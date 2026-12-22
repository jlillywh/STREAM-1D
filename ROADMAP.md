# STREAM-1D Roadmap

Single source of truth for STREAM-1D engine parity (`night/ladder` in `/home/jason/stream1d`) and web application hygiene (`/home/jason/Lillywhite_Consulting/lillywhite_web/stream1d`).

- **Parity checklist:** [verification/ladder/CHECKLIST.md](verification/ladder/CHECKLIST.md)
- **HEC-RAS parity results & known differences:** [docs/reference/hecras_parity.md](docs/reference/hecras_parity.md)
- **Engine audit:** `/home/jason/MissionControl/handoffs/stream1d_engine_audit.md`
- **Preview artifacts:** `/home/jason/MissionControl/previews/stream1d/latest.png`, `/home/jason/MissionControl/previews/stream1d/demo.webm`

## Vision (CEO 2026-12-22)

1. **Phase A: 100% parity with HEC-RAS 7.0.2, done systematically one feature at a time.**
   - Keep a parity matrix (`docs/HECRAS_PARITY_MATRIX.md`): one row per HEC-RAS steady-flow feature. Examples: cross sections, ineffective flow areas, levees, blocked obstructions, contraction/expansion losses, bridges (energy, momentum, Yarnell, WSPRO, pressure/weir), culverts (all shapes, inlet/outlet control), inline and lateral structures, junctions and flow splits, mixed-flow regime, critical depth methods, friction slope methods, conveyance subdivision, multiple profiles, boundary conditions.
   - Columns: supported (`yes`/`partial`/`no`), verification examples, worst residual vs `0.01 ft`, documented exceptions.
   - Work down the matrix in order of how often engineers use each feature. A row is DONE only when its examples are within `0.01 ft`, or carry a CEO-approved exception with a plan to remove it.
2. **Phase B (starts only when Phase A is complete):** Push into unsteady flow, using the same matrix approach for HEC-RAS unsteady features.
3. **Next always comes from the matrix.** Report progress to the Chief as `"X of Y features at parity"`.

## Current State

