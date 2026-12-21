# STREAM-1D Roadmap

Single source of truth for STREAM-1D engine parity (`night/ladder` in `/home/jason/stream1d`) and web application hygiene (`/home/jason/Lillywhite_Consulting/lillywhite_web/stream1d`).

- **Parity checklist:** [verification/ladder/CHECKLIST.md](verification/ladder/CHECKLIST.md)
- **HEC-RAS parity results & known differences:** [docs/reference/hecras_parity.md](docs/reference/hecras_parity.md)
- **Engine audit:** `/home/jason/MissionControl/handoffs/stream1d_engine_audit.md`
- **Preview artifacts:** `/home/jason/MissionControl/previews/stream1d/latest.png`, `/home/jason/MissionControl/previews/stream1d/demo.webm`

## Current State

- **Main Branch (`main`):** PR #71 (`https://github.com/jlillywh/STREAM-1D/pull/71`) **merged into `main`** at **`bbfd899`** (`bbfd899edfd33d68e5e8ab735a0dd45f0c452fd2`) after all 4 GitHub CI checks passed — landing Stage A (`A00`–`A14`, `A16`), Stage B (`B01`–`B13`), Engine Audit HIGH (`H-1`–`H-4`), and Engine Audit MEDIUM (`M-1`–`M-7`).
- **Active Engine Branch (`night/ladder`):** Local commits ahead of `main` (`9f79947` C01, `feaf2ff` C04/C05/C06-ellipse, `b140549` Stage C docs, `97e5212` D03 lateral weir, `7835e65` E01/E02 junctions, `613eabc` Stage E docs, `bc7867a` F03 Class C bridge exit, `bd5b644` F01 exact WSPRO `L_av < L_opt` + approach-panel conveyance, `c305c4f` F03 Wailupe pressure-fallback / supercritical escape / post-levee `CRIT_SEC`; local only, not pushed). Verified: `507/507` `--lib`, `45/45` `tests/hecras_ladder.rs`, `11/11` `tests/hecras_examples.rs`, `1/1` `baldeagle_regression_verification`, `12/12` `tests/unsteady.rs`, `25/25` `tests/wasm_json_contract.rs`, `26/26` `python/test_stream1d.py` (wheel rebuilt via `maturin develop --release`), and `.agy/limits.py da65671 HEAD` `lowered 127, raised 0`.
- **HEC-RAS runner:** `16ac067` hardens `run2.ps1`, `run_hecras.py`, and `.agy/ladder_gate.py` so every run unconditionally terminates its child `Ras*` process tree on exit, timeout, or `SIGTERM` (0 leaked `Ras*` processes).
- **Web companion:** Dedicated worktree `/home/jason/Lillywhite_Consulting-stream1d-web` on branch `feat/stream1d-web-next` (9 local commits `c7a512e3`..`0e3df958`, not pushed; includes `.g01` culvert shape code mapping fix + regression test; WASM rebuilt to `API_VERSION=43`; `axe-core` dark+light 0 serious/critical violations; `run_release_audit.mjs` npm+pip audit; Node + 44/44 Django + live Puppeteer UI tests PASS). Left `/home/jason/Lillywhite_Consulting`, stale `/home/jason/Lillywhite_Consulting-stream1d`, and `fix/site-security` files (`views.py`, `views_agent.py`, `geotiff_reader.py`, `package.json`, share-page/CSP) untouched; next web release should use version **`1.16`** (`fix/site-security` uses `1.15`).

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

### Stage C — Culverts (Partial, local on `night/ladder`)
- `9f79947` — **C01** (`EXIT 0`): One circular pipe, outlet control (full & partly full, `15/15` base + `45/45` unseen + `626/626` earlier `<= 0.01 ft`). Implemented HEC-RAS `C_OUTLET`/`C_BCKWTR` `dy = 0.02 ft` direct step, `C_I_SUP` full-barrel burp check, and Chart 1 Scale 2 `K = 0.0078` fix.
- `feaf2ff` — **C04, C05 & C06-Ellipse** (`C04` & `C05` `EXIT 0`): Multi-barrel flow split (`15/15` base `<= 0.0009 ft` + `45/45` unseen), road overtopping (`15/15` base `<= 0.0050 ft` + `45/45` unseen via `crest_above_ground` collinear clipping, `B_WEIR` midpoint head + `effective_weir_submergence`, and two-pass `C_I_SUP`), and exact analytical `CulvertShape::Elliptical` (`P1–P4 <= 0.0006 ft`).

