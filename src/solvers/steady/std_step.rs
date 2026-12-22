//! HEC-RAS `STD_REAL` trial sequence (standard step), moved out of
//! `solve_step_varying_flow_outcome_with_options` unchanged so that other solvers (the four-section
//! bridge) can reuse it. Behavior is bit-identical to the former inline closure; see
//! docs/development/BRIDGE_STDSTEP_LATTICE_PLAN.md, step 1.

use super::*;

/// Everything the trial loop reads from the surrounding step besides the trial evaluator.
pub(super) struct StdRealEnv<'a> {
    pub z2_min: f64,
    pub tols: StepTolerances,
    pub is_subcritical: bool,
    pub d_prev: f64,
    pub has_ineff_override: bool,
    pub y1: f64,
    pub ws_crit: f64,
    /// Alternate bisection on even bracketed trials (`iter >= 12`) in subcritical flow too
    /// (verified in HEC-RAS `B_STDSTP` logs for Wailupe `w0_75` and `w0_9`).
    pub bisect_even_subcritical: bool,
    /// HEC-RAS `WSCHECK` fallback for a minimum-error trial.
    pub minimum_error_fallback:
        &'a dyn Fn(f64, f64, Option<(f64, f64)>, Option<(f64, f64)>, Option<f64>, f64, f64) -> StepOutcome,
}

