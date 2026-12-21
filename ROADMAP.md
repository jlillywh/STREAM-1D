# STREAM-1D Roadmap

Single source of truth for STREAM-1D engine parity (`night/ladder` in `/home/jason/stream1d`) and web application hygiene (`/home/jason/Lillywhite_Consulting/lillywhite_web/stream1d`).

- **Parity checklist:** [verification/ladder/CHECKLIST.md](verification/ladder/CHECKLIST.md)
- **HEC-RAS parity results & known differences:** [docs/reference/hecras_parity.md](docs/reference/hecras_parity.md)
- **Engine audit:** `/home/jason/MissionControl/handoffs/stream1d_engine_audit.md`
- **Preview artifacts:** `/home/jason/MissionControl/previews/stream1d/latest.png`, `/home/jason/MissionControl/previews/stream1d/demo.webm`

## Current State

- **Branch:** `night/ladder` (PR into `main` approved by CEO batch `0194b344`).
- **Status:** Stage A (`A00`–`A14`, `A16`), Stage B (`B01`–`B13`), **Engine Audit HIGH (`H-1`–`H-4`)**, and **Engine Audit MEDIUM (`M-1`–`M-7`)** are **100% complete** against HEC-RAS 7.0.2 (`626/626` base ladder profiles + 100% unseen scaled profiles + `170/170` HEC-RAS default-tolerance profiles; `504/504` `--lib`, `36/36` `tests/hecras_ladder.rs`, `11/11` `tests/hecras_examples.rs`, `1/1` `baldeagle_regression_verification`, `12/12` `tests/unsteady.rs`, `25/25` `tests/wasm_json_contract.rs`, `26/26` `python/test_stream1d.py`; `limits.py` `raised 0`).
- **HEC-RAS runner:** `16ac067` hardens `run2.ps1`, `run_hecras.py`, and `.agy/ladder_gate.py` so every run unconditionally terminates its child `Ras*` process tree on exit, timeout, or `SIGTERM` (0 leaked `Ras*` processes).
- **Web companion:** Dedicated worktree `/home/jason/Lillywhite_Consulting-stream1d-web` (`feat/stream1d-web-next` from `origin/main`, CEO batch `95cc0d52`) active for WASM rebuild + Web Quality Gaps (local commits only, leaving `/home/jason/Lillywhite_Consulting` and stale `/home/jason/Lillywhite_Consulting-stream1d` untouched, and avoiding `fix/site-security` overlap).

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

### Engine Audit MEDIUM Findings (`7/7` complete)
- `1394c6d` — **M-1, M-2, M-5**: Verified `B_D_M` weight-off (`< 0.0 ft`) and `B_D_END` momentum fallback (`<= -0.030 ft`) thresholds against level-6 logs; fixed ineffective-area `subcritical_floor >= ws_crit` on bed rises; verified Yarnell Eq. 5-8 overbank `alpha_2` placement and blank BU/BD reporting (`Option<(f64, f64)>`)
- `cefdbbf` — **M-3 & M-4**: Centralized and boundary-tested all log-derived `CRIT_PAR`/`CRIT_SEC`/`WSCHECK` constants; added `StructureMemory` discontinuity breaks, exact critical refinement (`0.04585 ft -> 0.000002 ft` B06 agreement), and bounded cache caps
- `a79bcc9` — **M-6 & M-7**: Restored A12 high-elevation (`z_down = 100 ft`) REAL\*4 jitter band regression test and tightened 50+ open-channel/bridge/Bald Eagle/Wailupe limits toward `0.01 ft` (`limits.py` `lowered 41, raised 0`)

## Active

1. **Stage C — Culverts (`C01`–`C06`)**:
   - `C01`: One circular pipe, outlet control (full & partly full) — base 15/15 <= 0.01 ft, fixing 2 unseen scaled-flow edge cases.
   - `C02`–`C06`: Circular inlet control, box culvert, multi-barrel, road overtopping, arch/pipe-arch/ellipse.
2. **STREAM-1D Web Integration (`feat/stream1d-web-next` in `/home/jason/Lillywhite_Consulting-stream1d-web`)**:
   - Rebuild WASM bundle from current engine (`H-1`–`H-4`, `M-1`–`M-7` included) and close Web Quality Gaps one by one with automated tests (zero overlap with `fix/site-security`).

## Next (Priority Order)

1. **Stage D — Inline and Lateral Structures (`D01`–`D03`)**: Inline weir, inline gates, lateral weir.
2. **Stage E — Junctions (`E01`–`E02`)**: Energy and momentum junctions (0°, 30°, 60°).
3. **Stage F — HEC-RAS Example Projects (`F01`–`F03`)**: Bridge sweep, Critical Creek / mixed flow, Wailupe.

## Quality Gaps (STREAM-1D Web — `lillywhite_web/stream1d`)

Baseline read-only audit against `/home/jason/MissionControl/handoffs/orders/WEB_APP_STANDARDS.md` (close one gap per shift with an automated check):

1. **Security — CSRF & auth coverage:** Handled by Security Engineer on `fix/site-security` (`0be6c4b8` CSRF on state-changing endpoints); do not duplicate.
2. **Security — Error info leaks:** 12 `JsonResponse` handlers in `views.py` return raw `str(e)`; wait for `fix/site-security` merge before touching `views.py` to avoid conflicts.
3. **Security — Rate limiting:** Handled by Security Engineer on `fix/site-security` (`f8a1a107` AI rate limit, `8f6bf8af` upload limits); do not duplicate.
4. **Security — Strict CSP & inline scripts/handlers:** Removed inline `onclick=` from `agentChat.js` (`c7a512e3`); remaining inline `<script>` / `on*` handlers in templates tracked for follow-up.
5. **Security — XSS / `innerHTML` hygiene:** Share-page `|safe` XSS handled on `fix/site-security` (`e395efcc`). Closed dynamic `innerHTML` sinks in `agentChat.js` (`c7a512e3`), `workspace_hecras.js` (`e5a4cbcc`), and `workspace_ui.js` project/recent lists (`ce2077a8`) with automated Node tests; remaining JS files tracked.
6. **Reliability — Bare HTTP error messages & stale-asset detection:** Closed bare `HTTP ${status}` errors in `agentChat.js` (`c7a512e3`, `test_agent_chat_safety.mjs`); cache-busting & live console-error gate next.
7. **Accessibility & Responsive:** Only 1 axe-core reference across 63 tests; wire an automated Playwright axe-core (zero serious/critical violations) + light/dark desktop/tablet/phone viewport check and Lighthouse performance tracking.
8. **Dependency & Release hygiene:** Add `pip-audit` / `npm audit` release check and ensure one-command local run instructions stay current.

## Open CEO Questions

_None currently open._ (Merge of `night/ladder` to `main` approved in batch `0194b344`; dedicated web worktree approved in batch `95cc0d52`; H-4 Option A approved 2026-12-20.)