### Stage D — Inline and Lateral Structures (Partial, local on `night/ladder`)
- `97e5212` — **D03** (`EXIT 0`): Lateral weir (WS head, EG head, multi-XS sloping/notched crest, left-bank unequal L/Ch/R reach lengths; `20/20` base `<= 0.0036 ft` & `<= 0.36%` lateral outflow + `60/60` unseen + `671/671` earlier).
- **D01 & D02** (inline weirs & gates): Both already **proven `EXIT 0`** (`20/20` base `<= 0.009 ft` + `60/60` unseen + HEC-RAS 7.0.2 Example 12 `0.000–0.011 ft`) with our atomic inline-structure patch; intentionally held pending **CEO Q4** (1998 printed Example 12 fixture/unit test update).

### Stage E — Junctions (`2/2` steps COMPLETE, local on `night/ladder`)
- `7835e65` — **E01** (`EXIT 0`): Two streams join, energy method (equal, unequal, and asymmetric-width backwater; `45/45` base reach-profiles `0.000 ft` + `135/135` unseen + `691/691` earlier).
- `7835e65` — **E02** (`EXIT 0`): Two streams join, momentum method (`0°`, `30°`, `60°`; `45/45` base reach-profiles `<= 0.006 ft` + `135/135` unseen + `691/691` earlier). Matched HEC-RAS 7.0.2 `J_M_3` overbank weight force (`mean_bed = WS - A_ch / T_tot` and `vol_weight` using `A_ch`, while friction `F_f` keeps `A_tot`; verified to `±0.1–1.5 ft³` across 30 sensitivity cases and `0.000–0.006 ft` across all 9 junction probes).

### Stage F — HEC-RAS Example Projects (`F01`–`F03`, audited & improved locally on `night/ladder`)
- `bd5b644` — **F01 (Bogue Chitto WSPRO `L_av < L_opt` + approach-panel conveyance):** Implemented exact Schneider (1977) / HEC-RAS Appendix D `L_opt`, 21-boundary trapezoidal `L_av` with the water-edge parabola for `L < L_opt`, and upstream persistence of WSPRO Section 4 panel-subdivided overbank conveyance (`52.46 -> 52.67`), plus ladder gate `stage_f01_wspro_lav_short_approach_and_panel_upstream` (`100/100 <= 0.01 ft`). Bogue Chitto P1–P5 max error dropped `0.040–0.060 -> 0.0024–0.0083 ft`, P6–P8 `0.058–0.088 -> 0.0111–0.0188 ft`, P9–P10 `<= 0.0335 ft` (bounds tightened `(0.012, 0.095) -> (0.009, 0.035)`).
- **F02 (Critical Creek & Mixed, 23 profiles):** `12/23 <= 0.01 ft`; remaining profiles have `0.000–0.008 ft` mean (`0.011–0.034 ft` max, plus `hold_0_9` `0.317 ft` from `0.005 ft` critical-depth crossing of `0.30 ft` `WSCHECK` at RS `7.8`).
- `bc7867a` & `c305c4f` — **F03 (Wailupe, 63 fixture / 90 total profiles):** Fixed mixed-flow Class C bridge exit force (`bc7867a`), high-flow bridge Pressure/Weir -> Energy fallback when `EG_pr < EG(yc)`, supercritical `4x` divergence (`iter == 9` & `ws_crit` clamp) and `iter > 10` improving secant escapes, and post-levee `CRIT_SEC` 20/15 zone slicing + local downhill basin + near-crest minimum (`c305c4f`), plus ladder gate `stage_f03_wailupe_bridge_pressure_energy_fallback_and_jump_edges` and 15 tightened `hecras_examples.rs` bounds (`limits.py` `lowered 127, raised 0`). Lower-reach improvements: `w1_5 P1` `1.514 -> 0.217 ft` (`mean 0.1307 -> 0.0032 ft`, RS `0.12`, `.228571`, `0.89` all `<= 0.01 ft`), `w1_5 P3` `0.484 -> 0.073 ft`, `w0_9 P3` `0.376 -> 0.045 ft`, `w1_2 P2` `0.316 -> 0.058 ft`, `w0_75 P3` `0.367 -> 0.129 ft`, `g02 P3` `0.125 -> 0.057 ft`.