- **Main Branch (`main`):** PR #75 (`https://github.com/jlillywh/STREAM-1D/pull/75`) **merged into `main`** at **`e139ae4`** (CEO approved Q `0c03b634cc4f`, `4/4` PR CI green on `16c38b2`; **post-merge `main` CI run `50976595521` confirmed green**) — landing 6 Stage F Wailupe/Beaver/Putah/unsteady improvements (`415c88e`..`52dcf42`), `0` compiler warnings, and `.agy/limits.py da65671 HEAD`: `lowered 133, raised 0`. Earlier merges: PR #74 (`a0cce39`, Stage F01 Bogue Chitto/Napa/Baxter/Beaver/Pine Creek), PR #73 (`d694b19`, Stage G `G01`–`G07`), PR #72 (`f1ca580`, Stages C–E + F01/F03), PR #71 (`bbfd899`, Stages A–B + Audit `H-1`–`H-4` & `M-1`–`M-7`).
- **Active Engine Branch (`feat/stage-f-edges-3`, cut from `origin/main @ e139ae4`, local only):**
  - `74fd772`: tightened 63 loose Critical Creek and Wailupe example bounds in `tests/hecras_examples.rs` to measured HEC-RAS 7.0.2 actuals (`0` raised; `12/12` examples pass).
  - `fe6c563`, `0910f7e`, `0643d90`: wrote `docs/development/BRIDGE_STDSTEP_LATTICE_PLAN.md`, added RS `.6` acceptance test, and completed **Step 1** (extracted `STD_REAL` into `src/solvers/steady/std_step.rs`, bit-identical across ~73k calls / 16 suites).
  - **Step 2 + 3 landed (`4a4c68c`, CEO approved 2026-12-22, batch `6d663ac6`):** wired `FourSectionBridge::energy_step_flow` (`Bd`/`Bu`/`Two`) to `bridge_subcritical_trials` with `high_chord` cap and exact-root fallback (`w0_5 P3` `-0.1349 -> +0.0021 ft`, `w0_9 P1` `-0.0988 -> -0.0007 ft`, `g02 P2` `-0.039 -> +0.0004 ft`, `w0_75 P2` `-0.0405 -> -0.0320 ft`), tightened `w0_5 P3`/`w0_9 P1`/`w0_75 P2`/`g02 P2`/`w1_2 P1` (130 non-`.6` sections `0.460 -> 0.040 ft`), un-ignored `wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice`, added 3 `bridge_subcritical_trials` unit tests, and documented the temporary `0.49 ft` exemption on `w1_2_wailupe_lower_p1` RS `.6` (pending `CRIT_SEC` low-chord refinement to `<= 0.01 ft`).
  - **Inverted subcritical bracket (`245a148`, `w1_5_wailupe_lower_p1` RS `.84*`):** matched HEC-RAS `STD_REAL`'s `cand <= wsl` bisection on inverted subcritical brackets (`wn < wp`, `probe_stage == 0`, verified in `new_w1_5/WAILUPE.LOG` L17513–17688), dropping `w1_5_wailupe_lower_p1` from `0.0032 / 0.2169 ft` to **`0.0016 / 0.0352 ft`** (bound tightened `0.0045 / 0.229 -> 0.0022 / 0.038 ft`) with unit regression test and 0 regressions.
  - **Trial 0 `w <= ws_crit` & Critical Creek `Calc Critical at every XS` (`8de8e5c`):** fixed subcritical Trial 0 in `src/solvers/steady.rs` to test projected `w = max(depth_proj, sf_proj) <= ws_crit` (instead of `depth_proj <= ws_crit`) and passed `calc_critical_always = true` for `CRITCREK.p01`/`p02` (which both enable `Calc Critical at every XS`), dropping `w0_5_wailupe_lower_p2` `0.0465 -> 0.0231 ft`, `critical_creek_p02_q25` `0.0201 -> 0.0017 ft`, `q50` `0.0077 -> 0.0020 ft`, `hold_1_15` `0.0215 -> 0.0092 ft`, `hold_1_75` `0.0347 -> 0.0115 ft`, `hold_2_2` `0.0304 -> 0.0130 ft`, and `hold_0_6` `0.0174 -> 0.0112 ft` (`limits.py`: 21 lowered, 0 raised).
  - **Subcritical Trial 0 when `calc_critical_always` is false (`85dd40b`, `w0_5_wailupe_lower_p3` RS `.425*`/`.433333*` & `w0_75_wailupe_lower_p1`):** matched HEC-RAS `STD_REAL` (`new_w0_5/WAILUPE.LOG` L109711, `new_w1_5/WAILUPE.LOG` L17513, `new_w0_75/WAILUPE.LOG` L110349) by running Trial 0 directly at `max(depth_proj, sf_proj)` when neither `calc_critical_always` nor `prev_was_critical` holds (and ignoring Trial 0 points below `lower_bound` when recording subcritical brackets), dropping `w0_5_wailupe_lower_p3` `0.0042 / 0.0946 -> 0.0024 / 0.0404 ft` (2.3x drop) and `w0_75_wailupe_lower_p1` `0.0033 / 0.032 -> 0.0013 / 0.0261 ft` (2.5x mean drop; 4 bounds lowered, 0 raised).
  - **Supercritical below-bed `STD_REAL` parity & `crit_sf` fix (`w1_5_wailupe_lower_p3`, Kului Gorge, and Audit H-4 `A13 P3 RS 720`):** matched HEC-RAS `STD_REAL` on supercritical `ws_comp < z2_min` (`iter = 1..=3` 70% damping toward `w_p` keeping same-sign secant history, `iter == 4` upward improving secant exit, and `iter > 3` 4x unbracketed blow-up bisection `0.5 * (w_p + ws_crit_b)` verified across 26/26 Wailupe cases), and unified `CriticalDepth` `crit_sf` to prefer `crit_eval`'s friction slope over stale `last_sf` across levee discontinuities. Results: `w1_5_wailupe_lower_p3` RS `1.1425*` `+0.0727 -> +0.0000 ft` and RS `.55*` `0.0516 -> -0.0055 ft` (profile `0.0035 / 0.0727 -> 0.0023 / 0.0322 ft`), Kului Gorge 2–2.6x tighter (`g01_p1 0.0014 -> 0.0006 ft`, `w0_9_p1 0.0029 -> 0.0014 ft`, `w1_2_p1 0.0033 -> 0.0013 ft`, `w1_5_p1 0.0044 -> 0.0017 ft`), and **removed the Audit H-4 `A13 P3 RS 720` exemption** (`30.4408 -> 30.4326 ft` vs HEC-RAS `30.4304 ft`, `+0.0022 ft <= 0.01 ft`). All 19 release suites pass (`522/522` lib, `13/13` `hecras_examples`, `50/50` steady ladder, `7/7` unsteady ladder, `12/12` unsteady, `25/25` WASM contract), 8/9 non-example suites 100% bit-identical (`bad_input` 100% pass), `limits.py` `raised 0`.
- **HEC-RAS runner:** `16ac067` hardens `run2.ps1`, `run_hecras.py`, and `.agy/ladder_gate.py` so every run unconditionally terminates its child `Ras*` process tree on exit, timeout, or `SIGTERM` (0 leaked `Ras*` processes).
- **Web companion:** Worktree `/home/jason/Lillywhite_Consulting-stream1d-web`. **SHIPPED TO PRODUCTION** (Heroku v1047, tag `release-2026-12-21` @ `b5796805`, all live checks passed): STREAM-1D `1.15.2` with CEO staging items #1-#6, P0 #7 startup-hang fix (`dcd1e893`) and P0 #8 progress-aware watchdog, immutable hashed WASM and non-killing long solves (`77661415`). Post-release branch `feat/stream1d-web-next-after-1221` now contains the release (merge `dd7faf58`). Next web version: **`1.16`** (ready: `46953ad4` on `feat/stream1d-web-next-after-1221`, WASM rebuilt from engine `a44a8f2` and re-verified byte-identical to a rebuild from the `main` engine source (`e139ae4`); 90/90 Django, release check vs `production/main`, 10 Node/UI suites incl. Slow/Fast 3G + 22 s solve PASS; waits for the Chief to schedule staging).

## Done

