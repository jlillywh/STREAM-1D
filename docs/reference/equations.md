# Equations and structure hydraulics

Theory and hydraulics. Field names: [`wasm_api.types.ts`](../wasm_api.types.ts). Versions: [`api_changelog.md`](api_changelog.md). Doc index: [`../README.md`](../README.md).

## Mathematical Formulations

### 1. Equivalent Composite Roughness (Horton-Einstein)
When Manning's roughness coefficient ($n$) varies across a cross-section, the composite roughness $n_{composite}$ for a wetted perimeter $P$ composed of $M$ segments is:
$$n_{composite} = \left( \frac{\sum_{j=1}^{M} P_j n_j^{1.5}}{P} \right)^{2/3}$$

In a main channel this blended value is used only when a side between two changes of $n$ (or a change and a bank) is steeper than 5 horizontal to 1 vertical. Flatter channels are divided where $n$ changes, like the overbanks, and the conveyances are added. This is the HEC-RAS rule.

For culverts with varying bottom and top roughness, the Horton-Einstein composite Manning's $n$ is evaluated when the water depth exceeds the specified bottom roughness depth ($d_{bottom}$):
$$n_c = \left[ \frac{P_{bottom} n_{bottom}^{1.5} + P_{top} n_{top}^{1.5}}{P_{total}} \right]^{2/3}$$

### 2. Gradually Varied Flow Energy Balance
The Standard Step Method solves the 1D Energy Equation between two adjacent cross-sections:
$$WSEL_2 + \alpha_2 \frac{V_2^2}{2g} = WSEL_1 + \alpha_1 \frac{V_1^2}{2g} + h_f + h_o$$
where:
* $\alpha_1, \alpha_2$ are velocity-head coefficients from the conveyance split between overbanks and channel. Culvert outlet-control energy uses $\alpha \approx 1.3$ on adjacent approach/departure velocities (see Section 5B).
* Section 2 is the upstream section in a subcritical sweep. $L$ is the channel distance, or with `reach_lengths_left` / `reach_lengths_right` the flow-weighted mean of the left overbank, channel and right overbank distances.
* Friction loss ($h_f$) uses the average conveyance by default; `friction_slope_method` selects the average, geometric mean or harmonic mean of the two friction slopes instead:
  $$h_f = L \bar{S}_f = L \left( \frac{Q}{\bar{K}} \right)^2, \quad \bar{K} = \frac{K_1 + K_2}{2}$$
* Minor expansion/contraction losses are represented by $h_o$:
  $$h_o = C_{c/e} \left| \alpha_2 \frac{V_2^2}{2g} - \alpha_1 \frac{V_1^2}{2g} \right|$$
  The contraction coefficient applies when the velocity head increases downstream, the expansion coefficient when it decreases. A section's own coefficients cover the reach from it to the next section downstream.
* Conveyance: the channel is one part. Each overbank has a new part after every dry gap and at every change of Manning's n, and the conveyances of the parts are added.
* Critical depth is the depth of minimum specific energy $y + \alpha Q^2 / (2 g A^2)$.

**Junction:** by default all reaches share the water level of the junction section. With `junction_method: 1`, the energy equation above is applied from the junction section, at the combined flow, to the last section of each upstream reach. The main-stem distance is the station difference and the tributary distance is `junction_tributary_length`. With `junction_method: 2`, the upstream reaches are balanced by the HEC-RAS 7.0.2 momentum equation along the direction of the flow below the junction:

$$SF_3 = \sum_i \left[ SF_i \cos\theta_i + (S_{0,i} - \bar S_{f,i}) L_i \left( 0.25\,A_i \cos\theta_i + 0.50\,A_3 \frac{Q_i}{Q_3} \right) \right], \qquad SF = \frac{\beta Q^2}{gA} + A \bar y$$

$$\bar S_{f,i} = \left( \frac{Q_i + Q_3}{0.5\,K_i + K_3} \right)^2$$

Section 3 is the junction section and $i$ runs over the last sections of the reaches above it. $S_{0,i} = (z_i - z_3) / L_i$ uses the mean bed elevation of the full wet cross section ($z = WSEL - A / T$), and $\bar S_{f,i}$ is independent of `friction_slope_method`. As in HEC-RAS 7.0.2, if adding bed weight would push any branch below the downstream energy grade ($EG_i < EG_3$), the balance is re-solved without weight, and any branch still below $EG_3$ is clamped to $EG_i = EG_3$.

`tributaries` takes any number of reaches. Each one is a complete set of steady inputs with its own flow, structures and `tributaries`, plus the station where it joins, the method, its distance and its angle. Flows below a junction are the river's own flow plus everything that has joined. Results come back in `tributaries` in the same order.

### 3. Mixed Regime Selection (Specific Force / Momentum)
For mixed regime profiles (`regime = 2`), selection follows the HEC-RAS mixed-flow procedure:

1. **Subcritical sweep:** Solve from downstream to upstream, recording at each section whether the energy equation balanced (`valid`) or fell back to critical depth or minimum-error (`invalid`). Neither fallback competes with a valid supercritical answer.
2. **Supercritical pass and `MIX_NEXT` restarts:** Start at the upstream boundary if the upstream boundary condition is supercritical and either beats a valid subcritical answer by specific force or has no valid subcritical answer. Otherwise, scan downstream for the first section without a valid subcritical answer and start a supercritical profile there from critical depth.
3. **Specific force comparison:** Where both a valid subcritical answer and a supercritical answer exist, compare specific force with the HEC-RAS momentum coefficient $\beta$:
$$SF = \frac{\beta Q^2}{g A_m} + A_t \bar{y}, \qquad \beta = \frac{A_m}{K_t^2} \sum_{j \in \{\text{LOB, CH, ROB}\}} \frac{K_j^2}{A_{m,j}}, \qquad A_t \bar{y} = \int_{Y_{\min}}^{WSEL} A_t(y)\,dy$$
where $A_m$ is the active flow area and $A_t$ is the total submerged area including ineffective flow storage. If $SF_{\text{sub}} \ge SF_{\text{super}}$, a hydraulic jump occurs and the solver resumes scanning downstream (`MIX_NEXT`) for the next invalid subcritical section. At bridges, culverts and inline structures, supercritical flow can also start below a choked crossing or drop, and structure reporting uses the explicit per-section record of which profile was chosen. Reversed flow ($Q < 0$) mirrors the sweep directions and boundary roles.

### 4. Unsteady Flow

`src/solvers/unsteady.rs`, `solve_unsteady` (Python), `solveUnsteady` (WASM). Every section has a flow $Q$ and a level $z$:

* **Continuity:** $\frac{\partial (A + S)}{\partial t} + \frac{\partial Q}{\partial x} = q_l$, with $S$ the area where water stands still (ineffective areas)
* **Momentum:** $\frac{\partial Q}{\partial t} + \frac{\partial (\beta Q^2 / A)}{\partial x} + gA\left(\frac{\partial z}{\partial x} + S_f\right) = 0$

Both are written between neighbouring sections with the four-point implicit scheme of HEC-RAS. `theta` (0.5 to 1, default 1) is the weight of the new time level. Overbanks have their own reach lengths, areas and conveyances; $\beta$ follows from the conveyances. Expansion and contraction losses are not part of the momentum equation, as in HEC-RAS.

