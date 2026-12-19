# HEC-RAS Manual Notes: Bridge Weir Flow Over a Non-Level, Submerged Road

Verbatim excerpts collected from official USACE HEC-RAS 7.0 (latest) documentation (`https://www.hec.usace.army.mil/confluence/rasdocs/`). Every blockquote below is copied verbatim from the cited URL; interpretation is separated at the end of each section and in the final summary.

---

## 1. Non-Level Weir Crest Computation (Segments, Sloping Crest, Combination Flow)

### Source 1A — HEC-RAS Hydraulic Reference Manual, Chapter 5: *High Flow Computations* (`Weir Flow Computations`)
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/high-flow-computations`

> Flow over the bridge, and the roadway approaching the bridge, is calculated using the standard weir equation (see the figure below):
>
> $$Q = C L H^{3/2}$$
>
> - $Q$: Total flow over the weir
> - $C$: Coefficient of discharge for weir flow
> - $L$: Effective length of the weir
> - $H$: Difference between energy upstream and road crest
>
> The approach velocity is included by using the energy grade line elevation in lieu of the upstream water surface elevation for computing the head, H.

> The total weir flow is computed by subdividing the weir crest into segments, computing L, H, a submergence correction, and a Q for each section, then summing the incremental discharges.

### Source 1B — HEC-RAS Hydraulic Reference Manual, Chapter 5: *Combination Flow*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/combination-flow`

> Sometimes combinations of low flow or pressure flow occur with weir flow. In these cases, an iterative procedure is used to determine the amount of each type of flow. The program continues to iterate until both the low flow method (or pressure flow) and the weir flow method have the same energy (within a specified tolerance) upstream of the bridge (section 3). The combination of low flow and weir flow can only be computed with the energy and Yarnell low flow method.

### Source 1C — HEC-RAS Hydraulic Reference Manual, Chapter 8: *Modeling Lateral Structures* (sloping weir segment integral)
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-gated-spillways-weirs-and-drop-structures/modeling-lateral-structures`

> The standard weir equation (Overflow Gates:1) assumes that the weir is parallel with the water surface (i.e. that the depth of water is constant from one end of the weir segment to the other). The following general equation is derived for a sloping weir and water surface by integrating the standard weir equation:
>
> 1) $dQ = C (y_{ws} - y_w)^{3/2} dx$
>
> 2) $dQ = C (a_{ws} x + C_{ws} - a_w x - C_w)^{3/2} dx$
>
> 3) $dQ = C ((a_{ws} - a_w) x + C_{ws} - C_w)^{3/2} dx$
>
> Assuming: $a_1 = a_{ws} - a_w$ and $C_1 = C_{ws} - C_w$
>
> 4) $\int_{x_1}^{x_2} dQ = C \int_{x_1}^{x_2} (a_1 x + C_1)^{3/2} dx = \frac{2C}{5 a_1} (a_1 x + C_1)^{5/2} \Big|_{x_1}^{x_2}$
>
> 5) $Q_{x_1 - x_2} = \frac{2C}{5 a_1} \left( (a_1 x_2 + C_1)^{5/2} - (a_1 x_1 + C_1)^{5/2} \right)$
>
> The above equation is valid as long as a1 is not zero. When a1 is zero, this implies that the water surface and the weir segment are parallel. When this is true, the original weir equation (Overflow Gates:1) is used.

**Interpretation:**
- For a bridge roadway, HEC-RAS explicitly specifies **subdividing the weir crest into segments**, computing $L$, $H$, a submergence correction, and $Q$ for each segment, and summing the incremental discharges — **not** collapsing the entire crest into one average-depth weir ($C \cdot W \cdot H_{\text{avg}}^{3/2}$).
- The upstream head $H$ is measured from the **upstream energy grade line (section 3)** to the weir crest.
- Chapter 8 gives the analytical sloping-crest integral for each linear segment; for a horizontal energy grade line ($a_{\text{ws}} = 0$) over a linear crest segment of length $L$ with endpoint heads $h_0, h_1$, Eq. (5) simplifies to $Q_{\text{free},i} = C L_i \cdot \frac{2}{5}\frac{h_1^{5/2} - h_0^{5/2}}{h_1 - h_0}$ (reducing to $C L_i h_0^{3/2}$ when $h_0 = h_1$). As already verified on Baxter's free-flow Lateral Structure 33042 (`sub = 0`), HEC-RAS 7.0.2 reproduces this exact integral to within `0.03%–0.14%`.

---

## 2. Definition of Percent Submergence

### Source 2A — HEC-RAS Hydraulic Reference Manual, Chapter 5: *High Flow Computations*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/high-flow-computations`

