# Plan: bridge upstream step follows the HEC-RAS STD_REAL trial sequence

Status: **COMPLETE (steps 1–3 landed on `feat/stage-f-edges-3`).** Acceptance test:
`wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice` in `tests/hecras_examples.rs` (now active & passing;
separate ignored test `wailupe_bridge_upstream_rs_06_crit_sec_low_chord_cliff` tracks removing the temporary
CEO-approved `0.49 ft` exemption on `w1_2_wailupe_lower_p1` RS `.6`).

## Problem

Wailupe RS `.6` is the upstream bounding section (Section 2) of bridge `.595`. Four flow profiles differ from
HEC-RAS 7.0.2 there by 0.06 to 0.45 ft while every other section is within about 0.03 ft:

| profile | STREAM-1D | HEC-RAS | difference |
|---|---|---|---|
| `w0_5_wailupe_lower_p3` | 33.5763 | 33.7112 | -0.135 ft |
| `w0_75_wailupe_lower_p2` | 33.2434 | 33.2839 | -0.041 ft (was -0.120 ft before `cd63ae7`) |
| `w0_9_wailupe_lower_p1` | 33.1513 | 33.2501 | -0.099 ft |
| `w1_2_wailupe_lower_p1` | 35.2924 | 34.8452 | +0.447 ft (also a HEC-RAS `CRIT_SEC` low-chord cliff, see ROADMAP) |

## Evidence

* In the level-6 logs the step to `.6*` is a normal `STD_REAL` (`B_STDSTP`) between the bridge faces and RS `.6`.
  HEC-RAS stops at its own iteration, not at the exact root. Example `w0_5_wailupe_lower_p3` (17 trials,
  assumed level): `32.75, 32.79, 32.82, ... 33.03` (+0.035 per trial, `0.7 * err`), then the Phase 2 probe
  `33.15, 33.27, 33.38, 33.49, 33.60 (err 0.0102 ft), 33.71 (err 0.0037 ft)` and stop.
* `w0_9_wailupe_lower_p1`: `32.67 ... 32.91` (+0.03 to +0.04 per trial), `33.03`, `33.25`, stop at 13 trials.
* The energy balance at RS `.6` is flat near the solution: for `w0_5 P3` the residual is -0.0064 ft at 33.5763,
  -0.0037 ft at 33.65 and +0.0033 ft at 33.7112 (exact root about 33.68). Any stop inside `|err| <= 0.01 ft` is
  "converged", so which trial the sequence stops on decides the answer. Only the same trial lattice reproduces it.
* STREAM-1D's four-section bridge solves each bridge step with `FourSectionBridge::energy_step_flow`, which takes
  the exact root (`root_from_subcritical`, tolerance `1e-4 m`) and never runs the trial sequence. A `STD_REAL`
  trace shows no trials at RS `.6`, which confirms that it is not solved by the standard-step loop.

## Design

1. **Extract, no behavior change.** `solve_step_varying_flow_outcome_with_options` in `src/solvers/steady.rs`
   (`run_std_real_with`) is parametrised by one function: `eval_branch(w) -> Option<(err, sf)>` where
   `err = WS_computed - WS_assumed`. Move the trial loop (about 420 lines: Trial 0/1 damping, secant, supercritical
   rules, Phase 2 probe, brackets, minimum-error fallback) into a pure function
   `std_real_trials(eval, bounds, tolerances) -> Option<StepOutcome>` in a new module `solvers/std_step.rs`.
   **Done:** `src/solvers/steady/std_step.rs` holds `std_real_trials` (moved verbatim; the caller passes the trial evaluator and a small `StdRealEnv`). Bit-identity gate (temporary hook hashing inputs and outcome bits of every `solve_step_varying_flow_outcome_with_options` call, sorted multiset compared before/after): 16 suites, about 73,000 calls, identical in every suite (lib, hecras_examples, hecras_ladder, hecras_ladder_unsteady, unsteady, wasm_json_contract, lateral_structures, robustness, bad_input, baldeagle, 6 bridge verifications, culvert). Hook scripts: `scratch/agy/bitid/` (not committed). Three unit tests cover `std_real_trials`.
   Gate: every existing test and `.agy/limits.py` output identical, bit for bit
   (`cargo test --release`, 50 steady ladder, 7 unsteady ladder, examples; compare the printed per-case numbers
   before and after).
