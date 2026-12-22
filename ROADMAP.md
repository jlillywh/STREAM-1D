# STREAM-1D Roadmap

Single source of truth for STREAM-1D engine parity (`night/ladder` in `/home/jason/stream1d`) and web application hygiene (`/home/jason/Lillywhite_Consulting/lillywhite_web/stream1d`).

- **Parity checklist:** [verification/ladder/CHECKLIST.md](verification/ladder/CHECKLIST.md)
- **HEC-RAS parity results & known differences:** [docs/reference/hecras_parity.md](docs/reference/hecras_parity.md)
- **Engine audit:** `/home/jason/MissionControl/handoffs/stream1d_engine_audit.md`
- **Preview artifacts:** `/home/jason/MissionControl/previews/stream1d/latest.png`, `/home/jason/MissionControl/previews/stream1d/demo.webm`

## Current State

- **Main Branch (`main`):** PR #74 (`https://github.com/jlillywh/STREAM-1D/pull/74`) **merged into `main`** at **`a0cce39`** (CEO approved batch `616b7d25`, `3/3` PR CI green; **post-merge `main` CI run `50923958485` confirmed `3/3` green**: `verification notebook (headless)`, `test-and-coverage`, `Python tests and HEC-RAS oracle`) — landing Stage F01 Bogue Chitto `0.3x`–`2.2x` (`<= 0.0071 ft`), Napa `2.2x` (`<= 0.005 ft`), Example 10 `19/20 <= 0.010 ft`, Baxter P3 `<= 0.022 ft`, Beaver 2.2x & Pine Creek `<= 0.005 ft`, and Stage F level-6 audits (`0` raised limits). Earlier PR #73 (`d694b19`) landed Stage G (`G01`–`G07`, `7/7` COMPLETE); PR #72 (`f1ca580`) landed Stages C–E + F01/F03 (`40/40` steady ladder steps); PR #71 (`bbfd899`) landed Stages A–B and Audit `H-1`–`H-4` & `M-1`–`M-7`.
- **Active Engine Branch (`feat/stage-f-edges-2` — PR #75 open -> `main`):** `https://github.com/jlillywh/STREAM-1D/pull/75` opened at **`52dcf42`** (CI running; `.agy/limits.py da65671 HEAD`: `77 77 lowered 133 raised 0`):
  - `415c88e`: supercritical leveed `STDSTPBR` `MinimumError` branch retention, dropping Wailupe `w0_75_wailupe_lower_p3` `0.1285 -> 0.0920 ft` and tightening bound `0.140 -> 0.095 ft`.
  - `0d4bb45`: eliminated all 14 `stream1d` library compiler warnings (`cargo check --lib`: 0 warnings) and tightened unsteady HEC-RAS example bounds (`Beaver Creek` `0.08 -> 0.040 ft`, `Fall River` `0.13/0.15/0.30 -> 0.085/0.040/0.10`).
  - `8b200f9`: moved `|de| >= 0.01 ft` guard to `err < 0` secant branch only in supercritical `4x` divergence escape (per level-6 `WAILUPE.LOG` RS `1.09*` iter 8->9 `103.0806 vs 103.08 ft` with `|de| = 0.0091 ft`), dropping `g02_wailupe_lower_p3` `0.0568 -> 0.0121 ft` (removing all 4 legacy exemptions up to `0.95 ft`), `w1_5_wailupe_lower_p2` `0.0573 -> 0.0177 ft`, and tightening `w1_2_wailupe_lower_p3` `0.025 -> 0.015 ft`.
  - `5e73630`: applied Phase 2 subcritical `±0.10 ft` probe on top of normal step (`0.7*err` when `|de| < 0.01 ft`, secant when `|de| >= 0.01 ft`, verified across 12 `WAILUPE.LOG` traces), dropping `w0_75_wailupe_lower_p3` `0.0920 -> 0.0575 ft` (bound tightened `0.005/0.095 -> 0.004/0.060`).
  - `cd63ae7`: settled `FourSectionBridge::subcritical_step_crossing` deterministically on the upper (`r >= 0`, energy-conserving) side of upward step discontinuities, dropping `w0_75_wailupe_lower_p2` `0.1204 -> 0.0405 ft` (bound tightened `0.006/0.135 -> 0.003/0.045`).
  - `cee6e0d` & `52dcf42`: updated `beaver_creek_pressure_weir` (`0.003/0.010 ft`) and `beaver_creek_high_flow_energy` (`0.002/0.004 ft`) in `hecras_examples.json` to CEO-approved HEC-RAS 7.0.2 (`BEAVCREK.p03.hdf`/`p04.hdf`), tightened 7 example bounds (`putah_creek_4200/6000`, `inline_gates_3/5/7`), and synced `docs/reference/hecras_parity.md`.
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

1. **PR #75 (`feat/stage-f-edges-2 -> main`, `https://github.com/jlillywh/STREAM-1D/pull/75`):** Opened with 6 verified Stage F commits (`415c88e`, `0d4bb45`, `8b200f9`, `5e73630`, `cd63ae7`, `cee6e0d`) + `docs/reference/hecras_parity.md` (`52dcf42`), `0` compiler warnings, `511/511` lib, `12/12` examples, `50/50` steady ladder, `7/7` unsteady ladder, `12/12` unsteady, `25/25` WASM contract, and `.agy/limits.py`: `lowered 133, raised 0`. Awaiting CI green + CEO merge approval.
2. **Web companion (`feat/stream1d-web-next-after-1221` @ `46953ad4`, `1.16`):** Contains production `release-2026-12-21` plus the WASM rebuild and release note; verified locally, waiting for the Chief to schedule staging (no push or deploy by me).
3. **Parked draft (documented, stopped after two bisect rounds):** supercritical below-bed trial-step parity (`scratch/agy/supercritical_below_bed_draft.patch`). HEC-RAS RS 10.2 trace (`mx_q150/CRITCREK.LOG`): trials `1806.60, 1806.63 (= crit), 1806.00, 1806.36, 1806.27, 1806.23`; the draft's added rule "at critical depth with err > 0, probe `0.05*yc` below" overrides HEC-RAS's secant step (`1806.093` vs `~1806.00`) and causes the two `0.0125/0.0100 ft` regressions; limiting that probe to the no-valid-secant case clears both. But the draft's below-bed block (iter 0..3 back-up, diverging jump, climbing secant) still breaks `w1_5_wailupe_lower_p3` RS .54 by `0.49 ft` in the `stage_f03` gate when its `keep_prev`/`climbing` parts are both on, and needs its own HEC-RAS trace of `new_w1_5` profile 3 RS .54/.55. Not committed; baseline engine (`e139ae4`) is unchanged and green.

4. **Wailupe RS `.6` edges (blocked twice, documented):** `w0_5_wailupe_lower_p3` (`-0.1349 ft`), `w0_9_wailupe_lower_p1` (`-0.0988 ft`), `w1_2_wailupe_lower_p1` (`+0.4472 ft`) are all RS `.6`, the upstream bounding section (Section 2) of bridge `.595`, solved inside `FourSectionBridge` (not in the `STD_REAL` loop; a `STD_REAL` trace shows no RS `.6` trials). HEC-RAS stops its bridge `B_STDSTP` at its own iteration lattice (`err <= 0.01 ft`, Phase 2 `+0.10 ft` probes: `33.49, 33.60 (err 0.0102), 33.71`), while our bridge root finder takes a different point inside the flat `|res| < 0.01 ft` band (`33.5763`, res `-0.0064 ft`; exact energy root ~`33.68`). Plan: `docs/development/BRIDGE_STDSTEP_LATTICE_PLAN.md`. **Step 1 done** (the `STD_REAL` trial loop now lives in `src/solvers/steady/std_step.rs`, bit-identical on about 73k calls across 16 suites); next: step 2, the bridge adapter with exact-root fallback. Acceptance test `wailupe_bridge_upstream_rs_06_matches_hecras_trial_lattice` is committed `#[ignore]` (4 profiles, now `-0.135/-0.041/-0.099/+0.447 ft`).

5. **Example bounds tightened (done):** 63 loose Critical Creek and Wailupe example bounds in `tests/hecras_examples.rs` lowered to measured actual + 5% (max) / +30% (mean); none raised, exempted cases untouched; `12/12` examples pass.

## Next (Priority Order)

1. **Merge PR #75 (`feat/stage-f-edges-2 -> main`)** once all GitHub checks are green and CEO approves, and confirm post-merge `main` CI green.
2. **Web companion release `1.16`:** Rebuild WASM with the latest verified engine on `feat/stream1d-web-next-after-1221`, bump `stream1d/__init__.py` + `CHANGELOG.md` + release notes to `1.16`, run `stream1d_release.py check` + the full browser suite, and prepare the PR for the Chief.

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

## Open CEO Questions

*(None open. Answered: Q `0c03b634cc4f` - merge engine PR #75 once all GitHub checks are green: **approved by the CEO and merged** at `e139ae4` with 4/4 checks green on head `16c38b2`; post-merge `main` CI run `50976595521` (`e139ae4`) completed **success**.)*
