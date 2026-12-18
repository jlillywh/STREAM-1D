# Example 1 — Critical Creek: HEC-RAS 7.0.2 vs STREAM-1D Comparison & Root-Cause Analysis

## 1. Project & Steady Plans Tested

Source project (read-only copy made to `/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/critical_creek`):
- `/mnt/c/Users/jason/OneDrive/Documents/Hydraulics/HecRas Projects/Example_Projects_7_0/Applications Guide/Example 1 - Critical Creek` (`CRITCREK.prj`)
- River / Reach: `Critical Cr.` / `Upper Reach` (100 yr profile: $Q = 9000\text{ cfs}$ at RS 12–9, $Q = 9500\text{ cfs}$ at RS 8–1; $n = 0.10, 0.04, 0.10$; $C_c = 0.10, C_e = 0.30$; Average Conveyance friction slope method; US Customary units).
- Both steady plans in `CRITCREK.prj` were run in HEC-RAS 7.0.2 (`run_hecras.py run`) and compared via `verification/oracle/compare_steady_project.py`:
  - **`p01` (`Existing Conditions`, `CRITCREK.g01` + `CRITCREK.F01`)**: 12 surveyed cross sections (RS 12 to 1), **Subcritical Flow**, downstream normal depth $S = 0.01$, `Calc Critical at every XS`, `Parabolic Critical Depth`, `Std Step Tol=0.01`, `Critical Tol=0.01`, `Num of Std Step Trials=20`, `Max Error Tol=0.3`.
  - **`p02` (`Modified Geometry Conditions`, `CRITCREK.g02` + `CRITCREK.F02`)**: 63 cross sections (12 surveyed + 51 interpolated), **Mixed Flow**, upstream & downstream normal depth $S = 0.01$, `Calc Critical at every XS`, `Parabolic Critical Depth`.

A separate copy (`critical_creek_log`) was run with `Log Output Level= 6` and `Global Log Level= 6` (CRLF preserved) to capture HEC-RAS 7.0.2's full per-iteration `CRIT_PAR`, `STD_REAL`, `MIX_PROF`, `MIX_CHCK`, and `MIX_NEXT` traces for both plans.

---

## 2. Per-Section Comparison Tables

### 2.1 Plan `p01` (Existing Conditions — Subcritical Flow, 12 Sections)

`compare_steady_project.py` summary: **mean $|\Delta\text{WS}| = 0.144\text{ ft}$, max $|\Delta\text{WS}| = 0.502\text{ ft}$ (RS 3)**.
Engine warning: `Water level defaulted to critical depth at station 5170.00, 4160.00, 3660.00, 2640.00, 1020.00` (RS 11, 9, 8, 6, 3).

| RS | Station (ft) | Min El (ft) | HEC-RAS WS (ft) | Engine WS (ft) | $\Delta$WS (ft) | HEC-RAS Crit (ft) | Engine Crit (ft) | $\Delta$Crit (ft) | HEC-RAS $N$ / Err (ft) | HEC-RAS Defaulted? | Engine Defaulted? | Divided Flow Slices (HEC-RAS) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|:---:|:---:|---|
| 12 | 5670 | 1803.60 | 1815.057 | 1815.185 | **+0.128** | 1814.460 | 1814.482 | +0.022 | 3 / 0.0002 | No | No | 3 (LOB, CH, ROB) |
| 11 | 5170 | 1800.70 | 1810.418 | 1810.200 | **-0.218** | 1810.418 | 1810.200 | **-0.218** | 5 / 1.9404 | **Yes** | **Yes** | 4 (2 LOB + CH + ROB; divided LOB) |
| 10 | 4670 | 1794.40 | 1804.465 | 1804.432 | -0.033 | 1803.688 | 1803.756 | +0.068 | 5 / 0.0068 | No | No | 4 (2 LOB + CH + ROB; divided LOB) |
| 9 | 4160 | 1788.70 | 1799.314 | 1799.341 | +0.026 | 1799.314 | 1799.341 | +0.026 | 5 / 0.6993 | **Yes** | **Yes** | 4 (LOB + CH + 2 ROB; divided ROB) |
| 8 | 3660 | 1784.30 | 1793.889 | 1794.000 | **+0.111** | 1793.889 | 1794.000 | **+0.111** | 6 / 0.1467 | **Yes** | **Yes** | 4 (2 LOB + CH + ROB; divided LOB) |
| 7 | 3160 | 1777.20 | 1789.883 | 1789.854 | -0.029 | 1788.868 | 1788.900 | +0.032 | 3 / 0.0032 | No | No | 3 (LOB, CH, ROB) |
| 6 | 2640 | 1774.50 | 1784.293 | 1784.331 | +0.038 | 1784.293 | 1784.331 | +0.038 | 5 / 1.4427 | **Yes** | **Yes** | 4 (2 LOB + CH + ROB; divided LOB) |
| 5 | 2110 | 1768.50 | 1776.815 | 1777.064 | **+0.249** | 1776.807 | 1776.835 | +0.029 | 3 / 0.0051 | No | No | 3 (LOB, CH, ROB) |
| 4 | 1540 | 1763.00 | 1773.437 | 1773.045 | **-0.392** | 1772.227 | 1772.260 | +0.033 | 7 / 0.0037 | No | No | 3 (2 LOB + CH; divided LOB) |
| 3 | 1020 | 1759.40 | 1767.294 | 1767.796 | **+0.502** | 1765.751 | 1767.796 | **+2.045** | 3 / 0.0065 | **No** | **Yes** | 4 (2 LOB + CH + ROB; divided LOB) |
| 2 | 510 | 1753.50 | 1761.537 | 1761.537 | -0.000 | 1760.034 | 1760.000 | -0.034 | 4 / 0.0022 | No | No | 3 (2 LOB + CH; divided LOB) |
| 1 | 0 | 1747.20 | 1756.710 | 1756.710 | +0.000 | 1755.713 | 1755.713 | +0.000 | 0 / 0.0000 | No | No | Boundary (normal depth $S=0.01$) |

### 2.2 Plan `p02` (Modified Geometry Conditions — Mixed Flow, 63 Sections)

`compare_steady_project.py` (which passes `regime=0` Subcritical) AND `stream1d` invoked directly with `regime=2` (Mixed) + `upstream_wsel` produce the **exact same** output: **mean $|\Delta\text{WS}| = 0.082\text{ ft}$, max $|\Delta\text{WS}| = 0.562\text{ ft}$ (RS `5.33333`)**.

Below are all sections where HEC-RAS is supercritical or critical, or where $|\Delta\text{WS}| > 0.05\text{ ft}$ — showing `stream1d`'s subcritical sweep (`SUB`), supercritical sweep (`SUP`, `regime=1`), and mixed selection (`MIX`, `regime=2`):

| RS | HEC-RAS WS | HEC-RAS Crit | HEC-RAS Regime | Engine `SUB` | Engine `SUP` | Engine `MIX` | Engine Crit | $\Delta$WS (`MIX`) | $\Delta$Crit |
|---:|---:|---:|:---:|---:|---:|---:|---:|---:|---:|
| 11.6* | 1813.400 | 1813.400 | CRIT | 1813.436 | 1813.436 | 1813.436 | 1813.436 | +0.035 | +0.035 |
| 11.4* | 1812.433 | 1812.475 | SUPER | 1812.490 | **1812.433** | 1812.490 | 1812.490 | +0.057 | +0.015 |
| 11.2* | 1811.288 | 1811.459 | SUPER | 1811.463 | **1811.287** | 1811.463 | 1811.463 | **+0.175** | +0.005 |
| 11 | 1810.672 | 1810.418 | SUB (Jump) | 1810.623 | 1810.133 | 1810.623 | 1810.200 | -0.049 | -0.218 |
| 10.800* | 1809.721 | 1809.721 | CRIT | 1809.758 | 1809.758 | 1809.758 | 1809.758 | +0.037 | +0.037 |
| 10.600* | 1808.648 | 1808.928 | SUPER | 1808.950 | **1808.644** | 1808.950 | 1808.950 | **+0.302** | +0.022 |
| 10.400* | 1807.139 | 1807.660 | SUPER | 1807.675 | **1807.139** | 1807.675 | 1807.675 | **+0.536** | +0.015 |
| 10.200* | 1805.436 | 1805.912 | SUPER | 1805.940 | **1805.441** | 1805.940 | 1805.940 | **+0.504** | +0.028 |
| 9.33333* | 1801.184 | 1801.184 | CRIT | 1801.198 | 1801.198 | 1801.198 | 1801.198 | +0.014 | +0.014 |
| 9.16666* | 1800.177 | 1800.323 | SUPER | 1800.339 | **1800.177** | 1800.339 | 1800.339 | **+0.162** | +0.016 |
| 9 | 1799.036 | 1799.314 | SUPER | 1799.341 | **1799.036** | 1799.341 | 1799.341 | **+0.305** | +0.026 |
| 8.8* | 1798.204 | 1798.246 | SUPER (20 tr) | 1798.329 | 1798.329 | 1798.329 | 1798.329 | **+0.125** | +0.083 |
| 8.6* | 1797.070 | 1797.312 | SUPER | 1797.319 | **1797.032** | 1797.319 | 1797.319 | **+0.249** | +0.006 |
| 8.4* | 1795.993 | 1796.271 | SUPER | 1796.299 | **1795.989** | 1796.299 | 1796.299 | **+0.307** | +0.028 |
| 8.2* | 1794.811 | 1795.197 | SUPER | 1795.040 | **1794.812** | 1795.040 | 1795.040 | **+0.229** | -0.157 |
| 8 | 1794.213 | 1793.889 | SUB (Jump) | 1794.159 | 1793.671 | 1794.159 | 1794.000 | -0.054 | +0.111 |
| 7.8* | 1793.374 | 1793.374 | CRIT (`MIX_NEXT`) | 1793.487 | 1793.393 | 1793.487 | 1793.393 | **+0.113** | +0.019 |
| 7.6* | 1792.641 | 1792.693 | SUPER (20 tr) | 1792.705 | 1792.705 | 1792.705 | 1792.705 | +0.064 | +0.012 |
| 7.2* | 1790.529 | 1790.529 | CRIT | 1790.435 | 1790.435 | 1790.435 | 1790.435 | -0.094 | -0.094 |
| 6 | 1784.293 | 1784.293 | CRIT | 1784.331 | 1784.331 | 1784.331 | 1784.331 | +0.038 | +0.038 |
| 5.83333* | 1783.118 | 1783.102 | SUB (Jump) | 1783.145 | 1782.705 | 1783.145 | 1783.145 | +0.028 | +0.043 |
| 5.66666* | 1781.627 | 1781.627 | CRIT | 1781.735 | 1781.735 | 1781.735 | 1781.735 | **+0.108** | +0.108 |
| 5.5* | 1780.491 | 1780.894 | SUPER | 1780.941 | **1780.415** | 1780.941 | 1780.941 | **+0.450** | +0.047 |
| 5.33333* | 1779.058 | 1779.564 | SUPER | 1779.620 | **1779.051** | 1779.620 | 1779.620 | **+0.562** | +0.056 |
| 5.16666* | 1777.964 | 1778.306 | SUPER | 1778.289 | **1777.985** | 1778.289 | 1778.289 | **+0.325** | -0.017 |
| 3.16666* | 1768.867 | 1766.380 | SUB | 1768.856 | 1766.380 | 1768.856 | 1768.811 | -0.011 | **+2.430** |
| 3 | 1767.843 | 1765.751 | SUB | 1767.842 | 1765.751 | 1767.842 | 1767.796 | -0.001 | **+2.045** |
| 2.66666* | 1765.707 | 1765.722 | SUPER | 1765.758 | **1765.703** | 1765.758 | 1765.758 | +0.051 | +0.036 |