### Stage A — Open Channel (`16/16` steps, `382/382` base profiles `<= 0.01 ft`)
- `d83f76e` — **A01**: Trapezoidal channel, mild slope
- `da65671` — **A00**: Exact section properties in steady flow
- `13ef5bf` — **A16**: Trial levels and stopping rule of HEC-RAS (`STDSTPBR`, `WSCHECK`, `CRIT_PAR`, `CRIT_SEC`)
- `d203aae` — **A02**: Engine's own downstream boundary (normal, critical, known)
- `9092cf8` — **A03**: Changing slope and uneven reach lengths
- `b8dcd37` — **A04**: Contraction and expansion losses
- `6e93c74` — **A05**: Compound overbanks and unequal L/Ch/R lengths
- `f8d0820` — **A06**: Varying Manning's n and composite channel n
- `3fec31e` — **A07**: All five friction slope methods including program-selected (`4`)
- `0722ae2` — **A08**: Ineffective flow areas (normal/block, permanent/non-permanent)
- `2f7db07` — **A09**: Levees and blocked obstructions
- `9b891ba` — **A10**: Natural irregular sections (divided, overtopped, 495-pt)
- `37d7058` — **A11**: Flow changes along the reach
- `1db484d` — **A12**: Critical depth (Parabolic & Secant, two energy minima) + A09–A12 review fixes
- `acf5670` — **A13**: Supercritical flow and target-section C&E
- `ab2bbaa` — **A14**: Mixed flow with hydraulic jumps (Stage A complete)

### Stage B — Bridges (`13/13` steps, `244/244` base profiles `<= 0.01 ft`)
- `ac1e1b4` — **B01**: Opening without piers, low flow, energy method
- `a3d7597` — **B02**: One pier, energy method (+ pier drag area `A_p(w2)` & Class B handoff)
- `fc34e57` — **B03**: One pier, momentum method (`Add Friction`, `Cd = 1.2 / 2.0`)
- `5f58c5c` — **B04**: One pier, Yarnell method (Eq. 5-8 hydraulic depth `omega` & Class B)
- `4e8b934` — **B05**: Highest energy of Energy, Momentum, and Yarnell
- `f140521` — **B06**: Several piers (stepped, overbank, shifted stations)
- `15e056e` — **B07**: Sloping abutments with piers (exact pier-layer integration & `B_D_END` check)
- `1bc3b49` — **B08**: Class B and Class C bridge low flow (subcritical, mixed, supercritical)
- `a5c9196` — **B09**: Pressure flow (sluice & orifice, EG vs WSEL trigger)
- `e6318fc` — **B10**: Pressure and weir flow (level & sagging road, free & submerged)
- `4631635` — **B11**: High flow by the energy method (submerged decks)
- `ca880dd` — **B12**: WSPRO contracted-opening low flow (Matthai abutment types 1–4, with/without piers)
- `16ac067` — HEC-RAS runner process-tree cleanup hardening
- `9a1a2a0` — **B13**: Skewed bridge (deck & pier skew, solid-boundary-only wetted perimeter walls)

### Engine Audit HIGH Findings (`4/4` complete)
- `51f1f07` — Root `ROADMAP.md` created with Stage A/B hashes, audit queue, and web quality gaps
- `75c4d00` — **H-1 & H-2**: Make four-section bridge engine the default (legacy opt-in with deprecation warning) and unify Yarnell onto one canonical Eq. 5-8 implementation (`A/T` hydraulic-depth `omega`, gross-area `alpha`, `< 1e-6 ft` cross-engine agreement)
- `34b0999` — **H-3**: Residual-validated bridge root finder (`|r| <= 1e-4 m`), geometry-sized + auto-expanding backwater window, unified `StructureMemory::SEARCH_STEPS = 400`, and critical-depth fallback warnings
- `c94aae2` — **H-4**: HEC-RAS default-tolerance (`0.01 ft`, 20 trials) verification across 30 representative Stage A & B models (`170/170` profiles, including `y_n = 25.5..34.8 ft` deep normal depth at `0.0000 ft` max diff). **Decision (Option A, 2026-12-20):** keep STREAM-1D's secant stopping rule (no forced 20-iteration minimum); gate `lad_deftol_A13_slope_and_ce` P3 RS 720 against the tight-tolerance (`0.0001 ft`) exact root (`30.4396 ft`, STREAM-1D `30.4408 ft`) while keeping the other 169 default-tolerance profiles at `<= 0.01 ft` and documenting HEC-RAS's default-tol early stop at iter 9 (`30.4304 ft`, `-0.0092 ft` vs exact) in `docs/reference/hecras_parity.md`.

### Engine Audit MEDIUM Findings (`7/7` complete — merged in PR #71 `bbfd899`)
- `1394c6d` — **M-1, M-2, M-5**: Verified `B_D_M` weight-off (`< 0.0 ft`) and `B_D_END` momentum fallback (`<= -0.030 ft`) thresholds against level-6 logs; fixed ineffective-area `subcritical_floor >= ws_crit` on bed rises; verified Yarnell Eq. 5-8 overbank `alpha_2` placement and blank BU/BD reporting (`Option<(f64, f64)>`)
- `cefdbbf` — **M-3 & M-4**: Centralized and boundary-tested all log-derived `CRIT_PAR`/`CRIT_SEC`/`WSCHECK` constants; added `StructureMemory` discontinuity breaks, exact critical refinement (`0.04585 ft -> 0.000002 ft` B06 agreement), and bounded cache caps
- `a79bcc9` — **M-6 & M-7**: Restored A12 high-elevation (`z_down = 100 ft`) REAL\*4 jitter band regression test and tightened 50+ open-channel/bridge/Bald Eagle/Wailupe limits toward `0.01 ft` (`limits.py` `lowered 41, raised 0`)
- `6ce555c` — **H-4 Option A**: Finalized default-tolerance gate on `lad_deftol_A13_slope_and_ce` P3 RS 720 against tight-tol exact root (`30.4396 ft`)
- `bbfd899` — **PR #71 merged into `main`** (`4/4` CI checks green)

