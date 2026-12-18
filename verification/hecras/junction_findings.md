# Example 10 (Stream Junction) — Momentum Junction Analysis vs. HEC-RAS 7.0.2

## 1. Executive Summary

Running HEC-RAS 7.0.2 on **Applications Guide Example 10 — Stream Junction** (`JUNCTION.prj`, plans `p01` Energy and `p02` Momentum) and comparing against STREAM-1D (`stream1d._stream1d.solve_steady_json`, current prebuilt module) shows:

- **Per-reach isolated standard step (`compare_steady_project.py`):** every individual reach agrees with HEC-RAS 7.0.2 to **0.001–0.005 ft** max (Lower Reach `0.002 ft`, Upper Reach `0.004–0.005 ft`, Spruce Creek `0.001 ft`).
- **Energy junction (`p01` / `stream_junction_energy`):** full coupled solve matches HEC-RAS 7.0.2 to **mean 0.0023 ft, max 0.0041 ft** across all 19 sections; the jump across the junction itself agrees to within **0.0007 ft**.
- **Momentum junction (`p02` / `stream_junction_momentum`):** full coupled solve differs by **mean 0.0176 ft, max +0.0286 ft** vs. HEC-RAS 7.0.2 (`+0.0324 ft` vs. the rounded 2-decimal Applications Guide fixture `75.50 ft` at RM `10.106` and `0.013`). At HEC-RAS's exact downstream water surface (`75.0378 ft` at RM `10.091`), STREAM-1D's momentum solver computes **`75.5280 ft`** vs. HEC-RAS 7.0.2's **`75.5038 ft`** (**`+0.0242 ft`** junction error; the remaining `+0.0041 ft` is inherited from Lower Reach).

**Root cause (discovered by term-by-term reconstruction + 25+ controlled HEC-RAS 7.0.2 sensitivity runs):**

STREAM-1D's `Specific Force` (`beta * Q^2 / (g * A) + moment`) matches HEC-RAS 7.0.2's COM `Specif Force` to **0.0002–0.0004 ft³** (with `g = 32.174 ft/s²`). The `+0.0242 ft` (`-13.97 ft³` net external force) discrepancy is the net result of **three larger, partially cancelling differences** in the weight ($W_x$) and friction ($F_f$) force terms between [junction.rs](file:///home/jason/stream1d/src/solvers/junction.rs) and HEC-RAS 7.0.2's actual implementation:

1. **Mean bed elevation definition ($z_j$) in $W_x$ (`-89.7 ft³` error in engine):** `junction.rs::Node::mean_bed` uses **main-channel-only** hydraulic depth ($z_{\text{ch}} = WS - A_{\text{ch}}/T_{\text{ch}}$), whereas HEC-RAS 7.0.2 uses **total cross-section** hydraulic depth ($z_{\text{tot}} = WS - A_{\text{tot}}/T_{\text{tot}}$). At Spruce Creek RM `0.013` (`WS = 75.5038 ft`, banks at `75.00 ft`), shallow overbank flow drops $D_{\text{tot}}$ to `7.2503 ft` vs. $D_{\text{ch}} = 7.8790\text{ ft}$, raising $z_{\text{tot}}$ by `+0.6287 ft`.
2. **Upstream half-segment area weighting (`+75.8 ft³` error in engine for $W_x$):** Although the HEC-RAS Hydraulic Reference Manual writes $0.5\,L_{i-3}(A_i\cos\theta_i + A_3 Q_i/Q_3)$, HEC-RAS 7.0.2 actually applies an additional factor of `0.5` to the upstream segment area in **both** $W_x$ and $F_f$:
   $$V_{i-3}^{\text{RAS}} = L_{i-3}\!\left(0.25\,A_i\cos\theta_i + 0.50\,A_3\frac{Q_i}{Q_3}\right)$$
   Verified to **0.05–0.30 ft³ (`0.0001–0.0006 ft`)** across 5 in-bank weight-only tests spanning angles `45°/60°`, `+1 ft` bed shifts on each upstream reach, and flow splits `3000/1100` & `2050/2050`.
3. **Upstream conveyance weighting in friction slope (`-6.0 ft³` error in engine for $F_f$):** HEC-RAS 7.0.2 ignores the plan's `Friction Slope Method` inside the momentum junction solver and always computes:
   $$\overline{S}_{f,i-3}^{\text{RAS}} = \left(\frac{Q_i + Q_3}{0.5\,K_i + K_3}\right)^2, \qquad F_{f,i-3}^{\text{RAS}} = \overline{S}_{f,i-3}^{\text{RAS}} \, L_{i-3}\!\left(0.25\,A_i\cos\theta_i + 0.50\,A_3\frac{Q_i}{Q_3}\right)$$
   Verified to **0.25–3.29 ft³ (`0.0005–0.0071 ft`)** — entirely inside HEC-RAS's one-sided junction convergence tolerance band — across 19 friction-only tests (`n = 0.025..0.100`, `n_dn = 0.050`, `L = 0..700 ft`, $\theta = 30^\circ..60^\circ$, `Q = 1100/2050/3000 cfs`).

**Crucial warning:** Fixing *only* `mean_bed` to total-XS hydraulic depth while keeping the manual's `0.50/0.50` area weights and `K_i + K_d` worsens Example 10 `p02` to **`75.4021 ft` (`-0.1017 ft` error, 4× worse)**. Applying all three HEC-RAS 7.0.2 terms reduces the junction error from **`+0.0242 ft`** to **`+0.0049 ft`** (within HEC-RAS's own `~0.005–0.007 ft` one-sided junction stopping tolerance), and lowers the 19-section error from **mean `0.0176 ft` / max `0.0286 ft`** to **mean `0.0052 ft` / max `0.0083 ft`**.

Additionally, our sensitivity sweeps uncovered two secondary HEC-RAS 7.0.2 behaviors:
- **Energy-gain guardrail:** If adding weight force causes an upstream branch's energy grade to fall below downstream energy ($EG_i < EG_3$, observed at $\theta \le 40^\circ$), HEC-RAS drops $W_x$; if even without weight $EG_i < EG_3$ (observed at $\theta = 0^\circ, 15^\circ$), HEC-RAS clamps that branch's WS to $EG_i = EG_3$.
- **Junction iteration tolerance:** `JUNCTION.r02` carries a `.02` junction tolerance on line 1 of `Section - Junction Information`, independent of `Std Step Tol`; even at `Std Step Tol = 0.001 ft`, all `W=0, F=0` runs stopped `0.0002–0.0071 ft` below the exact root.