| Input | Meaning |
|-------|---------|
| `reach` | A complete set of steady inputs: sections, structures, `tributaries`, `lateral_structures`, downstream boundary |
| `time_step`, `duration`, `output_interval` | Seconds |
| `upstream` | One hydrograph per reach: `kind` 0 = flow, 1 = level; `times` (s); `values`. Main river first, then each tributary followed by its own |
| `downstream` | Flow or level hydrograph; default: the boundary of `reach` (level, critical depth, normal depth or rating curve) |
| `lateral_inflows` | Flow entering at a `station`, or spread down to `downstream_station` |
| `storage_areas` | Ponds with a volume curve, linked to lateral structures |
| `friction_slope_method` | Default 1 (average friction slope), as in HEC-RAS for unsteady flow. Structures use the method of `reach` |
| `mixed_flow` | Multiplies the inertia terms by $1 - Fr^{10}$, down to nothing at critical flow (HEC-RAS "LPI"). For rivers that are partly supercritical |
| `table_increment` | Height between the rows of the section tables. The default of 250 rows is finer than that of HEC-RAS |

**Solution.** All flows and levels, those of storage areas included, are solved together by Newton's method with a sparse elimination. A step that does not converge is divided, down to 1/128. The solver also tries from a level 0.1 and 0.3 m higher and lower at the section that keeps moving, since a level can have to pass from one side to the other where an ineffective area starts to carry flow. Where the curve of a structure jumps there may be no exact solution: the best iteration counts if it is within 0.03 m, and a warning gives the number of such steps and their largest error. Otherwise the run stops, `completed` is false and the results end there.

**First state.** The steady profile for the hydrographs at time zero, or for `flow_rate` / `flow_rates` of `reach` if they are not zero. In the first case the levels then settle to the momentum equation.

**Bridges, culverts, inline weirs and gates.** The steady solution of the structure gives the upstream level for a flow and a downstream level. It is computed on a grid when first needed and interpolated. Water may run in both directions. Where the steady level of a bridge falls with more flow or a higher tailwater (a change of method), the highest level so far holds. Four-section bridges interpolate their section properties between levels 1 cm apart. No volume is stored between the two sections beside a structure.

**Outlet.** Where the given level or rating curve lies below critical depth, the water leaves at critical depth.

**Junctions.** Equal level in all sections that meet; the flows add up.

**Lateral structures.** The weir and gate equations of §6c, at the levels of the new time.

**Near critical flow** (Froude number above 0.9) the equations can make false waves. A warning then advises `mixed_flow`.

**Volume.** `volume_in`, `volume_out`, `volume_stored` and `volume_error_percent` give the balance over the whole run.

### 5. Structure Hydraulics: Culvert Solver
The culvert solver evaluates both inlet and outlet control to determine the controlling upstream water surface elevation:
$$WSEL_{up} = \max(WSEL_{inlet}, WSEL_{outlet})$$

#### A. Inlet Control (FHWA Nomograph Formulations)
Based on Federal Highway Administration (FHWA) standards, the inlet control headwater-to-depth ratio ($HW/D$) is computed using one of two formulations based on the selected HDS-5 chart/scale or inlet type:

* **Form 1 (Standard):** Used by circular, arch, and some box/CMP charts.
  * **Unsubmerged Flow ($\frac{Q}{AD^{0.5}} \le 3.0$):**
    $$\frac{HW}{D} = \frac{H_c}{D} + K \left[\frac{Q}{A D^{0.5}}\right]^M - 0.5 S$$
    The effective headwater depth is $HW = \max\left( \frac{HW}{D} \cdot D, H_c \right)$ where $H_c$ is the specific head at critical depth above the effective invert.
* **Form 2 (Orifice-like Unsubmerged):** Used by box charts 9, 10, 11, 12, and 13.
  * **Unsubmerged Flow ($\frac{Q}{AD^{0.5}} \le 3.0$):**
    $$\frac{HW}{D} = K \left[\frac{Q}{A D^{0.5}}\right]^M$$
    The effective headwater depth is $HW = \frac{HW}{D} \cdot D$ (critical depth constraint and slope correction are omitted).
* **Submerged Flow (Both forms, $\frac{Q}{AD^{0.5}} \ge 4.0$):**
  $$\frac{HW}{D} = c \left[\frac{Q}{A D^{0.5}}\right]^2 + Y - 0.5 S$$
* **Transition Zone ($3.0 < \frac{Q}{AD^{0.5}} < 4.0$):**
  Linear interpolation between unsubmerged and submerged ratios.

*Note: The parameters $K, M, c, Y$ and the form type are determined by direct FHWA HDS-5 chart/scale selection (`culvert_chart_numbers` and `culvert_scale_numbers`). If omitted or set to `None`/`0`, the solver falls back to mapping the legacy `culvert_inlet_types` and `culvert_entrance_loss_coeffs` (Form 1 coefficients).*

* **Chart & Scale selection:** `culvert_chart_numbers` (1, 2, 3, 8, 9, 10, 11, 12, 13, 14, 15, 16, 29, 30, 34, 35) and `culvert_scale_numbers` (1, 2, 3, 4) configure the nomograph coefficients directly.
* **Inlet types:** `culvert_inlet_types` per culvert — Circular: 1 square headwall, 2 groove end, 3 beveled 45°, 4 projecting; Box: 10 square edge, 11 flared wingwalls, 12 beveled top; Arch/ConSpan: 20 projecting, 21 smooth entry; 0 = legacy $K_e$ threshold.
* **Invert overrides:** Optional `culvert_z_ups` / `culvert_z_downs` (defaults to adjacent section bed).
* **Roadway overtopping:** Optional `culvert_crest_elevs` with `culvert_weir_coeffs` (default 2.6 US / 1.44 metric) and `culvert_weir_lengths` (default sum of projected active-barrel spans; omit `culvert_crest_elevs` entirely when overtopping is off). When the roadway crest is exceeded, total discharge splits iteratively between barrel flow and weir flow until balanced. The head on the road is measured from the upstream energy grade. A road profile (`culvert_roadway_stations`, `culvert_roadway_elevations`) is integrated over its wet width.
* **Control reporting:** `solve_steady` returns `culvert_control_types` aligned with `culvert_stations`.
* **Extended diagnostics:** The solver also returns `culvert_wsel_inlet`, `culvert_wsel_outlet`, `culvert_q_barrels`, `culvert_q_weirs`, `culvert_barrel_depths`, `culvert_barrel_velocities`, and `culvert_barrel_froude`. Barrel slope $S$ in the inlet nomograph includes adverse grade (upstream invert above downstream).
* **Rating curve:** `computeCulvertRatingCurve` samples headwater vs discharge at fixed tailwater for a single culvert (same geometry/loss fields as the steady solver).
* **Barrel skew:** Optional `culvert_skew_angles` (degrees from normal to flow) adjust projected inlet span ($B' = B\cos\theta$) and friction length ($L' = L/\cos\theta$), clamped to 59°.
* **Active barrels:** Optional `culvert_active_barrels` (open barrels ≤ `culvert_barrels`) splits total discharge among open barrels only and reduces default overtopping weir length.
* **Per-barrel geometry:** Optional `culvert_barrel_spans` and `culvert_barrel_rises` (nested arrays per culvert) assign span/rise to each open barrel; flow splits by barrel capacity at a shared headwater. Omit entries to use culvert-level `culvert_spans` / `culvert_rises`.
* **Multi-barrel hydraulics:** Parallel barrels share one upstream pool elevation. With uniform geometry, discharge divides equally among `culvert_active_barrels`. With per-barrel span/rise, the solver bisects on headwater and assigns each barrel the flow its geometry carries at that elevation (capacity-based split). Reported barrel depth, velocity, and Froude are flow-weighted across active barrels.
* **Supercritical / mixed-regime routing (steady):** In the upstream-to-downstream supercritical sweep (`regime` 1 or 2), culvert intervals invert the rating curve: given upstream headwater and discharge, the solver finds the minimum downstream tailwater that reproduces that headwater (`solve_culvert_from_headwater`). Bridge intervals use `solve_bridge_tailwater` (Class A/B/C low flow or pressure/weir high flow), not a critical-depth stub.