### Stage C — Culverts (`6/6` steps COMPLETE on `night/ladder`)
- `9f79947` — **C01** (`EXIT 0`): One circular pipe, outlet control (full & partly full, `15/15` base + `45/45` unseen + `626/626` earlier `<= 0.01 ft`). Implemented HEC-RAS `C_OUTLET`/`C_BCKWTR` `dy = 0.02 ft` direct step, `C_I_SUP` full-barrel burp check, and Chart 1 Scale 2 `K = 0.0078` fix.
- `a83942b` — **C02, C03 & C06** (`EXIT 0` all 3 gates, CEO Q1–Q3): Circular inlet control (`15/15` base + `45/45` unseen), box culvert inlet & outlet (`15/15` base + `45/45` unseen), and all other shapes — Ellipse, PipeArch (AISI 3-arc table), Arch (semi-ellipse `pi/4*W*D`) (`15/15` base + `45/45` unseen, `781/781` earlier, `75/85` sweep). Added HEC-RAS 7.0.2 steep-barrel `C_OUTLET` default with opt-in `use_hds5_steep_inlet_handover`, equal-area vena contracta `Cc = 0.72` `C_I_SUP` burp, updated stale `circular_multi_barrel_2x36in` fixture (`33.623 -> 33.679 ft`), and fixed Beaver Creek P3 non-permanent ineffective trigger check in `four_section.rs`.
- `feaf2ff` — **C04 & C05** (`EXIT 0`): Multi-barrel flow split (`15/15` base `<= 0.0009 ft` + `45/45` unseen) and road overtopping (`15/15` base `<= 0.0050 ft` + `45/45` unseen via `crest_above_ground` collinear clipping, `B_WEIR` midpoint head + `effective_weir_submergence`, and two-pass `C_I_SUP`).

### Stage D — Inline and Lateral Structures (`3/3` steps COMPLETE on `night/ladder`)
- `2185a91` — **D01 & D02** (`EXIT 0` both gates, CEO Q4): Inline weirs (broad-crested & ogee, free & submerged; `20/20` base `<= 0.005 ft` + `60/60` unseen) and inline gates (sluice & radial, single & multi-opening, free & submerged; `20/20` base `<= 0.009 ft` + `60/60` unseen + `826/826` earlier). Added full-section bounding faces, direct US->DS inline solve, HEC-RAS 7.0.2 19-point `OGEE_HEAD` + 23-point EM 1110-2-1603 Plate 3-5 `OGEE_SUBM`, upstream-energy submerged gate drop (`EG_us - WS_ds`), and updated Example 12 (`NIT.p01.hdf`) `inline_gates_1..7` to all 35 HEC-RAS 7.0.2 sections (`0.0002–0.0069 ft` mean, `0.0003–0.0117 ft` max, zero loosened limits).
- `97e5212` — **D03** (`EXIT 0`): Lateral weir (WS head, EG head, multi-XS sloping/notched crest, left-bank unequal L/Ch/R reach lengths; `20/20` base `<= 0.0036 ft` & `<= 0.36%` lateral outflow + `60/60` unseen + `671/671` earlier).

### Stage E — Junctions (`2/2` steps COMPLETE, local on `night/ladder`)
- `7835e65` — **E01** (`EXIT 0`): Two streams join, energy method (equal, unequal, and asymmetric-width backwater; `45/45` base reach-profiles `0.000 ft` + `135/135` unseen + `691/691` earlier).
- `7835e65` — **E02** (`EXIT 0`): Two streams join, momentum method (`0°`, `30°`, `60°`; `45/45` base reach-profiles `<= 0.006 ft` + `135/135` unseen + `691/691` earlier). Matched HEC-RAS 7.0.2 `J_M_3` overbank weight force (`mean_bed = WS - A_ch / T_tot` and `vol_weight` using `A_ch`, while friction `F_f` keeps `A_tot`; verified to `±0.1–1.5 ft³` across 30 sensitivity cases and `0.000–0.006 ft` across all 9 junction probes).