/// Runs the `STD_REAL` trials. `eval_branch(y2)` returns `(WS_computed - WS_assumed, friction slope)`
/// for the assumed level `y2`, or `None` when the section has no flow area there.
pub(super) fn std_real_trials(
    env: &StdRealEnv<'_>,
    eval_branch: &dyn Fn(f64) -> Option<(f64, f64)>,
    w_start: f64,
    lower_bound: f64,
    upper_bound: Option<f64>,
    ws_crit_b: f64,
) -> Option<StepOutcome> {
    let StdRealEnv {
        z2_min,
        tols,
        is_subcritical,
        d_prev,
        has_ineff_override,
        y1: _y1,
        ws_crit: _ws_crit,
        bisect_even_subcritical,
        minimum_error_fallback,
    } = *env;
    let yc_b = (ws_crit_b - z2_min).max(0.0);
    // Hardcoded 0.01 ft secant denominator guard verified in both default (0.01 ft) and tight
    // (0.0001 ft) HEC-RAS 7.0.2 level-6 logs.
    const SECANT_DE_GUARD: f64 = HEC_SECANT_DE_GUARD_M;

    let mut w = w_start;
    let mut prev_trial: Option<(f64, f64)> = None;
    let mut best: Option<(f64, f64, f64)> = None;
    let mut last_sf: Option<f64> = None;
    let mut neg_bracket: Option<(f64, f64)> = None;
    let mut pos_bracket: Option<(f64, f64)> = None;
    let mut crit_hits: usize = 0;
    let mut sup_crit_hits: usize = 0;
    let mut probe_stage: u8 = 0;

    for iter in 0..=tols.max_trials {
        // Ensure the trial elevation has wet area (e.g. V-bed, or ineffective/blocked zone
        // covering the entire width below a trigger elevation).
        let eval = match eval_branch(w) {
            Some(v) => Some(v),
            None => {
                let mut w_wet = w;
                let mut found = None;
                let max_bumps = if is_subcritical { 400 } else { 12 };
                for _ in 0..max_bumps {
                    if is_subcritical {
                        w_wet += 0.05;
                    } else {
                        let d = (w_wet - z2_min).max(1e-5);
                        w_wet = (z2_min + d * 10.0).min(ws_crit_b - 1e-5);
                    }
                    if let Some(v) = eval_branch(w_wet) {
                        w = w_wet;
                        found = Some(v);
                        break;
                    }
                }
                found
            }
        };
        let Some((err, sf)) = eval else {
            break;
        };
        last_sf = Some(sf);

        let ws_comp = w + err;
        if ws_comp > z2_min + 1e-5 || best.is_none() {
            if best.is_none_or(|b| err.abs() < b.1.abs()) {
                best = Some((w, err, sf));
            }
        }
        if is_subcritical {
            // Subcritical residual decreases with WSEL: err > 0 is lower bound, err < 0 is upper bound.
            // Ignore Trial 0 evaluations strictly below `lower_bound` (when `calc_critical_always`
            // is false) because they lie on the supercritical branch with opposite residual slope.
            if w >= lower_bound - 1e-5 {
                if err > 0.0 && pos_bracket.is_none_or(|b| w > b.0) {
                    pos_bracket = Some((w, err));
                } else if err < 0.0 && neg_bracket.is_none_or(|b| w < b.0) {
                    neg_bracket = Some((w, err));
                }
            }
        } else {
            // Supercritical residual increases with WSEL: err < 0 is lower bound, err > 0 is upper bound.
            if err < 0.0 && neg_bracket.is_none_or(|b| w > b.0) {
                neg_bracket = Some((w, err));
            } else if err > 0.0 && pos_bracket.is_none_or(|b| w < b.0) {
                pos_bracket = Some((w, err));
            }
        }

        // Stopping check: |WS_calc - WS_assumed| <= std_step_tol.
        if err.abs() <= tols.std_step_tol {
            if !is_subcritical {
                // Supercritical stops immediately and reports WS_assumed, provided the
                // trial is strictly below critical depth (or computed WSEL <= ws_crit_b).
                if (w < ws_crit_b - 1e-5 || ws_comp <= ws_crit_b + 1e-6)
                    && w <= ws_crit_b + 1e-6
                    && w > z2_min + 1e-5
                {
                    return Some(StepOutcome {
                        wsel: w,
                        case: StandardStepCase::Balanced,
                        sf: Some(sf),
                        err: err.abs(),
                    });
                }
            } else if ws_comp >= lower_bound - 1e-6
                && upper_bound.is_none_or(|u| ws_comp <= u + 1e-6)
            {
                // Subcritical performs one final evaluation at WS_calc and reports WS_calc.
                match eval_branch(ws_comp) {
                    Some((err_f, sf_f)) if err_f.abs() <= tols.std_step_tol => {
                        return Some(StepOutcome {
                            wsel: ws_comp,
                            case: StandardStepCase::Balanced,
                            sf: Some(sf_f),
                            err: err_f.abs(),
                        });
                    }
                    Some((err_f, sf_f)) => {
                        // Discontinuity jump between w and ws_comp: do not accept yet.
                        if ws_comp + err_f > z2_min + 1e-5
                            && best.is_none_or(|b| err_f.abs() < b.1.abs())
                        {
                            best = Some((ws_comp, err_f, sf_f));
                        }
                        prev_trial = Some((w, err));
                        w = ws_comp;
                        continue;
                    }
                    None => {
                        return Some(StepOutcome {
                            wsel: ws_comp,
                            case: StandardStepCase::Balanced,
                            sf: Some(sf),
                            err: err.abs(),
                        });
                    }
                }
            }
        }

        if iter == tols.max_trials {
            break;
        }

        // Subcritical critical-depth probes (+0.20*yc and +0.40*yc) after hitting the floor
        // twice with negative error, matching STD_REAL logs before defaulting to critical.
        if is_subcritical && !has_ineff_override {
            if probe_stage == 0 && (w - lower_bound).abs() <= 1e-5 && err < 0.0 {
                crit_hits += 1;
                if crit_hits >= 2 {
                    // HEC-RAS checks ws_crit + std_step_tol when |err| <= std_step_tol at
                    // ws_crit (verified in hold_1_3 RS 11.4 and mx_q50 RS 6.5 logs).
                    if err.abs() <= tols.std_step_tol {
                        let w_bump = lower_bound + tols.std_step_tol;
                        if upper_bound.is_none_or(|u| w_bump <= u + 1e-6) {
                            if let Some((err_b, sf_b)) = eval_branch(w_bump) {
                                if err_b.abs() <= tols.std_step_tol {
                                    return Some(StepOutcome {
                                        wsel: w_bump,
                                        case: StandardStepCase::Balanced,
                                        sf: Some(sf_b),
                                        err: err_b.abs(),
                                    });
                                }
                            }
                        }
                    }
                    probe_stage = 1;
                    prev_trial = None;
                    let delta = (0.20 * yc_b).max(0.2 * FT_TO_M);
                    w = lower_bound + delta;
                    if let Some(cap) = upper_bound {
                        w = w.min(cap);
                    }
                    continue;
                }
            } else if probe_stage == 1 {
                if err >= 0.0 {
                    probe_stage = 3;
                } else {
                    probe_stage = 2;
                    prev_trial = None;
                    let delta = (0.40 * yc_b).max(0.4 * FT_TO_M);
                    w = lower_bound + delta;
                    if let Some(cap) = upper_bound {
                        w = w.min(cap);
                    }
                    continue;
                }
            } else if probe_stage == 2 {
                if err >= 0.0 {
                    probe_stage = 3;
                } else {
                    return Some(StepOutcome {
                        wsel: ws_crit_b,
                        case: StandardStepCase::CriticalDepth,
                        sf: eval_branch(ws_crit_b).map(|(_, sf)| sf),
                        err: err.abs(),
                    });
                }
            }
        } else if is_subcritical && has_ineff_override && (w - lower_bound).abs() <= 1e-5 && err < 0.0 {
            // Legacy bridge ineffective-override floor at y1: accept y1 when nearly balanced.
            if err.abs() < 0.05 {
                return Some(StepOutcome {
                    wsel: w,
                    case: StandardStepCase::Balanced,
                    sf: Some(sf),
                    err: err.abs(),
                });
            }
        }

        let valid_bracket = match (neg_bracket, pos_bracket) {
            (Some((wn, _)), Some((wp, _))) if is_subcritical && wp < wn => Some((wp, wn)),
            (Some((wn, _)), Some((wp, _))) if !is_subcritical && wn < wp => Some((wn, wp)),
            _ => None,
        };

        // Supercritical below-bed computed WSEL (`ws_comp < z2_min`, physically impossible
        // negative depth):
        // - For `iter <= 3` with a previous trial, HEC-RAS damps 70% back toward `w_p`
        //   (`w + 0.7 * (w_p - w)`), keeping secant history when error has the same sign
        //   (verified in ex_wail1 RS 0.07, 0.22, 1.40, 1.18, new_w0_5 .083333*, and mx_q50
        //   RS 9.16666*) and resetting it on a sign flip (RS 0.17, 0.27, 0.11, 1.36).
        // - At `iter == 4` when moving upward with improving same-sign error (`w > w_p` and
        //   `|err| < |err_p|`), HEC-RAS takes a normal secant step out of the `iter <= 3`
        //   damping phase (verified across 9/9 logs: ex_wail1 0.07, 0.22, 1.40, 1.18,
        //   new_w0_5 .083333* P1/P2, new_w1_5 1.18 P1-P3).
        // - Otherwise for `iter > 3`: bisect when bracketed (WAILUPE.LOG Pass 3 I=4, .805*,
        //   1.12, .374286*); bisect `0.5 * (w_p + ws_crit_b)` on an unbracketed downward 4x
        //   blow-up (verified to <=0.005 ft across 26/26 WAILUPE.LOG cases including RS 1.26,
        //   0.45, 1.18, 0.22, and new_w1_5 P3 RS 1.1425* I=4->5); else climb by +10% depth.
        let iter4_secant_exit = iter == 4
            && prev_trial.is_some_and(|(w_p, err_p)| {
                w > w_p && err * err_p > 0.0 && err.abs() < err_p.abs()
            });
        if !is_subcritical && iter < 10 && ws_comp < z2_min && !iter4_secant_exit {
            let (w_next, keep_prev) = if iter <= 3 && prev_trial.is_some() {
                let (w_p, err_p) = prev_trial.unwrap();
                (w + 0.7 * (w_p - w), err * err_p > 0.0)
            } else if let Some((b_lo, b_hi)) = valid_bracket {
                (0.5 * (b_lo + b_hi), false)
            } else if prev_trial.is_some_and(|(w_p, _)| w < w_p)
                && best.is_some_and(|(_, be, _)| err * be > 0.0 && err.abs() >= 4.0 * be.abs())
            {
                let (w_p, _) = prev_trial.unwrap();
                (0.5 * (w_p + ws_crit_b), false)
            } else {
                ((w + 0.10 * (w - z2_min)).min(ws_crit_b), false)
            };
            prev_trial = if keep_prev { Some((w, err)) } else { None };
            w = w_next.clamp(z2_min + 1e-5, ws_crit_b);
            continue;
        }

        // Supercritical divergence escape (iter < 10, unbracketed):
        // when |err| grows to >= 4x the best trial so far with the same sign, HEC-RAS
        // rejects the diverging step:
        // - err > 0: jump downward to 70% of the damped depth above bed (even when |de| < 0.01
        //   ft, verified to 0.0006 ft in WAILUPE w0_75 P3 RS 1.09* iter 8->9: 103.0806 vs
        //   103.08, plus .203333, .195).
        // - err < 0 (requires |de| >= 0.01 ft): halfway between the clamped secant target and
        //   `ws_crit` (preserving secant history) when iter == 9 or w_sec >= ws_crit, else
        //   halfway between `best_w` and `ws_crit` (verified to 0.001 ft in WAILUPE w0_75/w1_2
        //   .821667* and w1_5 0.89).
        if !is_subcritical
            && iter < 10
            && (neg_bracket.is_none() || pos_bracket.is_none())
        {
            if let Some((best_w, best_err, _)) = best {
                if err * best_err > 0.0 && err.abs() >= 4.0 * best_err.abs() {
                    if err > 0.0 {
                        prev_trial = None;
                        let w_damped = w + 0.7 * err;
                        w = (z2_min + 0.70 * (w_damped - z2_min)).max(z2_min + 1e-5);
                        continue;
                    } else if let Some((w_p, err_p)) = prev_trial {
                        if (err - err_p).abs() >= SECANT_DE_GUARD {
                            let w_sec = w - err * (w - w_p) / (err - err_p);
                            if iter == 9 || w_sec >= ws_crit_b {
                                let w_clamped = w_sec.clamp(z2_min + 1e-5, ws_crit_b);
                                prev_trial = Some((w, err));
                                w = 0.5 * (w_clamped + ws_crit_b);
                            } else {
                                prev_trial = None;
                                w = 0.5 * (best_w + ws_crit_b);
                            }
                            continue;
                        }
                    }
                }
            }
        }

        // Supercritical iter >= 10 escape when unbracketed with err <= 0:
        // At iter == 10 jump halfway between the minimum-error trial so far (`best_w`) and
        // `ws_crit`. At iter > 10, keep bisecting toward `ws_crit` when the step stalled
        // (|de| < 0.01 ft or error worsened, e.g. w0_75 0.45), but let normal secant run when
        // error moved meaningfully toward 0 (verified in WAILUPE w0_9 P3 RS 1.04 iter 10->11).
        if !is_subcritical
            && err <= 0.0
            && (neg_bracket.is_none() || pos_bracket.is_none())
            && iter >= 10
        {
            if iter > 10 && (w - ws_crit_b).abs() <= 1e-5 {
                break;
            }
            let secant_improving = iter > 10
                && prev_trial.is_some_and(|(_, err_p)| {
                    (err - err_p).abs() >= SECANT_DE_GUARD && err > err_p
                });
            if !secant_improving {
                let base_w = if iter == 10 {
                    best.map_or(w, |b| b.0).max(w).min(ws_crit_b)
                } else {
                    w
                };
                prev_trial = Some((w, err));
                w = 0.5 * (base_w + ws_crit_b);
                continue;
            }
        }

        // Compute next trial step: 70% on Trial 0 (or after reset), secant thereafter.
        // In supercritical, after the iter == 10 jump brackets the root, HEC-RAS alternates
        // bisection on even trials (iter = 12, 14, ...) and secant on odd trials (13, 15, ...).
        let dw = if (!is_subcritical || bisect_even_subcritical)
            && iter >= 12
            && iter % 2 == 0
            && valid_bracket.is_some()
        {
            let (b_lo, b_hi) = valid_bracket.unwrap();
            0.5 * (b_lo + b_hi) - w
        } else if let Some((w_p, err_p)) = prev_trial {
            let dw_prev = w - w_p;
            let de = err - err_p;
            let de_min = if iter < 10
                || (valid_bracket.is_none() && (iter == 10 || is_subcritical))
            {
                SECANT_DE_GUARD
            } else {
                1e-7
            };
            let mut step = if is_subcritical
                && iter >= 11
                && valid_bracket.is_none()
                && ws_comp < lower_bound
                && dw_prev * de > 0.0
            {
                // Computed WSEL dropped below critical depth across a levee/hump with
                // wrong-sign secant slope (verified in WAILUPE.LOG RS .433333* I=11 -> 20.55):
                // step downward toward critical depth instead of bouncing back upward.
                0.5 * (lower_bound - w)
            } else {
                let base = if de.abs() >= de_min && dw_prev.abs() >= 1e-9 {
                    -err * dw_prev / de
                } else {
                    0.7 * err
                };
                if is_subcritical && iter >= 10 && valid_bracket.is_none() {
                    // HEC-RAS Phase 2 subcritical probe (iter >= 10, unbracketed):
                    // add err.signum() * 0.10 ft to the normal step (0.7*err when
                    // |de| < 0.01 ft, secant when |de| >= 0.01 ft), verified to <=0.005 ft
                    // across WAILUPE.LOG RS .595/.6*, .322857*, .433333*, 0.09, and 1.175.
                    base + err.signum() * (0.10 * FT_TO_M)
                } else {
                    base
                }
            };
            // If a sign-change bracket is known and the step jumps outside it, bisect.
            // In subcritical flow before critical-depth probing (`probe_stage == 0`), if an
            // inverted bracket (`wn < wp`, e.g. across a non-monotonic overbank terrace as in
            // WAILUPE.LOG new_w1_5 P1 RS .84* I=3..20) attempts to step downward (`cand <= wp`)
            // onto an unphysical wrong-sign root, HEC-RAS's `cand <= wsl || cand >= wsh` check
            // bisects to `0.5 * (wp + wn)` instead.
            // At the Phase 1 -> Phase 2 handoff (iter == 10 in supercritical), HEC-RAS takes
            // the secant step before starting bracketed alternation at iter >= 11 (verified in
            // WAILUPE.LOG RS .475714* I=10 -> 23.88).
            if is_subcritical {
                if let Some((b_lo, b_hi)) = valid_bracket {
                    let cand = w + step;
                    if (b_hi - b_lo) > 1e-9 && (cand <= b_lo || cand >= b_hi) {
                        step = 0.5 * (b_lo + b_hi) - w;
                    }
                } else if probe_stage == 0 {
                    if let (Some((wn, _)), Some((wp, _))) = (neg_bracket, pos_bracket) {
                        let cand = w + step;
                        if wp > wn + 1e-9 && cand <= wp {
                            step = 0.5 * (wp + wn) - w;
                        }
                    }
                }
            } else if iter != 10 {
                if let Some((b_lo, b_hi)) = valid_bracket {
                    let cand = w + step;
                    if (b_hi - b_lo) > 1e-9 && (cand <= b_lo || cand >= b_hi) {
                        step = 0.5 * (b_lo + b_hi) - w;
                    }
                }
            }
            let max_jump = (2.0 * d_prev).max(5.0);
            if step.abs() > max_jump {
                step = step.signum() * max_jump;
            }
            step
        } else {
            let mut step = 0.7 * err;
            if iter == 0 && d_prev > 1e-6 {
                let max_step = 0.14 * d_prev;
                step = step.clamp(-max_step, max_step);
            }
            step
        };

        let mut w_next = w + dw;
        if is_subcritical {
            if w_next < lower_bound {
                w_next = lower_bound;
            }
            if let Some(cap) = upper_bound {
                if w_next > cap {
                    w_next = cap;
                }
            }
        } else {
            if w_next >= ws_crit_b {
                if iter <= 10 && (w - ws_crit_b).abs() <= 1e-5 {
                    sup_crit_hits += 1;
                    if sup_crit_hits <= 4 {
                        // Probe progressively below ws_crit (ws_crit + std_step_tol - 0.05*k*yc,
                        // k=1..4), verified across WAILUPE and CRITCREK level-6 logs to 0.0001 ft.
                        let probe_d = if yc_b > 1e-6 { yc_b } else { d_prev };
                        w_next = (ws_crit_b + tols.std_step_tol
                            - 0.05 * (sup_crit_hits as f64) * probe_d)
                            .max(z2_min + 1e-5);
                    } else {
                        w_next = ws_crit_b;
                    }
                } else {
                    w_next = ws_crit_b;
                }
            }
            // Supercritical iter == 10 escape when err > 0 and unbracketed: reduce trial
            // depth by 30% (verified across 13 WAILUPE P1/P2 sections, including 0.70*0.95*yc
            // when iter == 10 probed from ws_crit).
            if iter == 10
                && err > 0.0
                && (neg_bracket.is_none() || pos_bracket.is_none())
            {
                w_next = (z2_min + 0.70 * (w_next - z2_min)).max(z2_min + 1e-5);
            }
            if w_next <= z2_min + 1e-5 {
                // HEC-RAS clamps below-bed supercritical trials to halfway between bed and
                // critical depth (verified in WAILUPE.LOG RS .58 I=3 and RS .475714* I=3/4).
                w_next = (0.5 * (ws_crit_b + z2_min)).max(z2_min + 1e-5);
            }
        }

        prev_trial = Some((w, err));
        w = w_next;
    }

    let (best_w, best_err, best_sf) = best?;
    let ws_comp = best_w + best_err;
    Some(minimum_error_fallback(
        best_w,
        best_err,
        eval_branch(ws_comp),
        eval_branch(ws_crit_b),
        last_sf.or(Some(best_sf)),
        ws_crit_b,
        lower_bound,
    ))
}