### STREAM-1D Web (`feat/stream1d-web-next` in `/home/jason/Lillywhite_Consulting-stream1d-web`, local only)
- `c7a512e3` — `agentChat.js`: human-readable HTTP/network errors + safe DOM APIs (no `innerHTML`/`onclick=`) + `test_agent_chat_safety.mjs`
- `e5a4cbcc` — `workspace_hecras.js`: eliminated all 4 dynamic `innerHTML` XSS sinks + `test_workspace_hecras_dom_safety.mjs`
- `ce2077a8` — `workspace_ui.js`: safe DOM APIs for project/recent lists + automated safety assertions
- `43448b2c` — `workspace_app.js`: safe DOM APIs for DEM/search/error messages + automated safety assertions
- `6604ca29` — Rebuilt WASM bundle (`pkg/stream1d.js` + `pkg/stream1d_bg.wasm`, `API_VERSION=43`; 8/8 Node + 44/44 Django PASS)
- `5c7615d8` — Added live Puppeteer `test_workspace_a11y_console_ui.js` (37 labeled buttons, 3 viewports, light/dark toggle, 0 console/page/HTTP errors; all 5 live Puppeteer UI tests PASS)
- `f88bc888` — **Gap 7 CLOSED:** Fixed dark/light color contrast and 16 form/select accessibility labels in `workspace.html` & `geometry_spreadsheet.js`; wired vendored `axe-core` into `test_workspace_a11y_console_ui.js` asserting **0 serious and 0 critical violations** on dark & light themes (`43` rules passed each).
- `a1ab2a9c` — **Gap 8 CLOSED:** Added repeatable `stream1d/tests/run_release_audit.mjs` (`npm audit` + `pip-audit`). Baseline: `npm audit` `22` findings (`1` critical, `16` high, `4` moderate, `1` low in shared `lillywhite_web/package.json`); `pip-audit` `69` pinned deps scanned, `7` packages with advisories (all 7 already have open `origin/dependabot/pip/*` PRs; shared deps left untouched per rules).
- `0e3df958` — **`.g01` culvert shape code mapping FIXED:** Corrected HEC-RAS `.g01` culvert shape code rotation (`3=Pipe Arch, 4=Ellipse, 5=Arch`) on import (`workspace_io.js`) and export (`workspace_app.js`) with `test_g01_culvert_shape_mapping.mjs` (6 canonical round-trips + 3 arch variants + Puppeteer UI PASS).

## Active

1. **Stage C (`C02`, `C03`, `C06`) & Stage D (`D01`, `D02`) — Held on CEO Q1–Q4**:
   - `C02` & `C03`: proven `EXIT 0` (`15/15` base `<= 0.0001 ft` + `45/45` unseen) with HEC-RAS steep-barrel `C_OUTLET`; held pending **CEO Q1**.
   - `C06`: Ellipse `P1–P4 <= 0.0006 ft`; `Arch` & `PipeArch` geometry held pending **CEO Q3**.
   - `D01` & `D02`: proven `EXIT 0` (`20/20` base `<= 0.009 ft` + `60/60` unseen + Example 12 7.0.2 `0.000–0.011 ft`); held pending **CEO Q4**.
2. **Web companion (`feat/stream1d-web-next` -> release `1.16`)**: Rebase/merge after `fix/site-security` (`1.15`) lands, rebuild WASM with Stage F engine commits (`bd5b644`..`c305c4f`), and clear shared `npm`/`pip` Dependabot PRs.

## Next (Priority Order)

1. **Land Stage C (`C02`/`C03`/`C06`) & Stage D (`D01`/`D02`)** immediately upon CEO sign-off on Q1–Q4.
2. **Web companion (`feat/stream1d-web-next` -> release `1.16`)**: Rebase/merge after `fix/site-security` (`1.15`) lands, rebuild WASM with Stage C/D/E/F engine gains, and clear remaining `views.py` error-leak / template inline-script gaps.
3. **Stage G / Unsteady parity**: Once steady ladder Stages C–F are merged to `main`, begin systematic unsteady parity gates.

## Quality Gaps (STREAM-1D Web — `lillywhite_web/stream1d`)

Baseline read-only audit against `/home/jason/MissionControl/handoffs/orders/WEB_APP_STANDARDS.md` (close one gap per shift with an automated check):