### Stage F — HEC-RAS Example Projects (`F01`–`F03`, audited & improved locally on `night/ladder`)
- `bd5b644` — **F01 (Bogue Chitto WSPRO `L_av < L_opt` + approach-panel conveyance):** Implemented exact Schneider (1977) / HEC-RAS Appendix D `L_opt`, 21-boundary trapezoidal `L_av` with the water-edge parabola for `L < L_opt`, and upstream persistence of WSPRO Section 4 panel-subdivided overbank conveyance (`52.46 -> 52.67`), plus ladder gate `stage_f01_wspro_lav_short_approach_and_panel_upstream` (`100/100 <= 0.01 ft`). Bogue Chitto P1–P5 max error dropped `0.040–0.060 -> 0.0024–0.0083 ft`, P6–P8 `0.058–0.088 -> 0.0111–0.0188 ft`, P9–P10 `<= 0.0335 ft` (bounds tightened `(0.012, 0.095) -> (0.009, 0.035)`).
- **F02 (Critical Creek & Mixed, 23 profiles):** `12/23 <= 0.01 ft`; remaining profiles have `0.000–0.008 ft` mean (`0.011–0.034 ft` max, plus `hold_0_9` `0.317 ft` from `0.005 ft` critical-depth crossing of `0.30 ft` `WSCHECK` at RS `7.8`).
- `bc7867a` & `c305c4f` — **F03 (Wailupe, 63 fixture / 90 total profiles):** Fixed mixed-flow Class C bridge exit force (`bc7867a`), high-flow bridge Pressure/Weir -> Energy fallback when `EG_pr < EG(yc)`, supercritical `4x` divergence (`iter == 9` & `ws_crit` clamp) and `iter > 10` improving secant escapes, and post-levee `CRIT_SEC` 20/15 zone slicing + local downhill basin + near-crest minimum (`c305c4f`), plus ladder gate `stage_f03_wailupe_bridge_pressure_energy_fallback_and_jump_edges` and 15 tightened `hecras_examples.rs` bounds (`limits.py` `lowered 127, raised 0`). Lower-reach improvements: `w1_5 P1` `1.514 -> 0.217 ft` (`mean 0.1307 -> 0.0032 ft`, RS `0.12`, `.228571`, `0.89` all `<= 0.01 ft`), `w1_5 P3` `0.484 -> 0.073 ft`, `w0_9 P3` `0.376 -> 0.045 ft`, `w1_2 P2` `0.316 -> 0.058 ft`, `w0_75 P3` `0.367 -> 0.129 ft`, `g02 P3` `0.125 -> 0.057 ft`.

### Stage G — Unsteady Flow (`7/7` steps COMPLETE on `night/ladder`, HEC-RAS 7.0.2 `<= 0.01 ft` & `0.0000%` vol error)
- `2ade9a1` — **G01** (`EXIT 0`): Open-channel flood wave (prismatic trapezoid; `theta=1.0` & `0.6`, avg friction slope & avg conveyance, upstream flow & stage hydrographs; `4/4` base `<= 0.0015 ft` + `12/12` unseen, `0.0000%` volErr). Added `verification/ladder/unsteady_models.py`, `verification/ladder/unsteady_gate.py`, and `tests/hecras_ladder_unsteady.rs`.
- `8a4d6fa` — **G02** (`EXIT 0`): Compound overbanks, meandering unequal L/Ch/R reach lengths, and permanent/non-permanent ineffective storage areas (`4/4` base `<= 0.0037 ft` + `12/12` unseen). Fixed `ZoneProperties::subarea_conveyance` exact-trigger NaN bug (`0.0 / 0.0` at `ws == ineff_elev`).
- `1ff43ef` — **G03** (`EXIT 0`): Downstream rating curve, tidal reversal (negative flows), and out-of-phase stage backwater (`3/3` base `<= 0.0070 ft` + `9/9` unseen).
- `4e32bb4` — **G04** (`EXIT 0`): Point & uniform lateral inflow hydrographs and two-stream unsteady junction with offset peaks (`3/3` base `<= 0.0100 ft` + `9/9` unseen).
- `7831aae` — **G05** (`EXIT 0`): Unsteady bridge (low flow + high flow low->pressure->weir->recession) and twin circular culvert with road overtopping (`3/3` base `0.0042–0.0099 ft` + `9/9` unseen + `14/14` earlier). Added UNET bridge convective momentum term (`beta/A`), Barkau 2-zone floodplain friction length `0.5*(L_lob + L_rob)`, culvert `free_flow` monotonicity clamp & 80-step grid, sluice-to-orifice cap, and `culvert_face_row -> full_section_face_row`. Improved Beaver Creek (`0.071 -> 0.031 ft` levels) and Fall River (`0.110/0.128 -> 0.078/0.034 ft`).
- `215f789` — **G06** (`EXIT 0`): Unsteady inline weir (`max 0.0006 ft`), inline sluice gates + spillway (`max 0.0008 ft`), and lateral weir filling & draining a 20-acre storage area (`river max 0.0082 ft`, `pond max 0.0043 ft`, `3/3` base + `9/9` unseen + `17/17` earlier, `0.0000%` volErr). Added direct `Gap::Inline(InlineRating)` with UNET `V_total^2/(2g)` approach head and segment-level lateral weir submergence in `lateral.rs`.
- **G07** (`EXIT 0`, completing Stage G `7/7`): Mixed-flow unsteady (LPI / Froude reduction) on mild-steep-mild reach (`theta=1.0`, `max 0.0043 ft`) and steep-to-mild reach with out-of-phase tailwater stage moving the hydraulic jump (`theta=0.6`, `max 0.0027 ft`; `2/2` base + `6/6` unseen `0.0014–0.0076 ft` + `20/20` earlier, `0.0000%` volErr). Fixed `Row::froude` to HEC-RAS UNET `|V| / sqrt(g * D)` (without `beta`) and `theta`-consistent LPI momentum flux (`theta * sigma_new * flux_new + (1 - theta) * sigma_old * flux_old`) eliminating the `theta = 0.6` near-critical sawtooth instability.