#### Culvert WASM / JSON field reference (`api_version` 8)

Parallel arrays — index `i` matches `culvert_stations[i]`. Use on **`SteadyInputs`** (for unsteady flow, inside `reach`). Discover enums and field lists via `getWasmApiMetadata()`.

| Field | Required | Description |
|-------|----------|-------------|
| `culvert_stations` | Yes (if modeling culverts) | Station of each culvert along the reach |
| `culvert_shape_types` | Recommended | `0` Circular, `1` Box, `2` Arch, `3` ConSpan, `4` Pipe-arch, `5` Elliptical, `6` Horseshoe |
| `culvert_spans` | Recommended | Diameter (circular) or width (box/arch/ConSpan), user units |
| `culvert_rises` | Recommended | Barrel rise / height, user units |
| `culvert_lengths` | Recommended | Barrel length, user units |
| `culvert_roughness_ns` | Recommended | Manning's *n* (top/sides) |
| `culvert_entrance_loss_coeffs` | Optional | $K_e$ (default 0.5) |
| `culvert_exit_loss_coeffs` | Optional | $K_x$ (default 1.0) |
| `culvert_barrels` | Optional | Total barrel count (default 1) |
| `culvert_inlet_types` | Optional | FHWA nomograph code (see inlet list above); `0` = legacy $K_e$ threshold |
| `culvert_chart_numbers` | Optional | FHWA HDS-5 chart number (direct chart selection, e.g., 1–16, 29, 30, 34, 35) |
| `culvert_scale_numbers` | Optional | FHWA HDS-5 scale number (direct scale selection, e.g., 1–4) |
| `culvert_z_ups`, `culvert_z_downs` | Optional | Invert elevations; default to adjacent section bed |
| `culvert_roughness_n_bottoms` | Optional | Bottom/sediment *n* (defaults to `culvert_roughness_ns`) |
| `culvert_depth_bottom_ns` | Optional | Depth to which bottom *n* applies |
| `culvert_depth_blockeds` | Optional | Sediment blockage depth from invert |
| `culvert_crest_elevs` | Optional | Roadway crest for overtopping weir — **omit** when overtopping is disabled |
| `culvert_weir_coeffs` | Optional | Weir $C_w$ (default 2.6 US / 1.44 metric) |
| `culvert_weir_lengths` | Optional | Weir length (default projected span × active barrels) |
| `culvert_skew_angles` | Optional | Skew from normal to flow, degrees (0–59° enforced) |
| `culvert_active_barrels` | Optional | Open barrels ≤ `culvert_barrels`; omit = all open |
| `culvert_barrel_spans` | Optional | `culvert_barrel_spans[i][j]` span of barrel `j` at culvert `i` |
| `culvert_barrel_rises` | Optional | `culvert_barrel_rises[i][j]` rise of barrel `j` at culvert `i` |

**Culvert outputs** (when culverts are present): `culvert_control_types`, `culvert_wsel_inlet`, `culvert_wsel_outlet`, `culvert_q_barrels`, `culvert_q_weirs`, `culvert_barrel_depths`, `culvert_barrel_velocities`, `culvert_barrel_froude`. On **`solve_steady`** these are per culvert; on **`solve_unsteady`** they are `[time_step][culvert_index]` histories alongside WSEL/$Q$/velocity.

**Rating curve:** `computeCulvertRatingCurve({ q_values, ...culvert fields })` — same geometry/loss/skew/barrel fields as steady; `q` in culvert params is ignored.