1. **Security — CSRF & auth coverage:** Handled by Security Engineer on `fix/site-security` (`0be6c4b8` CSRF on state-changing endpoints); do not duplicate.
2. **Security — Error info leaks:** 12 `JsonResponse` handlers in `views.py` return raw `str(e)`; wait for `fix/site-security` merge before touching `views.py` to avoid conflicts.
3. **Security — Rate limiting:** Handled by Security Engineer on `fix/site-security` (`f8a1a107` AI rate limit, `8f6bf8af` upload limits); do not duplicate.
4. **Security — Strict CSP & inline scripts/handlers:** Removed inline `onclick=` from `agentChat.js` (`c7a512e3`); remaining inline `<script>` / `on*` handlers in templates tracked for follow-up.
5. **Security — XSS / `innerHTML` hygiene:** Share-page `|safe` XSS handled on `fix/site-security` (`e395efcc`). Closed dynamic `innerHTML` sinks in `agentChat.js` (`c7a512e3`), `workspace_hecras.js` (`e5a4cbcc`), `workspace_ui.js` (`ce2077a8`), and `workspace_app.js` (`43448b2c`) with automated Node tests; remaining JS files tracked.
6. **Reliability — Bare HTTP error messages & live console-error gate:** Closed bare `HTTP ${status}` errors in `agentChat.js` (`c7a512e3`, `test_agent_chat_safety.mjs`), added live 3-viewport Puppeteer console/page/HTTP error + theme + button-label check (`5c7615d8`), and fixed the `.g01` culvert shape code mapping bug (`0e3df958`, `test_g01_culvert_shape_mapping.mjs`); cache-busting tracked for follow-up.
7. **Accessibility & Responsive (CLOSED `f88bc888`):** Fixed all dark/light color contrast and 16 form/select label issues; wired vendored `axe-core` into `test_workspace_a11y_console_ui.js` asserting **0 serious and 0 critical violations** across dark and light themes (`43` rules passed each) plus 3-viewport responsive + 0 console/page/HTTP errors.
8. **Dependency & Release hygiene (CLOSED `a1ab2a9c`):** Added repeatable `stream1d/tests/run_release_audit.mjs` running `npm audit` (`22` findings in shared `lillywhite_web/package.json`) and `pip-audit` (`69` deps scanned, `7` packages with advisories — all 7 tracked on `origin/dependabot/pip/*`); web version **`1.16`** reserved (`fix/site-security` uses `1.15`).

## Open CEO Questions

1. **Q1 (Stage C02/C03 — HEC-RAS vs HY-8 steep-barrel `C_OUTLET`):** On steep barrels (`S0 > Sc`), HEC-RAS `C_OUTLET` sets `DEPTH I = yc` and computes `EG_outlet = z_up + yc + (1 + Ke)*hv(yc)`, then takes `max(EG_inlet, EG_outlet)`, which exceeds FHWA HDS-5 Eq. 26 at low unsubmerged flows by `+0.12..0.70 ft`. Enabling it passes `C02` (`15/15` + `45/45`) and `C03` (`15/15` + `45/45`) at `0.0000 ft`, but flips 13 pre-existing STREAM-1D HY-8 unit tests + `box_inlet_flared_wingwalls`. **Choose Option A** (match HEC-RAS 7.0.2 & update those 13 HY-8 unit tests) or **Option B** (keep HY-8/HDS-5 & document the divergence)?
2. **Q2 (Stage C01 — Stale 10-step culvert benchmark fixture):** `circular_multi_barrel_2x36in` in `tests/fixtures/culvert_point_benchmarks.json` (self-generated in `bb7c58f0` by the old coarse 10-step solver) expects `33.623 ± 0.05 ft`, while exact direct-step & HEC-RAS 7.0.2 give `33.679 ft` (`diff = 0.056 ft`). Approve updating that fixture expected value `33.623 -> 33.679 ft`?
3. **Q3 (Stage C06 — `Arch` & `PipeArch` geometry):** STREAM-1D `CulvertShape::Arch` is currently a parabolic arch (`A = 2/3*W*D`, asserted in `test_shape_areas`), whereas HEC-RAS `Arch` (`code 5`) is a semi-ellipse (`A = pi/4*W*D`); STREAM-1D `PipeArch` uses flat-bottom vertical legs + circular crown, whereas HEC-RAS `Pipe Arch` (`code 3`) uses AISI 3-arc tables. Approve switching `Arch` & `PipeArch` to HEC-RAS geometry (updating `test_shape_areas`), or keep current shapes and document the difference?
4. **Q4 (Stage D01/D02 — Update 1998 printed Example 12 fixtures to HEC-RAS 7.0.2):** Our verified atomic inline-structure patch passes `D01` (`20/20` `<= 0.004 ft` + `60/60` unseen), `D02` (`20/20` `<= 0.009 ft` + `60/60` unseen), and HEC-RAS 7.0.2 Example 12 (`NIT.p01.hdf`, 35 XS, 7 profiles at `0.000–0.011 ft`), using full-section bounding faces, direct US->DS inline solve, EM 1110-2-1603 Plate 3-5 ogee submergence table, and `drop = EG_us - WS_ds` for submerged gates. However, `verification/fixtures/hecras_examples.json` (`inline_gates_4..7`: `9.76, 13.17, 17.89` vs HEC-RAS 7.0.2 `9.6989, 13.0654, 17.7895`) and `src/solvers/gates.rs::radial_gates_match_hec_ras_example_12` still store 1998 HEC-RAS 2.x printed manual values. Approve updating those Example 12 baselines to HEC-RAS 7.0.2 so `D01` & `D02` can land cleanly?
5. **Housekeeping FYI:** Stale worktree `/home/jason/Lillywhite_Consulting-stream1d` (older branch) was left untouched pending Chief confirmation; next web release version reserved as `1.16` (`fix/site-security` uses `1.15`).
