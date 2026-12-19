//! Diagnostic binary comparing STREAM-1D FourSectionBridge flow split (opening vs weir)
//! against HEC-RAS at HEC-RAS's fixed upstream EG (section 3) and downstream WS (section 2).
//!
//! Reads a JSON payload on stdin containing:
//!   - `dump_path`: path to Baxter `dump.json`
//!   - `rows`: array of HEC-RAS sweep rows (reach, profile, bridge_idx, eg_us_ft, ws_us_ft,
//!     tw_ds_ft, q_total_cfs, q_bridge_cfs, q_weir_cfs, sub_rep, hec_regime)
//! Writes a JSON array of diagnostic results to stdout.

use std::collections::HashMap;
use std::io::{self, Read};

use serde::{Deserialize, Serialize};
use stream1d::solvers::bridge::four_section::FourSectionBridge;
use stream1d::solvers::steady::{solve_steady, with_four_section_bridge, SteadyInputs};
use stream1d::utils::{CFS_TO_CMS, FT_TO_M};

#[derive(Deserialize)]
struct DumpCase {
    name: String,
    payload: SteadyInputs,
}

#[derive(Deserialize)]
struct InputSpec {
    dump_path: String,
    rows: Vec<HecRow>,
}

#[derive(Deserialize, Clone)]
struct HecRow {
    reach: String,
    case_suffix: String,
    profile: String,
    bridge_idx: usize,
    eg_us_ft: f64,
    ws_us_ft: f64,
    tw_ds_ft: f64,
    q_total_cfs: f64,
    q_bridge_cfs: f64,
    q_weir_cfs: f64,
    sub_rep: f64,
    hec_regime: String,
}

#[derive(Serialize)]
struct RowOutput {
    reach: String,
    profile: String,
    hec_regime: String,
    // Inputs
    eg_us_ft: f64,
    ws_us_ft: f64,
    tw_ds_ft: f64,
    q_total_hec_cfs: f64,
    q_bridge_hec_cfs: f64,
    q_weir_hec_cfs: f64,
    sub_hec: f64,
    // Geometry diagnostics
    low_chord_max_bu_ft: f64,
    low_chord_max_bd_ft: f64,
    min_weir_elev_ft: f64,
    area_bu_ft2: f64,
    area_bd_ft2: f64,
    // Engine weir at fixed (EG_hec, TW_hec)
    q_weir_eng_cfs: f64,
    weir_sub_eng: f64,
    weir_face_eng: String,
    dq_weir_deg_cfs_per_ft: f64,
    // Engine pressure flow at fixed (EG_hec, TW_hec)
    q_press_eng_cfs: f64,
    press_mode: String,
    dq_press_deg_cfs_per_ft: f64,
    // Engine low-flow energy (full section, as unmodified engine runs) at fixed (EG_hec, TW_hec)
    q_energy_full_cfs: f64,
    dq_energy_full_deg_cfs_per_ft: f64,
    // Engine low-flow energy (opening only, blocking over-road spans[1]) at fixed (EG_hec, TW_hec)
    q_energy_open_cfs: f64,
    dq_energy_open_deg_cfs_per_ft: f64,
    // Actual engine solve_upstream(TW_hec, Q_total_hec)
    solved_regime: String,
    solved_ws_ft: f64,
    solved_eg_ft: f64,
    solved_q_weir_cfs: f64,
    // Intermediate diagnostics from solve_upstream logic
    low_flow_eg_ft: f64,
    energy_only_eg_ft: f64,
    pw_eg_ft: f64,
    pw_q_weir_cfs: f64,
    pw_sub: f64,
    // Finite-difference dEG checks (using regime-matched engine model)
    engine_model_used: String,
    q_open_used_cfs: f64,
    q_weir_used_cfs: f64,
    q_total_used_cfs: f64,
    dq_tot_deg_cfs_per_ft: f64,
    deg_needed_fd_ft: f64,
    deg_from_open_ft: f64,
    deg_from_weir_ft: f64,
    // Also P&W or E+W split finite difference (opening-only + weir) for E+W rows
    deg_ew_split_fd_ft: f64,
    deg_ew_from_open_ft: f64,
    deg_ew_from_weir_ft: f64,
}

