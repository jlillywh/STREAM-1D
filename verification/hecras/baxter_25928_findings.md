# Baxter River Lower Reach RS 25928 → 28813 (Profile 3): Root-Cause Analysis

## Executive Summary

The −0.050 to −0.087 ft water-surface deficit in STREAM-1D at Baxter River Lower Reach RS `26396`–`28813` in Profile 3 (`Q = 154,000 cfs`) is **not** a geometry, roughness, reach-length, vertical-wall, or loss-coefficient discrepancy. Both HEC-RAS 7.0.2 and STREAM-1D compute identical section properties (within 0.001% in conveyance and 0.000001 ft in velocity head) at every water surface away from `67.84 ft`.

Instead, the discrepancy originates at a single step — **`25928 ← 25535`** — where **no mathematical root of the divided-overbank energy equation exists**:

1. **Geometric discontinuity at RS `25928`, elevation `67.84 ft`:** The right overbank (`x > 3007.99 ft`) contains a deep inner pocket (`x = 3007.99–3137.12 ft`), a **126.51 ft-wide flat ridge at `y = 67.840 ft`** (`x = 3137.12–3263.63 ft`), and a 2.00 ft-deep outer pocket behind it (`x = 3263.63–3421.211 ft`, `y = 65.840 ft`, no levee). As water crosses `67.840 ft`, the two ROB conveyance subareas merge into one and instantaneously pick up `126.51 ft` of zero-depth wetted perimeter. `K_ROB` drops by **−43.0%** (`281,677 → 160,690 cfs`), `alpha` jumps (`2.4164 → 2.5501`), and velocity head jumps by **`+0.0753 ft`** (`1.3602 → 1.4355 ft`).
2. **Residual straddles zero without crossing it:** Across `WS = 67.8400 ft`, the energy residual $f(\text{WS}) = \text{EG}_{\text{us}} - (\text{EG}_{\text{ds}} + h_f + h_{ce})$ jumps from **`−0.03579 ft`** (at `67.840000−`) to **`+0.04077 ft`** (at `67.840003+`), and is strictly monotonic on both sides. No water surface balances the energy equation.
3. **HEC-RAS 7.0.2 (`Std Stp Case = 2`, minimum error):** COM output proves RS `25928` is the *only* section in Lower Reach Profile 3 that failed to converge: `Num Trials = 20`, `Std Stp Case = 2` (*minimum error*), `Min Error = 0.035797 ft` (< `Max Error Tol = 0.30 ft`). HEC-RAS selected the smaller-error trial (`WS_assumed = 67.840000−`, `|err| = 0.03579 ft < 0.04077 ft`), kept its reach losses (`Frctn Loss = 0.298472`, `C & E Loss = 0.012782`, `Sf_avg = 0.000787683`, `L_eff = 378.925`), and stored **`WS = WS_computed = EG_req − hv(WS_assumed) = 67.8400 + 0.0358 = 67.8758 ft`**. Re-evaluating section properties at `67.8758 ft` (now *above* the ridge) raised `hv` to `1.4243 ft` and **`EG` to `69.3001 ft`** — `+0.06411 ft` above `EG_ds + Headloss = 69.2360 ft` (explaining the note in `docs/reference/hecras_parity.md`).
4. **STREAM-1D phantom root inside `JUMP_WIDTH = 1e-6 m`:** `GeometryTable::interpolate` linearly interpolates between the two jump-bracketing rows `[67.840000, 67.8400033 ft]`. Bisection in `solve_step_varying_flow` zoomed inside that `1e-6 m` ramp (`t = 0.464`) to a spurious blended root at `WS = 67.8400015 ft` (`TW = 2942.30 ft`, `K = 5,567,346`, `alpha = 2.4785`, `hv = 1.3952 ft`, `EG = 69.2352 ft`), defeating the `!balanced(best_y)` jump detector.
5. **Upstream amplification to −0.087 ft at RS `26396`:** Although `WS` at `25928` only differed by `−0.0358 ft`, STREAM-1D's blended `EG(25928) = 69.235 ft` was **`−0.065 ft` below** HEC-RAS's `69.3001 ft` (`−0.067 ft` in the full reach solve). At RS `26396` (wider, slower: `hv = 0.942 ft`), that energy deficit maps into **`−0.0871 ft`** in `WS` and attenuates upstream (`−0.0836` at `27038`, `−0.0827` at `27723`, `−0.0729` at `28114`, `−0.0504` at `28813`). Pinning `25928` to HEC-RAS's `67.8758 ft` eliminates the entire upstream error (`26396` drops from `−0.0871 ft` to **`−0.0005 ft`**).