---

## 2. Example 10 Project Setup & HEC-RAS 7.0.2 Runs

Source project copied intact (6 files) to work folder `/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/junction` via [run_hecras.py](file:///home/jason/stream1d/verification/hecras/run_hecras.py):

| Plan | Title | Geometry | Flow | Junction Flags (`Junct Desc`) | Junction `L&A` | Flow Regime / `Std Step Tol` / `Friction Slope Method` |
|---|---|---|---|---|---|---|
| `p01` | Junction - Energy | `JUNCTION.g01` | `JUNCTION.F01` | `0, 0, 0` (Energy) | Upper `80,`, Spruce `70,` | Subcritical / `0.01 ft` / `1` (Avg Conv) |
| `p02` | Junction - Momentum | `JUNCTION.G02` | `JUNCTION.F01` | `-1, -1, -1` (Momentum, Add Weight=True, Add Friction=True) | Upper `80,`, Spruce `70,45` | Subcritical / `0.01 ft` / `1` (Avg Conv) |

Flows (`JUNCTION.F01`, single profile `10 yr`):
- `Spring Creek / Upper Reach` (7 XS, RM `10.212` to `10.106`): `Q = 3000 cfs`
- `Spruce Creek / Spruce Creek` (6 XS, RM `0.094` to `0.013`): `Q = 1100 cfs`
- `Spring Creek / Lower Reach` (6 XS, RM `10.091` to `10.000`): `Q = 4100 cfs`, downstream normal depth `S = 0.001`

Verification against [hecras_examples.json](file:///home/jason/stream1d/verification/fixtures/hecras_examples.json) (`stream_junction_energy` and `stream_junction_momentum`) confirmed that all cross-section `x`/`y` coordinates at the junction-adjacent sections match `JUNCTION.G02` identically (`max dx = 0.0`, `max dy = 0.0`), and the fixture's `hecras_wsel` / `hecras_tributary_wsel` match HEC-RAS 7.0.2 HDF outputs to the fixture's 2-decimal rounding.

---

## 3. Per-Section Comparison: Engine vs. HEC-RAS 7.0.2

### 3.1 Isolated Per-Reach Standard Step (`compare_steady_project.py`)

Each reach starts from HEC-RAS 7.0.2's own downstream WS (`JUNCTION.p01.hdf` and `JUNCTION.p02.hdf`):

| Plan | River / Reach | Sections | Mean \|Diff\| (ft) | Max \|Diff\| (ft) | Worst RM |
|---|---|---:|---:|---:|---:|
| `p01` (Energy) | Spring Creek / Upper Reach | 7 | 0.003 | 0.005 | `10.212` (`-0.005`) |
| `p01` (Energy) | Spruce Creek / Spruce Creek | 6 | 0.000 | 0.001 | `0.079` (`-0.001`) |
| `p01` (Energy) | Spring Creek / Lower Reach | 6 | 0.001 | 0.002 | `10.091` (`+0.002`) |
| `p02` (Momentum) | Spring Creek / Upper Reach | 7 | 0.001 | 0.004 | `10.212` (`-0.004`) |
| `p02` (Momentum) | Spruce Creek / Spruce Creek | 6 | 0.000 | 0.001 | `0.079` (`-0.001`) |
| `p02` (Momentum) | Spring Creek / Lower Reach | 6 | 0.001 | 0.002 | `10.091` (`+0.002`) |

Conclusion: single-reach standard-step hydraulics agree to **≤ 0.005 ft** on every reach.

### 3.2 Full Coupled Junction Solve (`solve_steady_json` vs. HEC-RAS 7.0.2 HDF)

| Reach | RM | Engine Sta | `p01` RAS 7.0.2 | `p01` Engine | `p01` Diff | `p02` RAS 7.0.2 | `p02` Fixture | `p02` Engine | `p02` Diff (7.0.2) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Spring Upper | 10.212 | 1119 | 75.7838 | 75.7816 | -0.0022 | 76.1672 | 76.17 | 76.1854 | +0.0182 |
| Spring Upper | 10.195 | 1027 | 75.6515 | 75.6504 | -0.0011 | 76.0543 | 76.05 | 76.0745 | +0.0202 |
| Spring Upper | 10.177 | 932 | 75.5146 | 75.5144 | -0.0003 | 75.9383 | 75.94 | 75.9607 | +0.0224 |
| Spring Upper | 10.158 | 837 | 75.3766 | 75.3769 | +0.0003 | 75.8223 | 75.82 | 75.8466 | +0.0243 |
| Spring Upper | 10.141 | 745 | 75.2481 | 75.2500 | +0.0019 | 75.7172 | 75.72 | 75.7425 | +0.0253 |
| Spring Upper | 10.124 | 655 | 75.1193 | 75.1220 | +0.0027 | 75.6110 | 75.61 | 75.6383 | +0.0274 |
| **Spring Upper** | **10.106** | **560** | **74.9863** | **74.9904** | **+0.0041** | **75.5038** | **75.50** | **75.5324** | **+0.0286** |
| **Spring Lower** | **10.091** | **480** | **75.0378** | **75.0419** | **+0.0041** | **75.0378** | **75.04** | **75.0419** | **+0.0041** |
| Spring Lower | 10.073 | 385 | 74.9171 | 74.9197 | +0.0025 | 74.9171 | 74.92 | 74.9197 | +0.0025 |
| Spring Lower | 10.054 | 285 | 74.8035 | 74.8050 | +0.0015 | 74.8035 | 74.80 | 74.8050 | +0.0015 |
| Spring Lower | 10.035 | 185 | 74.6985 | 74.7005 | +0.0020 | 74.6985 | 74.70 | 74.7005 | +0.0020 |
| Spring Lower | 10.018 | 95 | 74.6186 | 74.6214 | +0.0028 | 74.6186 | 74.62 | 74.6214 | +0.0028 |
| Spring Lower | 10.000 | 0 | 74.5464 | 74.5486 | +0.0022 | 74.5464 | 74.55 | 74.5486 | +0.0022 |
| Spruce Creek | 0.094 | 428 | 75.9001 | 75.9021 | +0.0020 | 75.9327 | 75.93 | 75.9551 | +0.0224 |
| Spruce Creek | 0.079 | 348 | 75.8104 | 75.8124 | +0.0021 | 75.8444 | 75.84 | 75.8678 | +0.0234 |
| Spruce Creek | 0.062 | 260 | 75.7150 | 75.7179 | +0.0029 | 75.7507 | 75.75 | 75.7759 | +0.0252 |
| Spruce Creek | 0.047 | 180 | 75.6334 | 75.6365 | +0.0030 | 75.6706 | 75.67 | 75.6969 | +0.0263 |
| Spruce Creek | 0.029 | 85 | 75.5393 | 75.5425 | +0.0032 | 75.5782 | 75.58 | 75.6058 | +0.0275 |
| **Spruce Creek** | **0.013** | **0** | **75.4633** | **75.4667** | **+0.0034** | **75.5038** | **75.50** | **75.5324** | **+0.0286** |
| **Summary** | | | **Mean \|d\|** | **0.0023** | **Max 0.0041** | **Mean \|d\|** | | **0.0176** | **Max 0.0286** |

All of the excess error in `p02` originates in the momentum balance across the junction (`10.091` → `10.106` & `0.013`), where the error jumps from `+0.0041 ft` to `+0.0286 ft` (`+0.0245 ft` added right at the junction) and then gently decays upstream via backwater attenuation.

---

## 4. HEC-RAS 7.0.2 Compute Messages, COM Outputs, and Official Manual

### 4.1 HDF Compute Messages & `.r02` Junction Block

`JUNCTION.p02.hdf` (`Results/Summary/Compute Messages (text)`) reports a clean steady run with no warnings (`Finished Steady Flow Simulation`, `<1 s`). `Geometry/Junctions/Attributes` confirms `Momentum=1, Add Weight=1, Add Friction=1, Unsteady Energy=0`.

`JUNCTION.r02` (`Section - Junction Information`):
```text
Section - Junction Information
       T       2       1       F     .02       F
       1       0       2      45
       3        
       1       T       T     .01    .001
      80      80      80      70      70      70
```
- Line 1: `T` (momentum enabled), `2` upstream reaches, `1` downstream reach, `.02` junction WS tolerance parameter (`ft`).
- Line 2: Reach 1 (Upper) angle `0°`, Reach 2 (Spruce) angle `45°`.
- Line 3: Downstream Reach `3` (Lower).
- Line 4: Method `1` (momentum), `T` (Add Friction), `T` (Add Weight), `.01` (`Std Step Tol`), `.001` (`Flow Tol Ratio`).
- Line 5: Junction reach lengths L/Ch/R = `(80, 80, 80)` for Upper and `(70, 70, 70)` for Spruce.

### 4.2 COM `Output_NodeOutput` (`updn = 0`, Profile 1) at Junction-Adjacent XS (`p02`)

Queried via `RAS702.HECRASController` across all 272 COM variables at `Spring Creek / Upper Reach 10.106` (`riv=1, rch=1, node=7`), `Spruce Creek / Spruce Creek 0.013` (`riv=2, rch=1, node=6`), and `Spring Creek / Lower Reach 10.091` (`riv=1, rch=2, node=1`):

| Var ID | Name | Upper `10.106` | Spruce `0.013` | Lower `10.091` |
|---:|---|---:|---:|---:|
| 2 | `W.S. Elev` (ft) | 75.50379 | 75.50379 | 75.03776 |
| 3 | `E.G. Elev` (ft) | 76.42996 | 76.01638 | 75.87705 |
| 5 | `Min Ch El` (ft) | 63.20 | 63.15 | 63.12 |
| 9 | `Q Total` (cfs) | 3000.0 | 1100.0 | 4100.0 |
| 6/7/8 | `Q L / Ch / R` (cfs) | — / 3000.0 / — | 0.1744 / 1099.723 / 0.1028 | — / 4100.0 / — |
| 10 | `Flow Area` (ft²) | 388.6043 | 192.0096 | 557.9046 |
| 11/12/13 | `Area L / Ch / R` (ft²) | — / 388.6043 / — | 0.3384 / 191.4597 / 0.2115 | — / 557.9046 / — |
| 14 | `W.P. Total` (ft) | 54.54874 | 38.54924 | 73.60964 |
| 18 | `Conv. Total` (cfs) | 85515.51 | 34594.45 | 127947.6 |
| 22 | `Vel Head` (ft) | 0.926173 | 0.512588 | 0.839292 |
| 27 | `Alpha` | 1.000000 | 1.004994 | 1.000000 |
| 28 | `Beta` | 1.000000 | 1.002389 | 1.000000 |
| 29 | `Top Wdth Act` (ft) | 45.46042 | 26.48310 | 67.19046 |
| 30 | `E.G. Slope` (ft/ft) | 0.00123070 | 0.00101105 | 0.00102684 |
| 40/42 | `Length Wtd / Chnl` (ft) | 80.0 | 70.0 | 95.0 |
| 49 | `Froude # XS` | 0.465505 | 0.376030 | 0.449620 |
| **53** | **`Specif Force` (ft³)** | **2677.188** | **1131.749** | **3661.140** |
| 56 | `Crit W.S.` (ft) | 71.44093 | 70.43091 | 70.95919 |
| 126 | `Hydr Depth` (total, ft) | 8.548189 | **7.250268** | 8.303330 |
| 128 | `Hydr Depth C` (channel, ft) | 8.548189 | **7.878997** | 8.303330 |
| 158/159 | `Ch Sta L / R` (ft) | 24.0 / 74.0 | 44.0 / 68.3 | 28.8 / 103.8 |
| 197/198 | `LOB / ROB Elev` (ft) | 77.5 / 78.9 | 75.0 / 75.0 | 77.4 / 78.8 |
| 208 | `Hydr Radius` (ft) | 7.123982 | 4.980891 | 7.579233 |

Note the key geometry contrast at Spruce Creek `0.013`: at `WS = 75.5038 ft`, water overtops the `75.00 ft` banks by `0.5038 ft` (`Top W Left = 1.343 ft`, `Top W Right = 0.840 ft`), reducing `Hydr Depth` (total) from `7.8790 ft` (channel) to `7.2503 ft` (total).

### 4.3 Official HEC-RAS Hydraulic Reference Manual (Verbatim Excerpts & URLs)

**Source 1 — Momentum Based Junction Method** (HEC-RAS 1D Hydraulic Reference Manual, v7.0 latest):
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/overview-of-optional-capabilities/modeling-stream-junctions/momentum-based-junction-method`

> "For subcritical flow, the water surface is computed up to section 3.0 of reach 3 by normal standard step backwater calculations. If the momentum equation is selected, the program solves for the water surfaces at sections 4.0 and 0.0 by performing a momentum balance across the junction. The momentum balance is written to only evaluate the forces in the X direction (the direction of flow based on cross section 3.0 of reach 3). For this example the equation is as follows:
>
> $$SF_3 = SF_4 \cos\theta_1 - F_{4-3} + W_{x_{4-3}} + SF_0 \cos\theta_2 - F_{f_{0-3}} + W_{x_{0-3}} \qquad (1)$$
>
> The frictional and the weight forces are computed in two segments. For example, the friction and weight forces between sections 4.0 and 3.0 are based on the assumption that the centroid of the junction is half the distance between the two sections. The first portion of the forces are computed from section 4.0 to the centroid of the junction, utilizing the area at cross section 4.0. The second portion of the forces are computed from the centroid of the junction to section 3.0, using a flow weighted area at section 3.0. The equations to compute the friction and weight forces for this example are as follows:
>
> Forces due to friction:
> $$F_{x_{4-3}} = \overline{S}_{f_{4-3}} \frac{L_{4-3}}{2} A_4 \cos\theta_1 + \overline{S}_{f_{4-3}} \frac{L_{4-3}}{2} A_3 \frac{Q_4}{Q_3} \qquad (2)$$
> $$F_{x_{0-3}} = \overline{S}_{f_{0-3}} \frac{L_{0-3}}{2} A_0 \cos\theta_1 + \overline{S}_{f_{0-3}} \frac{L_{0-3}}{2} A_3 \frac{Q_0}{Q_3} \qquad (3)$$
> *(Note: Eq. 3 in the manual contains a typo writing $\cos\theta_1$ instead of $\cos\theta_2$; Eq. 5 below contains a typo repeating $W_{x_{4-3}}$ with $S_{f_{4-3}}$ instead of $W_{x_{0-3}}$ with $S_{0_{0-3}}$.)*
>
> Forces due to weight of water:
> $$W_{x_{4-3}} = S_{0_{4-3}} \frac{L_{4-3}}{2} A_4 \cos\theta_1 + S_{0_{4-3}} \frac{L_{4-3}}{2} A_3 \frac{Q_4}{Q_3} \qquad (4)$$
> $$W_{x_{4-3}} = S_{f_{4-3}} \frac{L_{4-3}}{2} A_4 \cos\theta_1 + S_{f_{4-3}} \frac{L_{4-3}}{2} A_3 \frac{Q_4}{Q_3} \qquad (5)$$
>
> To solve the momentum balance equation (Equation 4-5) for this example, the following assumptions are made:
> - The water surface elevations at section 4.0 and 0.0 are solved simultaneously, and are assumed to be equal to each other. This is a rough approximation, but it is necessary in order to solve (1). Because of this assumption, the cross sections around the junction should be closely spaced in order to minimize the error associated with this assumption.
> - The area used at section 3.0 for friction and weight forces is distributed between the upper two reaches by using a flow weighting. This is necessary in order not to double account for the flow volume and frictional area."

For **flow splits** (same URL):
> "For the flow split shown in in the figure above, the momentum equation is written as follows:
> $$SF_4 = SF_2 \cos\theta_1 + F_{f_{4-2}} - W_{x_{4-2}} + SF_3 \cos\theta_2 + F_{f_{4-3}} - W_{x_{4-3}} \qquad (6)$$
> For subcritical flow, the water surface elevation is known at sections 2.0 and 3.0, and the water surface elevation at section 4.0 can be found by solving Equation 4-10. For supercritical flow, the water surface is known at section 4.0 only, and, therefore, the water surface elevations at sections 3.0 and 2.0 must be solved simultaneously. In order to solve Equation 4-10 for supercritical flow, it is assumed that the water surface elevations at sections 2.0 and 3.0 are equal."

**Source 2 — Specific Force Definition** (Mixed Flow Regime Calculations):
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/overview-of-optional-capabilities/mixed-flow-regime-calculations`

> "When the specific force equation is applied to natural channels, it is written in the following manner:
> $$SF = \frac{Q^2 \beta}{g A_m} + A_t \overline{Y} \qquad (3)$$
> where $A_m$ = Flow area in which there is motion, $A_t$ = Total flow area, including ineffective flow areas."

**Source 3 — Weight Force & Mean Bed Slope ($S_0$)** (Applications of the Momentum Equation):
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/theoretical-basis-for-one-dimensional-and-two-dimensional-hydrodynamic-calculations/1d-steady-flow-water-surface-profiles/applications-of-the-momentum-equation`

> "$$W_x = \gamma \left(\frac{A_1 + A_2}{2}\right) L S_0, \qquad S_0 = \sin\theta = \frac{z_2 - z_1}{L}$$
> where $S_0$ = Slope of the channel, based on mean bed elevations; $z_i$ = Mean bed elevation at locations 1 and 2."

---

## 5. Term-by-Term Momentum Balance Reconstruction & Controlled Sensitivity Proofs

### 5.1 Specific Force Verification (Exact Match)

At HEC-RAS 7.0.2's `p02` solution (`WS_up = WS_tr = 75.503792 ft`, `WS_dn = 75.037758 ft`), using exact piecewise-trapezoidal integration and $g = 32.174\text{ ft/s}^2$:

| Section | $Q$ (cfs) | $A$ (ft²) | $\beta$ | Dynamic $\frac{\beta Q^2}{gA}$ | Static $A\overline{Y}$ | Computed $SF$ (ft³) | HEC-RAS COM `Specif Force` | Diff (ft³) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Lower `10.091` | 4100 | 557.9045 | 1.000000 | 936.4893 | 2724.6503 | 3661.1396 | 3661.1400 | -0.0004 |
| Upper `10.106` | 3000 | 388.6043 | 1.000000 | 719.8298 | 1957.3584 | 2677.1882 | 2677.1880 | +0.0002 |
| Spruce `0.013` | 1100 | 192.0096 | 1.002389 | 196.3332 | 935.4156 | 1131.7489 | 1131.7490 | -0.0001 |

From Eq. (1), the exact net external force required to balance HEC-RAS 7.0.2's own Specific Force values is:
$$(W_x - F_f)_{\text{required}} = SF_3 - \bigl(SF_4 \cos 0^\circ + SF_0 \cos 45^\circ\bigr) = 3661.1396 - (2677.1882 + 800.2673) = \mathbf{+183.6841\text{ ft}^3}$$

### 5.2 Controlled HEC-RAS 7.0.2 Sensitivity Experiments (Isolating Every Term)

By running binary-CRLF-preserving copies of Example 10 in temp work folders with `Std Step Tol = 0.001 ft`, toggling `Add Weight`, `Add Friction`, reach lengths $L_u, L_t$, tributary angle $\theta$, Manning's $n$ (at Upper, Trib, and Lower independently), flow split $Q_u/Q_t$, and raising Spruce `0.013`'s two `75 ft` bank points to `78 ft` (eliminating overbank flow), we isolated every single term:

#### A. Pure Specific Force (`Add Weight = 0, Add Friction = 0`) — Convergence Tolerance
| Case | $\theta$ | `Std Step Tol` | HEC-RAS `WS_up` | `SF_u + SF_t cos θ - SF_d` (ft³) | Implied `dWS` from exact root |
|---|---:|---:|---:|---:|---:|
| `a_none_30` | 30° | 0.01 | 75.509705 | -1.174 | -0.0026 ft |
| `a_none_35` | 35° | 0.01 | 75.624123 | -3.192 | -0.0071 ft |
| `a_none_40` | 40° | 0.01 | 75.767395 | -0.115 | -0.0003 ft |
| `a_none_45` | 45° | 0.01 | 75.914734 | -3.096 | -0.0068 ft |
| `t_none_45` | 45° | 0.001 | 75.916901 | -3.091 | -0.0067 ft |
| `f_0_0_45` (`L=0,0`) | 45° | 0.001 | 75.920135 | -1.613 | -0.0035 ft |
| `w_inb_00` (in-bank) | 45° | 0.001 | 75.920219 | -2.563 | -0.0056 ft |
| `a_none_60` | 60° | 0.01 | 76.480309 | -2.702 | -0.0058 ft |

Even when `Std Step Tol` is reduced 10× to `0.001 ft`, HEC-RAS's junction momentum solver stops one-sidedly `0.0003–0.0071 ft` below the exact root (consistent with the `.02` junction tolerance on line 1 of `Section - Junction Information` in `.r02`, stopping once `|dWS| < 0.01 ft`).

#### B. Pure Weight Force (`Add Weight = 1, Add Friction = 0`)
Key proofs:
1. **Length cancellation:** Doubling $L_u$ (`80 → 160 ft`) produced bit-identical `WS_up = 75.430344 ft` (`w_Lu160` vs. `t_wonly_45`), confirming $L$ cancels in $S_0 \cdot L = z_i - z_3$.
2. **Total vs. channel hydraulic depth:** Raising ONLY Spruce `0.013`'s bank elevations from `75 ft → 78 ft` (`w_tr_inb`) left `z_ch = 67.6248 ft` unchanged and altered area by only `0.3%`, yet caused HEC-RAS `WS_up` to jump **`+0.2086 ft`** (`75.4303 → 75.6390 ft`, `ΔW_x = -88.45 ft³`), proving HEC-RAS uses $z_{\text{tot}} = WS - A_{\text{tot}}/T_{\text{tot}}$.
3. **Exact `0.25 / 0.50` area weights:** Across all 5 in-bank weight cases (angles `45°`/`60°`, `+1 ft` bed shifts on Up and Tr, and equal flow split `2050/2050`):

| Case | $\theta$ | $Q_u / Q_t$ | Geometry | HEC-RAS `Obs W_x` (ft³) | Manual `0.50/0.50` (ft³) | Reconstructed `0.25/0.50` (ft³) | Error `0.25/0.50` (ft³ / ft) |
|---|---:|---|---|---:|---:|---:|---:|
| `w_tr_inb` | 45° | 3000/1100 | In-bank Tr | 127.01 | 167.51 (`-40.5`) | **126.9** | **+0.1 ft³ (+0.0002 ft)** |
| `w_inb_ang60` | 60° | 3000/1100 | In-bank Tr | 184.65 | 241.68 (`-57.0`) | **184.4** | **+0.3 ft³ (+0.0006 ft)** |
| `w_inb_up1` | 45° | 3000/1100 | In-bank + Up bed +1 ft | 257.31 | 338.80 (`-81.5`) | **257.2** | **+0.1 ft³ (+0.0002 ft)** |
| `w_inb_tr1` | 45° | 3000/1100 | In-bank + Tr bed +1 ft | 172.63 | 226.74 (`-54.1`) | **172.5** | **+0.1 ft³ (+0.0002 ft)** |
| `w_inb_eqQ` | 45° | 2050/2050 | In-bank Tr, equal Q | 142.55 | 185.08 (`-42.5`) | **142.50** | **+0.05 ft³ (+0.0001 ft)** |
| `t_wonly_45` | 45° | 3000/1100 | Original overbank | 215.45 | 280.73 (`-65.3`) | **213.8** | +1.6 ft³ (+0.0035 ft) |
| `w_ang42` | 42° | 3000/1100 | Original overbank | 202.08 | 264.49 (`-62.4`) | **200.6** | +1.5 ft³ (+0.0033 ft) |
| `a_wonly_60` | 60° | 3000/1100 | Original (`tol=0.01`) | 292.99 | 368.33 (`-75.3`) | **288.1** | +4.9 ft³ (+0.010 ft) |

4. **Energy-gain guardrail:** For $\theta \in \{30^\circ, 35^\circ, 40^\circ\}$, including $W_x$ would drive `WS_up` below `75.342 ft` (where $EG_{\text{Spruce}} = EG_{\text{Lower}} = 75.877\text{ ft}$), causing a negative energy loss; HEC-RAS silently drops $W_x$ and returns the exact `W=0` water surface (`75.5097`, `75.6241`, `75.7674 ft`). At $\theta = 42^\circ$, the root with weight is `75.366 ft > 75.342 ft`, so weight is retained. At $\theta = 0^\circ, 15^\circ$ even `W=0` violates $EG_{\text{Spruce}} \ge EG_{\text{Lower}}$, so HEC-RAS clamps Spruce `0.013` at `75.342 ft` while allowing Upper `10.106` to drop lower (`75.174`, `75.260 ft`).

#### C. Pure Friction Force (`Add Weight = 0, Add Friction = 1`)
Key proofs:
1. **Plan `Friction Slope Method` ignored:** Switching `Friction Slope Method` from `1` (Avg Conv) to `2` (Avg Sf) or `3` (Geometric) on `n_up = 0.050` produced identical `ΔWS = 0.999733 ft` across the junction.
2. **Independent per-branch evaluation:** Doubling $n$ on Upper `10.106` with $L_u = 0, L_t = 70$ (`nup_on_tr`) gave bit-identical `75.938705 ft` as `f_0_70_45`.
3. **Exact `(0.5 K_i + K_d)` denominator and `0.25/0.50` area weights:** Changing $n_u \in \{0.025, 0.050, 0.100\}$ and $n_d = 0.050$ holds $\sqrt{F_f / V_{25/50}} \cdot (0.5 K_u + K_d)$ constant at `7078.6, 7064.2, 7060.2, 7062.1` (= $Q_u + Q_d = 7100$ to `0.3%`), and long-length runs (`L = 400–700 ft`) confirm the same formula across angles and flow splits:

| Case | $L_u, L_t$ | $\theta$ | $Q_u / Q_t$ | $n$ mod | HEC-RAS `Obs F_f` (ft³) | Engine `F_eng` (ft³) | Reconstructed `F1` (ft³) | `F1` Error (ft³ / ft) |
|---|---|---:|---|---|---:|---:|---:|---:|
| `f_80_0_45` | 80, 0 | 45° | 3000/1100 | none | 40.51 | 33.96 (+6.54) | **40.75** | -0.25 (-0.0005 ft) |
| `n_up_05` | 80, 0 | 45° | 3000/1100 | $n_u=0.05$ | 53.64 | 54.38 (-0.73) | **54.19** | -0.54 (-0.0012 ft) |
| `n_up_10` | 80, 0 | 45° | 3000/1100 | $n_u=0.10$ | 62.90 | 72.41 (-9.51) | **63.61** | -0.71 (-0.0015 ft) |
| `n_dn_05` | 80, 0 | 45° | 3000/1100 | $n_d=0.05$ | 97.57 | 65.08 (+32.49) | **98.62** | -1.05 (-0.0023 ft) |
| `f_Lu160` | 160, 70 | 45° | 3000/1100 | none | 90.35 | 77.46 (+12.90) | **90.83** | -0.47 (-0.0010 ft) |
| `t_fonly_45` | 80, 70 | 45° | 3000/1100 | none | 49.22 | 44.00 (+5.22) | **50.44** | -1.21 (-0.0026 ft) |
| `f_Lt700_45` | 0, 700 | 45° | 3000/1100 | none | 96.71 | 100.62 (-3.91) | **97.10** | -0.39 (-0.0008 ft) |
| `f_Lt700_60` | 0, 700 | 60° | 3000/1100 | none | 83.58 | 84.28 (-0.69) | **86.87** | -3.29 (-0.0070 ft) |
| `f_Lu400_eqQ` | 400, 0 | 45° | 2050/2050 | none | 117.23 | 105.66 (+11.57) | **119.67** | -2.43 (-0.0052 ft) |
| `f_Lt400_eqQ` | 0, 400 | 45° | 2050/2050 | none | 121.62 | 114.62 (+6.99) | **122.05** | -0.44 (-0.0009 ft) |

Notice every single error of `F1` is negative in `[-0.0070, -0.0005] ft` — matching the exact one-sided convergence tolerance band of `W=0, F=0`!

### 5.3 Term-by-Term Comparison on Example 10 `p02` (at HEC-RAS `WS_up = 75.5038`, `WS_dn = 75.0378`)

| Quantity | Current Engine (`junction.rs`) | Manual Literal (`z_tot`, `0.5/0.5`, `K+Kd`) | Reconstructed HEC-RAS 7.0.2 (`z_tot`, `0.25/0.50`, `0.5K+Kd`) |
|---|---:|---:|---:|
| $z_{\text{dn}}$ (`10.091`, ft) | 66.7344 | 66.7344 | 66.7344 |
| $z_{\text{up}}$ (`10.106`, ft) | 66.9556 | 66.9556 | 66.9556 |
| $z_{\text{tr}}$ (`0.013`, ft) | 67.6248 (`z_ch`) | 68.2535 (`z_tot`) | 68.2535 (`z_tot`) |
| $S_{0,\text{up}}$ / $S_{0,\text{tr}}$ | 0.002765 / 0.012720 | 0.002765 / 0.021701 | 0.002765 / 0.021701 |
| $V_{\text{up}}$ / $V_{\text{tr}}$ (ft³) | 31,873.1 / 9,990.9 | 31,873.1 / 9,990.9 | 24,101.0 / 7,614.9 |
| $W_{x,\text{up}}$ / $W_{x,\text{tr}}$ (ft³) | 88.12 / 127.08 | 88.12 / 216.82 | 66.63 / 165.25 |
| **Total $W_x$ (ft³)** | **215.20** | **304.93** | **231.88** |
| $\overline{S}_{f,\text{up}}$ / $\overline{S}_{f,\text{tr}}$ | 0.001106 / 0.001023 | 0.001106 / 0.001023 | 0.001730 / 0.001282 |
| $F_{f,\text{up}}$ / $F_{f,\text{tr}}$ (ft³) | 35.26 / 10.22 | 35.26 / 10.22 | 41.69 / 9.76 |
| **Total $F_f$ (ft³)** | **45.48** | **45.48** | **51.45** |
| **Net $W_x - F_f$ (ft³)** | **+169.72** | **+259.45** | **+180.44** |
| **Residual vs. Target `+183.68` (ft³)** | **-13.97** | **+75.77** | **-3.25** |
| **Solved `WS_up` (from `WS_dn = 75.0378`)** | **75.5280 (+0.0242 ft)** | **75.4021 (-0.1017 ft)** | **75.5087 (+0.0049 ft)** |

---

## 6. Proposed Engine Change (Not Applied) & Expected Effect

### 6.1 Concrete Proposed Changes in `src/solvers/junction.rs`

1. **Use total cross-section hydraulic depth for `Node::mean_bed`** ([junction.rs:144-162](file:///home/jason/stream1d/src/solvers/junction.rs#L144-L162)):
   Replace the bank-clipped loop with total wetted area divided by total wetted top width (`row = self.table.interpolate(level); level - flow_area_for_row(&row) / row.top_width` when `top_width > 0`, falling back to `self.bed`).
2. **Match HEC-RAS 7.0.2's `0.25/0.50` area factor and `0.5 * up.conveyance + down.conveyance` friction slope** in `momentum_level` ([junction.rs:191-196](file:///home/jason/stream1d/src/solvers/junction.rs#L191-L196)):
   ```rust
   let friction = ((node.q + below.q) / (0.5 * up.conveyance + down.conveyance)).powi(2);
   let slope = if *length > 0.0 { (node.mean_bed(w) - below.mean_bed(level)) / length } else { 0.0 };
   let share = if below.q.abs() > 0.0 { node.q / below.q } else { 0.0 };
   let vol = length * (0.25 * up.area * along + 0.5 * down.area * share);
   sum += force(&up, node.q) * along + (slope - friction) * vol;
   ```
   *(Design note: This matches HEC-RAS 7.0.2's actual Fortran behavior rather than the literal printed equations (2)–(4) in the manual. For $N_{\text{up}} > 2$ simultaneous tributaries at one junction, a follow-up HEC-RAS 3-tributary check should verify whether HEC-RAS uses a hardcoded `0.5` or `1 / N_up`.)*
3. **Optional (recommended for full HEC-RAS parity beyond Example 10):**
   - Add `junction_add_weight: Option<bool>` (default `false` in HEC-RAS, `true` for Example 10 `p02`) and `junction_add_friction: Option<bool>` (default `true`) flags to `SteadyInputs` / `Tributary`.
   - Add HEC-RAS's energy-gain guardrail: if `add_weight` yields an upstream level where any branch has `node.energy(w) < below.energy(level)`, re-solve without weight force (`slope = 0.0`), and if any branch still has `node.energy(w) < below.energy(level)`, clamp that branch's mouth level to `node.energy(w_i) == below.energy(level)`.

### 6.2 Expected Effect on Example 10 `p02` (All 19 Sections)

Using the current engine's Lower Reach solution (`WS_dn = 75.0419 ft` at RM `10.091`) and propagating the new junction `WS_up = 75.5121 ft` upstream through Upper Reach and Spruce Creek via `solve_steady_json`:

| Metric (19 Sections vs. HEC-RAS 7.0.2) | Current Engine | With Proposed Change | Improvement |
|---|---:|---:|---:|
| Junction `WS_up` (from HEC-RAS `WS_dn = 75.0378`) | `75.5280` (`+0.0242 ft`) | `75.5087` (`+0.0049 ft`) | **-80% error** |
| Junction `WS_up` (from Engine `WS_dn = 75.0419`) | `75.5324` (`+0.0286 ft`) | `75.5121` (`+0.0083 ft`) | **-71% error** |
| 19-XS Mean \|Diff\| | `0.0176 ft` | **`0.0052 ft`** | **-70% error** |
| 19-XS Max \|Diff\| | `0.0286 ft` | **`0.0083 ft`** | **-71% error** |

At RM `10.212` (upstream end of Upper Reach) the error drops from `+0.0182 ft` to `+0.0025 ft`, and at RM `0.094` (upstream end of Spruce Creek) from `+0.0224 ft` to `+0.0060 ft`. The `stream_junction_momentum` test tolerance in `verification/fixtures/hecras_examples.json` could subsequently be tightened from `max_mean: 0.03, max_difference: 0.04` to `~0.01 / 0.015` (matching `stream_junction_energy`).

---

## 7. Permanent 11-Run Suite & Tributary-Dominated Fallback (`chk_revQ`, `chk_revQb`)

### 7.1 Permanent Fixture & Verification Script

Because the earlier temporary sensitivity folders no longer hold `.p02.hdf` outputs, 11 controlled HEC-RAS 7.0.2 runs of Example 10 `p02` (momentum with weight and friction enabled: `chk_base`, `chk_ang00`, `chk_ang15`, `chk_ang30`, `chk_ang40`, `chk_ang60`, `chk_ang80`, `chk_long`, `chk_eqQ`, `chk_revQ`, `chk_revQb`) were captured into [hecras_junction_momentum.json](file:///home/jason/stream1d/verification/fixtures/hecras_junction_momentum.json) by [build_junction_momentum_fixture.py](file:///home/jason/stream1d/verification/hecras/build_junction_momentum_fixture.py). The coupled Rust suite `hecras_junction_momentum_suite` in [hecras_examples.rs](file:///home/jason/stream1d/tests/hecras_examples.rs) checks all 19 sections of every case against HEC-RAS 7.0.2.

### 7.2 Investigation of `chk_revQ` and `chk_revQb`

In the two tributary-dominated runs (`chk_revQ`: Upper `1100 cfs`, Spruce `3000 cfs`, lengths `300/200 ft`, `50 deg`; `chk_revQb`: Upper `1500 cfs`, Spruce `2600 cfs`, lengths `80/70 ft`, `30 deg`), the previous solver disagreed by up to `0.64 ft`:

| Case | Mouth | HEC-RAS 7.0.2 WS | HEC-RAS Crit WS | HEC-RAS EG | Previous Engine (isolated) | Previous Engine (coupled) |
|---|---|---:|---:|---:|---:|---:|
| `chk_revQ` | Upper `10.106` | `76.0057` | `68.2221` | `76.1167` | `76.0607` (`+0.0550`) | `76.0647` (`+0.0590`) |
| `chk_revQ` | Spruce `0.013` | `75.4201` | `75.4201` | `79.3161` | `76.0607` (`+0.6406`) | `76.0647` (`+0.6445`) |
| `chk_revQb` | Upper `10.106` | `75.7750` | `69.0604` | `75.9924` | `75.6534` (`-0.1216`) | `75.6568` (`-0.1181`) |
| `chk_revQb` | Spruce `0.013` | `74.6376` | `74.6376` | `78.2503` | `75.0237` (`+0.3861`) | `75.0286` (`+0.3910`) |

Key findings from the HDF datasets, `.O02` binary warning flags, and pure-Python hand calculations (`build_junction_momentum_fixture.py --hand`):

1. **Tributary-at-critical momentum balance hypothesis falsified:** Fixing Spruce `0.013` at `Crit W.S.` and solving the momentum equation for Upper `10.106` misses HEC-RAS by `-0.836 ft` (`W=1, F=1`) or `+0.079 ft` (`W=0, F=1`) in `chk_revQ`, and by `-1.145 ft` (`W=1, F=1`) or `-0.741 ft` (`W=0, F=1`) in `chk_revQb`.
2. **Actual HEC-RAS 7.0.2 behavior (energy-method fallback):** In both `chk_revQ` and `chk_revQb`, HEC-RAS falls back from the momentum method to the **standard-step energy method** across the junction:
   - Pure hand standard-step energy from `Lower 10.091` (`WS = 75.0378 ft`, `EG = 75.8771 ft`, contraction `C_c = 0.1`, average conveyance) reproduces all 4 junction mouth levels to **`0.0000-0.0001 ft`**:
     - `chk_revQ`: Upper `76.0057` vs RAS `76.0057` (`-0.0000 ft`); Spruce cannot balance (`cEG = 79.3161 > EG_dn = 75.8771`) and defaults to critical depth `75.4201` (`-0.0000 ft`).
     - `chk_revQb`: Upper `75.7749` vs RAS `75.7750` (`-0.0001 ft`); Spruce cannot balance (`cEG = 78.2503 > EG_dn = 75.8771`) and defaults to critical depth `74.6376` (`+0.0000 ft`).
   - Binary warning bitmasks in `JUNCTION.O02` confirm this directly:
     - `chk_revQ` and `chk_revQb` (and none of the other 9 runs) set warning bit `w6[26]` on **both** `Upper 10.106` and `Spruce 0.013` (junction momentum-to-energy fallback).
     - `Spruce 0.013` also sets `w5=[4, 16], w6=[14]`, identical to `CRITCREK.O01` RS 11/9/8/6 where standard-step energy defaults to critical depth.
     - By contrast, `chk_ang00` (where momentum succeeds after dropping weight and clamps Spruce to `EG_3`) sets only `w6[18]` on `Spruce 0.013`.
3. **Trigger rule and solver fix in [junction.rs](file:///home/jason/stream1d/src/solvers/junction.rs):**
   - Evaluating the momentum residual `SF_u + SF_t*cos(theta) + W_x - F_f - SF_d` at `start = max(crit_u, crit_t)` with `W=1, F=1` cleanly separates the two groups:
     - All 9 good runs: `excess(start, W=1, F=1)` is between `-1926.5` and `-1362.2 ft^3` (`< 0`, so a subcritical momentum root exists).
     - `chk_revQ`: `excess(start, W=1, F=1) = +106.85 ft^3 > 0` (raw root `75.272 < 75.420 = crit_t`).
     - `chk_revQb`: `excess(start, W=1, F=1) = +3.04 ft^3 > 0` (`+0.71 ft^3` at engine coupled `WS_dn = 75.0419`; raw root `74.632 < 74.638 = crit_t`).
   - Previously, `momentum_levels_with_options` caught `solve_common(true) == None` in the energy-gain guardrail branch and silently dropped `W_x` (finding spurious `W=0` roots at `76.0607` and `75.0237`), and `solve_river` fell back to equal water level instead of `ENERGY` when `momentum_levels` returned `None`.
   - Changing `momentum_levels_with_options` to return `None` when `solve_common(true)` has no subcritical root (dropping `W_x` only when `Some(w)` violates `EG_i >= EG_3`), and falling back to `ENERGY` in `solve_river` when `momentum_levels` returns `None`, resolves both `chk_revQ` and `chk_revQb` while leaving all 9 other runs bit-for-bit unchanged.
   - Note on boundary sensitivity: because `chk_revQb` sits only `+3.04 ft^3` (`0.006 ft`) past the critical-depth momentum root and also defaults to critical depth under the energy method, two additional HEC-RAS runs would confirm the exact trigger boundary if ever needed: (a) `Q_u = 1500, Q_t = 2600, L = 80/70, theta = 45 or 60 deg` (where `excess(start, W=1, F=1) < 0` so momentum has a subcritical root, while energy still hits critical depth), and (b) `chk_revQ` with `Add Weight = False` (where `excess(start, W=0, F=1) = -259 < 0`).

### 7.3 Before / After Across All 11 Coupled Runs (19 Sections Each)

| Case | Q_u / Q_t (cfs) | L_u / L_t (ft) | Angle | Before Up Err (ft) | Before Tr Err (ft) | Before Max / Mean (ft) | After Up Err (ft) | After Tr Err (ft) | After Max / Mean (ft) |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| `base` | 3000 / 1100 | 80 / 70 | 45 | +0.0084 | +0.0084 | 0.0084 / 0.0053 | +0.0084 | +0.0084 | 0.0084 / 0.0053 |
| `ang00` | 3000 / 1100 | 80 / 70 | 0 | +0.0060 | +0.0039 | 0.0060 / 0.0031 | +0.0060 | +0.0039 | 0.0060 / 0.0031 |
| `ang15` | 3000 / 1100 | 80 / 70 | 15 | +0.0044 | +0.0044 | 0.0044 / 0.0029 | +0.0044 | +0.0044 | 0.0044 / 0.0029 |
| `ang30` | 3000 / 1100 | 80 / 70 | 30 | +0.0108 | +0.0108 | 0.0108 / 0.0068 | +0.0108 | +0.0108 | 0.0108 / 0.0068 |
| `ang40` | 3000 / 1100 | 80 / 70 | 40 | +0.0057 | +0.0057 | 0.0057 / 0.0037 | +0.0057 | +0.0057 | 0.0057 / 0.0037 |
| `ang60` | 3000 / 1100 | 80 / 70 | 60 | +0.0178 | +0.0178 | 0.0178 / 0.0113 | +0.0178 | +0.0178 | 0.0178 / 0.0113 |
| `ang80` | 3000 / 1100 | 80 / 70 | 80 | +0.0271 | +0.0271 | 0.0271 / 0.0176 | +0.0271 | +0.0271 | 0.0271 / 0.0176 |
| `long` | 3000 / 1100 | 400 / 400 | 45 | +0.0106 | +0.0106 | 0.0106 / 0.0067 | +0.0106 | +0.0106 | 0.0106 / 0.0067 |
| `eqQ` | 2050 / 2050 | 80 / 70 | 60 | +0.0211 | +0.0211 | 0.0211 / 0.0144 | +0.0211 | +0.0211 | 0.0211 / 0.0144 |
| `revQ` | 1100 / 3000 | 300 / 200 | 50 | +0.0590 | +0.6445 | 0.6445 / 0.0726 | +0.0030 | -0.0000 | 0.0098 / 0.0027 |
| `revQb` | 1500 / 2600 | 80 / 70 | 30 | -0.1181 | +0.3910 | 0.3910 / 0.0755 | +0.0032 | +0.0000 | 0.0083 / 0.0024 |

### 7.4 Check of the trigger rule with nine more runs

Nine further HEC-RAS 7.0.2 runs, made before the rule was known and not used to find it (tributary 1100 to 2600 cfs, main river 400 to 2700 cfs, 30 to 70 degrees), all agree within 0.014 ft over 19 sections. `t2600` is run (a) proposed in 7.2: the flows of `revQb` at 45 degrees. Momentum has a subcritical balance there and HEC-RAS uses it, which confirms the trigger. All 20 runs are in the fixture.