> For high tailwater elevations, the program will automatically reduce the amount of weir flow to account for submergence on the weir. Submergence is defined as the depth of water above the minimum weir elevation on the downstream side (section 2) divided by the height of the energy gradeline above the minimum weir elevation on the upstream side (section 3). The reduction of weir flow is accomplished by reducing the weir coefficient based on the amount of submergence. Submergence corrections are based on a trapezoidal weir shape or optionally an ogee spillway shape. The total weir flow is computed by subdividing the weir crest into segments, computing L, H, a submergence correction, and a Q for each section, then summing the incremental discharges. The submergence correction for a trapezoidal weir shape is from "Hydraulics of Bridge Waterways" (Bradley, 1978). Figure 5-8 shows the relationship between the percentage of submergence and the flow reduction factor.

### Source 2B — HEC-RAS Hydraulic Reference Manual, Chapter 8: *Uncontrolled Overflow Weirs — Submerged Weir Flow*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-gated-spillways-weirs-and-drop-structures/uncontrolled-overflow-weirs/submerged-weir-flow`

> The program automatically accounts for submergence on the weir when the tailwater is high enough to slow down the flow. Submergence is defined as the depth of water above the weir on the downstream side divided by the headwater energy depth of water above the weir on the upstream side. As the degree of submergence increases, the program reduces the weir flow coefficient.

**Interpretation:**
- **Tailwater:** Downstream water surface elevation at **section 2** ($\text{WS}_2$), *not* downstream energy grade line.
- **Headwater:** Upstream **energy grade line** elevation at **section 3** ($\text{EG}_3$).
- **Crest elevation:** Two closely related readings appear in the same paragraph of Source 2A:
  1. *Global minimum weir elevation:* $s_{\min} = (\text{WS}_2 - z_{\min}) / (\text{EG}_3 - z_{\min})$, stated literally in the sentence defining submergence.
  2. *Per-segment crest elevation:* computing "a submergence correction, and a Q for each section [segment], then summing the incremental discharges," i.e., $s_i = (\text{WS}_2 - z_i) / (\text{EG}_3 - z_i)$ using either the segment's minimum elevation $\min(y_0, y_1)$ or midpoint elevation $\tfrac{1}{2}(y_0 + y_1)$ (or point-wise $z(x)$).
- Both readings should be tested explicitly in `fit_weir_rule.py`.

---

## 3. Submergence Reduction Curve Used for Bridges / Roadways