/// Adapter for the four-section bridge (plan step 2): runs the same `STD_REAL` trial sequence
/// (`B_STDSTP`) for a subcritical bridge energy step. `eval(y2)` is the energy residual
/// `EG(y2) - (EG1 + losses(y2))` (zero at the exact root). Returns the `WSCHECK`-validated level
/// (`Balanced`, `MinimumError`, or `CriticalDepth`), or `None` if no valid wet trial was found so
/// the caller falls back to its exact-root solver.
pub(crate) fn bridge_subcritical_trials(
    z2_min: f64,
    bed_from: f64,
    w1: f64,
    ws_crit: f64,
    upper_bound: Option<f64>,
    std_step_tol: f64,
    eval: &dyn Fn(f64) -> Option<f64>,
) -> Option<f64> {
    let mut tols = StepTolerances::default();
    tols.std_step_tol = std_step_tol;
    let fallback = |y_trial: f64,
                    err_trial: f64,
                    comp_eval: Option<(f64, f64)>,
                    _crit: Option<(f64, f64)>,
                    sf: Option<f64>,
                    ws_crit_local: f64,
                    lower_bound_local: f64|
     -> StepOutcome {
        let ws_comp = y_trial + err_trial;
        let abs_err = err_trial.abs();
        if abs_err <= tols.std_step_tol
            && comp_eval.is_some_and(|(ec, _)| ec.abs() <= tols.std_step_tol)
            && ws_comp >= lower_bound_local - 1e-6
        {
            return StepOutcome {
                wsel: ws_comp,
                case: StandardStepCase::Balanced,
                sf,
                err: abs_err,
            };
        }
        if abs_err <= tols.max_error_tol && ws_comp > ws_crit_local + tols.max_error_tol {
            StepOutcome {
                wsel: ws_comp,
                case: StandardStepCase::MinimumError,
                sf,
                err: abs_err,
            }
        } else {
            StepOutcome {
                wsel: ws_crit_local,
                case: StandardStepCase::CriticalDepth,
                sf,
                err: abs_err,
            }
        }
    };
    let d_prev = (w1 - bed_from).max(0.0);
    let env = StdRealEnv {
        z2_min,
        tols,
        is_subcritical: true,
        d_prev,
        has_ineff_override: false,
        y1: w1,
        ws_crit,
        bisect_even_subcritical: true,
        minimum_error_fallback: &fallback,
    };
    let yc = (ws_crit - z2_min).max(0.0);
    let mut w0 = z2_min + d_prev;
    if yc > 0.0 {
        w0 = w0.max(ws_crit + 0.05 * yc);
    }
    let floor = ws_crit;
    w0 = w0.max(floor);
    if let Some(cap) = upper_bound {
        w0 = w0.min(cap);
    }
    // HEC-RAS error is WS_computed - WS_assumed = -(energy residual).
    let eval_err = |y2: f64| eval(y2).map(|r| (-r, 0.0));
    let out = std_real_trials(&env, &eval_err, w0, floor, upper_bound, ws_crit)?;
    // Plan step 3: fall back to the exact-root solver when `std_real_trials` defaults to critical
    // depth despite `residual(ws_crit) < 0` (meaning enough energy exists for a subcritical root,
    // e.g. secant trapped in a wrong-sign loop above critical on tight-tolerance bridge steps).
    if out.case == StandardStepCase::CriticalDepth && eval(ws_crit).is_some_and(|r| r < 0.0) {
        return None;
    }
    Some(out.wsel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_with<'a>(
        fallback: &'a dyn Fn(f64, f64, Option<(f64, f64)>, Option<(f64, f64)>, Option<f64>, f64, f64) -> StepOutcome,
    ) -> StdRealEnv<'a> {
        StdRealEnv {
            z2_min: 0.0,
            tols: StepTolerances::default(),
            is_subcritical: true,
            d_prev: 2.0,
            has_ineff_override: false,
            y1: 2.0,
            ws_crit: 1.0,
            bisect_even_subcritical: false,
            minimum_error_fallback: fallback,
        }
    }

    fn never_used(_: f64, _: f64, _: Option<(f64, f64)>, _: Option<(f64, f64)>, _: Option<f64>, _: f64, _: f64) -> StepOutcome {
        panic!("the minimum-error fallback must not run when the trials balance")
    }

    /// A flat energy balance with the computed level 5.0 m above the bed: the trials must stop
    /// within the standard-step tolerance of the root.
    #[test]
    fn linear_error_balances_at_the_root() {
        let env = env_with(&never_used);
        let eval = |w: f64| Some((5.0 - w, 0.001));
        let out = std_real_trials(&env, &eval, 2.0, 1.0, None, 1.0).expect("outcome");
        assert!(matches!(out.case, StandardStepCase::Balanced), "{:?}", out.case);
        assert!((out.wsel - 5.0).abs() <= env.tols.std_step_tol, "wsel {}", out.wsel);
    }

    /// A curved error function with a second, far root: the trials stay on the near root.
    #[test]
    fn curved_error_stays_on_the_near_root() {
        let env = env_with(&never_used);
        let eval = |w: f64| Some((4.0 - w + 0.05 * (w - 4.0) * (w - 4.0), 0.001));
        let out = std_real_trials(&env, &eval, 2.0, 1.0, None, 1.0).expect("outcome");
        assert!(matches!(out.case, StandardStepCase::Balanced), "{:?}", out.case);
        assert!((out.wsel - 4.0).abs() <= env.tols.std_step_tol, "wsel {}", out.wsel);
    }

    /// The same inputs always give the same trial result (no hidden state between calls).
    #[test]
    fn trials_are_deterministic() {
        let env = env_with(&never_used);
        let eval = |w: f64| Some((3.7 - w, 0.002));
        let a = std_real_trials(&env, &eval, 2.0, 1.0, None, 1.0).expect("a");
        let b = std_real_trials(&env, &eval, 2.0, 1.0, None, 1.0).expect("b");
        assert_eq!(a.wsel.to_bits(), b.wsel.to_bits());
        assert_eq!(a.err.to_bits(), b.err.to_bits());
    }

    /// Flat-slope bridge residual: `bridge_subcritical_trials` runs 0.7*err damping through
    /// Trial 10 and then enters the HEC-RAS Phase 2 `+0.10 ft` probe, stopping on the first
    /// trial lattice point with `|err| <= std_step_tol` (0.01 ft).
    #[test]
    fn bridge_trials_follow_phase2_lattice_on_flat_residual() {
        let tol = 0.01 * FT_TO_M;
        let target = 10.5;
        // Flat residual: d(res)/dw = 0.04 so |de| < 0.01 ft keeps 0.7*err until Phase 2.
        let eval = |w: f64| Some(0.04 * (w - target));
        let got = bridge_subcritical_trials(8.0, 8.0, 10.0, 9.8, None, tol, &eval)
            .expect("balanced on trial lattice");
        let err = eval(got).unwrap().abs();
        assert!(err <= tol, "expected |err| <= {tol}, got {err} at w={got}");
        assert!(got > 10.0 && got < target, "stopped on Phase 2 lattice below exact root: {got}");
    }

    /// Plan step 3 exact-root fallback: when `std_real_trials` gets trapped in a wrong-sign
    /// secant loop and defaults to `CriticalDepth` even though `residual(ws_crit) < 0`,
    /// `bridge_subcritical_trials` returns `None` so the caller falls back to the exact root.
    #[test]
    fn bridge_trials_returns_none_when_critical_fallback_contradicts_negative_residual() {
        let tol = 0.0001 * FT_TO_M;
        // Non-monotonic residual: negative at critical (10.0) and even more negative slightly
        // above critical (creating a wrong-sign secant slope back to floor), then crossing 0
        // high above.
        let eval = |w: f64| {
            let d = w - 10.0;
            if d < 1.0 {
                Some(-0.05 - 0.15 * d)
            } else {
                Some(-0.20 + 0.5 * (d - 1.0))
            }
        };
        let got = bridge_subcritical_trials(7.0, 7.0, 10.0, 10.0, None, tol, &eval);
        assert!(
            got.is_none(),
            "expected None exact-root fallback when residual(ws_crit) < 0, got {got:?}"
        );
    }

    /// Under-deck `upper_bound` cap prevents secant steps from leaping over a bridge high chord
    /// onto an over-roadway branch when a pressurized under-deck root is bracketed below the cap.
    #[test]
    fn bridge_trials_respects_high_chord_upper_bound() {
        let tol = 0.01 * FT_TO_M;
        let high_chord = 12.0;
        // Under-deck root at 11.75 (below high_chord = 12.0); over-deck root at 14.5.
        let eval = |w: f64| {
            if w <= high_chord {
                Some(if w < 11.5 { -0.4 + 0.1 * (w - 10.0) } else { 1.0 * (w - 11.75) })
            } else {
                Some(0.5 * (w - 14.5))
            }
        };
        let got = bridge_subcritical_trials(8.0, 8.0, 10.2, 10.0, Some(high_chord - 1e-4), tol, &eval)
            .expect("under-deck root");
        assert!(
            (got - 11.75).abs() <= tol,
            "expected under-deck root ~11.75 below high_chord {high_chord}, got {got}"
        );
    }

    /// Inverted subcritical bracket (`wn < wp` before critical-depth probing, matching HEC-RAS
    /// WAILUPE.LOG `new_w1_5` P1 RS `.84*` I=3..20): when a non-monotonic overbank terrace creates
    /// `err < 0` at `wn` and `err > 0` at `wp > wn`, a downward secant step (`cand <= wp`) toward
    /// the unphysical wrong-sign root must bisect to `0.5 * (wp + wn)` so `WSCHECK` keeps the
    /// physical upper `MinimumError` trial instead of converging onto the wrong-sign crossing.
    #[test]
    fn inverted_subcritical_bracket_bisects_instead_of_taking_wrong_sign_root() {
        let min_err_fb = |y_trial: f64,
                          err_trial: f64,
                          _comp: Option<(f64, f64)>,
                          _crit: Option<(f64, f64)>,
                          sf: Option<f64>,
                          _ws_crit: f64,
                          _lower: f64|
         -> StepOutcome {
            StepOutcome {
                wsel: y_trial + err_trial,
                case: StandardStepCase::MinimumError,
                sf,
                err: err_trial.abs(),
            }
        };
        let env = StdRealEnv {
            z2_min: 17.0,
            tols: StepTolerances::default(),
            is_subcritical: true,
            d_prev: 3.5,
            has_ineff_override: false,
            y1: 20.5,
            ws_crit: 20.96,
            bisect_even_subcritical: false,
            minimum_error_fallback: &min_err_fb,
        };
        // Non-monotonic error mirroring WAILUPE new_w1_5 P1 RS .84* (m):
        // err < 0 at 21.12 -> 21.04 -> 20.96 (err decreases on last step so secant jumps up),
        // err = +0.015 m at 21.43 (wrong-sign zero crossing near 21.38 m).
        let eval = |w: f64| {
            let e = if w <= 21.04 {
                -0.075 - 0.20 * (21.04 - w)
            } else if w <= 21.25 {
                -0.075 - 0.45 * (w - 21.04)
            } else {
                -0.17 + 1.03 * (w - 21.25)
            };
            Some((e, 0.015))
        };
        let out = std_real_trials(&env, &eval, 21.12, 20.96, None, 20.96).expect("outcome");
        assert!(
            matches!(out.case, StandardStepCase::MinimumError),
            "expected MinimumError (not wrong-sign Balanced root), got {:?} at {:.4}",
            out.case,
            out.wsel
        );
        assert!(
            out.wsel > 21.42,
            "expected WSCHECK to adopt physical upper trial (>21.42 m), got {:.4}",
            out.wsel
        );
    }

    /// Supercritical unbracketed below-bed blow-up at `iter > 3` (verified to <=0.005 ft across
    /// 26/26 WAILUPE.LOG cases including RS 1.26, 0.45, and new_w1_5 P3 RS 1.1425* I=4->5):
    /// instead of crawling up by +10% depth from the blown-up trial, HEC-RAS jumps halfway
    /// between the previous trial `w_p` and `ws_crit` (`0.5 * (w_p + ws_crit)`).
    #[test]
    fn supercritical_below_bed_unbracketed_after_iter3_bisects_prev_toward_critical() {
        let min_err_fb = |y_trial: f64,
                          err_trial: f64,
                          _comp: Option<(f64, f64)>,
                          _crit: Option<(f64, f64)>,
                          sf: Option<f64>,
                          _ws_crit: f64,
                          _lower: f64|
         -> StepOutcome {
            StepOutcome {
                wsel: y_trial + err_trial,
                case: StandardStepCase::MinimumError,
                sf,
                err: err_trial.abs(),
            }
        };
        let mut tols = StepTolerances::default();
        tols.max_trials = 6;
        let env = StdRealEnv {
            z2_min: 100.0,
            tols,
            is_subcritical: false,
            d_prev: 10.0,
            has_ineff_override: false,
            y1: 112.0,
            ws_crit: 110.0,
            bisect_even_subcritical: false,
            minimum_error_fallback: &min_err_fb,
        };
        // Record visited trial elevations; trigger a downward secant blow-up at iter 4 (`w < 105`
        // gives `ws_comp < z2_min = 100`) after `w_3 = 109.6`, verifying `w_5 = 0.5*(109.6 + 110.0) = 109.8`.
        let visited = std::cell::RefCell::new(Vec::<f64>::new());
        let eval = |w: f64| {
            visited.borrow_mut().push(w);
            let n = visited.borrow().len();
            let err = match n {
                1 => -0.20, // iter 0 at 109.0 -> w1 = 108.86
                2 => -0.25, // iter 1 at 108.86 -> secant jumps up toward 109.56
                3 => -0.15, // iter 2 -> continues up toward 109.6+
                4 => -0.17, // iter 3 at w_p (~109.6): err worsened -> secant shoots down below 105!
                _ if w < 107.0 => -20.0, // iter 4: ws_comp < z2_min (100.0)
                _ => -0.12, // iter 5 at 0.5*(w_p + ws_crit)
            };
            Some((err, 0.02))
        };
        let _ = std_real_trials(&env, &eval, 109.0, 100.0, None, 110.0).expect("outcome");
        let v = visited.borrow();
        assert!(v.len() >= 6, "expected at least 6 trials, got {:?}", *v);
        let w3 = v[3];
        let w4 = v[4];
        let w5 = v[5];
        assert!(w4 < 107.0, "expected blow-up trial at iter 4, got w4={w4:.4} (all={v:?})");
        let expected_w5 = 0.5 * (w3 + 110.0);
        assert!(
            (w5 - expected_w5).abs() < 1e-6,
            "expected iter 5 to bisect 0.5*(w3+ws_crit)={expected_w5:.4}, got w5={w5:.4} (all={v:?})"
        );
    }

    /// Supercritical below-bed oscillation on `iter = 1..=3` followed by `iter == 4` secant exit
    /// (verified on HEC-RAS A13 P3 RS 720, ex_wail1 RS 0.22/1.40/1.18, and new_w0_5 RS .083333*):
    /// `iter = 1..=3` damps 70% back toward `w_p` while preserving same-sign secant history, and
    /// `iter == 4` exits upward via secant when error improves.
    #[test]
    fn supercritical_below_bed_iter1_to_3_damps_and_iter4_exits_via_secant() {
        let min_err_fb = |y_trial: f64,
                          err_trial: f64,
                          _comp: Option<(f64, f64)>,
                          _crit: Option<(f64, f64)>,
                          sf: Option<f64>,
                          _ws_crit: f64,
                          _lower: f64|
         -> StepOutcome {
            StepOutcome {
                wsel: y_trial + err_trial,
                case: StandardStepCase::MinimumError,
                sf,
                err: err_trial.abs(),
            }
        };
        let mut tols = StepTolerances::default();
        tols.max_trials = 6;
        let env = StdRealEnv {
            z2_min: 100.0,
            tols,
            is_subcritical: false,
            d_prev: 5.0,
            has_ineff_override: false,
            y1: 112.0,
            ws_crit: 108.0,
            bisect_even_subcritical: false,
            minimum_error_fallback: &min_err_fb,
        };
        let visited = std::cell::RefCell::new(Vec::<f64>::new());
        // At iter 0 (w = 103.5), ws_comp = 101.5 > z2_min (100.0), so iter 0 steps down by
        // -0.14 * d_prev = -0.7 to w = 102.8. Below 103.4, err = -5.0 + 10.0 * (w - 103.5) has
        // ws_comp < 100.0 and root at 104.0: iter 1..3 damp 70% back and forth, and iter 4
        // exits via secant directly to 104.0!
        let eval = |w: f64| {
            visited.borrow_mut().push(w);
            let err = if (w - 103.5).abs() < 1e-9 {
                -2.5
            } else {
                -5.0 + 10.0 * (w - 103.5)
            };
            Some((err, 0.02))
        };
        let out = std_real_trials(&env, &eval, 103.5, 100.0, None, 108.0).expect("outcome");
        let v = visited.borrow();
        assert_eq!(out.case, StandardStepCase::Balanced);
        assert!((out.wsel - 104.0).abs() < 1e-4, "expected root 104.0, got {:.4} (v={v:?})", out.wsel);
        // iter 0: 103.5 -> iter 1: 102.8 (0.14*5=0.7) -> iter 2: 102.8+0.7*0.7=103.29
        // -> iter 3: 103.29+0.7*(102.8-103.29)=102.947 -> iter 4: 102.947+0.7*(103.29-102.947)=103.1871
        // -> iter 5: exact secant to 104.0!
        assert!((v[1] - 102.8).abs() < 1e-6, "v={v:?}");
        assert!((v[2] - 103.29).abs() < 1e-6, "v={v:?}");
        assert!((v[3] - 102.947).abs() < 1e-6, "v={v:?}");
        assert!((v[4] - 103.1871).abs() < 1e-6, "v={v:?}");
        assert!((v[5] - 104.0).abs() < 1e-6, "expected iter 4 secant exit to 104.0, got v={v:?}");
    }
}