### STREAM-1D Web (`feat/stream1d-web-next-after-1221` in `/home/jason/Lillywhite_Consulting-stream1d-web`, local only)
- `c7a512e3`..`0e3df958` (`feat/stream1d-web-next`, merged cleanly at `5386d873` onto `release/2026-12-21 @ a9455c36`): safe DOM APIs (`agentChat.js`, `workspace_hecras.js`, `workspace_ui.js`, `workspace_app.js`), `.g01` culvert shape code mapping fix (`3=Pipe Arch, 4=Ellipse, 5=Arch`), `axe-core` dark+light 0 serious/critical violations (Gap 7), and repeatable `run_release_audit.mjs` (`npm audit` + `pip-audit`, Gap 8).
- `4237efb3` — **Gap 2 CLOSED:** Sanitized all raw `str(e)`/`str(err)`/`str(queue_err)` exception responses in `views.py`, `views_agent.py`, and `tasks.py`, preserved `Http404` in `stream1d_download_dem`, and added `Stream1DErrorSanitizationTests` (6 tests; `45/45` Django PASS).
- `32af446c` — Updated `test_workspace_a11y_console_ui.js` to assert `0` console/page/HTTP errors under strict CSP before running `axe-core` in a separate bypass-CSP page (`43` rules passed dark & light, `37` labeled buttons, 3 viewports PASS).
- `b7320da4` — **Gap 4 CLOSED:** Extracted `dashboard.html` inline `onclick=` handlers and script into external `static/stream1d/js/dashboard.js`, added `nonce="{{ csp_nonce }}"` to remaining head/modal scripts in `dashboard.html`, `landing.html`, and `project_not_published.html`, and added `Stream1DTemplateCspComplianceTests` enforcing zero inline event handlers and zero nonce-less inline `<script>` tags across all STREAM-1D templates.
- `783a7661` — Rebuilt WASM bundle (`stream1d_bg.wasm`) from verified Stage C–G + Stage F engine (`f828cea`, `API_VERSION=43`, zero JS/TS glue diff; `8/8` Node/WASM tests + ConSpan `0.005–0.011 ft` + live Puppeteer a11y/structure tests PASS).
- `ce7b1639` — **Gap 5 CLOSED:** Added strict URL-scheme sanitization (`/` relative or `http:`/`https:` only) and pure DOM construction with `rel="noopener noreferrer"` to `xs_photo_modal.js` (removing the last dynamic URL `innerHTML` sink) + `test_xs_photo_modal_safety.mjs` PASS (`46/46` Django PASS).
- `c0fd1169` — **Gap 6 CLOSED:** Added `?v=1.0.0` cache-busting to `csp_actions.js`, bumped `?v=` on all 7 updated JS modules in `workspace.html`, and added `test_all_stream1d_static_js_assets_are_cache_busted` (`47/47` Django + live strict-CSP `axe-core` Puppeteer check PASS). All **8/8 Quality Gaps CLOSED**.

- `a69be479` & `5136f9fa` — Updated Example 12 UI gate test (`test_inline_gates_ui.js`) to CEO-approved HEC-RAS 7.0.2 (`NIT.p01.hdf`) with tightened `0.02 ft / 0.5%` bounds (`0.000–0.017 ft`, `0.00%–0.30%`), preserved `cb_<reach>` DOM id in `workspace_hecras.js`, and passed all **`12/12`** live Puppeteer UI suites.
- `c93e9ff5` — Wired full HEC-RAS `.g01` WSPRO (`WSPro=`, `BR Coef` WSPRO / Highest+WSPRO `8`–`11`), `Bridge Culvert-`, and `Deck` embankment-slope (`f[10]`) & ogee-weir (`f[9]`) import/save/payload fields into WASM (`test_g01_wspro_bridge_import.mjs` + `test_hecras_structures_ui.js` PASS).
- `4086af72` & `529dd9c1` — Merged `release/2026-12-21` (`5b567959`, STREAM-1D `1.15.1` staging fixes + safe demo sync + registered UI tests) into `feat/stream1d-web-next-after-1221` (keeping strict-CSP external `dashboard.js?v=1.0.1` with unified `lw-theme` + cross-tab `storage` sync) and rebuilt zero-warning `stream1d_bg.wasm` from `0d4bb45` (`API_VERSION=43`, zero JS glue diff). Verified `makemigrations --check` clean, `88/88` Django tests, `12/12` Node/WASM tests, and `9/9` live Puppeteer UI suites (`test_tablet_layout_ui.js`, `test_stylus_touch_drag_ui.js`, `test_cad_viewport_layout_ui.js`, `test_public_demos_zero_warnings_ui.js`, `test_theme_sync_ui.js`, `test_workspace_a11y_console_ui.js`, `test_hecras_structures_ui.js`, `test_inline_gates_ui.js`, `test_menus_dialogs_ui.js`) PASS.

## Active