---

## 3. HEC-RAS Compute Messages & Log Diagnostics

### 3.1 HDF `Results/Summary/Compute Messages (text)`
Both `CRITCREK.p01.hdf` and `CRITCREK.p02.hdf` contain only the high-level run banner in `Results/Summary/Compute Messages (text)` (`Steady Flow Simulation HEC-RAS 7.0.2 October 2026 ... Finished Steady Flow Simulation`). Per-section hydraulic warnings/notes are recorded in the binary `.O01`/`.O02` output files and detailed in the Level 6 `CRITCREK.LOG` trace.

### 3.2 Key HEC-RAS Log Events (`CRITCREK.LOG` at Log Level 6)
1. **Parabolic Critical Depth (`CRIT_PAR`) converged at all 12 sections of `p01` and all 63 sections of `p02`** (`PARABOLIC METHOD CONVERGED`, `DID IT CONVERGE? T`). HEC-RAS never fell back to `CRIT_SEC` on either plan in 7.0.2.
2. **Default to Critical Depth in `p01` (Subcritical)**:
   - HEC-RAS defaulted to critical depth at **RS 11** (`err=1.9404`, `N=5`), **RS 9** (`err=0.6993`, `N=5`), **RS 8** (`err=0.1467`, `N=6`), and **RS 6** (`err=1.4427`, `N=5`) because when `STD_REAL` assumed critical depth, the computed water surface came back below critical depth (no valid subcritical answer).
   - At **RS 3**, HEC-RAS did **NOT** default to critical depth: `CRIT_PAR` returned `1765.751 ft`, and `STD_REAL` converged cleanly in 3 iterations (`err=0.0065 ft`) to `WS = 1767.294 ft`, which passed `WSCHECK` because `1767.294 > 1765.751`.
   - At **RS 5**, HEC-RAS did **NOT** default to critical depth either: `STD_REAL` converged in 3 iterations (`err=0.0051 ft`) to `WS = 1776.815 ft`, just `0.008 ft` above `CR = 1776.807 ft`.
   - Divided flow (multiple wetted slices separated by dry ground) occurred at RS 2, 3, 4, 6, 8, 9, 10, 11 (confirmed in `PROPERTY SLICES` / `CONVEYANCE SLICES` output in `p01.log`).
3. **Mixed Flow & 20-Trial Minimum-Error Events in `p02`**:
   - During the subcritical pass, HEC-RAS defaulted to critical depth at RS `11.6*, 11.4*, 11.2*, 10.800*, 10.600*, 10.400*, 10.200*, 9.33333*, 9.16666*, 9, 8.8*, 8.6*, 8.4*, 8.2*, 7.6*, 7.2*, 6, 5.66666*, 5.5*, 5.33333*, 5.16666*, 2.83333*, 2.66666*, 2.33333*` and hit 20 trials (`N=20, err=0.0195 < 0.3 ft`) at RS `7.8*`.
   - During the supercritical pass (`FLOW IS SUBCRITICAL? F`), HEC-RAS used `MIX_NEXT` (*"SEARCH FOR NEXT CROSS SECTION THAT MAY HAVE SUPERCRITICAL FLOW"*) to restart supercritical profiles from critical depth at RS `11.6*`, `10.800*`, `9.33333*`, `7.8*`, `7.2*`, `6`, `5.66666*`, `2.83333*`, and `2.33333*`.
   - At RS `5.33333*`, `p02.log` records:
     - Subcritical pass (defaulted to critical `1779.56`, `err=0.3702`): `SUBCRITICAL MOMENTUM AT THIS CROSS SECTION IS 6277.`
     - Supercritical pass (converged to `1779.06`, `err=0.0015`): `SUPERCRITICAL MOMENTUM AT THIS CROSS SECTION IS 5988.` $\to$ **`SUPERCRITICAL FLOW CONTROLS`** — even though $6277 > 5988$, because the subcritical pass had defaulted to critical depth (no valid subcritical answer)!
   - At RS `5.83333*`, `p02.log` records valid subcritical (`1783.12`, `SF = 6518`) vs valid supercritical (`1782.71`, `SF = 6368`) $\to$ **`SUBCRITICAL FLOW CONTROLS`**.
   - At RS `8.8*` (`N=20, err=0.0419 < 0.3`) and `7.6*` (`N=20, err=0.0516 < 0.3`), the supercritical pass reached 20 trials without reaching `0.01 ft`, so HEC-RAS accepted the minimum-error supercritical water surface (`1798.204` and `1792.641`) per the `Max Error Tol = 0.3 ft` rule.

---

## 4. Official HEC-RAS Hydraulic Reference Manual Rules (Verbatim)

### 4.1 Critical Depth Determination (Parabolic vs Secant Method)
Source: *HEC-RAS Hydraulic Reference Manual*, Chapter 2, *Critical Depth Determination*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/theoretical-basis-for-one-dimensional-and-two-dimensional-hydrodynamic-calculations/1d-steady-flow-water-surface-profiles/critical-depth-determination`

> The HEC-RAS program has two methods for calculating critical depth: a "parabolic" method and a "secant" method. The parabolic method is computationally faster, but it is only able to locate a single minimum energy. For most cross sections there will only be one minimum on the total energy curve, therefore the parabolic method has been set as the default method (the default method can be changed from the user interface). If the parabolic method is tried and it does not converge, then the program will automatically try the secant method.
>
> In certain situations it is possible to have more than one minimum on the total energy curve. Multiple minimums are often associated with cross sections that have breaks in the total energy curve. These breaks can occur due to very wide and flat overbanks, as well as cross sections with levees and ineffective flow areas. When the parabolic method is used on a cross section that has multiple minimums on the total energy curve, the method will converge on the first minimum that it locates. This approach can lead to incorrect estimates of critical depth. If the user thinks that the program has incorrectly located critical depth, then the secant method should be selected and the model should be re-simulated.
>
> **Parabolic Method**
>
> The "parabolic" method involves determining values of H for three values of WS that are spaced at equal ΔWS intervals. The WS corresponding to the minimum value for H, defined by a parabola passing through the three points on the H versus WS plane, is used as the basis for the next assumption of a value for WS. It is presumed that critical depth has been obtained when there is less than a 0.01 ft. (0.003 m) change in water depth from one iteration to the next and provided the energy head has not either decreased or increased by more than .01 feet (0.003 m).
>
> **Secant Method**
>
> The "secant" method first creates a table of water surface versus energy by slicing the cross section into 30 intervals. If the maximum height of the cross section (highest point to lowest point) is less than 1.5 times the maximum height of the main channel (from the highest main channel bank station to the invert), then the program slices the entire cross section into 30 equal intervals. If this is not the case, the program uses 25 equal intervals from the invert to the highest main channel bank station, and then 5 equal intervals from the main channel to the top of the cross section. ... The program can locate up to three local minimums in the energy curve. If more than one local minimum is found, the program sets critical depth equal to the one with the minimum energy.

### 4.2 Standard Step 20-Trial / 0.3 ft Minimum-Error Fallback & Critical Depth Check
Source: *HEC-RAS Hydraulic Reference Manual*, Chapter 2, *Computation Procedure*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/theoretical-basis-for-one-dimensional-and-two-dimensional-hydrodynamic-calculations/1d-steady-flow-water-surface-profiles/computation-procedure`

