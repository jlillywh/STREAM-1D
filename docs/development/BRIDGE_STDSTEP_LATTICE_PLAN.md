# Plan: bridge upstream step follows the HEC-RAS STD_REAL trial sequence

Status: step 1 (extraction) done and committed; steps 2 and 3 open. Acceptance test: `wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice`
in `tests/hecras_examples.rs` (currently `#[ignore]`).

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
2. **Bridge adapter.** In `four_section.rs`, for the subcritical energy step that ends at Section 2 or Section 3
   (`energy_step_flow` with `subcritical = true`), build `eval(w2)` as HEC-RAS does: compute `EG2(w2)` from
   the energy equation (`w1 + h1 + hl(w2)`), find the level that carries that energy (`level_for_energy`), and
   return `err = level - w2`. Start Trial 0 at the same level HEC-RAS uses (the level at the downstream face plus
   `h1 - h2` estimate; read from the logs: `32.75` for `w0_5 P3`).
3. **Fall back to the exact root** when the trial sequence returns `None` or the stopped trial is not within
   `std_step_tol`, so unusual bridge geometries keep today's behavior.
4. Keep the momentum and WSPRO paths unchanged; only the Energy step ends at a trial lattice in HEC-RAS
   (`B_D_M` momentum uses `B_MOMENT`, a different iteration).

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