/// Invert `energy_grade(Section::Two, ws_fn(q), q_bound) == target_eg` for `q >= 0`.
/// When `opening_only` is true, `q_total_cms` is used at bounding sections 2 & 3 while `q`
/// flows through the bridge opening (`BdOpen` -> `BuOpen`), matching HEC-RAS E+W.
fn solve_q_for_energy_fn(
    bridge: &FourSectionBridge<'_>,
    tw_m: f64,
    target_eg_m: f64,
    q_total_cms: f64,
    q_guess_cms: f64,
    opening_only: bool,
) -> f64 {
    let eg_of = |q: f64| {
        if opening_only {
            let w = bridge.diagnostic_energy_opening_answer(tw_m, q_total_cms, q);
            bridge.diagnostic_energy_grade_upstream(w, q_total_cms)
        } else {
            let w = bridge.diagnostic_energy_answer(tw_m, q);
            bridge.diagnostic_energy_grade_upstream(w, q)
        }
    };
    if target_eg_m <= tw_m {
        return 0.0;
    }
    let mut lo = (0.5 * q_guess_cms).max(1.0);
    while eg_of(lo) > target_eg_m && lo > 1e-3 {
        lo *= 0.5;
    }
    let mut hi = (1.5 * q_guess_cms).max(100.0);
    while eg_of(hi) < target_eg_m && hi < 1e7 {
        lo = hi;
        hi *= 2.0;
    }
    for _ in 0..38 {
        let mid = 0.5 * (lo + hi);
        if eg_of(mid) < target_eg_m {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn main() {
    let mut stdin_buf = String::new();
    io::stdin().read_to_string(&mut stdin_buf).expect("read stdin");
    let spec: InputSpec = serde_json::from_str(&stdin_buf).expect("parse stdin JSON");

    let dump_str = std::fs::read_to_string(&spec.dump_path).expect("read dump.json");
    let dump: Vec<DumpCase> = serde_json::from_str(&dump_str).expect("parse dump.json");

    let mut payloads: HashMap<String, SteadyInputs> = HashMap::new();
    for case in dump {
        for suffix in ["Upper Reach 3", "Lower Reach 3"] {
            if case.name.ends_with(suffix) {
                payloads.insert(suffix.to_string(), case.payload.clone());
            }
        }
    }

    // Sanity check: confirm with_four_section_bridge matches solve_steady on both reaches.
    for suffix in ["Upper Reach 3", "Lower Reach 3"] {
        let inp = payloads.get(suffix).expect("missing Baxter payload");
        let steady = solve_steady(inp);
        let bs = inp.bridge_stations.as_ref().unwrap()[1];
        let mut pairs: Vec<(f64, f64)> = inp
            .cross_sections
            .iter()
            .zip(&steady.wsel)
            .map(|(xs, &w)| (xs.station, w))
            .collect();
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let idx = pairs.windows(2).position(|w| w[0].0 >= bs && w[1].0 <= bs).unwrap();
        let ws_up_steady = pairs[idx].1;
        let ws_dn_steady = pairs[idx + 1].1;
        let q_cms = inp.flow_rate * CFS_TO_CMS;
        let solved = with_four_section_bridge(inp, 1, |b| b.solve_upstream(ws_dn_steady * FT_TO_M, q_cms))
            .expect("build bridge");
        let diff_ft = (solved.wsel / FT_TO_M - ws_up_steady).abs();
        eprintln!(
            "[parity check] {}: solve_steady WS_up={:.6} ft vs with_four_section_bridge={:.6} ft (diff={:.2e} ft, regime={})",
            suffix,
            ws_up_steady,
            solved.wsel / FT_TO_M,
            diff_ft,
            solved.regime
        );
        assert!(diff_ft < 1e-6, "parity mismatch on {}: {}", suffix, diff_ft);
    }

    let deg_ft = 1e-3_f64;
    let deg_m = deg_ft * FT_TO_M;

    let mut outputs = Vec::with_capacity(spec.rows.len());
    for row in &spec.rows {
        let inp = payloads.get(&row.case_suffix).expect("payload suffix");
        let out = with_four_section_bridge(inp, row.bridge_idx, |bridge| {
            let eg_m = row.eg_us_ft * FT_TO_M;
            let tw_m = row.tw_ds_ft * FT_TO_M;
            let q_tot_cms = row.q_total_cfs * CFS_TO_CMS;

            let (lc_bu_m, lc_bd_m) = bridge.diagnostic_low_chord_max();
            let min_weir_m = bridge.diagnostic_min_weir_elevation();

            // 1. Engine weir flow & finite difference dQ_weir/dEG
            let (q_weir_cms, weir_sub, weir_face) = bridge.diagnostic_weir_flow(eg_m, tw_m, q_tot_cms);
            let q_weir_p = bridge.diagnostic_weir_flow(eg_m + deg_m, tw_m, q_tot_cms).0;
            let q_weir_m = bridge.diagnostic_weir_flow(eg_m - deg_m, tw_m, q_tot_cms).0;
            let dq_weir_deg = (q_weir_p - q_weir_m) / CFS_TO_CMS / (2.0 * deg_ft);

            // 2. Engine pressure flow & finite difference dQ_press/dEG
            let (q_press_cms, press_mode, area_bu_m2, area_bd_m2) =
                bridge.diagnostic_pressure_flow(eg_m, tw_m, q_tot_cms);
            let q_press_p = bridge.diagnostic_pressure_flow(eg_m + deg_m, tw_m, q_tot_cms).0;
            let q_press_m = bridge.diagnostic_pressure_flow(eg_m - deg_m, tw_m, q_tot_cms).0;
            let dq_press_deg = (q_press_p - q_press_m) / CFS_TO_CMS / (2.0 * deg_ft);

            // 3. Engine low-flow energy (only needed on low-flow E+W rows where EG <= low_chord_max)
            let (q_efull_cms, dq_efull_deg, q_eopen_cms, dq_eopen_deg) = if eg_m <= lc_bu_m {
                let q_ef = solve_q_for_energy_fn(bridge, tw_m, eg_m, q_tot_cms, q_tot_cms, false);
                let q_ef_p = solve_q_for_energy_fn(bridge, tw_m, eg_m + deg_m, q_tot_cms, q_ef, false);
                let q_ef_m = solve_q_for_energy_fn(bridge, tw_m, eg_m - deg_m, q_tot_cms, q_ef, false);
                let dq_ef = (q_ef_p - q_ef_m) / CFS_TO_CMS / (2.0 * deg_ft);

                let q_eo = solve_q_for_energy_fn(
                    bridge,
                    tw_m,
                    eg_m,
                    q_tot_cms,
                    row.q_bridge_cfs * CFS_TO_CMS,
                    true,
                );
                let q_eo_p = solve_q_for_energy_fn(bridge, tw_m, eg_m + deg_m, q_tot_cms, q_eo, true);
                let q_eo_m = solve_q_for_energy_fn(bridge, tw_m, eg_m - deg_m, q_tot_cms, q_eo, true);
                let dq_eo = (q_eo_p - q_eo_m) / CFS_TO_CMS / (2.0 * deg_ft);
                (q_ef, dq_ef, q_eo, dq_eo)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

            // 5. Actual engine solve_upstream(TW_hec, Q_total_hec)
            let solved = bridge.solve_upstream(tw_m, q_tot_cms);
            let solved_eg_m = bridge.diagnostic_energy_grade_upstream(solved.wsel, q_tot_cms);
            let low_ws_m = bridge.diagnostic_low_flow_answer(tw_m, q_tot_cms);
            let low_eg_m = bridge.diagnostic_energy_grade_upstream(low_ws_m, q_tot_cms);
            let en_ws_m = bridge.diagnostic_energy_answer(tw_m, q_tot_cms);
            let en_eg_m = bridge.diagnostic_energy_grade_upstream(en_ws_m, q_tot_cms);
            let pw_eg_m = bridge.diagnostic_pressure_weir_energy(tw_m, q_tot_cms, true);
            let (pw_qw_cms, pw_sub, _) = bridge.diagnostic_weir_flow(pw_eg_m, tw_m, q_tot_cms);

            let q_weir_cfs = q_weir_cms / CFS_TO_CMS;
            let q_press_cfs = q_press_cms / CFS_TO_CMS;
            let q_efull_cfs = q_efull_cms / CFS_TO_CMS;
            let q_eopen_cfs = q_eopen_cms / CFS_TO_CMS;

            // Choose the regime-matched engine model:
            // - For P&W (EG > low_chord_max): pressure_flow + weir_flow
            // - For E+W (EG <= low_chord_max): low-flow opening-only energy + weir_flow
            let (model_used, q_open_used, q_weir_used, dq_tot_deg) = if eg_m > lc_bu_m {
                (
                    format!("pressure({}) + weir", press_mode),
                    q_press_cfs,
                    q_weir_cfs,
                    dq_press_deg + dq_weir_deg,
                )
            } else {
                (
                    "low_energy(opening) + weir".to_string(),
                    q_eopen_cfs,
                    q_weir_cfs,
                    dq_eopen_deg + dq_weir_deg,
                )
            };
            let q_tot_used = q_open_used + q_weir_used;
            let deg_needed_fd = (row.q_total_cfs - q_tot_used) / dq_tot_deg;
            let deg_from_open = (row.q_bridge_cfs - q_open_used) / dq_tot_deg;
            let deg_from_weir = (row.q_weir_cfs - q_weir_used) / dq_tot_deg;

            // Split E+W diagnostic (opening-only energy + engine weir) on E+W rows
            let (deg_ew_fd, deg_ew_open, deg_ew_weir) = if eg_m <= lc_bu_m {
                let dq_ew_deg = dq_eopen_deg + dq_weir_deg;
                let q_ew_tot = q_eopen_cfs + q_weir_cfs;
                (
                    (row.q_total_cfs - q_ew_tot) / dq_ew_deg,
                    (row.q_bridge_cfs - q_eopen_cfs) / dq_ew_deg,
                    (row.q_weir_cfs - q_weir_cfs) / dq_ew_deg,
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            RowOutput {
                reach: row.reach.clone(),
                profile: row.profile.clone(),
                hec_regime: row.hec_regime.clone(),
                eg_us_ft: row.eg_us_ft,
                ws_us_ft: row.ws_us_ft,
                tw_ds_ft: row.tw_ds_ft,
                q_total_hec_cfs: row.q_total_cfs,
                q_bridge_hec_cfs: row.q_bridge_cfs,
                q_weir_hec_cfs: row.q_weir_cfs,
                sub_hec: row.sub_rep,
                low_chord_max_bu_ft: lc_bu_m / FT_TO_M,
                low_chord_max_bd_ft: lc_bd_m / FT_TO_M,
                min_weir_elev_ft: min_weir_m / FT_TO_M,
                area_bu_ft2: area_bu_m2 / (FT_TO_M * FT_TO_M),
                area_bd_ft2: area_bd_m2 / (FT_TO_M * FT_TO_M),
                q_weir_eng_cfs: q_weir_cfs,
                weir_sub_eng: weir_sub,
                weir_face_eng: weir_face.to_string(),
                dq_weir_deg_cfs_per_ft: dq_weir_deg,
                q_press_eng_cfs: q_press_cfs,
                press_mode: press_mode.to_string(),
                dq_press_deg_cfs_per_ft: dq_press_deg,
                q_energy_full_cfs: q_efull_cfs,
                dq_energy_full_deg_cfs_per_ft: dq_efull_deg,
                q_energy_open_cfs: q_eopen_cfs,
                dq_energy_open_deg_cfs_per_ft: dq_eopen_deg,
                solved_regime: solved.regime.to_string(),
                solved_ws_ft: solved.wsel / FT_TO_M,
                solved_eg_ft: solved_eg_m / FT_TO_M,
                solved_q_weir_cfs: solved.q_weir / CFS_TO_CMS,
                low_flow_eg_ft: low_eg_m / FT_TO_M,
                energy_only_eg_ft: en_eg_m / FT_TO_M,
                pw_eg_ft: pw_eg_m / FT_TO_M,
                pw_q_weir_cfs: pw_qw_cms / CFS_TO_CMS,
                pw_sub,
                engine_model_used: model_used,
                q_open_used_cfs: q_open_used,
                q_weir_used_cfs: q_weir_used,
                q_total_used_cfs: q_tot_used,
                dq_tot_deg_cfs_per_ft: dq_tot_deg,
                deg_needed_fd_ft: deg_needed_fd,
                deg_from_open_ft: deg_from_open,
                deg_from_weir_ft: deg_from_weir,
                deg_ew_split_fd_ft: deg_ew_fd,
                deg_ew_from_open_ft: deg_ew_open,
                deg_ew_from_weir_ft: deg_ew_weir,
            }
        })
        .expect("build four_section bridge");
        outputs.push(out);
    }

    println!("{}", serde_json::to_string_pretty(&outputs).unwrap());
}