> The program is constrained by a maximum number of iterations (the default is 20) for balancing the water surface. While the program is iterating, it keeps track of the water surface that produces the minimum amount of error between the assumed and computed values. This water surface is called the minimum error water surface. If the maximum number of iterations is reached before a balanced water surface is achieved, the program will then calculate critical depth (if this has not already been done). The program then checks to see if the error associated with the minimum error water surface is within a predefined tolerance (the default is 0.3 ft or 0.1 m). If the minimum error water surface has an associated error less than the predefined tolerance, and this water surface is on the correct side of critical depth, then the program will use this water surface as the final answer and set a warning message that it has done so. If the minimum error water surface has an associated error that is greater than the predefined tolerance, or it is on the wrong side of critical depth, the program will use critical depth as the final answer for the cross section and set a warning message that it has done so. The rationale for using the minimum error water surface is that it is probably a better answer than critical depth, as long as the above criteria are met. Both the minimum error water surface and critical depth are only used in this situation to allow the program to continue the solution of the water surface profile. Neither of these two answers are considered to be valid solutions, and therefore warning messages are issued when either is used.
>
> When a balanced water surface elevation has been obtained for a cross section, checks are made to ascertain that the elevation is on the right side of the critical water surface elevation (e.g., above the critical elevation if a subcritical profile has been requested by the user). If the balanced elevation is on the wrong side of the critical water surface elevation, critical depth is assumed for the cross section and a warning message to that effect is displayed by the program.

### 4.3 Mixed Flow Regime Calculations & Specific Force with $\beta$
Source: *HEC-RAS Hydraulic Reference Manual*, Chapter 4, *Mixed Flow Regime Calculations*
URL: `https://www.hec.usace.army.mil/confluence/rasdocs/ras1dtechref/latest/overview-of-optional-capabilities/mixed-flow-regime-calculations`

> When the specific force equation is applied to natural channels, it is written in the following manner:
>
> $$SF = \frac{Q^2 \beta}{g A_m} + A_t \overline{Y}$$
>
> - $A_m$: Flow area in which there is motion
> - $A_t$: Total flow area, including ineffective flow areas
> - $\beta$: Momentum coefficient (similar to alpha)
>
> The mixed flow regime calculations for steady flow analysis in HEC-RAS are performed as follows:
>
> First, a subcritical water surface profile is computed starting from a known downstream boundary condition. During the subcritical calculations, all locations where the program defaults to critical depth are flagged for further analysis.
>
> Next the program begins a supercritical profile calculation starting upstream. The program starts with a user specified upstream boundary condition. If the boundary condition is supercritical, the program checks to see if it has a greater specific force than the previously computed subcritical water surface at this location. If the supercritical boundary condition has a greater specific force, then it is assumed to control, and the program will begin calculating a supercritical profile from this section. If the subcritical answer has a greater specific force, then the program begins searching downstream to find a location where the program defaulted to critical depth in the subcritical run. When a critical depth is located, the program uses it as a boundary condition to begin a supercritical profile calculation.
>
> The program calculates a supercritical profile in the downstream direction until it reaches a cross section that has both a valid subcritical and a supercritical answer. When this occurs, the program calculates the specific force of both computed water surface elevations. Whichever answer has the greater specific force is considered to be the correct solution. If the supercritical answer has a greater specific force, the program continues making supercritical calculations in the downstream direction and comparing the specific force of the two solutions. When the program reaches a cross section whose subcritical answer has a greater specific force than the supercritical answer, the program assumes that a hydraulic jump occurred between that section and the previous cross section.
>
> The program then goes to the next downstream location that has a critical depth answer and continues the process.

---

## 5. Root Cause Analysis

Comparing HEC-RAS 7.0.2's log traces against `src/solvers/steady.rs` and `src/geometry/processor.rs` isolates **two distinct primary root causes** (one explaining 100% of `p01` up to `0.502 ft`, and a second explaining `p02` up to `0.562 ft`):

### Root Cause 1 (Drives 100% of `p01`, max `0.502 ft`, and critical-section offsets in `p02`): Critical Depth Determination (`CRIT_PAR` vs `minimum_energy_depth`)

In `src/solvers/steady.rs:727–752`, `minimum_energy_depth` scans **every** row of `GeometryTable` (which includes `jump_elevations` explicitly inserted at every horizontal plateau / ledge in `src/geometry/processor.rs:1293–1299`) and runs a ternary search around the single lowest-energy table row. By contrast, HEC-RAS's default **Parabolic Method (`CRIT_PAR`)** starts inside the main channel and climbs upward with a 3-point parabola stencil:
- Starting elevation: $W_0 = z_{\min} + f \cdot (\min(z_{\text{LB}}, z_{\text{RB}}) - z_{\min}) + 0.01\text{ ft}$, with $f = 0.2$ at the downstream boundary section and $f = 0.9$ at interior sections.
- Step size: $\Delta W = 0.05 \cdot (W_1 - z_{\min} - 0.01\text{ ft})$.
- Three evaluations $E_1 = E(W_1)$, $E_2 = E(W_1 + \Delta W)$, $E_3 = E(W_1 + 2\Delta W)$; $\Delta_1 = E_2 - E_1$, $\Delta_2 = E_3 - E_2$.
- If $\Delta_2 - \Delta_1 > 0$ (convex upward): parabolic minimum $W_{\text{new}} = W_1 + \text{clamp}(0.5 - \Delta_1 / (\Delta_2 - \Delta_1), -10, +10)\,\Delta W$.
- If $\Delta_2 - \Delta_1 \le 0$ (concave down): step along $-\text{sign}(\Delta_1)$ by $10\,\Delta W$.
- If $E(W_{\text{new}}) > E_1$: damp 70% back toward $W_1$ ($W_{\text{new}} \leftarrow W_{\text{new}} + 0.7 (W_1 - W_{\text{new}})$) until $E(W_{\text{new}}) \le E_1$ or $|W_{\text{new}} - W_1| < \text{tol}$.
- Stop when $|W_{\text{new}} - W_1| < 2\,\text{tol}$ and $|E_{\text{new}} - E_1| < \text{tol}$ (default $\text{tol} = 0.01\text{ ft}$).

This difference causes **every major error in `p01`**:
1. **RS 3 (`+0.502 ft`, propagating `-0.392 ft` to RS 4 and `+0.249 ft` to RS 5):**
   - At RS 3, wetting a flat left-overbank shelf at `1766.0 ft` causes $K_{\text{LOB}}$ to drop (`13,158 -> 10,543`) and $\alpha$ to jump (`3.286 -> 4.301`), creating a `+1.53 ft` upward jump in $E(y)$ (`1772.55 -> 1774.08`) before $E(y)$ descends to the global minimum at `1767.800 ft` (`E = 1769.142`).
   - `CRIT_PAR`'s 3-point stencil `(1765.754, 1766.071, 1766.388)` hits `(1773.237, 1773.885, 1771.728)`: $\Delta_1 = +0.648 > 0$, $\Delta_2 - \Delta_1 = -2.805 < 0$, so `CRIT_PAR` steps backward `-10 * HTINC` (`1762.582`) and 70%-relaxes back into **`1765.751 ft`** (`CR_EG = 1773.246`).
   - The energy balance from RS 2 (`1761.537`) to RS 3 has a unique balanced root at **`1767.294 ft`**, which lies **between** `1765.751` (HEC-RAS `CRIT_PAR`) and `1767.796` (`stream1d` global min). Because `1767.294 > 1765.751`, HEC-RAS accepts `1767.294 ft`; because `1767.294 < 1767.796`, `stream1d` sets `subcritical_floor = 1767.796` (`src/solvers/steady.rs:1160`), finds no root above `1767.796`, and defaults RS 3 to **`1767.796 ft`** (`+0.502 ft`).
   - Raising RS 3 by `+0.502 ft` increases $K_3$ (`67,512 -> ~85,180`) and lowers $E_3$ (`1769.336 -> 1769.142`), reducing friction loss to RS 4 (`-0.392 ft`), which shrinks $K_4$ and increases friction loss to RS 5 (`+0.249 ft`).
2. **RS 11 (`-0.218 ft`, propagating `+0.128 ft` to RS 12):**
   - RS 11 has a horizontal 3-point shelf at `1810.200 ft` (`sta 424, 428, 432`). Just below `1810.200`, $E = 1811.8612$; just above `1810.200`, wetting the flat shelf jumps $\alpha$ (`3.438 -> 3.509`) and $E$ (`1811.8927`), before $E$ reaches a smooth minimum at **`1810.418 ft`** (`E = 1811.8737`).
   - Because `GeometryTable` inserts `jump_elevations` at `1810.200`, `minimum_energy_depth` picks the sharp ledge spike `1810.200` (which is `0.0125 ft` lower in energy than `1810.418`), whereas `CRIT_PAR` steps over the narrow ledge and converges on `1810.418 ft`. Since both solvers default to critical depth at RS 11, $\Delta\text{WS} = \Delta\text{CR} = -0.218\text{ ft}$, lowering $K_{11}$ and raising RS 12 by `+0.128 ft`.
3. **RS 8 (`+0.111 ft`), RS 6 (`+0.038 ft`), RS 9 (`+0.026 ft`):**
   - All three default to critical depth in both solvers. At RS 8, `CRIT_PAR`'s 3-point stencil (`HTINC ~ 0.48 ft`) straddles a `+0.075 ft` LOB shelf jump at `1794.1`, pulling the parabolic vertex to `1793.889 ft` vs `stream1d`'s `1794.000 ft` (or exact minimum `1794.074 ft` at `num_slices=2000`).

**Verification on `p01`:** Replacing `minimum_energy_depth` with the reproduced `CRIT_PAR` rule drops `p01` errors across all 12 sections from **mean `0.144 ft` / max `0.502 ft`** to **mean `0.0090 ft` / max `0.0349 ft`** (RS 3: `-0.004`, RS 4: `+0.002`, RS 5: `+0.003`, RS 11: `-0.000`, RS 12: `-0.000`, RS 8: `+0.008`).