---

## 1. HEC-RAS Per-Section Detail (COM `Output_NodeOutput`, Profile 3, `updn = 0`)

Data source: `Baxter.p01.original.hdf` and `Baxter.p01.hdf` (verified identical to `0.0000 ft` across all 173 sections and 3 profiles), queried via `RAS702.HECRASController` (`Output_GetNodes`, `Output_NodeOutput`, `Output_Variables`) on `Baxter River / Lower Reach` at verified XS nodes (`52 = 25535.`, `51 = 25928.`, `50 = 26396.`).

| COM ID | Variable | RS `25535.` (node 52) | RS `25928.` (node 51) | RS `26396.` (node 50) |
|---:|---|---:|---:|---:|
| 2 | W.S. Elev (ft) | 67.4367 | **67.8758** | 68.6938 |
| 3 | E.G. Elev (ft) | 68.9247 | **69.3001** | 69.6361 |
| 5 | Min Ch El (ft) | 28.50 | 29.50 | 29.50 |
| 6 | Q Left (cfs) | 28,655.6 | 29,077.5 | 44,205.8 |
| 7 | Q Channel (cfs) | 122,494 | 120,373 | 102,336 |
| 8 | Q Right (cfs) | 2,850.11 | 4,549.91 | 7,458.20 |
| 9 | Q Total (cfs) | 154,000 | 154,000 | 154,000 |
| 10 | Flow Area Total (ft²) | 24,889.0 | 25,695.6 | 32,384.6 |
| 11 / 12 / 13 | Flow Area L / Ch / R (ft²) | 12,546.9 / 11,228.8 / 1,113.37 | 12,924.3 / 11,189.9 / 1,581.46 | 17,982.2 / 10,890.2 / 3,512.12 |
| 14 | W.P. Total (ft) | 2,975.61 | 3,022.44 | 3,062.61 |
| 15 / 16 / 17 | W.P. L / Ch / R (ft) | 2,187.52 / 420.93 / 367.16 | 2,196.86 / 408.34 / 417.24 | 2,214.41 / 362.86 / 485.33 |
| 18 | Conv. Total (cfs) | 5,350,744 | 5,524,379 | 6,719,262 |
| 19 / 20 / 21 | Conv. L / Ch / R (cfs) | 995,642 / 4,256,070 / 99,027.4 | 1,043,084 / 4,318,079 / 163,217 | 1,928,770 / 4,465,080 / 325,413 |
| 22 | Vel Head (ft) | 1.48802 | 1.42431 | 0.94227 |
| 27 | Alpha | 2.50102 | 2.55161 | 2.68129 |
| 29 | Top Wdth Act (ft) | 2,963.79 | 3,011.60 | 3,054.82 |
| 63 / 64 / 65 | Top W L / Ch / R (ft) | 2,186.99 / 412.16 / 364.64 | 2,196.15 / 402.23 / 413.22 | 2,213.65 / 358.21 / 482.96 |
| 30 | E.G. Slope (ft/ft) | 0.000828349 | 0.000777096 | 0.000525289 |
| 40 | Length Wtd. (ft) | 566.107 | **378.925** | 454.244 |
| 41 / 42 / 43 | Length L / Ch / R (ft) | 528.69 / 574.56 / 573.70 | 309.94 / 393.16 / 426.71 | 407.87 / 468.66 / 469.88 |
| 44 / 45 / 46 | Mann Wtd L / Ch / R | 0.060 / 0.035 / 0.035 | 0.060 / 0.035 / 0.035 | 0.0572 / 0.035 / 0.060 |
| 56 / 119 | Crit W.S. / Crit Num | — / 0 | — / 0 | — / 0 |
| 59 | Frctn Loss (ft) | 0.457676 | **0.298472** | 0.287455 |
| 60 | C & E Loss (ft) | 0.008153 | **0.012782** | 0.048204 |
| 61 | Headloss (ft) | 0.465829 | **0.311254** | 0.335659 |
| 66 | **Num Trials** | 3 | **20** | 3 |
| 67 | **Std Stp Case** | 1 (converged) | **2 (minimum error)** | 1 (converged) |
| 68 | **Frctn Slope** (ft/ft) | 0.000808463 | **0.000787683** | 0.000632820 |
| 70 | **Min Error** (ft) | 0.000046 | **0.035797** | 0.000320 |
| 72 / 163 | Delta EG / XS Delta EG (ft) | 0.465874 | **0.375366** | 0.335976 |

