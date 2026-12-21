# STREAM-1D Roadmap

Single source of truth for STREAM-1D engine parity (`night/ladder` in `/home/jason/stream1d`) and web application hygiene (`/home/jason/Lillywhite_Consulting/lillywhite_web/stream1d`).

- **Parity checklist:** [verification/ladder/CHECKLIST.md](verification/ladder/CHECKLIST.md)
- **HEC-RAS parity results & known differences:** [docs/reference/hecras_parity.md](docs/reference/hecras_parity.md)
- **Engine audit:** `/home/jason/MissionControl/handoffs/stream1d_engine_audit.md`
- **Preview artifacts:** `/home/jason/MissionControl/previews/stream1d/latest.png`, `/home/jason/MissionControl/previews/stream1d/demo.webm`

## Current State

- **Branch:** `night/ladder` (local commits only — not pushed/merged to `main`).
- **HEAD:** `9a1a2a0` — Stage A (`A00`–`A14`, `A16`) and Stage B (`B01`–`B13`) **100% complete** against HEC-RAS 7.0.2 (`626/626` base ladder profiles and 100% unseen scaled profiles within `0.01 ft`; `29/29` `tests/hecras_ladder.rs`, `11/11` `tests/hecras_examples.rs`, `26/26` `python/test_stream1d.py`; `limits.py` `raised 0`).
- **HEC-RAS runner:** `16ac067` hardens `run2.ps1`, `run_hecras.py`, and `.agy/ladder_gate.py` so every run unconditionally terminates its child `Ras*` process tree on exit, timeout, or `SIGTERM`.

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

## Active

1. **Engine Audit HIGH findings (`H-1`..`H-4`)** (per Chief order `stream1d_2026-12-20_roadmap_and_audit.md`):
   - **H-1:** Make the ladder-verified four-section bridge engine the default (`bridge_computation_methods = None` uses four-section; legacy path opt-in with warning).
   - **H-2:** Remove the duplicate Yarnell implementation; keep one shared implementation with the B04 `A/T` hydraulic-depth `omega` and gross-area `alpha` fix.
   - **H-3:** Harden bridge root finder (`root_from`/`refine`): require residual check `|r| < 1e-4 m`, geometry-sized search window, consistent search density in memory mode, and emit warnings on any critical-depth fallback.
   - **H-4:** Add HEC-RAS default-tolerance (`0.01 ft`, 20 trials) ladder parity verification alongside tight `1e-4 ft` tests.

## Next (Priority Order)

1. **Engine Audit MEDIUM findings (`M-1`..`M-7`):**
   - `M-1`: Document/unify `B_D_END` momentum energy-drop threshold against level-6 logs.
   - `M-2`: Audit ineffective-area `subcritical_floor` vs `ws_crit2` against HEC-RAS level-6 logs.
   - `M-3`: Centralize and boundary-test log-derived `CRIT_PAR` / `WSCHECK` constants.
   - `M-4`: Add discontinuity grid breaks & cache cap to `StructureMemory`.
   - `M-5`: Verify Yarnell `alpha != 1` velocity head & internal BU/BD reporting against HEC-RAS.
   - `M-6`: Add documented high-elevation (`z ~ 100 ft`) `CRIT_SEC` jitter test capturing HEC-RAS REAL\*4 band.
   - `M-7`: Tighten open-channel `tests/hecras_examples.rs` limits from `0.03 ft` to `0.01 ft` where passing and document any remaining exceptions.
2. **Stage C — Culverts (`C01`–`C06`)**: Circular outlet/inlet control, box culvert, multi-barrel, road overtopping, arch/pipe-arch/ellipse.
3. **Stage D — Inline and Lateral Structures (`D01`–`D03`)**: Inline weir, inline gates, lateral weir.
4. **Stage E — Junctions (`E01`–`E02`)**: Energy and momentum junctions (0°, 30°, 60°).
5. **Stage F — HEC-RAS Example Projects (`F01`–`F03`)**: Bridge sweep, Critical Creek / mixed flow, Wailupe.
6. **STREAM-1D Web Quality Gaps** (one gap per shift with an automated check; see below).

## Quality Gaps (STREAM-1D Web — `lillywhite_web/stream1d`)

Baseline read-only audit against `/home/jason/MissionControl/handoffs/orders/WEB_APP_STANDARDS.md` (close one gap per shift with an automated check):

1. **Security — CSRF & auth coverage:** 1 `@csrf_exempt` view in `views.py`; audit all 36 views (13 currently `@login_required`) so every write/save endpoint enforces CSRF and auth.
2. **Security — Error info leaks:** 12 `JsonResponse` handlers in `views.py` return raw `str(e)`; replace with structured server logs and generic user-safe error messages + regression test.
3. **Security — Rate limiting:** 0 rate-limited endpoints on expensive operations (AI agent chat, DEM/HEC-RAS uploads, server-side solves).
4. **Security — Strict CSP & inline scripts/handlers:** 13 inline `<script>` blocks and 32 inline `on*` handlers across `workspace.html`, `dashboard.html`, `landing.html`, and modal includes; 0 automated CSP enforcement tests.
5. **Security — XSS / `innerHTML` hygiene:** 21 JS files under `static/stream1d/js/` assign `.innerHTML` (top: `workspace_ui.js` 23, `workspace_app.js` 12, `workspace_hecras.js` 10, `culvert_spreadsheet.js` 8, `agentChat.js` 7) and 4 `|safe` filters in `workspace.html`; migrate user/model text to `textContent` or sanitized DOM builders with automated check.
6. **Reliability — Bare HTTP error messages & stale-asset detection:** `agentChat.js` surfaces bare `HTTP ${status}`; add clear human-readable fetch error handling and verify cache-busted static assets + console-error/unhandled-rejection E2E gate.
7. **Accessibility & Responsive:** Only 1 axe-core reference across 63 tests; wire an automated Playwright axe-core (zero serious/critical violations) + light/dark desktop/tablet/phone viewport check and Lighthouse performance tracking.
8. **Dependency & Release hygiene:** Add `pip-audit` / `npm audit` release check and ensure one-command local run instructions stay current.

## Open CEO Questions

- **Merge/Push Gate:** Stage A (`A00`–`A16`) and Stage B (`B01`–`B13`) are 100% green locally on `night/ladder` (`9a1a2a0`). Ready for CEO approval when you want `night/ladder` merged/pushed to `main` (or hold until after Audit `H-1`..`H-4` / Stage C).
- **WASM / Web Integration Timing:** After `H-1` (making four-section the default bridge engine) lands, should we rebuild and ship the updated WASM bundle into `lillywhite_web/stream1d` for staging review?