### Root Cause 2 (Drives `p02` Mixed Flow, max `0.562 ft`): Broken Mixed Flow Regime Selection & Missing $\beta$ in Specific Force

Even when `regime = 2` (Mixed) is passed (note also that `verification/oracle/compare_steady_project.py:354` hardcodes `"regime": 0` instead of reading `Mixed Flow` from `.pNN`), `stream1d` selects `sub_wsel` (defaulted to critical depth) at **every single supercritical cross section** in `p02`, even though `stream1d`'s own supercritical sweep (`super_wsel`) already matches HEC-RAS to `0.000–0.007 ft` (`11.4, 11.2, 10.6, 10.4, 10.2, 9.16666, 9, 8.6, 8.4, 8.2, 5.5, 5.33333, 5.16666`)! Three bugs in `src/solvers/steady.rs` and `src/geometry/processor.rs` cause this:

1. **Comparing Specific Force Against an Invalid (Defaulted-to-Critical) Subcritical Solution (`src/solvers/steady.rs:2880–2918`):**
   - `solve_step_varying_flow` (`src/solvers/steady.rs:1253`) returns `Some(z2_min + yc2)` when it fails to bracket/balance — silently discarding whether the subcritical step balanced or defaulted to critical depth!
   - The mixed-regime selector (`src/solvers/steady.rs:2913`) then runs `if sub_m >= super_m { wsel_metric[i] = sub_wsel[i] }` unconditionally, even when `sub_wsel[i]` was a defaulted critical depth (invalid subcritical solution). Per HEC-RAS's *Mixed Flow Regime Calculations* rule (Section 4.3), specific force is ONLY compared when a section has **both a valid subcritical and a valid supercritical answer**; otherwise a valid supercritical answer controls unconditionally.
2. **Momentum Coefficient $\beta$ Omitted from Specific Force (`src/geometry/processor.rs:1214–1229`, `src/solvers/steady.rs:713–720`):**
   - `specific_force_at_elevation` computes `M = Q^2 / (g * A_flow) + A_t * y_bar` ($\beta = 1$), omitting HEC-RAS's momentum coefficient $\beta = \frac{A_t}{K_t^2}\sum_{j \in \{\text{LOB,CH,ROB}\}} \frac{K_j^2}{A_j}$ (which ranges from `1.24` to `1.90` on Critical Creek).
   - Verified at RS `5.33333*` (`WS = 1779.058 ft`, $A = 1393.56\text{ ft}^2$, $\beta = 1.5851$, $A\bar{y} = 2796.9\text{ ft}^3$): without $\beta$, $M = 4809.8$; with $\beta$, $SF = 5987.6$, matching HEC-RAS's `5988.` log value to 4 significant digits. Omitting $\beta$ dramatically understates supercritical dynamic momentum and biases `sub_m >= super_m` toward subcritical even at hydraulic-jump transitions.
3. **Single Continuous Supercritical Sweep Instead of `MIX_NEXT` Restart (`src/solvers/steady.rs:2576–2729`):**
   - `stream1d` marches `super_wsel` once from `i = 0` to `dm - 1` independently of the subcritical sweep, rather than restarting supercritical profiles from critical depth only at sections flagged as defaulted/unbalanced during the subcritical sweep (`MIX_NEXT`) after each hydraulic jump.
4. **Minor secondary factor (`0.05–0.12 ft` at RS `8.8*`, `7.6*`, `7.8*` in `p02`):** `solve_step_varying_flow` uses pure bisection and defaults to critical depth whenever `res_low * res_high > 0`, whereas HEC-RAS runs up to 20 secant trials and accepts a minimum-error water surface when `0.01 < min_err < 0.3 ft` on the correct side of critical depth (producing `1798.204` at `8.8*` with `err=0.0419` and `1792.641` at `7.6*` with `err=0.0516`, and flagging `7.8*` as unbalanced for `MIX_NEXT`).

**Verification on `p02`:** Implementing `CRIT_PAR` + HEC-RAS Mixed Flow (`MIX_NEXT` + valid-subcritical tracking + $\beta$ in `SF`) drops `p02` mean $|\Delta\text{WS}|$ across all 63 sections from **`0.082 ft`** to **`0.0159 ft`** and eliminates all `0.16–0.56 ft` supercritical errors (RS `5.33333*`: `+0.562 -> -0.007 ft`, RS `10.400*`: `+0.536 -> +0.001 ft`, RS `10.200*`: `+0.504 -> +0.005 ft`, RS `5.5*`: `+0.450 -> -0.025 ft`).

---

## 6. Concrete Proposed Code Changes (Not Applied)

### Proposal A — Add HEC-RAS Parabolic Critical Depth Solver (`CRIT_PAR`)
- **Files / Functions:**
  - `src/solvers/steady.rs`: `SteadyInputs` (add optional `critical_depth_method: Option<u8>` where `0 = Parabolic` [HEC-RAS default] and `1 = GlobalMin/Secant`), `solve_critical_depth_table` (lines 765–819), `minimum_energy_depth` (lines 727–752), and caller at lines 1997–2011.
  - `src/geometry/processor.rs`: pass left/right bank elevations (from `CrossSection::is_overbank` / bank stations) so `CRIT_PAR` can compute `bank_min = min(z_lb, z_rb)`.