1. **Engine Handoff to TRADMAN STREAM-1D ENGINE Agent (`feat/stage-f-edges-3` @ pushed tip, handed off 2026-12-22):**
   - **What was just completed:** On `feat/stage-f-edges-3` (17 commits ahead of `origin/main @ e139ae4`), landed bridge Step 1–3 (`4a4c68c`, CEO batch `6d663ac6`), inverted subcritical bracket bisection (`245a148`), Trial 0 `w <= ws_crit` + Critical Creek `Calc Critical` (`8de8e5c`), un-clamped Trial 0 without `Calc Critical`/`prev_was_critical` (`85dd40b`), and supercritical below-bed `STD_REAL` parity + unified `CriticalDepth` `crit_sf` (`8888f33`, cutting `w1_5_wailupe_lower_p3` `0.0727 -> 0.0322 ft` with RS `1.1425*` at `+0.0000 ft` and removing the Audit H-4 `A13 P3 RS 720` exemption). All 19 release suites pass (`522/522` lib, `13/13` `hecras_examples`, `50/50` steady ladder, `7/7` unsteady ladder, `12/12` unsteady, `25/25` WASM contract), 8/9 non-example suites bit-identical, `.agy/limits.py 4a4c68c HEAD`: `lowered 43 raised 0` (`e139ae4..HEAD`: `lowered 152 raised 1` — sole raise is the temporary CEO-approved `w1_2_wailupe_lower_p1` RS `.6` `0.49 ft` exemption).
   - **Next residual targets (priority order, targeting `0.01 ft` HEC-RAS 7.0.2 parity, zero loosened tolerances):**
     1. **Remove temporary `w1_2_wailupe_lower_p1` RS `.6` exemption (`0.49 ft -> <= 0.01 ft`):** Reproduce HEC-RAS `CRIT_SEC` 79-slice `SEARCH FOR LOCAL MINIMUM` sub-iteration on bridge faces (`src/solvers/bridge/four_section.rs::find_critical`) and un-ignore `wailupe_bridge_upstream_rs_06_crit_sec_low_chord_cliff`. Extracted 10-flow `.595 BU` fingerprint from `/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/*/WAILUPE.LOG` (`Slice 26/27/28 = 34.711/35.145/35.578`, low chord `35.00`): `Q=3789/3810 -> 35.14`, `4200 -> 35.06`, `4210 -> 34.82`, `4318 -> 35.02`, `4762/5052 -> 35.01`, `5207/5250/5715 -> 35.14`. Also resolve `w0_75_wailupe_lower_p2` `crit(Bd)` `0.003 ft` sill sensitivity (`-0.032 ft -> <= 0.01 ft`).
     2. **Remaining largest Stage F03/F02 edges:** `g02_wailupe_lower_p1` RS `.484286` (`0.0702 ft`, upstream `.492857*` `CRIT_PAR` vs `CRIT_SEC`), `w1_2_wailupe_lower_p2` RS `1.08` (`0.0581 ft`) & `w0_75_wailupe_lower_p3` RS `1.08` (`0.0575 ft`, Trial 3 `0.01 ft` tolerance edge), `w0_9_wailupe_lower_p3` (`0.0445 ft`), `w0_5_wailupe_lower_p1` (`0.0421 ft`), `w0_5_wailupe_lower_p3` (`0.0404 ft`), `critical_creek_subcritical`/`p01_coarse` (`0.034 ft`), and `putah_creek_mixed_flow_pressure_4200`/`6000` (`0.015–0.019 ft`).
   - **How to run the HEC-RAS test suite & guards:**
     - Prefix `export PATH="$HOME/.cargo/bin:$PATH"`.
     - Fast dev check on examples: `cargo test --test hecras_examples -- hecras_wailupe_mixed --nocapture` (~90s) or `hecras_critical_creek_mixed`.
     - Full release verification (all 19 suites): `cargo check --lib && cargo test --release --no-fail-fast` (individual suites: `cargo test --release --test hecras_examples -- --nocapture`, `--test hecras_ladder`, `--test hecras_ladder_unsteady`, `--test wasm_json_contract`, `--lib`).
     - Tolerance-regression guard (must report `raised 0` without CEO approval): `python3 .agy/limits.py 4a4c68c HEAD` (and `python3 .agy/limits.py e139ae4 HEAD`).
     - Saved HEC-RAS 7.0.2 level-6 logs live in `/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/` (`ex_wail1`, `ex_wail2`, `new_w0_5..new_w1_5`, `mx_q25..mx_q150`, `lad_*`, `br_*`); new HEC-RAS runs via `python3 verification/ladder/ladder_gate.py` / `unsteady_gate.py` (auto-cleans child `Ras*` processes).
     - Bit-identity guard baselines (`t0_prevcrit` and `sup_bb_v2`) + hook script are in untracked `scratch/agy/bitid/` (always verify `grep -rn S1D_DUMP src/` is empty before committing).
2. **Web companion (owned by STREAM-1D Web Manager — `/home/jason/Lillywhite_Consulting-stream1d-web`, branch `feat/stream1d-web-next-after-1221` @ `46953ad4`, `1.16`):** Contains production `release-2026-12-21` plus the WASM rebuild and release note; verified locally, waiting for Chief/CEO staging schedule and tablet/UI items.

## Next (Priority Order)

