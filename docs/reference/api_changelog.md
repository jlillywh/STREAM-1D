# API changelog

JSON/Python input schema version (`api_version` in WASM metadata). Current version: **43**.

| Version | Change |
|---------|--------|
| 43 | **Results change** in the cases listed here. Steady inputs are checked first: ones that cannot be solved are refused with a message for each problem (an error in WASM, `ValueError` in Python, `try_solve_steady` in Rust), and structures or sections that are left out of the solution are named in `warnings`. Culverts and inline weirs work when the flow runs against the stations. Elevations and stations below zero work for culvert inlets, levees and `bridge_min_weir_elevations`. Levees and changes of Manning's n between two ground points start at their own station. Flow shallower than 0.05 m is computed instead of rounded up, and geometry above the ends of a section is exact. Pipe-arch and horseshoe culverts use the right way up for their crown, which lowers their friction loss. Several culverts side by side share one road, counted once, and use the upstream energy level. Inline weirs use the upstream energy level, as in HEC-RAS. The headwater at a culvert is solved until it agrees with the approach velocity, and the velocity head beside a structure no longer includes the velocity distribution of overbanks that carry no flow there. A four-section momentum answer with less energy than the water downstream gives way to the energy answer. The opening method no longer puts the upstream level at the low chord when the deck is under water. |
| 42 | **Results change.** Overbanks are split into parts at dry ground and at every change of Manning's n before their conveyance is added up, as in HEC-RAS. Critical depth now respects ineffective areas, obstructions and guide banks. The standard step no longer returns an answer on the wrong side of critical depth, and it finds the balance above an ineffective area's elevation instead of stopping at it. An ineffective area now starts at its own station; before, it started at the nearest ground point. Culvert headwater uses the velocity heads of the neighbouring sections instead of a fixed coefficient of 1.3, also under inlet control. New bridge method `bridge_computation_methods: [1]` (HEC-RAS four sections) with `bridge_upstream_distances`, `bridge_deck_*_downstream`, `bridge_pier_drag_coeffs`, `bridge_yarnell_coeffs`, `bridge_min_weir_elevations`, low-flow methods `5`–`7`, and outputs `bridge_flow_types`, `bridge_q_weirs`. New junction method `junction_method: 1` with `junction_tributary_length`. Ineffective blocks take `permanent: true`. Left ineffective blocks accept `start` for an area inside the section. Flow over the road at a culvert uses the upstream energy grade, and `culvert_roadway_stations` / `culvert_roadway_elevations` are integrated over the part of the road under water; an empty list means the crossing has no road profile. When nothing conveys at the section downstream, the step falls back to critical depth instead of an unbounded level. |
| 41 | **Results change.** Contraction and expansion coefficients were applied to the wrong direction of flow change and are now correct (open channel and bridge energy method); per-section `coeff_contraction` / `coeff_expansion` apply from a section to the next one downstream. Critical depth on compound sections is the minimum-energy depth. Flow cut off by a levee no longer counts toward velocity. New inputs: `reach_lengths_left`, `reach_lengths_right` (overbank distance to the next section downstream), `friction_slope_method` (`0` average conveyance, `1` average friction slope, `2` geometric, `3` harmonic). New output: `warnings` on the steady result |
| 40 | Tapered culverts and bridge deck blockage: `culvert_tapered_types`, `culvert_tapered_face_spans`, `culvert_tapered_face_rises`, `culvert_tapered_falls`, `culvert_tapered_crest_weir_lengths`, `culvert_tapered_crest_weir_coeffs`, `culvert_tapered_face_chart_numbers`, `culvert_tapered_face_scale_numbers`, `culvert_tapered_throat_chart_numbers`, `culvert_tapered_throat_scale_numbers` |
| 39 | Left/Right levee support: `levee_left_stations`, `levee_left_elevations`, `levee_right_stations`, `levee_right_elevations` in `SteadyInputs` to enforce overbank flow restrictions below levee elevations |
| 38 | Direct FHWA HDS-5 chart and scale selection for culverts: `culvert_chart_numbers`, `culvert_scale_numbers` in steady/unsteady inputs and metadata |
| 37 | Culvert HEC-RAS inline structure reach: `culvert_approach_reach_stations`, `culvert_departure_reach_stations` — inserts US/DS bounding nodes on the densified grid and couples culverts on that interval (mirrors bridge approach/departure reach) |
| 36 | Unsteady structure coupling modes **`3`** (`MonolithicNewton`, experimental) and **`4`** (`QuasiSteadyParticular`, quasi-steady re-anchor + mode-2 physics — recommended for culvert approach backwater on Q ramps); WASM metadata entries for both modes |
| 35 | Unsteady downstream BC types mirror steady: `downstream_bc_type` (`0` WSEL hydrograph default, `1` critical depth, `2` dynamic friction slope, `3` rating curve), `downstream_bc_slope`, `downstream_bc_rating_*`; reserved upstream stage fields; `theta` default **0.6** (clamp $[0.55,1.0]$) — see [`equations.md` §4](equations.md) |
| 34 | Hybrid structure coupling diagnostics on `solve_unsteady` when inline structures are present: `structure_coupling_converged`, `structure_implicit_interval_count`, `structure_explicit_fallback_count` (per time step); WASM metadata `unsteady_structure_coupling_outputs`. Mode `2` enum renamed `HybridImplicit` (description: implicit where eligible + explicit fallback). |
| 33 | Unsteady Preissmann structure coupling: `unsteady_structure_coupling_mode` — see [`unsteady_structure_coupling.md`](../development/unsteady_structure_coupling.md) |
| 32 | Bridge ice / debris (v32): optional opening blockage, pier debris, ice thickness — see [`bridge_extensions.md`](../development/bridge_extensions.md) |
| 31 | Bi-directional bridge rating and reverse-flow coupling — see [`bridge_extensions.md`](../development/bridge_extensions.md) |
| 30 | Bridge friction weighting (HEC-RAS §4.2): `bridge_friction_weighting` (`0` = opening only, `1` = approach + opening + departure), `bridge_approach_friction_lengths`, `bridge_departure_friction_lengths`; rating curve keys `friction_weighting`, `approach_friction_length`, `departure_friction_length` — energy / WSPRO low-flow friction uses three segments when weighting is `1` |
| 29 | Extended `bridge_pier_shapes` 4–11 — see [`bridge_extensions.md`](../development/bridge_extensions.md) |
| 28 | Pier footings and nosing — see [`bridge_extensions.md`](../development/bridge_extensions.md) |
| 27 | Tapered pier widths — see [`bridge_extensions.md`](../development/bridge_extensions.md) |
| 26 | `bridge_roadway_embankments` per bridge (steady/unsteady) and `roadway_embankment` on bridge rating curve — unified deck + abutment + ineffective + embankment blocked tops from grade profiles — see [`equations.md` §G2](equations.md) |
| 25 | `densify_reach_modifier_policy` on steady/unsteady inputs (`0` none, `1` upstream, `2` downstream, `3` nearest); reach ineffective/blocked/guide banks on `max_spacing` interior nodes; interpolated bridge BU/BD inherit `bridge_ineffective_*` — see [`equations.md` §H1](equations.md) |
| 24 | Guide banks on approach/departure cuts (`CrossSection.guide_banks`, `bridge_approach_*` / `bridge_departure_*` fields); resolved on `BridgeSectionContext`; guided active area in WSPRO/energy when guide banks configured |
| 23 | Bridge opening anchor modes (`bridge_opening_anchor_modes`, `bridge_opening_anchor_reach_stations`); reach river station ↔ opening origin resolution; `validateSteadyInputs` returns `{ warnings }` (bridge opening vs parent XS width) |
| 3 | Culvert extended diagnostics; culvert rating curve |
| 4 | Culvert skew angles; active barrel count |
| 5 | Per-barrel span and rise arrays |
| 6 | Culvert shapes: pipe-arch, elliptical, horseshoe |
| 7 | Culvert fields on unsteady inputs; supercritical culvert routing in mixed-regime steady |
| 8 | Unsteady culvert diagnostics per time step; stronger culvert coupling |
| 9 | Bridge fields on unsteady inputs; unsteady bridge coupling and diagnostics |
| 10 | `structure_coupling_order` for culvert/bridge post-step order |
| 11 | Bridge WSPRO and energy low-flow methods; `bridge_lengths`, `bridge_wspro_coeffs` |
| 12 | Bridge high-flow pressure (sluice gate, submerged orifice) and Bradley weir; submergence fallback |
| 13 | Piecewise bridge deck profiles (`bridge_deck_*`) |
| 14 | Bridge ineffective flow blocks (`bridge_ineffective_*`) |
| 15 | Bridge skew; explicit pier stations |
| 16 | Bridge rating curve function |
| 17 | Explicit bridge high-flow energy method |
| 18 | Separate upstream/downstream ineffective elevations per bridge face |
| 19 | Multiple ineffective blocks per bridge side (nested arrays) |
| 20 | `blocked_obstructions` on cross sections |
| 21 | Per-side bridge abutment geometry (`bridge_abutment_left_*` / `bridge_abutment_right_*`) |
| 22 | BU/BD bridge interior cross sections; `ineffective_flow_areas` on cuts; BU→BD reach layout and friction length |

WASM hosts can read `getWasmApiMetadata().api_version` after each upgrade. Python callers do not set a version; field compatibility follows the installed extension build.