### Source 3A — HEC-RAS Hydraulic Reference Manual, Chapter 5: *High Flow Computations*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/high-flow-computations`
Figure image URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/files/latest/43817317/43817334/1/1608272074618/worddav9a4f9bca887b718324225b3af8b99934.png`

> The submergence correction for a trapezoidal weir shape is from "Hydraulics of Bridge Waterways" (Bradley, 1978). Figure 5-8 shows the relationship between the percentage of submergence and the flow reduction factor.

### Source 3B — HEC-RAS Hydraulic Reference Manual, Chapter 8: *Submerged Weir Flow*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-gated-spillways-weirs-and-drop-structures/uncontrolled-overflow-weirs/submerged-weir-flow`
Figure image URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/files/latest/342566011/342566012/1/1773076757266/Figure+5-8.png`

> Submergence corrections are based on the shape of the spillway crest (broad crested, ogee shaped weir, or sharp crested). If the spillway is a broad crested shape, then the same submergence curve that is used for flow over a roadway at a bridge (the figure below) is used. If the spillway crest is ogee shaped, a submergence curve from the USACE EM 1110-2-1603 (Plate 3-5, A-A) is used. If the spillway is sharp crested, then the Villemonte equation (Villemonte, 1947) is used to compute the flow reduction coefficient.
>
> The submergence factor for flow over a broad-crested weir was adopted from the submergence curve for flow over roadways in Hydraulics of Bridge Waterways (Bradley, 1978, pp. 46).

### Numerical Coordinates of Figure 5-8 (*Discharge Reduction for Submerged Flow*)

The manual does not print a numerical table for Figure 5-8; it displays a chart titled **"Discharge Reduction for Submerged Flow"** (x-axis: *Percent Submergence* from 76 to 100; y-axis: *Discharge Reduction Factor* from 0 to 1) with **10 plotted black square markers** connected by a smooth curve. Direct sub-pixel measurement of the official HEC-RAS 7.0 PNG (`Figure+5-8.png`, 1422×1128 px) confirms the 10 plotted markers match the existing 10-point engine table to `±0.002`:

| Marker # | Percent Submergence (%) | Measured from `Figure+5-8.png` | Existing `ENGINE_CURVE_Y` |
|---:|---:|---:|---:|
| 1 | 76.0 | 1.001 | 1.000 |
| 2 | 84.0 | 0.984 | 0.985 |
| 3 | 88.0 | 0.958 | 0.960 |
| 4 | 90.0 | 0.929 | 0.930 |
| 5 | 92.0 | 0.878 | 0.880 |
| 6 | 94.0 | 0.820 | 0.820 |
| 7 | 96.0 | 0.721 | 0.720 |
| 8 | 98.0 | 0.576 | 0.575 |
| 9 | 99.4 | 0.398 | 0.400 |
| 10 | 100.0 | 0.000 | 0.000 |

Digitizing intermediate points along the smooth black line drawn through those 10 markers on `Figure+5-8.png` gives `0.998` (78%), `0.995` (80%), `0.991` (82%), `0.976` (86%), `0.905` (91%), `0.850` (93%), `0.773` (95%), `0.653` (97%), `0.478` (99%), `0.289` (99.7%) — within `±0.005` of piecewise-linear interpolation through 98%, and up to `+0.028` above linear interpolation at 99% (and `+0.089` at 99.7%).

**Interpretation:**
- The official manual specifies **Figure 5-8** (from Bradley, 1978, *Hydraulics of Bridge Waterways*, p. 46, Figure 24) for broad-crested/trapezoidal bridge roadways.
- The 10-point `ENGINE_CURVE` already in `fit_weir_rule.py` is an exact transcription of the 10 plotted square markers on Figure 5-8.
- Cross-checking Baxter's submerged broad-crested Lateral Structure 27470 (`P10` segment 7, `s_max = 0.848`) against `f_engine` gives `-0.04%` error (vs `+1.16%` unsubmerged), confirming HEC-RAS 7.0.2 indeed uses Figure 5-8 for broad-crested weirs.

---

## 4. Weir Coefficient Handling (Head Dependence, Broad-Crested vs. Ogee)

### Source 4A — HEC-RAS Hydraulic Reference Manual, Chapter 5: *High Flow Computations*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/high-flow-computations`

> Under free flow conditions (discharge independent of tailwater) the coefficient of discharge C, ranges from 2.5 to 3.1 (1.38 1.71 for metric) for broad-crested weirs depending primarily upon the gross head on the crest (C increases with head). Increased resistance to flow caused by obstructions such as trash on bridge railings, curbs, and other barriers would decrease the value of C.
>
> Tables of weir coefficients, C, are given for broadcrested weirs in King's Handbook (King, 1963), with the value of C varying with measured head H and breadth of weir. For rectangular weirs with a breadth of 15 feet and a H of 1 foot or more, the given value is 2.63 (1.45 for metric). Trapezoidal shaped weirs generally have a larger coefficient with typical values ranging from 2.7 to 3.08 (1.49 to 1.70 for metric).
>
> "Hydraulics of Bridge Waterways" (FHWA, 1978) provides a curve of C versus the head on the roadway. The roadway section is shown as a trapezoid and the coefficient rapidly changes from 2.9 for a very small H to 3.03 for H = 0.6 feet. From there, the curve levels off near a value of 3.05 (1.69 for metric).
>
> With very little prototype data available, it seems the assumption of a rectangular weir for flow over the bridge deck (assuming the bridge can withstand the forces) and a coefficient of 2.6 (1.44 for metric) would be reasonable. If the weir flow is over the roadway approaches to the bridge, a value of 3.0 (1.66 for metric) would be consistent with available data. If weir flow occurs as a combination of bridge and roadway overflow, then an average coefficient (weighted by weir length) could be used.

### Source 4B — HEC-RAS User's Manual: *Entering and Editing Bridge Data* (`Bridge Deck/Roadway`)
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/rasum/latest/entering-and-editing-geometric-data/bridges-and-culverts/entering-and-editing-bridge-data`

> Weir Coefficient - Coefficient that will be used for weir flow over the bridge deck in the standard weir equation.

> Submergence Criteria - When submergence occurs there are two choices available to figure out how much the weir coefficient should be reduced due to the submergence. The first method is based on work that was done on a trapezoidal shaped broad crested weir (FHWA, 1978). The second criterion was developed for an Ogee spillway shape (COE,1965). The user should pick the criterion that best matches their problem.

### Source 4C — HEC-RAS Hydraulic Reference Manual, Chapter 8: *Uncontrolled Overflow Weirs*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-gated-spillways-weirs-and-drop-structures/uncontrolled-overflow-weirs`