1. **Stage F03/F01/F02 remaining example edges (`feat/stage-f-edges-3`, unblocked, local):** Fix `g02_wailupe_lower_p1` (`0.070 ft`), `w1_2_wailupe_lower_p2` (`0.058 ft`), `w0_75_wailupe_lower_p3` (`0.058 ft`), `w0_9_wailupe_lower_p3` (`0.045 ft`), `w0_5_wailupe_lower_p1` (`0.042 ft`), and `F02` Critical Creek, each with a level-6 trace and tightened test bounds (`0` raised).
2. **Remove temporary `w1_2_wailupe_lower_p1` RS `.6` exemption (`0.49 ft -> <= 0.01 ft`):** Reproduce HEC-RAS's `CRIT_SEC` 79-slice low-chord refinement on bridge faces in `FourSectionBridge::find_critical` and pass `wailupe_bridge_upstream_rs_06_crit_sec_low_chord_cliff` alongside `g02_wailupe_lower_p2` (`<= 0.01 ft`), plus bring `w0_75_wailupe_lower_p2` RS `.6` (`-0.032 ft`) under `0.01 ft`.
3. **Web companion `1.16` staging deploy:** Already built and verified at `46953ad4` on `feat/stream1d-web-next-after-1221`; waits for Chief/CEO scheduling.

## Quality Gaps (STREAM-1D Web — `lillywhite_web/stream1d`)

Baseline read-only audit against `/home/jason/MissionControl/handoffs/orders/WEB_APP_STANDARDS.md` (**8/8 CLOSED** with automated checks):

1. **Security — CSRF & auth coverage (CLOSED in `release/2026-12-21`):** Shipped via `fix/site-security` (`0be6c4b8`).
2. **Security — Error info leaks (CLOSED `4237efb3`):** Sanitized all 12 `views.py` + `views_agent.py` + `tasks.py` exception responses so clients never receive raw `str(e)`, preserved `Http404` on `stream1d_download_dem`, and added `Stream1DErrorSanitizationTests` (6 tests).
3. **Security — Rate limiting (CLOSED in `release/2026-12-21`):** Shipped via `fix/site-security` (`f8a1a107`, `8f6bf8af`).
4. **Security — Strict CSP & inline scripts/handlers (CLOSED `b7320da4`):** Moved `dashboard.html` inline `onclick=` handlers and script into external `dashboard.js`, added `nonce="{{ csp_nonce }}"` to remaining templates, and added `Stream1DTemplateCspComplianceTests` asserting zero inline event handlers and zero nonce-less inline `<script>` tags across all STREAM-1D templates.
5. **Security — XSS / `innerHTML` hygiene (CLOSED `ce7b1639`):** Share-page `|safe` XSS shipped in `fix/site-security` (`e395efcc`); closed dynamic `innerHTML` sinks across `agentChat.js` (`c7a512e3`), `workspace_hecras.js` (`e5a4cbcc`), `workspace_ui.js` (`ce2077a8`), `workspace_app.js` (`43448b2c`), and `xs_photo_modal.js` (`ce7b1639`, strict URL scheme validation + pure DOM + `rel="noopener noreferrer"`) with automated Node tests (`test_agent_chat_safety.mjs`, `test_workspace_hecras_dom_safety.mjs`, `test_xs_photo_modal_safety.mjs`).
6. **Reliability — Bare HTTP errors, live console-error gate, `.g01` culvert mapping & cache-busting (CLOSED `c0fd1169`):** Human-readable HTTP/network errors (`c7a512e3`), live strict-CSP 3-viewport Puppeteer check (`32af446c`), `.g01` culvert shape code mapping fix (`0e3df958`), and `?v=` cache-busting enforced on all static JS assets (`c0fd1169`, `test_all_stream1d_static_js_assets_are_cache_busted`).
7. **Accessibility & Responsive (CLOSED `f88bc888`):** Fixed all dark/light color contrast and 16 form/select label issues; wired vendored `axe-core` into `test_workspace_a11y_console_ui.js` asserting **0 serious and 0 critical violations** across dark and light themes (`43` rules passed each) plus 3-viewport responsive + 0 console/page/HTTP errors.
8. **Dependency & Release hygiene (CLOSED `a1ab2a9c`):** Added repeatable `stream1d/tests/run_release_audit.mjs` running `npm audit` (`22` findings in shared `lillywhite_web/package.json`) and `pip-audit` (`69` deps scanned, `7` packages with advisories — all 7 tracked on `origin/dependabot/pip/*`); web version **`1.16`** reserved (`fix/site-security` uses `1.15`).

## Decisions

- **2026-12-22 (CEO batch `6d663ac6`):** Approved a temporary `0.49 ft` exemption on `w1_2_wailupe_lower_p1` RS `.6` (`tests/hecras_examples.rs`, documenting the HEC-RAS `CRIT_SEC` 79-slice low-chord cliff between `Q=4200` and `Q=4210`) so Wailupe bridge Step 2 + 3 (`B_STDSTP` trial lattice) can land while keeping our `0.01 ft` HEC-RAS parity target and tracking a follow-up item (`wailupe_bridge_upstream_rs_06_crit_sec_low_chord_cliff`) to remove the exemption.
- **2026-12-21 (CEO Q `0c03b634cc4f`):** Approved merging engine PR #75 (`feat/stage-f-edges-2 -> main`); merged at `e139ae4` with 4/4 PR checks green and post-merge `main` CI run `50976595521` green.

## Open CEO Questions

*(None.)*