### Compute Messages & Reach-Wide Convergence Scan
- `Results/Summary/Compute Messages (text)` in `Baxter.p01.original.hdf` reports only `"Steady Flow Simulation HEC-RAS 7.0.1 June 2026 / Finished Steady Flow Simulation"` (and `Results/Steady/Summary` has `Solution = "Steady Finished Successfully"`). Per-section warnings are not stored as text in the HDF; instead, COM exposes the solver status directly via `Num Trials (66)`, `Std Stp Case (67)`, and `Min Error (70)`.
- Scanning **all 84 cross sections** of Lower Reach Profile 3 via COM confirms **RS `25928.` is the only cross section in the reach** with `Num Trials = 20` or `Std Stp Case = 2` (all other open-channel sections converged in 1–4 trials with `Std Stp Case = 1` and `Min Error ≤ 0.0021 ft`).
- Neither RS `25535`, `25928`, nor `26396` has levees, ineffective flow areas, or blocked obstructions (`Ineff = 0`, `Obstr = 0`, `Levee = None`, `Contr = 0.1`, `Expan = 0.3`). All three sections are overtopped on the right end (`y[-1] = 66.60`, `65.84`, `68.04 ft`), and **both HEC-RAS and STREAM-1D include the vertical wall height in `W.P. Right`** (e.g., at `25928`, `WS = 67.8758`, `wall_h = 2.0358 ft`: `W.P. Right = 415.2048 + 2.0358 = 417.2406 ft`, matching HEC-RAS `417.2405 ft` to `0.0001 ft`).

---

## 2. Geometry Cause & Term-by-Term Energy Balance (`25928 ← 25535`)

### The Flat Ridge + Low Outer Pocket in RS `25928` ROB
Key survey points in the right overbank of RS `25928` (`Right Bank = 3007.99 ft`, `n = 0.035`):
- **Inner ROB pocket (`3007.99 – 3137.12 ft`):** bed rises from `50.40 ft` to `67.84 ft` (`A₁ = 1,346.40 ft²`, `P₁ = 131.09 ft`, `R₁ = 10.271 ft`, `K₁ = 270,086 cfs` at `WS = 67.84−`).
- **Flat ridge (`3137.12 – 3263.63 ft`, width `126.51 ft`):** four consecutive vertices at **`y = 67.840 ft`**.
- **Outer ROB pocket (`3263.63 – 3421.211 ft`, width `157.58 ft`):** drops to `65.840 ft` (`A₂ = 220.26 ft²`, `P₂ = 159.60 ft` incl. `2.00 ft` right vertical wall, `R₂ = 1.380 ft`, `K₂ = 11,591 cfs` at `WS = 67.84−`).

Under HEC-RAS's default overbank conveyance subdivision (`K Sum by GR = 0`, implemented identically in STREAM-1D as `Split::GapsAndN` in `src/geometry/processor.rs:895`):
- **At `WS = 67.840000−`:** the dry ridge splits ROB into two subareas, giving `K_ROB = K₁ + K₂ = 281,677 cfs`.
- **At `WS = 67.840003+`:** the two subareas merge into one single ROB subarea (`A = 1,566.67 ft²`, `P = 131.09 + 126.51 + 159.60 = 417.20 ft`, `R = 3.755 ft`), dropping `K_ROB` instantaneously to **`160,690 cfs` (−43.0%)**.