> The uncontrolled overflow weir can be specified as either a broad crested, ogee shaped, or sharp crested. The selection of a weir shape does not limit the modeling of other weir shapes. The limiting factor is what is entered for the weir coefficient. So the user can model other than the three listed weir shapes, by simply entering an appropriate weir coefficient. The selection of a weir shape does, however, fix how the program will calculate submerged weir flow.
>
> Additionally, if the weir is ogee shaped, the program will allow for fluctuations in the discharge coefficient to account for upstream energy heads that are either higher or lower than the design head (see figure below).

### Source 4D — HEC-RAS User's Manual: *Inline Structures (Dams, Weirs and Gated Spillways)* (`Weir Crest Shape`)
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/rasum/latest/entering-and-editing-geometric-data/inline-structures-dams-weirs-and-gated-spillways`

> Weir Crest Shape - When submergence occurs over the weir there are two choices available to figure out how much the weir coefficient should be reduced due to the submergence. These two criteria are based on the shape of the weir. The first method is based on work that was done on a trapezoidal shaped broad crested weir (FHWA, 1978). The second criterion was developed for an Ogee spillway shape (COE, 1965). The user should pick the criterion that best matches their problem. If the user selects the Ogee Spillway shape, then some additional information is required. For an Ogee shaped weir the user must enter the "Spillway Approach Height" and the "Design Energy Head". The spillway approach height is equal to the elevation of the spillway crest minus the mean elevation of the ground just upstream of the spillway. The design energy head is equal to the energy grade line elevation (at the design discharge) minus the elevation of the spillway crest. In addition to these two parameters, the user has the option to have the program calculate the weir coefficient at the design discharge. This is accomplished by pressing the C d button. Once this button is pressed, the program will compute a weir coefficient for the Ogee spillway based on the design head. During the weir calculations, this coefficient will fluctuate based on the actual head going over the spillway. The curves used for calculating the Ogee spillway coefficient at design head, and discharges other than design head, were taken from the Bureau of Reclamation publication "Design of Small Dams", Figures 249 and 250 on page 378 (Bureau of Reclamation, 1977).

**Interpretation:**
- For **broad-crested / roadway** bridge weirs (`Is_Ogee = 0`, as in both Baxter bridges with `Weir Coef = 2.61`), HEC-RAS does **not** vary the free-flow $C$ with head or roadway width; it uses the fixed user-entered `Weir Coefficient` and only reduces it via the **submergence reduction factor** from Figure 5-8 (Bradley, 1978). The King (1963) and FHWA (1978) $C$-vs-$H$ discussion in Chapter 5 is user-selection guidance.
- For **ogee-shaped** crests (`Is_Ogee = 1`), HEC-RAS both switches the submergence curve to USACE EM 1110-2-1603 (Plate 3-5, A-A / COE, 1965) and (for inline/lateral ogee spillways with design head entered) fluctuates $C$ with actual head relative to design head per USBR *Design of Small Dams* Figs. 249–250.

---

## 5. Behavior Above Max Submergence (0.95 / 0.98) and Definition of `Weir Submerg` Output

### Source 5A — HEC-RAS Hydraulic Reference Manual, Chapter 5: *High Flow Computations*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/hydraulic-computations-through-the-bridge/high-flow-computations`

> When the weir becomes highly submerged the program will automatically switch to calculating the upstream water surface by the energy equation (standard step backwater) instead of using the pressure and weir flow equations. The criteria for when the program switches to energy based calculations is user controllable. A default maximum submergence is set to 0.98 (98 percent).

### Source 5B — HEC-RAS Hydraulic Reference Manual, Chapter 5: *Selecting a Bridge Modeling Approach — High Flow Methods*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/modeling-bridges/selecting-a-bridge-modeling-approach/high-flow-methods`

> When the bridge and/or road embankment is overtopped, and the water going over top of the bridge is not highly submerged by the downstream tailwater, the pressure and weir method should be used. The pressure and weir method will automatically switch to the energy method if the bridge becomes 95 percent submerged. The user can change the percent submergence at which the program will switch from the pressure and weir method to the energy method. This is accomplished from the Deck/Roadway editor in the Bridge/Culvert Data editor.