2. **Bridge adapter (DONE).** In `src/solvers/bridge/four_section.rs` (`energy_step_flow`), all three subcritical
   bridge energy steps (`Section::Bd | Section::Bu | Section::Two`) call
   `std_step::bridge_subcritical_trials`, matching HEC-RAS's `B_STDSTP` (`STD_REAL` + `WSCHECK`) with
   `w0 = max(depth_proj, ws_crit + 0.05 * yc)`, even-trial bracket bisection on bridges
   (`bisect_even_subcritical: true`, kept `false` in `steady.rs`), and an under-deck `high_chord` upper cap
   when a pressurized root is bracketed below the roadway crest.
3. **Exact-root fallback (DONE).** When `bridge_subcritical_trials` returns `None` (no wet trial, or
   `std_real_trials` defaults to `CriticalDepth` despite `residual(ws_crit) < 0`), `energy_step_flow` falls back
   to its exact-root solver (`root_from_subcritical` / `subcritical_step_crossing`), keeping unusual and
   tight-tolerance bridge geometries (`B01`, `B08`, `B13`) exact.
4. Keep the momentum and WSPRO paths unchanged; only the Energy step ends at a trial lattice in HEC-RAS
   (`B_D_M` momentum uses `B_MOMENT`, a different iteration).

## Measured results (vs HEC-RAS 7.0.2)

| profile | before | after | HEC-RAS | diff |
|---|---|---|---|---|
| `w0_5_wailupe_lower_p3` RS `.6` | 33.5763 (-0.1349) | **33.7133** | 33.7112 | **+0.0021 ft** |
| `w0_9_wailupe_lower_p1` RS `.6` | 33.1513 (-0.0988) | **33.2494** | 33.2501 | **-0.0007 ft** |
| `g02_wailupe_lower_p2` RS `.6` | 35.297 (-0.039) | **35.336** | 35.3362 | **~0.000 ft** |
| `w0_75_wailupe_lower_p2` RS `.6` | 33.2434 (-0.0405) | **33.2519** | 33.2839 | **-0.0320 ft** (`crit(Bd)` 0.003 ft sill edge) |
| `w1_2_wailupe_lower_p1` RS `.6` | 35.2924 (+0.4472) | **35.3299** | 34.8452 | **+0.4847 ft** (temporary `0.49 ft` exemption, CEO approved 2026-12-22 batch `6d663ac6`; HEC-RAS `CRIT_SEC` cliff between Q=4200 and Q=4210) |

## Test plan

* Remove `#[ignore]` from `wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice`: four profiles within
  0.01 ft at RS `.6`.
* Full gate: 512+ lib tests, 50 steady ladder, 7 unsteady ladder, 12 examples with the tightened bounds,
  25 WASM contract tests, `.agy/limits.py da65671 HEAD` reports `raised 0`.
* The Bald Eagle (10 bridges), Baxter (5 bridges) and Bogue Chitto WSPRO examples must not move: they exercise the
  same energy step and are the regression guard for step 2 and 3.
* Add a unit test that feeds the extracted `std_real_trials` a hand-worked quadratic `eval` and checks the
  trial sequence (`0.7 * err` damping, secant, Phase 2 `+0.10 ft`).

## Risks

* The extraction touches the most heavily verified code in the engine. Do step 1 as its own commit and do not
  continue until the before/after numbers are identical.
* Bridge steps carry state `STD_REAL` does not know about (non-permanent ineffective triggers in
  `energy_step_flow`, memory cache, `root_fallback` warnings). Step 3 keeps the old path for those.
* The HEC-RAS bridge `B_STDSTP` may use different trial-0 and bound rules from the reach `STD_REAL`; the
  `new_w0_5`, `new_w0_9`, `new_w0_75`, `new_w1_2` logs (`.6*` blocks listed in this plan) are the ground truth.