### Term-by-Term Energy Balance Reconstruction (`25928 ← 25535`, `Q = 154,000 cfs`)
Downstream reference at RS `25535` (`WS_ds = 67.436722 ft`): `K_ds = 5,350,744 cfs`, `alpha_ds = 2.50102`, `hv_ds = 1.48802 ft`, `EG_ds = 68.92474 ft` (engine matches within `0.0001%`).
Plan settings (`Baxter.p01`): `Friction Slope Method = 1` (average conveyance, `((Q1+Q2)/(K1+K2))²`), `Std Step Tol = 0.01 ft`, `Num of Std Step Trials = 20`, `Max Error Tol = 0.30 ft`, `Contr = 0.1`, `Expan = 0.3`.

| Term | Exact at `67.840000−` (HEC-RAS min-err trial) | **HEC-RAS COM stored** (`25928`) | Exact at `67.840003+` (upper side of jump) | Exact at `67.875793` (HEC-RAS stored WS) | **STREAM-1D two-section** (`67.8400015`, `t=0.464` blend) |
|---|---:|---:|---:|---:|---:|
| `WS` (ft) | 67.840000 | **67.875790** | 67.840003 | 67.875793 | **67.840002** |
| `Area` (ft²) | 25,587.82 | 25,695.59 | 25,587.83 | 25,695.58 | 25,587.82 |
| `Top Width` (ft) | 2,883.57 | 3,011.60 | 3,010.08 | 3,011.60 | **2,942.30** *(blended!)* |
| `W.P. Right` (ft) | 290.695 | 417.241 | 417.205 | 417.241 | *(blended)* |
| `K_Right` (cfs) | 281,677 | 163,217 | 160,690 | 163,217 | *(blended)* |
| `K_Total` (cfs) | **5,623,504** | 5,524,379 | 5,502,519 | 5,524,372 | **5,567,346** *(blended!)* |
| `Alpha` | 2.41636 | 2.55161 | 2.55014 | 2.55161 | 2.47846 *(blended!)* |
| `hv` (ft) | **1.360196** | **1.424306** | 1.435501 | 1.424305 | 1.395151 *(blended!)* |
| `EG_us = WS + hv` (ft) | 69.200196 | **69.300100** | 69.275504 | 69.300095 | **69.235152** |
| `Sf_avg` (ft/ft) | **0.000787685** | **0.000787683** | 0.000805344 | 0.000802111 | 0.000795809 |
| `L_eff` (ft) | **378.9246** | **378.9246** | 378.4061 | 378.3669 | 378.6867 |
| `Frctn Loss` (ft) | **0.298473** | **0.298472** | 0.304747 | 0.303492 | 0.301362 |
| `C & E Loss` (`0.1·|Δhv|`) | **0.012782** | **0.012782** | 0.005251 | 0.006371 | 0.009286 |
| `Headloss` (ft) | **0.311255** | **0.311254** | 0.309998 | 0.309863 | 0.310649 |
| `EG_req = EG_ds + HL` (ft) | **69.235989** | 69.235990 | 69.234732 | 69.234597 | 69.235383 |
| Residual `EG_us − EG_req` | **−0.035793** | **+0.064110** | **+0.040772** | +0.065498 | ≈ 0 *(spurious)* |
| `WS_comp = EG_req − hv` | **67.875793** | **67.875790** | 67.799231 | 67.810292 | 67.840002 |

### Proof of the Exact Mechanism
1. **Why HEC-RAS stored `67.8758 ft` and missed its own energy balance by `+0.0641 ft`:**
   - Every reach-loss output stored by HEC-RAS (`Sf_avg = 0.000787683`, `L_eff = 378.9246`, `Frctn Loss = 0.298472`, `C & E Loss = 0.012782`, `Headloss = 0.311254`, `Min Error = 0.035797`) matches the **lower side `67.840000−`** to `≤ 0.000002 ft`.
   - After 20 oscillating trials (`Std Stp Case = 2`), HEC-RAS chose the minimum-error trial (`|err| = 0.03579 < 0.04077 < Max Error Tol = 0.30`), accepted its computed stage `WS_computed = EG_req(67.84−) − hv(67.84−) = 67.840000 + 0.035793 = 67.875793 ft`, and then post-processed section properties at `67.875793 ft` (which lies on the *upper* branch of the discontinuity).
   - Consequently, `ΔEG_stored − Headloss_stored = EG(67.8758) − EG_req(67.84−) = hv(67.8758) − hv(67.84−) = 1.424306 − 1.360196 = +0.064110 ft` (COM: `0.375366 − 0.311254 = +0.064112 ft`).