### Source 5C — HEC-RAS User's Manual: *Entering and Editing Bridge Data* (`Bridge Deck/Roadway`)
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/rasum/latest/entering-and-editing-geometric-data/bridges-and-culverts/entering-and-editing-bridge-data`

> Max Submergence - The maximum allowable submergence ratio that can occur during weir flow calculations over the bridge deck. If this ratio is exceeded, the program automatically switches to energy based calculations rather than pressure and weir flow. The default value is 0.98 (98 percent submerged).

> Min Weir Flow El - This field is used to set the minimum elevation for which weir flow will begin to be evaluated. Once the computed upstream energy becomes higher than this elevation, the program begins to calculate weir flow. However, the weir flow calculations are still based on the actual geometry of the deck/roadway, and are not affected by this elevation. If this field is left blank, the elevation that triggers weir flow is based on the lowest high chord elevation on the upstream side of the bridge deck. Also, weir flow is based on the elevation of the energy grade line and not the water surface.

### Source 5D — HEC-RAS User's Manual: *HEC-RAS Output Variables*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/rasum/latest/hec-ras-output-variables`

> Weir Submerg | The ratio of the downstream depth above the weir to the upstream depth above the weir.

> Q Weir | cfs | Flow over the weir.
>
> Weir Avg Depth | ft | The average depth of flow over the weir.
>
> Weir Max Depth | ft | The maximum depth of flow over the weir.
>
> Wr Flw Area | sq ft | Area of the flow going over the weir.
>
> Wr Top Wdth | ft | Top width of water over the weir.

**Interpretation:**
- **Max Submergence default & switch:** Older HEC-RAS documentation (still reflected in Source 5B and in Baxter's `.g02`, where `MaxSubmerge = 0.95`) uses **0.95**, while Source 5A and Source 5C list **0.98** as the current default. When weir submergence exceeds `Max Submergence`, HEC-RAS switches from **pressure and weir flow** to **energy-only (standard step)** calculations. In Baxter's sweep, Upper `P8` (`sub = 0.9524`) and Upper `P9` (`sub = 0.9600`) exceed `MaxSubmerge = 0.95` yet still report weir flow because the main opening is below max low chord (`83.0 ft`), i.e., in **Low Flow (Energy) + Weir** rather than Pressure + Weir; both rows are flagged accordingly.
- **`Weir Submerg` output:** The Output Variables table gives only the concise ratio definition (*"The ratio of the downstream depth above the weir to the upstream depth above the weir"*) without stating how multiple segments on an irregular crest are aggregated. On Baxter's Lateral Structure 27470 (`P10–P12`), flow-weighted segment submergence reproduces HEC-RAS's reported `Weir Submerg` to `0.00005–0.0005`; on the two bridges, flow-weighted segment submergence using `TW = WS_2` also gives the closest match (`mean |err| = 0.0109`, `max = 0.0240`), whereas the literal global minimum-crest definition `(WS_2 - z_min)/(EG_3 - z_min)` has `max |err| = 0.1413` on `Weir Submerg` (but must still be tested for `Q_Weir`, since Source 2A literally states it).

---

## 6. Summary of Manual Rules to Test in `fit_weir_rule.py`

1. **Manual-Global (`m1`):** Exact sloping-crest integral (Chapter 8 Eq. 5) multiplied by Figure 5-8 reduction factor evaluated at the manual's literal minimum-weir-elevation submergence $s_{\min} = (\text{WS}_2 - z_{\min})/(\text{EG}_3 - z_{\min})$ (Chapter 5 Source 2A).
2. **Manual-PerSeg-Min (`m2`):** Subdivided weir crest (Chapter 5 Source 1A & 2A), exact sloping-crest integral on each segment $i$, each reduced by Figure 5-8 at that segment's minimum crest elevation $s_{\min,i} = (\text{WS}_2 - \min(y_0, y_1))/(\text{EG}_3 - \min(y_0, y_1))$.
3. **Manual-PerSeg-Mid (`m3`):** Subdivided weir crest, exact sloping-crest integral on each segment $i$, each reduced by Figure 5-8 at that segment's midpoint crest elevation $s_{\text{mid},i} = (\text{WS}_2 - \tfrac{1}{2}(y_0 + y_1))/(\text{EG}_3 - \tfrac{1}{2}(y_0 + y_1))$. *(Note: existing Rule (c) is the midpoint-$h^{3/2}$ version and Rule (e) is the continuous point-wise version.)*
4. **Manual-Fig58-Smooth (`m4`):** Same as `m1` (and checked with `m3`) using the smooth curve digitized from the official `Figure+5-8.png` instead of piecewise-linear interpolation between the 10 markers, to confirm whether curve interpolation accounts for any error.