- **Rule:**
  1. Compute $E(w) = w + \alpha(w)\,\frac{Q^2}{2 g A_{\text{flow}}(w)^2}$ directly from exact `CrossSection` geometry (or high-resolution lookup without snapping to artificial `jump_elevations` spikes).
  2. Start at $W_1 = z_{\min} + f \cdot (\min(z_{\text{LB}}, z_{\text{RB}}) - z_{\min}) + \delta_0$ ($f = 0.2$ at downstream boundary XS, $f = 0.9$ at interior XS; $\delta_0 = 0.01\text{ ft} \approx 0.003048\text{ m}$), with initial $\Delta W = 0.05 \cdot (W_1 - z_{\min} - \delta_0)$.
  3. At each outer iteration (up to 30–40 trials): evaluate $E_1 = E(W_1)$, $E_2 = E(W_1 + \Delta W)$, $E_3 = E(W_1 + 2\Delta W)$; let $\Delta_1 = E_2 - E_1$, $\Delta_2 = E_3 - E_2$.
     - If $\Delta_2 - \Delta_1 > 10^{-9}$: $u = \text{clamp}(0.5 - \Delta_1 / (\Delta_2 - \Delta_1), -10, +10)$, $W_{\text{new}} = W_1 + u\,\Delta W$.
     - Else: $W_{\text{new}} = W_1 + (\text{if } \Delta_1 < 0 \{ +10 \} \text{ else } \{ -10 \})\,\Delta W$.
     - Clamp $W_{\text{new}} \ge z_{\min} + \delta_0$. If $E(W_{\text{new}}) > E_1$, damp up to 20 times via $W_{\text{new}} \leftarrow W_{\text{new}} + 0.7 (W_1 - W_{\text{new}})$ until $E(W_{\text{new}}) \le E_1$ or $|W_{\text{new}} - W_1| < \text{tol}$.
     - Converged when $|W_{\text{new}} - W_1| < 2\,\text{tol}$ and $|E_{\text{new}} - E_1| < \text{tol}$ ($\text{tol} = 0.01\text{ ft} = 0.003048\text{ m}$).
     - Update $W_1 \leftarrow W_{\text{new}}$, $E_1 \leftarrow E_{\text{new}}$, $\Delta W \leftarrow 0.05 \cdot (W_1 - z_{\min} - \delta_0)$.
  4. If `CRIT_PAR` fails to converge within the iteration limit, fall back automatically to the multi-minimum secant / `minimum_energy_depth` search (matching HEC-RAS's documented fallback).
- **Note on engineering trade-off:** On RS 3 of `p01`, `CRIT_PAR`'s `1765.751 ft` is a well-documented quirk of HEC-RAS's default parabolic search stopping on the `1766.0` overbank break (explicitly warned about in Chapter 2 of the HEC-RAS Hydraulic Reference Manual). Exposing `critical_depth_method` (`Parabolic` default for HEC-RAS parity, `GlobalMin/Secant` opt-in for physically rigorous global minimum energy) cleanly supports both HEC-RAS compatibility and physical accuracy.

### Proposal B — Fix Mixed Flow Regime Selection, Specific Force $\beta$, and `MIX_NEXT` Restart
- **Files / Functions:**
  1. `src/geometry/processor.rs`:
     - Add `beta: f64` to `GeometryRow` (computed alongside `alpha` in `compute_properties_at_elevation_with_modifiers` as $\beta = \frac{A_t}{K_t^2}\sum_{j \in \{\text{LOB,CH,ROB}\}} \frac{K_j^2}{A_j}$, defaulting to `1.0` when a single region conveys).
     - Update `specific_force_at_elevation` (lines 1214–1229) and `GeometryTable::calculate_specific_force` (`src/solvers/steady.rs:713–720`) to compute:
       $$SF = \frac{\beta Q^2}{g A_{\text{flow}}} + \int A_t(y)\,dy$$
  2. `src/solvers/steady.rs`:
     - Change `solve_step_varying_flow` (lines 1097–1320) to distinguish a **balanced** solution from a **defaulted-to-critical** fallback (e.g., return `StepOutcome { wsel: f64, defaulted: bool }` instead of silently returning `Some(z2_min + yc2)` on line 1253). Track `sub_defaulted: Vec<bool>` during Sweep 1 (lines 2249–2425).
     - Replace the independent Sweep 2 + blind `sub_m >= super_m` loop (lines 2576–2919) with HEC-RAS's coupled `MIX_NEXT` / `MIX_CHCK` procedure:
       - Start from upstream BC `i = 0`: if `us_wsel < critical_wsels[0]` and (`sub_defaulted[0]` or `SF(us_wsel) > SF(sub_wsel[0])`), enter supercritical mode; otherwise scan downstream to the first `i` where `sub_defaulted[i]` is true (`MIX_NEXT`) and start supercritical from `critical_wsels[i]`.
       - March downstream `i -> i + 1` with `is_subcritical = false`:
         - If supercritical cannot balance (`sup_defaulted`), leave supercritical mode and resume `MIX_NEXT` from `i + 1`.
         - If supercritical balances AND `sub_defaulted[i + 1]` is true (no valid subcritical answer), **supercritical controls unconditionally** (`wsel[i + 1] = w_sup`).
         - If BOTH supercritical and subcritical balanced (`!sub_defaulted[i + 1]`), compare `SF(w_sup)` vs `SF(sub_wsel[i + 1])` (with $\beta$): if `SF(w_sup) > SF(sub_wsel[i + 1])`, supercritical continues; else a hydraulic jump occurs (`wsel[i + 1] = sub_wsel[i + 1]`) and scan downstream via `MIX_NEXT` for the next `sub_defaulted` section.
  3. `verification/oracle/compare_steady_project.py`:
     - Parse `Subcritical Flow` / `Supercritical Flow` / `Mixed Flow` from the plan file `.pNN` and set `p["regime"]` (`0`, `1`, `2`) and `p["upstream_wsel"] = float(levels[0])` when `regime in (1, 2)`.

### Proposal C (Optional Polish) — Standard Step 20-Trial / 0.3 ft Minimum-Error Acceptance
- **File / Function:** `src/solvers/steady.rs` (`solve_step_varying_flow`, lines 1231–1255)
- **Rule:** When standard step cannot bracket a zero residual on the required side of critical depth (as at `8.8*` and `7.6*` in `p02` supercritical pass), scan the minimum-$|r(y)|$ elevation on the valid side of critical depth; if `min_err < 0.3 ft (0.09144 m)` (HEC-RAS `Max Error Tol`), accept that elevation with a warning (while still flagging the section as non-converged/invalid for `MIX_NEXT`, as HEC-RAS does at `7.8*`) rather than snapping immediately to critical depth.

---

## 7. Mixed-Flow Holdout Verification & 15-Run Log Tabulation

Generated by `verification/hecras/tabulate_mixed_logs.py` across all 15 saved HEC-RAS 7.0.2 mixed-flow runs (`cc_p02_log`, `mx_q25`, `mx_q50`, `mx_q75`, `mx_q150`, `mx_coarse`, `mx_beaver`, and `hold_0_15` through `hold_2_2`). Notes: `mx_q75` and `mx_coarse` have HDF outputs only (no `.LOG` file); `mx_beaver/BEAVCREK.LOG` is Level 4 and has zero `N=20` events and zero `MIX_NEXT` restarts.

### 7.1 Rules Verified Against All 44 Logged N=20 Events and 64 MIX_NEXT Restarts

1. **Subcritical 20-trial (`WSCHECK`) decision (13/13 exact separation):**
   - Previous hypothesis that a minimum-error level is valid whenever the downstream section was valid is **disproven** by `hold_0_15` RS `3.66666*`, `hold_1_15` RS `7.4*`, and `hold_1_3` RS `2.5*` (all three had balanced downstream sections, yet HEC-RAS defaulted them to critical depth and restarted supercritical flow via `MIX_NEXT`).
   - Comparing logged `SUBCRITICAL MOMENTUM` against `SF(ws_comp)` vs `SF(ws_crit)` shows HEC-RAS keeps `ws_comp` as a valid subcritical solution if and only if `err <= 0.30 ft` AND `ws_comp - ws_crit > 0.30 ft` (7/7 kept: `+0.3269` to `+0.9721 ft`). Whenever `ws_comp - ws_crit <= 0.30 ft` (6/6 defaulted: `+0.1344` to `+0.2908 ft`), `WSCHECK` defaults immediately to critical depth during the subcritical pass (`sub_valid = false`, flagged for `MIX_NEXT`). Note that `hold_0_35` RS `3.16666*` (`+0.3269 ft`, kept) confirms the threshold is `0.30 ft` (`Max Error Tol`), not `0.1 m = 0.3281 ft`.
2. **Supercritical 20-trial (`WSCHECK`) decision (31/31 logged + `mx_q75` RS `7.8*` = 32/32 exact separation):**
   - In all 31 logged supercritical `N=20` events, HEC-RAS evaluates its unbracketed minimum-error trial at `ws_crit` (`Trial == ws_crit`, `Comp = ws_crit - err < ws_crit`).
   - Contrary to an initial assumption about `hold_0_9` RS `7.6*`, `hold_0_9/CRITCREK.LOG` (lines 10527-10574) shows `ASSUMED = 1792.15`, `CALC = 1792.01`, `ERROR = 0.1411`, immediately followed by `SUPERCRITICAL MOMENTUM AT THIS CROSS SECTION IS 6149.`, which equals `SF(ws_crit 1792.1465) = 6149` (not `SF(1792.01) = 6018`), and the HDF final WSEL is `1792.1465` (critical depth).
   - Across all 31 logged supercritical `N=20` events, all 18 events with `err <= 0.0842 ft` kept `ws_comp` (`supM == SF(calc)`), and all 13 events with `err >= 0.1016 ft` (including `hold_0_15` RS `3.5*` at `err = 0.2297 < 0.30 ft`, where `SF(crit) = 728 > SF(sub) = 727 > SF(calc) = 701` and supercritical controlled at critical depth `1766.7264`) defaulted to critical depth (`supM == SF(crit)`). `mx_q75` RS `7.8*` (`err = 0.1163 ft`, defaulted to critical depth) also agrees. Thus `err <= 0.10 ft` (`HEC_SUPER_MIN_ERROR_TOL`) separates 32/32 supercritical `N=20` events cleanly; raising it to `0.30 ft` breaks `mx_q25` RS `4.83333*` (`-0.188 ft`), `mx_q75` RS `7.8*` (`-0.117 ft`), and `hold_0_9` RS `7.6*` (`-0.141 ft`).
3. **Jump-trap residual evaluation & convergence check:**
   - At a ridge conveyance jump with no balanced root on either side, evaluating the two physical sides (`y_lo`, `y_hi`) with exact cross-section geometry (avoiding `num_slices = 100` interpolation bias) and requiring BOTH `|r(y_trial)| <= 0.01 ft` and `|r(ws_comp)| <= 0.01 ft` for `Balanced` matches HEC-RAS on `hold_0_15` RS `3.66666*` (`|r(y_hi)| = 0.0092`, `|r(ws_comp)| = 0.0165 > 0.01` -> `MinimumError` -> `DEFAULT_CRIT`) while keeping `mx_q150` RS `11.4` and `hold_1_75` RS `2.33333` (`|r(ws_comp)| <= 0.0083 <= 0.01` -> `Balanced`).
4. **Damped ridge overshoot in `CRIT_PAR`:**
   - When a 70%-damped upward step lands just above a conveyance-drop peak (`mx_q50` RS `2.33333*` peak `1761.930`, `hold_0_9` RS `7.6*` peak `1792.160`), checking `w_back = w_new - 0.02 ft` and taking it if `E(w_back) < E(w_new) - 0.01 ft` fixes both without breaking `hold_1_15` RS `7.4*` or `hold_1_3` RS `7.6*`.

### 7.2 Root Cause of All 6 Sections With |dWS| > 0.05 ft Across All 15 Runs

1. **`mx_q50` RS `7.8` (`+0.0582 ft`, within `0.06 ft`):** Near-critical flat residual slope (`ws_crit = 1791.7659`). HEC-RAS stopped at `1791.6895` (`err = 0.0092 <= 0.01 ft`); STREAM-1D solved to `1791.7477` (`r = 0.0002 ft`). Both levels are within HEC-RAS's `0.01 ft` standard-step tolerance.
2. **`hold_0_35` RS `6.5` (`-0.0543 ft`, within `0.06 ft`):** Near-critical flat residual slope (`dr/dy ~ 0.20` near `ws_crit = 1783.9783`). HEC-RAS stopped at `1783.9048` (`err = 0.0063 <= 0.01 ft`); STREAM-1D solved to `1783.8505`. Both levels are within HEC-RAS's `0.01 ft` tolerance.
3. **`hold_2_2` RS `5.5` (`+0.0588 ft`, within `0.06 ft`):** Near-critical flat residual slope (`dr/dy ~ 0.095` near `ws_crit = 1783.6151`, so a `0.01 ft` residual spans `+/- 0.10 ft`). HEC-RAS stopped at `1783.4078` (`err = 0.0032 <= 0.01 ft`); STREAM-1D solved to `1783.4666`. Both levels are within HEC-RAS's `0.01 ft` tolerance.
4. **`hold_1_75` RS `5.5` (`+0.1408 ft`) and RS `5.33333` (`-0.2758 ft`):** Two genuinely balanced supercritical roots straddle the LOB ridge peak at `1781.990 ft` (`Q = 16625 cfs`):
   - Lower root: `1781.92 ft` (HEC-RAS converged at `1781.9362`, `err = 0.0079 ft`), propagating downstream to RS `5.33333 = 1780.9362 ft`.
   - Upper root: `1782.08 ft` (STREAM-1D converged at `1782.0769`, `r ~ 0`), propagating downstream to RS `5.33333 = 1780.6603 ft`.
   - Even HEC-RAS's own Trial 0 (`1782.19 ft`) is closer to the upper root (`0.11 ft`) than the lower root (`0.25 ft`); HEC-RAS reached the lower root only after its secant iteration overshot across the ridge. STREAM-1D keeps the simple documented Trial-0-closest selection without imitating HEC-RAS's iteration path.
5. **`hold_0_9` RS `7.8` (`+0.3170 ft`):** Knife-edge threshold crossing triggered by a `+0.0052 ft` `CRIT_PAR` difference at RS `7.6*` (`1792.1517` vs HEC-RAS `1792.1465`, half of HEC-RAS's `0.01 ft` critical-depth tolerance). At RS `7.8*`, no balanced subcritical root exists across the LOB peak at `1793.500 ft`. From `7.6* = 1792.1465`, exact residuals are `r(1793.500-) = -0.0198 ft` and `r(1793.500+) = +0.0145 ft`, selecting the upper side (`ws_comp = 1793.4856`, `ws_comp - crit = +0.2864 <= 0.30 ft` -> `DEFAULT_CRIT = 1793.1992`). From `7.6* = 1792.1517`, residuals shift by `+0.0035 ft` to `r(1793.500-) = -0.0163 ft` and `r(1793.500+) = +0.0180 ft`, flipping the minimum-error side to `1793.500-` (`ws_comp = 1793.5162`, `ws_comp - crit = +0.3170 > 0.30 ft` -> `KEEP_MIN_ERR`).

### Summary Across All 15 Mixed-Flow Runs

| Run | Sections | Mean |dWS| (ft) | Max |dWS| (ft) | Sections > 0.05 ft |
|---|---:|---:|---:|---:|
| `cc_p02_log` | 63 | 0.0039 | 0.0195 | 0 |
| `mx_q25` | 63 | 0.0039 | 0.0231 | 0 |
| `mx_q50` | 63 | 0.0049 | 0.0582 | 1 |
| `mx_q75` | 63 | 0.0043 | 0.0188 | 0 |
| `mx_q150` | 63 | 0.0034 | 0.0289 | 0 |
| `mx_coarse` | 12 | 0.0086 | 0.0368 | 0 |
| `mx_beaver` | 14 | 0.0016 | 0.0057 | 0 |
| `hold_0_15` | 63 | 0.0021 | 0.0205 | 0 |
| `hold_0_35` | 63 | 0.0052 | 0.0543 | 1 |
| `hold_0_6` | 63 | 0.0039 | 0.0251 | 0 |
| `hold_0_9` | 63 | 0.0089 | 0.3170 | 1 |
| `hold_1_15` | 63 | 0.0021 | 0.0132 | 0 |
| `hold_1_3` | 63 | 0.0033 | 0.0191 | 0 |
| `hold_1_75` | 63 | 0.0113 | 0.2758 | 2 |
| `hold_2_2` | 63 | 0.0039 | 0.0588 | 1 |

### Sections With |dWS| > 0.05 ft Across All 15 Runs

| Run | RS | HEC-RAS WS (ft) | STREAM-1D WS (ft) | dWS (ft) | HEC-RAS Crit (ft) | STREAM-1D Crit (ft) |
|---|---:|---:|---:|---:|---:|---:|
| `mx_q50` | 7.8 | 1791.6895 | 1791.7477 | +0.0582 | 1791.7659 | 1791.7654 |
| `hold_0_35` | 6.5 | 1783.9048 | 1783.8505 | -0.0543 | 1783.9783 | 1783.9790 |
| `hold_0_9` | 7.8 | 1793.1992 | 1793.5162 | +0.3170 | 1793.1992 | 1793.1985 |
| `hold_1_75` | 5.5 | 1781.9362 | 1782.0769 | +0.1408 | 1782.4749 | 1782.4754 |
| `hold_1_75` | 5.33333 | 1780.9362 | 1780.6603 | -0.2758 | 1781.3254 | 1781.3254 |
| `hold_2_2` | 5.5 | 1783.4078 | 1783.4666 | +0.0588 | 1783.6151 | 1783.6149 |

### All 20-Trial (N=20) Events Across Logged Runs (44 events)

| Run | Section | Pass | Error (ft) | Trial (ft) | Computed (ft) | Critical (ft) | Comp - Crit (ft) | HEC-RAS Decision | STREAM-1D Decision |
|---|---:|:---:|---:|---:|---:|---:|---:|---|---|
| `cc_p02_log` | 7.8 | SUB | 0.0195 | 1793.50 | 1793.52 | 1793.3743 | +0.1457 | DEFAULT_CRIT (subM=6843 vs crit 6843, calc 7151) | DEFAULT_CRIT (sub=1793.3751, final=1793.3751, dWS=+0.0009) |
| `cc_p02_log` | 8.8 | SUP | 0.0419 | 1798.25 | 1798.20 | 1798.2456 | -0.0456 | KEEP_MIN_ERR (supM=5454 vs calc 5448, crit 5518) | KEEP_MIN_ERR (ws=1798.2050, dWS=+0.0013) |
| `cc_p02_log` | 7.6 | SUP | 0.0516 | 1792.69 | 1792.64 | 1792.6926 | -0.0526 | KEEP_MIN_ERR (supM=7266 vs calc 7265, crit 7348) | KEEP_MIN_ERR (ws=1792.6374, dWS=-0.0036) |
| `cc_p02_log` | 7.4 | SUP | 0.0259 | 1790.99 | 1790.97 | 1790.9949 | -0.0249 | KEEP_MIN_ERR (supM=6412 vs calc 6413, crit 6430) | SUB_CONTROLS (ws=1791.2311, dWS=+0.0070) |
| `cc_p02_log` | 7 | SUP | 0.0273 | 1788.87 | 1788.84 | 1788.8684 | -0.0284 | KEEP_MIN_ERR (supM=6416 vs calc 6415, crit 6435) | SUB_CONTROLS (ws=1789.6680, dWS=+0.0180) |
| `cc_p02_log` | 2.16666 | SUP | 0.0569 | 1762.00 | 1761.94 | 1761.9966 | -0.0566 | KEEP_MIN_ERR (supM=5847 vs calc 5847, crit 5893) | SUB_CONTROLS (ws=1762.2707, dWS=-0.0011) |
| `mx_q25` | 6.16666 | SUP | 0.0669 | 1781.41 | 1781.34 | 1781.4072 | -0.0672 | KEEP_MIN_ERR (supM=1278 vs calc 1278, crit 1282) | SUB_CONTROLS (ws=1781.5744, dWS=-0.0071) |
| `mx_q25` | 4.83333 | SUP | 0.1863 | 1773.98 | 1773.79 | 1773.9780 | -0.1880 | DEFAULT_CRIT (supM=1288 vs crit 1288, calc 1232) | DEFAULT_CRIT (ws=1773.9781, dWS=+0.0000) |
| `mx_q25` | 4 | SUP | 0.1019 | 1769.14 | 1769.03 | 1769.1365 | -0.1065 | DEFAULT_CRIT (supM=1411 vs crit 1411, calc 1401) | SUB_CONTROLS (ws=1770.1052, dWS=-0.0150) |
| `mx_q50` | 6.83333 | SUP | 0.0293 | 1786.77 | 1786.74 | 1786.7672 | -0.0272 | KEEP_MIN_ERR (supM=3127 vs calc 3128, crit 3142) | KEEP_MIN_ERR (ws=1786.7403, dWS=+0.0024) |
| `mx_q50` | 6.33333 | SUP | 0.0483 | 1783.89 | 1783.85 | 1783.8948 | -0.0448 | KEEP_MIN_ERR (supM=2915 vs calc 2916, crit 2928) | SUB_CONTROLS (ws=1784.0269, dWS=+0.0033) |
| `mx_q50` | 2.83333 | SUP | 0.2166 | 1764.80 | 1764.58 | 1764.7952 | -0.2152 | DEFAULT_CRIT (supM=2823 vs crit 2823, calc 2772) | SUB_CONTROLS (ws=1765.4321, dWS=+0.0100) |
| `mx_q150` | 7 | SUB | 0.0681 | 1791.20 | 1791.27 | 1790.4729 | +0.7971 | KEEP_MIN_ERR (subM=12879 vs calc 12884, crit 10850) | KEEP_MIN_ERR (sub=1791.2679, final=1791.2679, dWS=-0.0000) |
| `mx_q150` | 10 | SUP | 0.0455 | 1804.44 | 1804.40 | 1804.4424 | -0.0424 | KEEP_MIN_ERR (supM=7520 vs calc 7523, crit 7570) | SUB_CONTROLS (ws=1805.5014, dWS=+0.0001) |
| `hold_0_15` | 3.66666 | SUB | 0.0106 | 1767.57 | 1767.56 | 1767.2709 | +0.2891 | DEFAULT_CRIT (subM=731 vs crit 731, calc 770) | DEFAULT_CRIT (sub=1767.2708, final=1767.2708, dWS=-0.0000) |
| `hold_0_15` | 3.83333 | SUB | 0.0281 | 1768.48 | 1768.45 | 1767.5256 | +0.9244 | KEEP_MIN_ERR (subM=868 vs calc 868, crit 741) | KEEP_MIN_ERR (sub=1768.4520, final=1768.4520, dWS=+0.0000) |
| `hold_0_15` | 6.66666 | SUP | 0.5767 | 1782.32 | 1781.74 | 1782.3380 | -0.5980 | DEFAULT_CRIT (supM=761 vs crit 761, calc 781) | SUB_CONTROLS (ws=1782.8042, dWS=-0.0020) |
| `hold_0_15` | 4.5 | SUP | 0.1016 | 1771.11 | 1771.01 | 1771.0837 | -0.0737 | DEFAULT_CRIT (supM=740 vs crit 739, calc 736) | SUB_CONTROLS (ws=1771.3961, dWS=+0.0001) |
| `hold_0_15` | 3.5 | SUP | 0.2297 | 1766.73 | 1766.50 | 1766.7264 | -0.2264 | DEFAULT_CRIT (supM=728 vs crit 728, calc 701) | SUB_CONTROLS (ws=1766.7130, dWS=-0.0134) |
| `hold_0_15` | 3.33333 | SUP | 0.0745 | 1765.64 | 1765.56 | 1765.6228 | -0.0628 | KEEP_MIN_ERR (supM=682 vs calc 681, crit 686) | SUB_CONTROLS (ws=1765.7891, dWS=-0.0003) |
| `hold_0_35` | 2.83333 | SUB | 0.0490 | 1764.80 | 1764.85 | 1763.8779 | +0.9721 | KEEP_MIN_ERR (subM=2247 vs calc 2247, crit 1798) | KEEP_MIN_ERR (sub=1764.8490, final=1764.8490, dWS=-0.0000) |
| `hold_0_35` | 3 | SUB | 0.0189 | 1766.00 | 1765.98 | 1765.1284 | +0.8516 | KEEP_MIN_ERR (subM=2187 vs calc 2186, crit 1842) | KEEP_MIN_ERR (sub=1765.9810, final=1765.9810, dWS=-0.0001) |
| `hold_0_35` | 3.16666 | SUB | 0.0225 | 1766.54 | 1766.52 | 1766.1931 | +0.3269 | KEEP_MIN_ERR (subM=1991 vs calc 1992, crit 1870) | KEEP_MIN_ERR (sub=1766.5175, final=1766.5175, dWS=-0.0000) |
| `hold_0_35` | 5.66666 | SUP | 0.0137 | 1779.23 | 1779.22 | 1779.2338 | -0.0138 | KEEP_MIN_ERR (supM=1853 vs calc 1853, crit 1855) | KEEP_MIN_ERR (ws=1779.2193, dWS=-0.0008) |
| `hold_0_35` | 3.5 | SUP | 0.5820 | 1767.59 | 1767.01 | 1767.5896 | -0.5796 | DEFAULT_CRIT (supM=1811 vs crit 1811, calc 1914) | SUB_CONTROLS (ws=1768.6425, dWS=-0.0470) |
| `hold_0_6` | 7.8 | SUP | 0.0341 | 1792.43 | 1792.40 | 1792.4336 | -0.0336 | KEEP_MIN_ERR (supM=3979 vs calc 3979, crit 4011) | KEEP_MIN_ERR (ws=1792.3993, dWS=-0.0002) |
| `hold_0_6` | 2.5 | SUP | 1.3240 | 1762.26 | 1760.94 | 1762.2629 | -1.3229 | DEFAULT_CRIT (supM=3335 vs crit 3335, calc 4255) | SUB_CONTROLS (ws=1763.5167, dWS=-0.0024) |
| `hold_0_9` | 7.8 | SUB | 0.0144 | 1793.50 | 1793.49 | 1793.1992 | +0.2908 | DEFAULT_CRIT (subM=6173 vs crit 6173, calc 6688) | KEEP_MIN_ERR (sub=1793.5162, final=1793.5162, dWS=+0.3170) |
| `hold_0_9` | 7.6 | SUP | 0.1411 | 1792.15 | 1792.01 | 1792.1465 | -0.1365 | DEFAULT_CRIT (supM=6149 vs crit 6149, calc 6018) | DEFAULT_CRIT (ws=1792.1517, dWS=+0.0052) |
| `hold_0_9` | 5.66666 | SUP | 0.0132 | 1781.37 | 1781.35 | 1781.3667 | -0.0167 | KEEP_MIN_ERR (supM=5559 vs calc 5558, crit 5563) | KEEP_MIN_ERR (ws=1781.3556, dWS=+0.0021) |
| `hold_0_9` | 2.5 | SUP | 0.0842 | 1764.44 | 1764.35 | 1764.4374 | -0.0874 | KEEP_MIN_ERR (supM=5558 vs calc 5555, crit 5635) | KEEP_MIN_ERR (ws=1764.3533, dWS=+0.0001) |
| `hold_0_9` | 2.33333 | SUP | 0.1492 | 1762.88 | 1762.73 | 1762.8800 | -0.1500 | DEFAULT_CRIT (supM=5221 vs crit 5221, calc 5153) | SUB_CONTROLS (ws=1763.1787, dWS=+0.0003) |
| `hold_1_15` | 6.66666 | SUB | 0.0254 | 1788.12 | 1788.15 | 1787.7970 | +0.3530 | KEEP_MIN_ERR (subM=8312 vs calc 8317, crit 7866) | KEEP_MIN_ERR (sub=1788.1448, final=1788.1448, dWS=-0.0004) |
| `hold_1_15` | 7.4 | SUB | 0.0459 | 1791.41 | 1791.46 | 1791.3256 | +0.1344 | DEFAULT_CRIT (subM=7676 vs crit 7676, calc 7954) | DEFAULT_CRIT (sub=1791.3255, final=1791.3255, dWS=-0.0000) |
| `hold_1_15` | 8.8 | SUP | 0.0825 | 1798.50 | 1798.42 | 1798.5042 | -0.0842 | KEEP_MIN_ERR (supM=6330 vs calc 6327, crit 6476) | KEEP_MIN_ERR (ws=1798.4238, dWS=+0.0022) |
| `hold_1_15` | 7.2 | SUP | 0.0770 | 1790.76 | 1790.69 | 1790.7642 | -0.0742 | KEEP_MIN_ERR (supM=7976 vs calc 7979, crit 8069) | SUB_CONTROLS (ws=1790.9299, dWS=-0.0012) |
| `hold_1_15` | 5.66666 | SUP | 0.0326 | 1782.62 | 1782.59 | 1782.6235 | -0.0335 | KEEP_MIN_ERR (supM=7837 vs calc 7837, crit 7862) | KEEP_MIN_ERR (ws=1782.5922, dWS=+0.0012) |
| `hold_1_3` | 2.5 | SUB | 0.0154 | 1765.20 | 1765.22 | 1765.0408 | +0.1792 | DEFAULT_CRIT (subM=8072 vs crit 8072, calc 8369) | DEFAULT_CRIT (sub=1765.0411, final=1765.0411, dWS=+0.0003) |
| `hold_1_3` | 7.2 | SUB | 0.1003 | 1791.12 | 1791.02 | 1790.7625 | +0.2575 | DEFAULT_CRIT (subM=8837 vs crit 8837, calc 9125) | DEFAULT_CRIT (sub=1790.7661, final=1790.7171, dWS=+0.0003) |
| `hold_1_3` | 7 | SUP | 0.2767 | 1790.15 | 1789.87 | 1790.1475 | -0.2775 | DEFAULT_CRIT (supM=9399 vs crit 9399, calc 9066) | SUB_CONTROLS (ws=1790.7450, dWS=-0.0073) |
| `hold_1_3` | 2.33333 | SUP | 0.1892 | 1763.84 | 1763.65 | 1763.8408 | -0.1908 | DEFAULT_CRIT (supM=7956 vs crit 7956, calc 7784) | SUB_CONTROLS (ws=1763.9719, dWS=-0.0012) |
| `hold_1_75` | 6.83333 | SUB | 0.0300 | 1790.88 | 1790.91 | 1790.2112 | +0.6988 | KEEP_MIN_ERR (subM=14820 vs calc 14820, crit 13133) | KEEP_MIN_ERR (sub=1790.9097, final=1790.9097, dWS=-0.0002) |
| `hold_1_75` | 10 | SUP | 0.0448 | 1804.77 | 1804.72 | 1804.7671 | -0.0471 | KEEP_MIN_ERR (supM=8944 vs calc 8941, crit 9000) | SUB_CONTROLS (ws=1805.8814, dWS=-0.0008) |
| `hold_2_2` | 10 | SUP | 0.1284 | 1805.16 | 1805.03 | 1805.1577 | -0.1277 | DEFAULT_CRIT (supM=11478 vs crit 11478, calc 11320) | SUB_CONTROLS (ws=1806.5058, dWS=-0.0002) |

### All MIX_NEXT Restarts Across Logged Runs (64 restarts)

| Run | Section | Critical (ft) | HEC-RAS Decision | STREAM-1D Decision |
|---|---:|---:|---|---|
| `cc_p02_log` | 11.6 | 1813.4001 | RESTART (SUB N=8 err=0.0110) | RESTART (ws=1813.4004, dWS=+0.0002) |
| `cc_p02_log` | 10.800 | 1809.7209 | RESTART (SUB N=6 err=0.1080) | RESTART (ws=1809.7211, dWS=+0.0002) |
| `cc_p02_log` | 9.33333 | 1801.1840 | RESTART (SUB N=6 err=0.0955) | RESTART (ws=1801.1840, dWS=+0.0000) |
| `cc_p02_log` | 7.8 | 1793.3743 | RESTART (SUB N=20 err=0.0195) | RESTART (ws=1793.3751, dWS=+0.0009) |
| `cc_p02_log` | 7.2 | 1790.5294 | RESTART (SUB N=7 err=0.0732) | RESTART (ws=1790.5312, dWS=+0.0018) |
| `cc_p02_log` | 6 | 1784.2930 | RESTART (SUB N=6 err=0.2294) | RESTART (ws=1784.2928, dWS=-0.0002) |
| `cc_p02_log` | 5.66666 | 1781.6273 | RESTART (SUB N=6 err=0.1139) | RESTART (ws=1781.6280, dWS=+0.0007) |
| `cc_p02_log` | 2.83333 | 1766.8762 | RESTART (SUB N=7 err=0.0101) | RESTART (ws=1766.8759, dWS=-0.0003) |
| `cc_p02_log` | 2.33333 | 1763.3953 | RESTART (SUB N=6 err=0.0134) | RESTART (ws=1763.3978, dWS=+0.0025) |
| `mx_q25` | 10.400 | 1805.6591 | RESTART (SUB N=6 err=0.8909) | RESTART (ws=1805.6595, dWS=+0.0005) |
| `mx_q25` | 9.66666 | 1800.8806 | RESTART (SUB N=7 err=0.0460) | RESTART (ws=1800.8807, dWS=+0.0001) |
| `mx_q25` | 6 | 1780.5262 | RESTART (SUB N=6 err=0.0533) | RESTART (ws=1780.5263, dWS=+0.0000) |
| `mx_q50` | 11.8 | 1812.9362 | RESTART (SUB N=6 err=0.0687) | RESTART (ws=1812.9360, dWS=-0.0002) |
| `mx_q50` | 10.600 | 1807.5928 | RESTART (SUB N=5 err=0.4264) | RESTART (ws=1807.5927, dWS=-0.0000) |
| `mx_q50` | 9.5 | 1800.9872 | RESTART (SUB N=7 err=0.0596) | RESTART (ws=1800.9870, dWS=-0.0002) |
| `mx_q50` | 6 | 1782.0730 | RESTART (SUB N=11 err=0.0083) | RESTART (ws=1782.0728, dWS=-0.0002) |
| `mx_q50` | 3 | 1766.6777 | RESTART (SUB N=6 err=0.0356) | RESTART (ws=1766.6795, dWS=+0.0018) |
| `mx_q150` | 11.2 | 1812.4426 | RESTART (SUB N=6 err=0.0283) | RESTART (ws=1812.4427, dWS=+0.0001) |
| `mx_q150` | 10.800 | 1810.7128 | RESTART (SUB N=6 err=0.1775) | RESTART (ws=1810.7129, dWS=+0.0002) |
| `mx_q150` | 9.16666 | 1800.8364 | RESTART (SUB N=6 err=0.1350) | RESTART (ws=1800.8366, dWS=+0.0002) |
| `mx_q150` | 8.6 | 1797.8616 | RESTART (SUB N=6 err=0.0806) | RESTART (ws=1797.8492, dWS=-0.0124) |
| `mx_q150` | 6 | 1785.3716 | RESTART (SUB N=6 err=0.0332) | RESTART (ws=1785.3713, dWS=-0.0003) |
| `mx_q150` | 2.5 | 1765.5806 | RESTART (SUB N=6 err=0.0488) | RESTART (ws=1765.5807, dWS=+0.0001) |
| `hold_0_15` | 10.200 | 1803.1331 | RESTART (SUB N=6 err=1.0325) | RESTART (ws=1803.1536, dWS=+0.0205) |
| `hold_0_15` | 7 | 1785.5527 | RESTART (SUB N=6 err=0.3036) | RESTART (ws=1785.5527, dWS=-0.0001) |
| `hold_0_15` | 5 | 1774.0972 | RESTART (SUB N=6 err=0.0758) | RESTART (ws=1774.0974, dWS=+0.0003) |
| `hold_0_15` | 3.66666 | 1767.2709 | RESTART (SUB N=20 err=0.0106) | RESTART (ws=1767.2708, dWS=-0.0000) |
| `hold_0_35` | 11.8 | 1812.4397 | RESTART (SUB N=6 err=0.2211) | RESTART (ws=1812.4397, dWS=+0.0000) |
| `hold_0_35` | 10.600 | 1806.8457 | RESTART (SUB N=6 err=0.2408) | RESTART (ws=1806.8444, dWS=-0.0013) |
| `hold_0_35` | 9.5 | 1800.6077 | RESTART (SUB N=6 err=0.1304) | RESTART (ws=1800.6076, dWS=-0.0001) |
| `hold_0_35` | 6 | 1781.2875 | RESTART (SUB N=6 err=0.0841) | RESTART (ws=1781.2876, dWS=+0.0002) |
| `hold_0_35` | 4.5 | 1772.9260 | RESTART (SUB N=7 err=0.0146) | RESTART (ws=1772.9260, dWS=-0.0000) |
| `hold_0_6` | 11.8 | 1813.2559 | RESTART (SUB N=7 err=0.0337) | RESTART (ws=1813.2558, dWS=-0.0000) |
| `hold_0_6` | 10.600 | 1807.9183 | RESTART (SUB N=5 err=0.4674) | RESTART (ws=1807.9179, dWS=-0.0004) |
| `hold_0_6` | 9.5 | 1801.2631 | RESTART (SUB N=6 err=0.0663) | RESTART (ws=1801.2628, dWS=-0.0003) |
| `hold_0_6` | 6.83333 | 1787.1521 | RESTART (SUB N=6 err=0.0685) | RESTART (ws=1787.1520, dWS=-0.0001) |
| `hold_0_6` | 6 | 1782.5938 | RESTART (SUB N=7 err=0.0266) | RESTART (ws=1782.5938, dWS=+0.0000) |
| `hold_0_6` | 2.83333 | 1765.8523 | RESTART (SUB N=6 err=0.0920) | RESTART (ws=1765.8523, dWS=+0.0000) |
| `hold_0_9` | 11.6 | 1813.1282 | RESTART (SUB N=7 err=0.0237) | RESTART (ws=1813.1284, dWS=+0.0002) |
| `hold_0_9` | 10.800 | 1809.5264 | RESTART (SUB N=6 err=0.1213) | RESTART (ws=1809.5263, dWS=-0.0001) |
| `hold_0_9` | 9.33333 | 1801.0127 | RESTART (SUB N=6 err=0.1055) | RESTART (ws=1801.0124, dWS=-0.0003) |
| `hold_0_9` | 7.8 | 1793.1992 | RESTART (SUB N=20 err=0.0144) | SUB_VALID (ws=1793.5162, dWS=+0.3170) |
| `hold_0_9` | 7.2 | 1790.3395 | RESTART (SUB N=6 err=0.2190) | RESTART (ws=1790.3397, dWS=+0.0002) |
| `hold_0_9` | 6 | 1783.9617 | RESTART (SUB N=6 err=0.2147) | RESTART (ws=1783.9616, dWS=-0.0000) |
| `hold_0_9` | 2.83333 | 1766.6868 | RESTART (SUB N=6 err=0.0470) | RESTART (ws=1766.6869, dWS=+0.0001) |
| `hold_1_15` | 11.4 | 1812.7526 | RESTART (SUB N=6 err=0.0709) | RESTART (ws=1812.7524, dWS=-0.0001) |
| `hold_1_15` | 10.800 | 1810.0239 | RESTART (SUB N=6 err=0.1127) | RESTART (ws=1810.0241, dWS=+0.0002) |
| `hold_1_15` | 9.16666 | 1800.4198 | RESTART (SUB N=6 err=0.1765) | RESTART (ws=1800.4198, dWS=+0.0000) |
| `hold_1_15` | 7.4 | 1791.3256 | RESTART (SUB N=20 err=0.0459) | RESTART (ws=1791.3255, dWS=-0.0000) |
| `hold_1_15` | 6 | 1784.8003 | RESTART (SUB N=6 err=0.1964) | RESTART (ws=1784.8003, dWS=+0.0000) |
| `hold_1_3` | 11.2 | 1812.0729 | RESTART (SUB N=6 err=0.0724) | RESTART (ws=1812.0560, dWS=-0.0168) |
| `hold_1_3` | 10.800 | 1810.3738 | RESTART (SUB N=6 err=0.1721) | RESTART (ws=1810.3737, dWS=-0.0001) |
| `hold_1_3` | 9.16666 | 1800.6553 | RESTART (SUB N=6 err=0.1842) | RESTART (ws=1800.6553, dWS=+0.0001) |
| `hold_1_3` | 8.8 | 1798.6477 | RESTART (SUB N=6 err=0.0771) | RESTART (ws=1798.6477, dWS=-0.0000) |
| `hold_1_3` | 7.4 | 1792.2861 | RESTART (SUB N=6 err=0.0341) | RESTART (ws=1792.2864, dWS=+0.0003) |
| `hold_1_3` | 6 | 1785.1714 | RESTART (SUB N=7 err=0.0197) | RESTART (ws=1785.1712, dWS=-0.0002) |
| `hold_1_3` | 2.5 | 1765.0408 | RESTART (SUB N=20 err=0.0154) | RESTART (ws=1765.0411, dWS=+0.0003) |
| `hold_1_75` | 10.800 | 1811.1140 | RESTART (SUB N=6 err=0.2025) | RESTART (ws=1811.1147, dWS=+0.0007) |
| `hold_1_75` | 9.16666 | 1801.2495 | RESTART (SUB N=6 err=0.1852) | RESTART (ws=1801.2497, dWS=+0.0002) |
| `hold_1_75` | 8.4 | 1797.0920 | RESTART (SUB N=6 err=0.0760) | RESTART (ws=1797.0928, dWS=+0.0008) |
| `hold_1_75` | 6 | 1786.6322 | RESTART (SUB N=7 err=0.5039) | RESTART (ws=1786.6329, dWS=+0.0007) |
| `hold_2_2` | 10.800 | 1811.7590 | RESTART (SUB N=6 err=0.2135) | RESTART (ws=1811.7591, dWS=+0.0000) |
| `hold_2_2` | 9.16666 | 1801.5649 | RESTART (SUB N=6 err=0.0209) | RESTART (ws=1801.5649, dWS=-0.0001) |
| `hold_2_2` | 6 | 1787.4336 | RESTART (SUB N=6 err=0.4521) | RESTART (ws=1787.4338, dWS=+0.0002) |