2. **Why STREAM-1D missed `25928` by `−0.0358 ft` and `26396` by `−0.0871 ft`:**
   - `CrossSection::generate_lookup_table_with_levees` (`src/geometry/processor.rs:1316-1320`) inserts a pair of rows `[z, z + JUMP_WIDTH]` (`JUMP_WIDTH = 1e-6 m = 0.00000328 ft`) at flat plateaus, and `GeometryTable::interpolate` (`src/geometry/processor.rs:1461`) linearly interpolates between them.
   - The 50-iteration bisection in `solve_step_varying_flow` (`src/solvers/steady.rs:1444-1473`) narrows to `~1.8e-14 m << 1e-6 m`, converging to an unphysical phantom blend at `t = 0.464` (`WS = 67.8400015 ft`, `EG = 69.235 ft`). Because `|target_residual(best_y)| < 1e-8`, the jump-recovery check `if is_subcritical && !balanced(best_y)` at `src/solvers/steady.rs:1478` never fires.
   - The next step (`26396 ← 25928`) inherits STREAM-1D's blended `EG(25928) = 69.233 ft` instead of HEC-RAS's `69.3001 ft` (`−0.067 ft` energy deficit), which expands into **`−0.0871 ft`** in `WS` at `26396` and decays slowly upstream through `28813`.

---

## 3. Proposed Engine Change (Not Applied) & Expected Effect

### Root Issue in Engine Code
In `src/solvers/steady.rs::solve_step_varying_flow` (lines 1475–1512):
1. The discontinuity detector `let balanced = |y: f64| target_residual(y).is_some_and(|r| r.abs() < 1e-3);` is blinded whenever a jump is represented in `GeometryTable` by a `[z, z + JUMP_WIDTH]` pair (`JUMP_WIDTH = 1e-6 m` in `src/geometry/processor.rs:410`), because linear interpolation across `1e-6 m` manufactures a fake zero residual.
2. When no balanced root exists on either side of a discontinuity (`scan(1.0, ...)` and `scan(-1.0, ...)` both return `None`), line 1511 falls through to `Some(best_y)` — an unphysical blended value (or an arbitrary bisection side).

### Concrete Proposed Change
Keep `GeometryTable::interpolate` untouched (avoiding any Newton-Jacobian impact on `src/solvers/unsteady.rs`), and update `solve_step_varying_flow` in `src/solvers/steady.rs` right after the bisection loop (lines 1475–1512):

1. **Detect table-backed jumps around `best_y`:**
   Sample `eps = 2.0 * JUMP_WIDTH` (`2e-6 m`) on each side of `best_y`:
   ```rust
   const JUMP_PROBE: f64 = 2e-6; // > JUMP_WIDTH (1e-6 m) in processor.rs
   const JUMP_TOL: f64 = 1e-3;   // 1 mm (~0.0033 ft)
   const HEC_MAX_ERROR_TOL: f64 = 0.3 * FT_TO_M; // 0.3 ft (0.09144 m)
   ```
   Compute `r_lo = target_residual(best_y - JUMP_PROBE)` and `r_hi = target_residual(best_y + JUMP_PROBE)`.
   Treat `best_y` as landing on a discontinuity if `!balanced(best_y)` **or** `matches!((r_lo, r_hi), (Some(a), Some(b)) if a < -JUMP_TOL && b > JUMP_TOL)` (for a smooth continuous root, `r_hi - r_lo` is `O(1e-6 m)`, never `> 2e-3 m`).
2. **Search for a genuine root first (existing logic):**
   Run the existing `scan(1.0, best_y + 5.0).or_else(|| scan(-1.0, floor))`. If a real balanced root exists elsewhere, return it (this also fixes any table-backed levee/obstruction jump that currently gets trapped in the `1e-6 m` ramp!).