#### B. Outlet Control (Energy losses)
The outlet control upstream elevation is computed via energy headwater balance:
$$WSEL_{outlet} = WSEL_{down} + \alpha_{down} \frac{V_{down}^2}{2g} + h_e + h_f + h_o - \alpha_{up} \frac{V_{up}^2}{2g}$$
where $V$ and $\alpha$ are those of the sections next to the culvert (§7B). Inlet control gives an energy level, so $\alpha_{up} V_{up}^2 / 2g$ is subtracted from it too:
* **Entrance Loss:** $h_e = K_e \frac{V_{barrel}^2}{2g}$
* **Exit Loss (Velocity Head Recovery):** $h_o = K_x \max\left(0, \frac{V_{barrel}^2}{2g} - \alpha_{down} \frac{V_{down}^2}{2g}\right)$
* **Friction Loss:** $h_f = L S_f$ (where friction slope $S_f$ utilizes composite Manning's $n_c$ and hydraulic radius $R_{barrel}$ evaluated at the barrel depth $y_{barrel} = \max(y_c, \min(D, y_{down}))$).

#### C. Sediment Blockage (Blocked Depth)
If a sediment/blockage depth ($d_b$) is specified:
* The active flow area is reduced: $A_{effective}(y) = A(y) - A(d_b)$.
* The wetted perimeter is modified to account for the horizontal sediment bed: $P_{effective}(y) = P(y) - P(d_b) + T(d_b)$, where $T(d_b)$ is the top width at the blockage height.
* The physical invert elevation is shifted upward: $z_{invert\_eff} = z_{invert} + d_b$.

---

### 6. Structure Hydraulics: Bridge Solver
The bridge solver evaluates backwater losses through pier obstructions, deck pressure flow, and roadway overtopping:

#### A. Low Flow Classification (HEC-RAS Classes A, B, and C)
Before computing losses, the solver classifies low flow by comparing downstream specific force to critical specific force in the bridge constriction (the more constricted of the upstream/downstream bridge sections):

* **Class A** — completely subcritical through the bridge ($M_{down} \geq M_{crit}$).
* **Class B** — passes through critical depth in the constriction ($M_{down} < M_{crit}$); solved with a momentum balance through the critical section and pier drag.
* **Class C** — completely supercritical through the bridge (downstream Froude $\geq 1$ below the low chord); solved with supercritical momentum and pier drag.

Set `bridge_low_flow_methods` per bridge: `0` = auto (classify A/B/C; Class A uses Yarnell when piers are present, WSPRO when abutments dominate, else energy), `1` = Yarnell, `2` = momentum, `3` = energy (standard step through the obstructed opening), `4` = WSPRO (FHWA contracted-opening energy with discharge coefficient `C` from `bridge_wspro_coeffs`, default 0.8). Friction in energy/WSPRO uses opening length $L_{open}$ along the **BU → BD** path by default (`bridge_friction_weighting: 0`): explicit face `CrossSection.station` values (summing interior cuts when provided), else the densified BU–BD interval spacing, else `bridge_lengths` when faces coincide (legacy). With `bridge_friction_weighting: 1`, HEC-RAS three-segment friction adds approach→BU and BD→departure reaches (`bridge_approach_friction_lengths` / `bridge_departure_friction_lengths` override auto station spacing). Skew applies $L' = L/\cos\theta$ per segment. Interior bridge cuts split opening friction into sub-reaches with conveyance at each node (WSEL interpolated BU → BD). Class B uses energy/WSPRO (with segment friction) when momentum fails, when methods `3`/`4` are selected, or when `bridge_friction_weighting: 1` (momentum cannot represent approach/departure friction).

#### A2. HEC-RAS four-section method (API v42)
`bridge_computation_methods: 1` solves the bridge between the cross section above it (2) and the one below it (3). BU and BD, just inside the faces, take their ground from sections 2 and 3, with the deck, abutments and piers taken out. Deck, pier and abutment stations are cross-section stations in the geometry's units.

* **Lengths:** section 2 to the deck is `bridge_upstream_distances`, the deck width is `bridge_lengths`, and the rest is below the bridge. The interval is not split by `max_spacing`.
* **Bridge face hydraulics:** active piers inside the overbanks split overbank conveyance into separate panels (keeping the main channel lumped), and when the water surface touches the deck low chord, pier top widths are deducted from the deck ceiling wetted perimeter. Critical depth at bridge faces extends above the surveyed ground top with vertical end walls when high discharges exceed the survey range.
* **Low flow** (`bridge_low_flow_methods`): `3` energy through 3 -> BD -> BU -> 2; `2` momentum, with `beta` in specific force, pier drag, submerged deck and abutment hydrostatic forces (HEC-RAS `R1_STAT`/`R4_STAT`), friction and bed weight (`bridge_momentum_add_weight`, default `true`, using critical-depth mean bed elevation `WSEL_c - A_c/T_c` for the `BU <-> BD` bed slope, matching HEC-RAS "Add Weight"; when enabled and the initial momentum pass shows an upstream energy drop on any bridge step, the solver retries once with weight disabled, matching HEC-RAS `B_D_M`); `1` Yarnell; `4` WSPRO contracted-opening (`B_D_CO` / `B_CO`), solving the iterative 6-section balance from the downstream exit (section 1) through section 2, BD, BU, section 3 and the approach section (section 4) with Appendix D Matthai discharge coefficient `C` (`bridge_wspro_abutment_types`, `bridge_wspro_embankment_slopes`, `bridge_wspro_approach_centroids`, `bridge_wspro_piers_continuous`, `bridge_wspro_use_geom_mean_sf`, `bridge_wspro_top_elevations_left`/`right`, `bridge_wspro_toe_elevations_left`/`right`, `bridge_wspro_abutment_widths`, `bridge_wspro_wingwall_angles`, or fixed `bridge_wspro_coeffs`), expansion loss `HE` using `alpha_c = 1/C^2` and `beta_c = 1/C`, panel-by-panel approach overbank conveyance, and Schneider 20-stream-tube effective approach length `L_av`; `5` to `11` the highest upstream energy of energy plus any bitmask of momentum (`+1`), Yarnell (`+2`), and WSPRO (`+4`) (so `5` = energy + momentum, `6` = energy + Yarnell, `7` = energy + momentum + Yarnell, `8` = energy + WSPRO, `9` = energy + momentum + WSPRO, `10` = energy + Yarnell + WSPRO, `11` = all four). In Class A (subcritical), all ticked methods compete by highest upstream energy. In Class B (passes through critical depth inside the bridge) and Class C (supercritical, stepping 2 -> BU -> BD -> 3), Yarnell and WSPRO do not apply and Momentum controls whenever enabled (`2`, `5`, `7`, `9`, `11`), provided water stays below the deck low chord and does not gain energy; otherwise Energy is used.
* **High flow** (`bridge_high_flow_methods`, `bridge_pressure_flow_use_energy`): `bridge_pressure_flow_use_energy` (default `true`, matching HEC-RAS "Use EG for Pressure Criteria") selects whether the controlling low-flow upstream energy grade line (`true`) or upstream water surface elevation (`false`) is compared against the maximum upstream low chord to trigger high flow; weir overtopping checks always use upstream energy. `bridge_high_flow_methods = 1` keeps the energy method; when Class B Momentum or WSPRO low flow is active and the water surface inside the bridge (`BU` and `BD`, plus upstream section for WSPRO) stays below the deck low chord, the low-flow solution is kept even if the upstream energy grade line exceeds the low chord (matching HEC-RAS 7.0.2 on Putah Creek and Bogue Chitto). `0` uses pressure flow (sluice gate while downstream section 3 tailwater is below the downstream maximum low chord, then full submerged orifice once tailwater reaches or exceeds the downstream maximum low chord, matching HEC-RAS `B_BEG` `SLUICE` selection even when over-deck standard-step `BD` exceeds the low chord) when the upstream pressure criterion exceeds the low chord and pressure flow needs more energy than low flow (or weir flow is active / downstream is submerged), combining it with weir flow over the road, reduced for submergence. The orifice uses the smaller opening of the two bridge faces with head $EG_{up} - WS_{down}$. The sluice gate uses the mean elevation of the open upstream bed (excluding pier bed footprints) for $Z$ and $Y_3$, extends pier top widths up to the deck low chord as HEC-RAS does, computes $EG_{up}$ with total discharge velocity head, stays on the continuous subcritical branch below non-permanent ineffective triggers when converting energy to WSEL for $Y_3/Z$, and when `bridge_pressure_flow_coeffs_inlet: 0` interpolates the HEC-RAS `B_PR_SL` $C_d(Y_3/Z)$ curve (`0.270` at `1.05`, `0.369` at `1.10`, `0.415` at `1.15`, `0.443` at `1.20` to `0.500` at `1.70`). The weir uses the face that lets less water over, with the ground as its crest past the ends of the deck.
* **Skew (`bridge_skew_angles`, `bridge_pier_skew_angles`):** Per HEC-RAS Ch. 5 (*Skewed Bridges*), non-zero deck skew `theta_d` (`0..59°`) projects deck, abutment, and pier centerline stations perpendicular to flow by `cos(theta_d)` around the opening center (keeping outer valley-wall embankments intact so roadway weir lengths also scale by `cos(theta_d)`). Per-pier skew `theta_p` (`0..59°`) projects each pier width as `w_eff = w * cos(theta_p) + L_deck * sin(theta_p)`.
* **Warnings:** whenever a requested bridge method is replaced (for example Yarnell without piers, WSPRO in Class C supercritical, or auto/unknown method codes) or an input has no effect in the four-section method (pier debris, ice settings, ogee roadway weir shape `bridge_weir_shapes`, or opening blockage factor), `warnings` includes a plain message naming the bridge station.
* **Outputs:** `bridge_flow_types` and `bridge_q_weirs`.

#### B. Low Flow Pier Loss (Yarnell Equation, Class A)
For Class A low flow with piers and auto/Yarnell method selected, the water surface rise from the downstream section to the upstream section is computed with the HEC-RAS Yarnell equation:
$$H_{3-2} = 2K(K + 10\omega - 0.6)(\alpha + 15\alpha^4)\frac{V^2}{2g}$$
where:
* $K$ is the Yarnell pier shape coefficient from `bridge_pier_shapes` (HEC-RAS table): $0.90$ semicircular; $0.95$ twin-cylinder with diaphragm; $1.05$ twin-cylinder without diaphragm, 90° triangular, and 30°/60°/120° triangular (momentum-only angles use the 90° $K$ when Yarnell is selected); $1.25$ square; $2.50$ ten-pile trestle bent. Elliptical noses ($C_D$ only in HEC-RAS) use $K=0.90$ if Yarnell is run. Full enum: [`bridge_extensions.md`](../development/bridge_extensions.md).
* Momentum low flow (`2`) uses pier drag $C_D$ from the same field: circular $1.20$; elongated / twin-cylinder $1.33$; elliptical 2:1 / 4:1 / 8:1 → $0.60$ / $0.32$ / $0.29$; square and trestle $2.00$; triangular 30° / 60° / 90° / 120° → $1.00$ / $1.39$ / $1.60$ / $1.72$.
* $\omega = (V^2/2g) / y$ is the velocity-head-to-depth ratio at the downstream section.
* $\alpha = A_{piers} / (A_{flow} - A_{piers})$ is the pier obstruction ratio over unobstructed flow area.
* $V$ is the mean velocity at the downstream section ($Q / A_{flow}$).

*Limitations:* Yarnell is intended for uniform channel sections without overbank storage, where piers dominate losses. For abutment-dominated openings use WSPRO (`4`) or auto; for general openings use energy (`3`), momentum (`2`), or auto.

#### C. Energy and WSPRO Low Flow (Class A and Class B fallback)
**Energy** (`3`) balances upstream and downstream energy through the bridge reach: friction loss from conveyance, plus contraction/expansion losses using the reach `coeff_contraction` / `coeff_expansion` inputs on velocity-head differences. **WSPRO** (`4`) uses the FHWA contracted-opening formulation with user coefficient `C` (`bridge_wspro_coeffs`) on the ratio of upstream to contracted opening areas. Both methods account for pier and abutment obstruction in effective area and conveyance.

**Guide banks (v24):** When configured on the approach cut, $A_1$ uses guided active area; otherwise BU obstructed area. $K_c$ / $C$ unchanged. See [`BRIDGE_INTERIOR_SECTIONS_API.md`](../BRIDGE_INTERIOR_SECTIONS_API.md).

#### D. Abutment Blocking (API v21)
Pass `bridge_abutment_block_widths` (legacy total horizontal width encroached by left + right abutments, perpendicular to flow), or per-side fields:

| Field | Description |
|-------|-------------|
| `bridge_abutment_left_widths` / `bridge_abutment_right_widths` | Width per side, perpendicular to flow |
| `bridge_abutment_left_stations` / `bridge_abutment_right_stations` | Outer-face station in opening coordinates (default: left/right deck edge) |
| `bridge_abutment_left_top_elevations` / `bridge_abutment_right_top_elevations` | Constant top elevation (omit for full-height blockage to the low chord) |
| `bridge_abutment_left_top_profile_stations` / `_elevations` (and right pair) | Piecewise top profile `[bridge][point]`, ≥ 2 points |

**Coordinate frame:** Same horizontal frame as `bridge_deck_stations` and `bridge_pier_stations` — station 0 at the left edge of the opening, increasing rightward. Left abutment grows from its outer face rightward; right abutment grows leftward from its outer face. Skew (`bridge_skew_angles`) converts perpendicular input widths to opening-aligned widths ($W' = W/\cos\theta$).

**One-sided abutment:** Set only the side you need — e.g. `bridge_abutment_left_widths: [3.0]` with no right width (or `bridge_abutment_right_widths: [0]`). Omitting a per-side width when the other side is set leaves that face open.

**Legacy split:** When only `bridge_abutment_block_widths` is provided, each side receives half the total width with full-height tops.

Submerged abutment plan area is integrated per side (trapezoidal rule along the face, including piecewise tops) and subtracted from effective opening area at each WSEL for Yarnell, momentum, energy, WSPRO, and pressure/weir hydraulics.

**Steady / unsteady JSON** (same keys on `SteadyInputs` and `UnsteadyInputs`):

```json
"bridge_stations": [500.0],
"bridge_low_chords": [5.0],
"bridge_high_chords": [7.0],
"bridge_low_flow_methods": [4],
"bridge_abutment_left_widths": [1.0],
"bridge_abutment_right_widths": [4.0],
"bridge_abutment_left_top_elevations": [0.0],
"bridge_abutment_right_top_elevations": [2.5]
```

**Rating curve** — flattened keys (no `bridge_` prefix) on `computeBridgeRatingCurve` / `BridgeRatingCurveInputs`: `abutment_block_width` (legacy), `abutment_left_width`, `abutment_right_width`, `abutment_left_station`, `abutment_right_station`, `abutment_left_top_elevation`, `abutment_right_top_elevation`, and optional `abutment_*_top_profile_stations` / `_elevations`. Discover the full list via `getWasmApiMetadata().bridge_fields.rating_curve_inputs`.

#### E. High Flow: Pressure (Sluice Gate and Submerged Orifice)
When the upstream energy grade (or upstream water surface when `bridge_pressure_flow_use_energy` / `pressure_flow_use_energy` is `false`, matching HEC-RAS "Use EG for Pressure Criteria") exceeds the maximum upstream low chord, pressure flow is evaluated and compared to the low-flow answer (the higher headwater is used). Weir flow checks always use upstream energy. HEC-RAS selects the equation automatically:

* **Sluice gate** (downstream tailwater below the low chord): FHWA sluice-gate form with $C_d$ from Y3/Z (0.27–0.5) unless `bridge_pressure_flow_coeffs_inlet` is set.
* **Submerged orifice** (both sides under the deck): $Q = C A_{net}\sqrt{2g(E_{up} - TW_{down})}$ using `bridge_orifice_coeffs` as the submerged coefficient (typical 0.8).

#### F. High Flow: Weir Overtopping (Combined Flow)
When upstream energy exceeds the high chord, flow is split between pressure flow under the deck and weir overtopping:
$$Q_{total} = Q_{pressure} + Q_{weir}$$
$$Q_{weir} = C_w f_s L_{road} (E_{up} - H_{road})^{1.5}$$
where $f_s$ is the Bradley (1978) submergence factor from downstream tailwater (1.0 up to 76% submergence, 0.93 at 90%, 0.72 at 96%, 0.575 at 98%, 0 at 100%), evaluated **per deck segment** when a piecewise profile is present; the maximum segment submergence ratio is compared to `bridge_max_weir_submergence` (default 0.98). If submergence exceeds the cap, the solver switches to the energy method through the opening instead of pressure/weir equations.

**Solver order (HEC-RAS):** low-flow Class A/B/C → reconcile with high flow when `EGL > max(low chord)` → pressure-only (opening + vents) → combined balance when segment weir flow is active → energy fallback on submergence cap. Reported `flow_regime` matches the branch taken.

**Known deltas vs HEC-RAS** — audit, Phase 4.2 fixes, and **intentional remaining deltas**: [`pressure_weir_combined_flow_audit.md`](../development/pressure_weir_combined_flow_audit.md#intentional-remaining-deltas). Parity summary: [`hecras_parity.md`](hecras_parity.md#bridge-high-flow-intentional-remaining-deltas).

#### F2. High-Flow Method Selection
Set `bridge_high_flow_methods` per bridge when downstream tailwater is at or above the low chord:

* `0` — **Pressure and weir** (default): sluice-gate / submerged-orifice pressure flow plus Bradley weir overtopping; energy is used only when weir submergence exceeds `bridge_max_weir_submergence`.
* `1` — **Energy**: always balance upstream and downstream energy through the obstructed opening (same formulation as the submergence fallback). Uses WSPRO contraction loss when `bridge_low_flow_methods` is `4` or auto with abutments; otherwise standard contraction/expansion velocity-head losses. Reported as flow regime `energy`.

#### G. Deck Geometry Profiles
Optional piecewise-linear deck/roadway profiles per bridge (HEC-RAS deck editor analogue):

* `bridge_deck_stations` — horizontal stations across the opening (user units, monotonic)
* `bridge_deck_low_elevations` — low chord (soffit) at each station
* `bridge_deck_high_elevations` — high chord (roadway crest) at each station

When provided (≥ 2 points each), the solver uses profile extrema: **minimum** low chord for free-flow limits, **maximum** low chord for the sluice/orifice switch and EGL pressure trigger, **segment-wise** crest elevations for weir overtopping and submergence, and a **trapezoidal opening area factor** for pressure flow (see [intentional deltas](../development/pressure_weir_combined_flow_audit.md#intentional-remaining-deltas) for WSEL-dependent opening). Scalar `bridge_low_chords` / `bridge_high_chords` remain required fallbacks when profiles are omitted.

#### G2. Unified roadway embankment (API v26)

Optional `bridge_roadway_embankments[b]` (steady/unsteady) and `roadway_embankment` (bridge rating curve) compose flat bridge fields before hydraulics:

| Source | Composed output |
|--------|-----------------|
| `deck` | `bridge_deck_*`, scalar `bridge_low_chords` / `bridge_high_chords` when omitted |
| `left` / `right`.abutment | Per-side `bridge_abutment_*` when that side's flat width omitted |
| `left` / `right`.embankment_profile` | `bridge_ineffective_*` activation blocks (each profile point → station + elevation); opening-frame `blocked_obstructions` top on BU/BD when `derive_blocked` ≠ false |
| `ineffective_faces` | Per-face overrides for upstream/downstream ineffective |

**Precedence:** explicit flat fields win when fully specified. See [`roadway_embankment_unified.md`](../development/roadway_embankment_unified.md).

#### H0. Geometry modifiers — blocked vs ineffective vs bridge ineffective

These HEC-RAS cross-section modifiers change how properties are computed. They are **not interchangeable**.

| Modifier | Where defined | Coordinate frame | Below threshold | Storage `area` | Conveyance `active_area` / `conveyance` |
|----------|---------------|------------------|-----------------|----------------|----------------------------------------|
| **Blocked obstruction** | `blocked_obstructions` on `CrossSection` | Reach lateral `x` | WSEL below obstruction **crest** | **Removed** (raises effective bed) | **Removed** |
| **Normal ineffective** | `ineffective_flow_areas` (alias `ineffective_areas`) on `CrossSection` | Reach lateral `x` | WSEL `<` block **activation elevation** | **Retained** (ponds storage) | **Removed** in ineffective zones |
| **Ineffective inside the section** | a left block with `start` | Reach lateral `x` | Covers `start` to `station` only | **Retained** | As for the other ineffective areas |
| **Permanent ineffective** | a block with `permanent: true` | Reach lateral `x` | Same as normal ineffective | **Retained** | Below the activation elevation: **removed** at every water level. Above it: carries flow, with the ground below as its wetted perimeter |
| **Bridge ineffective** | `bridge_ineffective_*` on steady/unsteady inputs; or `ineffective_flow_areas` on explicit BU/BD cuts | Opening station `s` (legacy fields, shifted by `bridge_opening_reach_station_origins`); reach `x` on BU/BD `CrossSection` | Same as normal ineffective | Same as normal ineffective | Same as normal ineffective |

**Choosing a modifier**

* Permanent fill, culvert embankment, or raised bed under a polyline → `blocked_obstructions`.
* Overbank or floodplain that can pond but does not convey until a higher stage → `ineffective_flow_areas` on the reach cut (or BU/BD cut at a bridge face).
* Ineffective tied to the bridge opening in HEC-RAS opening coordinates → `bridge_ineffective_*` (or explicit BU/BD `ineffective_flow_areas` in reach `x`).

**OR logic (ineffective only):** multiple left/right blocks per side merge with OR semantics — a wetted segment is ineffective if **any** matching block triggers (`x < station` and WSEL `< elevation` on the left; `x > station` on the right).

**`GeometryRow` fields:** `area` is total submerged storage; `active_area` and `conveyance` exclude ineffective zones and guide-bank clipping but include ponded ineffective volume in `area`. Blocked obstructions reduce both.

#### H1. Densified stations — modifier inheritance

When spacing exceeds `max_spacing`, or when bridge layout inserts BU/BD/internal river stations **without** an explicit `CrossSection` on that cut, the solver adds **synthetic** nodes between parent sections. Modifier fields on those nodes follow the rules below (not the parent reach face by default).

**Input:** `densify_reach_modifier_policy` (`u8`, steady and unsteady). Default **`0` (`none`)** — backward compatible with pre-policy steady profiles.

| Value | Name | Reach modifiers copied from |
|------:|------|-----------------------------|
| `0` | `none` | None — interior hydraulics from blended lookup tables only |
| `1` | `upstream` | Upstream user section (**recommended** when using reach ineffective with `max_spacing`) |
| `2` | `downstream` | Downstream user section |
| `3` | `nearest` | Closer parent by interpolation factor `t` (`t ≤ 0.5` → upstream, else downstream) |

**Geometry:** Policy `none` — `interpolate_geometry_table` between parent tables (blocked fill baked at user stations still blends hydraulically). Policy `1`/`2`/`3` — `interpolate_cross_section` between parents, copy modifiers per table below, rebuild lookup table from the synthetic cut.

| Node type | `ineffective_flow_areas` | `blocked_obstructions` | `guide_banks` |
|-----------|--------------------------|------------------------|---------------|
| **`max_spacing` interior** (`densify_reach_modifier_policy: 0`) | Not on cut; steady uses static table only | Polylines not copied; hydraulics via table blend |
| **`max_spacing` interior** (policy `1` / `2` / `3`) | Copied from chosen parent | Copied from chosen parent | Copied from chosen parent |
| **Bridge BU / BD** (interpolated, no explicit cut) | **`bridge_ineffective_*`** on that face (opening frame → reach `x` via `bridge_opening_reach_station_origins`); **does not** inherit reach `ineffective_flow_areas` from adjacent densified nodes | Not copied from reach policy; geometry from interpolated channel polyline |
| **Bridge internal** (interpolated, no explicit cut) | `densify_reach_modifier_policy` | Same policy | Same policy |
| **Explicit user / BU / BD / approach / departure cut** | On-cut `ineffective_flow_areas` when present; else bridge-level rules — [`BRIDGE_INTERIOR_SECTIONS_API.md`](../BRIDGE_INTERIOR_SECTIONS_API.md) | On-cut polylines | On-cut or bridge-level `bridge_*_guide_banks` |

**Precedence:** explicit `CrossSection` at a river station always replaces interpolated geometry at that station. Bridge ineffective on BU/BD faces does not fall back to reach ineffective on the adjacent densified node.

**Integrators:** models with reach `ineffective_flow_areas` and `max_spacing` should set `densify_reach_modifier_policy: 1` so interior standard-step nodes apply ineffective on the interpolated polyline. See §H1 above.

#### H. Ineffective Flow Areas
Optional HEC-RAS ineffective-flow blocks per bridge at the upstream and downstream bridge faces. Each side may have **multiple blocks** (OR logic: a segment is ineffective if any block on that side triggers).

* **Legacy shared fields** (apply to both faces when per-face fields are omitted): `bridge_ineffective_left_stations`, `bridge_ineffective_left_elevations`, `bridge_ineffective_right_stations`, `bridge_ineffective_right_elevations`
* **Upstream face:** `bridge_ineffective_left_stations_upstream`, `bridge_ineffective_left_elevations_upstream`, `bridge_ineffective_right_stations_upstream`, `bridge_ineffective_right_elevations_upstream`
* **Downstream face:** `bridge_ineffective_left_stations_downstream`, `bridge_ineffective_left_elevations_downstream`, `bridge_ineffective_right_stations_downstream`, `bridge_ineffective_right_elevations_downstream`

**Array shape:** flat `[s0, s1]` = one block per bridge (backward compatible); nested `[[s0, s1], [s2]]` = multiple blocks on bridge 0, one on bridge 1. The same pattern applies to elevations and per-face overrides.

Per-face values override legacy shared fields on that face only. Semantics: **§H0**. BU/BD resolution order: [`BRIDGE_INTERIOR_SECTIONS_API.md`](../BRIDGE_INTERIOR_SECTIONS_API.md).

#### H2. Blocked Obstructions (Cross Sections)
Permanent fill on any `CrossSection`. Semantics: **§H0**.

* **Field:** `blocked_obstructions` — `{ stations, elevations }[]` (≥ 2 points, monotonic stations).
* Overlapping polylines use the maximum crest elevation at each lateral station.

Example — 2 m tall blockage across 12–18 m on a trapezoidal section:

```json
"blocked_obstructions": [
  { "stations": [12.0, 18.0], "elevations": [2.0, 2.0] }
]
```

Blocked obstructions on **user** cross sections are baked into lookup tables at section build time. Inheritance on densified nodes: **§H1**.

#### I. BU / BD interior cross sections (API v22)

HEC-RAS uses dedicated **BU** (bridge upstream face) and **BD** (bridge downstream face) cuts. Optional explicit sections override reach interval geometry for bridge hydraulics:

* `bridge_upstream_cross_sections` — BU cut per bridge (`[bridge]` → `CrossSection`)
* `bridge_downstream_cross_sections` — BD cut per bridge
* `bridge_internal_cross_sections` — optional interior cuts `[bridge][section]`, US → DS (stored; multi-segment routing in a future release)
* `bridge_opening_reach_station_origins` — explicit reach XS lateral `x` at opening station 0 (overrides anchor mode when set).
* `bridge_opening_anchor_modes` — `0` = BU left `min(x)`, `1` = reach river station, `2` = explicit lateral `x`.
* `bridge_opening_anchor_reach_stations` — longitudinal reach station for mode `1` (densified grid lookup).

**Opening ↔ reach alignment:** Hosts pass deck, pier, abutment, and bridge ineffective stations in opening coordinates (station 0 = left deck edge). When `opening_origin` is resolved, the preprocessor maps them to reach lateral `x` via `reach_x = origin + opening_s` before bridge hydraulics. Plan-view and longitudinal diagrams: [`docs/BRIDGE_INTERIOR_SECTIONS_API.md` § Coordinate convention diagram](../BRIDGE_INTERIOR_SECTIONS_API.md#coordinate-convention-diagram-13).

**Reach layout:** after `max_spacing` densification, the solver inserts densified nodes at resolved BU/BD (and internal) river stations. Bridge hydraulics run on the interval `BU → BD`, not the wider reach interval around `bridge_stations`. Legacy models with only `bridge_stations` (no explicit faces, zero `bridge_lengths`) keep the prior center-station interval match.

**HEC-RAS weighting & ineffective resolution:** [`BRIDGE_INTERIOR_SECTIONS_API.md`](../BRIDGE_INTERIOR_SECTIONS_API.md).

Rating curve: `xs_up` / `xs_down` are BU/BD; optional `opening_reach_station_origin` and `xs_internal`.

**Example (steady JSON, one bridge with BU + internal + BD):**

```json
{
  "bridge_stations": [50.0],
  "bridge_low_chords": [5.0],
  "bridge_high_chords": [7.0],
  "bridge_low_flow_methods": [1],
  "bridge_opening_reach_station_origins": [0.0],
  "bridge_upstream_cross_sections": [{
    "station": 52.0,
    "x": [0.0, 0.0, 10.0, 10.0],
    "y": [10.05, 0.05, 0.05, 10.05],
    "n_stations": [0.0],
    "n_values": [0.03],
    "unit_system": "Metric"
  }],
  "bridge_downstream_cross_sections": [{
    "station": 48.0,
    "x": [0.0, 0.0, 10.0, 10.0],
    "y": [10.0, 0.0, 0.0, 10.0],
    "n_stations": [0.0],
    "n_values": [0.03],
    "unit_system": "Metric",
    "ineffective_flow_areas": {
      "left_blocks": [{ "station": 2.0, "elevation": 3.0 }],
      "right_blocks": []
    }
  }],
  "bridge_internal_cross_sections": [[{
    "station": 50.0,
    "x": [0.0, 0.0, 10.0, 10.0],
    "y": [10.025, 0.025, 0.025, 10.025],
    "n_stations": [0.0],
    "n_values": [0.03],
    "unit_system": "Metric"
  }]]
}
```

Full working fixture: [`examples/wasm/steady_bridge_bu_bd_v22.json`](examples/wasm/steady_bridge_bu_bd_v22.json). TypeScript types: [`docs/wasm_api.types.ts`](docs/wasm_api.types.ts). Design notes: [`docs/BRIDGE_INTERIOR_SECTIONS_API.md`](docs/BRIDGE_INTERIOR_SECTIONS_API.md).

#### J. Bridge Skew and Pier Spacing
* `bridge_skew_angles` — skew from normal to flow, degrees per bridge (0–59°, same convention as `culvert_skew_angles`). Adjusts projected opening width ($W' = W\cos\theta$), weir length, deck profile segments, friction reach length ($L' = L/\cos\theta$), and flow-normal pier blockage ($W_{pier}' = W_{pier}/\cos\theta$).
* `bridge_pier_stations` — pier centerline stations across the opening per bridge `[bridge][pier]` in the same horizontal frame as `bridge_deck_stations`. When omitted, piers are evenly spaced across the deck opening span. Pier count is taken from the station array length when provided.

#### J2. Tapered pier widths (API v27)
Per-pier shaft width vs elevation: legacy constant `bridge_pier_widths`, linear taper via `bridge_pier_top_widths` / `bridge_pier_bottom_widths` (optional `bridge_pier_top_elevations` / `bridge_pier_base_elevations`), or piecewise `bridge_pier_width_elevations` / `bridge_pier_width_values`. Submerged plan area $A_{shaft}(WSEL) = \int w(z)\,dz$ from pier base to WSEL feeds Yarnell $\alpha$, momentum drag, and obstructed opening area. Rating curve: `pier_top_widths`, `pier_bottom_widths`, etc. See [`bridge_extensions.md`](../development/bridge_extensions.md).

#### J3. Pier footings and nosing (API v28)
Optional attachments per pier (same `[bridge][pier]` indexing as v27):

| Field | Effect |
|-------|--------|
| `bridge_pier_footing_top_elevations`, `bridge_pier_footing_widths`, `bridge_pier_footing_bottom_elevations` | Footing shorthand below shaft base — composes into width profile when no user profile already extends below `footing_top` |
| `bridge_pier_nosing_lengths`, `bridge_pier_nosing_widths` | Upstream plan extension — adds $A_{nosing} = L_\perp W_{nose} h_{wet}$ and increases opening-plane top width at WSEL |

Total pier obstruction: $A_{pier} = A_{shaft} + A_{nosing}$ (plan polygons §C not yet implemented). Yarnell $K$ and momentum $C_D$ remain from `bridge_pier_shapes`. Skew: perpendicular widths convert to opening plane via $W' = W/\cos\theta$. Rating curve keys: `pier_footing_*`, `pier_nosing_*`. See [`bridge_extensions.md`](../development/bridge_extensions.md).

#### K. Bridge Rating Curve
* **Rating curve:** `computeBridgeRatingCurve({ q_values, ...bridge fields })` samples upstream headwater vs discharge at fixed tailwater for a single bridge opening. Uses the same hydraulics as the steady bridge solver (`solve_bridge_coupled`) without a full reach profile.
* **Input fields** (flattened, not `bridge_*` prefixed): `low_chord`, `high_chord`, `z_up`, `z_down`, `tw_wsel`, `units`, plus optional pier/deck/ineffective/skew/coupling fields (`pier_width`, `num_piers`, `deck_stations`, `skew_deg`, `pier_stations`, `ineffective_left_station` or `ineffective_left_stations` / `ineffective_left_elevations` vectors, etc.). **Abutments** use the same per-side keys as steady bridge fields but without the `bridge_` prefix: `abutment_block_width` (legacy total), `abutment_left_width`, `abutment_right_width`, `abutment_left_station`, `abutment_right_station`, `abutment_left_top_elevation`, `abutment_right_top_elevation`, and optional `abutment_left_top_profile_stations` / `_elevations` (and right pair). Defaults to rectangular approach/departure channels via `channel_width` (10 user units) when `xs_up` / `xs_down` are omitted.
* **Outputs:** `q`, `wsel` (upstream headwater), `wsel_down`, `flow_regimes` (`low_a` / `low_b` / `low_c` / `pressure` / `weir`), `head_losses`. Discover field names via `getWasmApiMetadata().bridge_fields.rating_curve_inputs` and `rating_curve_outputs`.
* **Reverse flow (API v31):** Negative `q_values`; `tw_wsel_reverse` for BU tailwater when $Q<0$; steady negative `flow_rate`; unsteady post-step bridge coupling with direction-aware TW/HW faces. Outputs are **hydraulic** HW/TW, not fixed BU/BD labels. **Not supported:** inferring direction from stages alone, `Q=0` rating samples. **Approximate:** asymmetric BU/BD mirror. Details: [`bridge_extensions.md`](../development/bridge_extensions.md).
* **Ice / debris (API v32):** Optional `bridge_opening_blockage_factors`, `bridge_pier_debris_*`, `bridge_ice_thicknesses`, `bridge_deck_ice_thicknesses` — scales net opening area, pier debris blockage, constant ice under deck, and deck ice weir crest lowering. Details: [`bridge_extensions.md`](../development/bridge_extensions.md).

---

### 6b. Structure Hydraulics: Gates and Spillway Crests

`src/solvers/gates.rs`, with the HEC-RAS equations. $H$ is the upstream energy level above the sill, $B$ the opening, $W$ the width, $T$ the trunnion height.

| Condition | Flow through one gate |
|---|---|
| $H \le B$ | weir: $Q = C W H^{1.5}$, with the submergence of the sill shape |
| $B < H < 1.25 B$ | linear change from the weir to the gate equation |
| $H \ge 1.25 B$, sluice | $Q = C_u W B \sqrt{2gH}$ |
| $H \ge 1.25 B$, radial | $Q = C_u \sqrt{2g}\, W T^{TE} B^{BE} H^{HE}$ |
| tailwater depth over $H$ from 0.67 to 0.80 | linear change from the free equation with $3 \Delta Z$ for $H$ to the submerged one |
| above 0.80 | $Q = C_s W B \sqrt{2g \Delta Z}$ |

$\Delta Z$ is the difference between the water levels on both sides. Overflow gates are weirs. An ogee crest changes its coefficient with $H$ over the design head (Bureau of Reclamation, 1977); a sharp crest uses the Villemonte submergence. The water level upstream is the one at which the crest and all gates together pass the flow.

### 6c. Structure Hydraulics: Lateral Structures

`src/solvers/lateral.rs`. The water level (or energy level) runs linearly between the cross sections along the chosen side. Over each straight piece of crest the weir equation is integrated exactly:

$$Q = \frac{2C}{5 a} \left[(a x_2 + c)^{5/2} - (a x_1 + c)^{5/2}\right]$$

where $a x + c$ is the head at position $x$. Submerged pieces are divided in eight parts, each with its own submergence. Water flows into the river where the other side is higher. Gates use the level at their own position.

The flow over each piece is missing at all sections below it. The profile is solved again with these flows until they change less than 0.001% (Aitken relaxation). A warning says when they do not settle.

### 7. Core Solver Assumptions & Corrections

#### A. Channel vs. Overbank Flow at Structures
When cross-sections are subdivided into channel and overbank zones (`is_overbank`), stagnant overbank storage can inflate total area near structures.
* **Implementation:** Geometry tables include a **`channel_area`** lookup (main channel only). At cross-sections adjacent to bridges and culverts, Standard Step and Yarnell pier losses use `channel_area` instead of total area where subdivision is present.

#### B. Culvert Outlet Velocity Head ($\alpha$)
The velocity heads next to a culvert use the active area and the velocity coefficient $\alpha$ of the section when it has its own ineffective areas. Any other section uses its channel area with $\alpha = 1$.

---