3. **If no real root exists anywhere (`unsolvable jump`), apply HEC-RAS `Std Stp Case = 2` (minimum error):**
   ```rust
   if let (Some(a), Some(b)) = (r_lo, r_hi) {
       let (y_best, r_best) = if a.abs() <= b.abs() {
           (best_y - JUMP_PROBE, a)
       } else {
           (best_y + JUMP_PROBE, b)
       };
       if r_best.abs() <= HEC_MAX_ERROR_TOL {
           // HEC-RAS Std Stp Case = 2: WS_computed = EG_req(y_best) - hv(y_best) = y_best - r_best
           return Some((y_best - r_best).max(z2_min + yc2));
       } else {
           // HEC-RAS Std Stp Case = 3: error exceeds Max Error Tol -> resort to critical depth
           return Some(z2_min + yc2);
       }
   }
   ```
   Optionally record a solver warning (*"Energy equation could not be balanced at station …; minimum-error water surface assumed"*) matching HEC-RAS's `Std Stp Case = 2` note.

*(Design trade-off note: HEC-RAS's `y_best - r_best` rule matches HEC-RAS to `0.002 ft`, but like HEC-RAS it accepts a `+0.064 ft` post-processed energy-balance discrepancy at the non-converged section because `y_computed` lands across the discontinuity. If pure energy-error minimization without overshoot is preferred over strict HEC-RAS parity, snapping to the upper wetted-ridge side `best_y + JUMP_PROBE` (`67.84001 ft`) keeps the energy error at `+0.041 ft` while still removing the phantom blend and cutting the `26396` error by 68%.)*

### Expected Effect (Measured on Baxter River Lower Reach Profile 3)

Scanning all 519 section-profiles across Baxter River (Upper Reach, Tule Creek, Lower Reach × 3 profiles) shows **only Lower Reach Profile 3 RS `25928`** triggers this path — all other sections and profiles are unaffected.

| Lower Reach RS (Prof. 3) | Current engine (`67.840001` blend) | Upper-side snap (`67.84001`) | Proposed HEC Case 2 (`67.8734` from engine DS) | Proposed HEC Case 2 (`67.8758` from HEC DS) |
|---|---:|---:|---:|---:|
| `25535.` | −0.0035 ft | −0.0035 ft | −0.0035 ft | −0.0035 ft |
| `25928.` | −0.0358 ft | −0.0358 ft | **−0.0024 ft** | 0.0000 ft |
| `26396.` | **−0.0871 ft** | −0.0272 ft | **−0.0023 ft** | −0.0005 ft |
| `27038.` | −0.0836 ft | −0.0261 ft | **−0.0022 ft** | −0.0005 ft |
| `27723.` | −0.0827 ft | −0.0260 ft | **−0.0025 ft** | −0.0008 ft |
| `28114.` | −0.0729 ft | −0.0242 ft | **−0.0040 ft** | −0.0025 ft |
| `28813.` | −0.0504 ft | −0.0157 ft | **−0.0012 ft** | −0.0001 ft |
| `29658.` | −0.0383 ft | −0.0135 ft | **−0.0031 ft** | −0.0023 ft |
| `44257.` (below bridge) | −0.0202 ft | −0.0068 ft | **−0.0026 ft** | −0.0023 ft |
| `45411.` (above weir bridge) | −0.0408 ft | −0.0283 ft | **−0.0245 ft** | −0.0242 ft |
| **Reach mean `|ΔWS|` (84 XS)** | **0.0214 ft** | **0.0106 ft** | **0.0062 ft** | **0.0059 ft** |
| **Reach max `|ΔWS|` (84 XS)** | **0.0871 ft** (`26396`) | **0.0358 ft** (`25928`) | **0.0245 ft** (`45411` bridge) | **0.0242 ft** (`45411` bridge) |

With the proposed HEC-RAS `Std Stp Case = 2` change, every open-channel section in Baxter Lower Reach Profile 3 (`1192` through `44257`) matches HEC-RAS within **0.004 ft**, and reach-wide max error drops from **0.087 ft to 0.0245 ft** (now solely due to submerged road-weir flow at the upstream bridge).
