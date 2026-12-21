# HEC-RAS scope and parity

What this solver implements vs a full HEC-RAS installation. Compare results via [`verification/`](../verification/) and [`verification/oracle/`](../verification/oracle/).

## Engine vs hosted app

This repository is the **stateless solve core** (geometry arrays in, profile arrays out). [stream1d.com](https://stream1d.com) adds editing, `.g01` import, and visualization separately.

## Supported today

| Area | STREAM-1D |
|------|-----------|
| Steady GVF | Subcritical, supercritical, mixed; standard step |
| Friction slope | Average conveyance (default), average slope, geometric, harmonic, or program-selected (`friction_slope_method` 0 to 4) |
| Reach lengths | Channel plus left/right overbank, weighted by conveyance |
| Steady junctions | Any number of tributaries, which can have their own structures and tributaries (`tributaries`); subcritical; equal water level, energy or momentum method |
| Unsteady flow | `solve_unsteady`: four-point implicit scheme with bridges, culverts, inline and lateral structures, joining reaches, lateral inflow, storage areas beside lateral structures, mixed flow option ([`equations.md`](reference/equations.md) §4) |
| Cross-sections | Polylines, composite *n*, overbank subdivision, blocked obstructions, ineffective flow (normal and permanent), levees, guide banks |
| Inline weirs | Overflow weirs with a level or surveyed crest (`inline_structure_*`), broad, ogee or sharp; sluice, radial and overflow gates (`inline_structure_gates`); flow in either direction |
| Lateral structures | Weirs and gates along a river (`lateral_structures`), with a known level on the other side (a storage area) or free fall; the flow is taken out of the river until flow and levels agree |
| Culverts | FHWA inlet/outlet, 7 shape families, multi-barrel, skew, overtopping, blockage, flow in either direction |
| Bridges, HEC-RAS method | `bridge_computation_methods: 1`: four sections; energy, momentum, Yarnell, WSPRO (`4`), or highest energy (`5` to `11`); pressure/weir or energy for high flow; plain warnings when a method is replaced or an input is inactive |
| Bridges, opening method | Class A/B/C, Yarnell/momentum/energy/WSPRO, pressure/weir, deck profiles, abutments, BU/BD cuts, piers (v27–v29), ice/debris (v32), reverse rating (v31) |

## Major gaps

| HEC-RAS | STREAM-1D |
|---------|-----------|
| 2D / coupled 1D–2D | **1D only** |
| Multi-reach networks | Reaches that join; no split flow or loops |
| Pumps, dam breach, gates that open and close, links between storage areas | Not modeled |
| Lateral flow that returns to another reach, lateral culverts, Hager's equation | Not modeled |
| Dynamic ice jam / reach ice transport | Bridge-local constant ice only (v32) |
| Full culvert shape catalog | 7 implemented families |
| Native `.prj` workflow | Host/oracle mappers only |

## Bridge pier mapping (summary)

HEC pier editor → flat JSON. Full field list: [`bridge_extensions.md`](development/bridge_extensions.md).

| HEC concept | STREAM-1D |
|-------------|-----------|
| Pier station, count | `bridge_pier_stations`, `bridge_num_piers` |
| Width vs elevation | `bridge_pier_width_elevations` / `_values` or top/bottom widths |
| Footing / nosing | `bridge_pier_footing_*`, `bridge_pier_nosing_*` |
| Nose shape | `bridge_pier_shapes` (one enum per bridge) |
| Floating debris | `bridge_pier_debris_widths` / `_heights` (partial) |

Not modeled: per-pier shape, fenders, wing walls.


## High-flow bridge deltas

Intentional remaining differences vs HEC: [`development/pressure_weir_combined_flow_audit.md`](development/pressure_weir_combined_flow_audit.md).

## Linked oracle status

| Scenario | Gate |
|----------|------|
| `conspan_steady_linked` | ±0.015 ft |
| `simple_channel` (open channel) | ±0.005 ft |
| `reach_mild` (open channel) | ±0.03 ft |

Steady HEC-RAS example projects, compared in the Rust suite:

| Project | Agreement |
|---------|-----------|
| Bald Eagle Creek: 178 sections, 10 bridges, average friction slope | 0.003 ft mean, 0.03 ft maximum; every bridge within 0.005 ft |
| Baxter River: 173 sections, 5 bridges, two flows inside the channel | 0.001 ft mean, 0.007 ft maximum |
| Baxter River, flood over three of the roads | 0.02 ft mean, 0.09 ft maximum |
| Example 2, Beaver Creek, 14,000 cfs over the road (plus 0.3x to 2.2x flow sweep across Plans 1 to 4, 60 profiles) | 0.000 to 0.004 ft mean, 0.001 to 0.015 ft maximum across all 60 profiles |
| Bogue Chitto, WSPRO contracted-opening bridge (`br_bog_p01_*`, 0.3x to 2.2x flows, 10 profiles) | 0.004 to 0.009 ft mean, 0.013 to 0.084 ft maximum across all five flows (WSPRO low flow through 1.5x, high-flow energy at 2.2x) |
| Pine Creek, bridge scour (`br_scour_p01_*`, 0.3x to 2.2x flows, 5 profiles including 1.5x sluice pressure and 2.2x sluice + weir) | 0.001 to 0.002 ft mean, 0.002 to 0.006 ft maximum across all five flows |
| Example 9, Putah Creek, mixed flow at a bridge (`putah_creek_mixed_flow`, HEC-RAS 7.0.2 `ex_mix9/MIXFLOW.p01.hdf`, all 20 sections, Class B Momentum) | 0.019 ft mean, 0.068 ft maximum |
| Example 10, stream junction, energy method | within 0.01 ft |
| Example 10, stream junction, momentum method | within 0.015 ft |
| Example 10 with the tributary at 0 to 80 degrees, equal flows, and 400 ft lengths, momentum method (9 runs of HEC-RAS 7.0.2) | within 0.03 ft |
| Example 10 with other flow splits, tributary 34% to 73% of the flow, momentum method (9 runs) | within 0.015 ft |
| Example 10 with a very fast tributary (about 15 ft/s), where momentum has no subcritical balance (2 runs) | within 0.01 ft; both programs change to the energy method, which puts the tributary mouth at critical depth. Read such results with care |
| Example 12, dam with 15 radial gates and an ogee spillway, seven flows | within 0.03 ft; gate flow within 1.2% |
| Example 15, lateral weir with gates, flow taken out of the river | within 0.01 ft; weir and gate flow within 0.2% |
| Baxter River, two lateral weirs (5,279 and 5,513 ft long) | flow over each weir from the levels of HEC-RAS: equal within 0.1%; from own levels: within 6% in the flood |
| Example 1, Critical Creek, steep reach (p01, 12 sections, subcritical) | 0.007 ft mean, 0.037 ft maximum |
| Example 1, Critical Creek, coarse geometry (p01, 12 sections, mixed flow) | 0.009 ft mean, 0.037 ft maximum |
| Example 1, Critical Creek, modified geometry (p02, 63 sections, mixed flow; 13 discharge scales 0.15x to 2.2x) | 0.002 to 0.005 ft mean, within 0.06 ft everywhere on 11 of 13 scales (at 0.5x RS 7.8, 0.35x RS 6.5, and 2.2x RS 5.5 both levels are within HEC-RAS's 0.01 ft tolerance); 1.75x RS 5.5/5.33333 selects the Trial-0-closest of two balanced supercritical roots; 0.9x RS 7.8 crosses the 0.30 ft WSCHECK threshold from a 0.005 ft critical-depth difference at RS 7.6 |
| Wailupe River without bridges (`ex_wail1`, WAILUPE.g01/p01, 3 reaches, 3 profiles, mixed flow with levees) | 0.003 to 0.008 ft mean, 0.008 to 0.029 ft maximum across all 9 reach/profiles |
| Wailupe River with bridges (`ex_wail2`, WAILUPE.g02/p02, 3 reaches, 3 profiles, 3 bridges on lower reach, mixed flow with levees) | upper & Kului Gorge: 0.004 to 0.010 ft mean, 0.024 to 0.036 ft maximum; lower (131 sections, 3 bridges): 0.021 / 0.034 / 0.038 ft mean and 0.193 / 1.149 / 1.191 ft max across profiles 1 to 3 (remaining differences > 0.10 ft come from HEC-RAS stopping within its 0.01 ft tolerance on flat-slope steps, two 0.10 ft WSCHECK threshold-edge crossings at `.931667` and `.475714`, and `STDSTPBR` over-levee root selection at P3 `0.40`) |
| Wailupe River with bridges, five flow scales (`new_w0_5` to `new_w1_5`, 0.5x to 1.5x of WAILUPE.g02/p02, 45 reach/profiles) | upper & Kului Gorge: 0.003 to 0.012 ft mean, 0.013 to 0.053 ft max; lower reach sluice-pressure profiles (`0.5x P3`, `0.75x P1/P2`, `0.9x P1`): 0.015 to 0.017 ft mean, RS `0.12` (above Kalanianaole Hwy Bridge) within 0.004 ft of HEC-RAS 7.0.2; other lower-reach profiles agree away from single-section regime transitions near RS `.49` to `.62` (and a HEC-RAS root jump to 10.90 ft at `1.5x P1` RS `0.12`) |
| HEC mixed flow example (`ex_mixed`, MIXED.g01/p01, 19 sections, 2 profiles) | 0.002 / 0.003 ft mean, 0.005 / 0.008 ft maximum |
| Channel modification, existing (`ex_chan1`, CHANMOD.g01/p01, 12 sections, mixed flow) | 0.009 ft mean, 0.037 ft maximum |
| Channel modification, modified (`ex_chan2`, CHANMOD.g02/p02, 12 sections, mixed flow) | 0.001 ft mean, 0.005 ft maximum |
| Example 9, Putah Creek in HEC-RAS 7.0.2 (`ex_mix9`, MIXFLOW.g01/p01, 20 sections, mixed flow with bridge) | 0.019 ft mean, 0.068 ft maximum vs HEC-RAS 7.0.2 (both keep Class B Momentum `1282.10/1277.81` ft when `BU`/`BD` remain below the `1282.00` ft low chord under High Flow Energy Only; fixture `putah_creek_mixed_flow` updated to all 20 HEC-RAS 7.0.2 sections, replacing older 2-decimal printed Applications Guide values) |
| Example 9, Putah Creek Plan 2 in HEC-RAS 7.0.2 (`ex_mix9b`, MIXFLOW.g02/p02, 20 sections, mixed flow with pressure bridge) | 0.004 ft mean, 0.016 ft maximum vs HEC-RAS 7.0.2 (sluice-gate pressure sets upstream RS `8` at `1284.39` ft while RS `6` keeps the Energy `B_D_S_MX` supercritical exit `1277.95` ft; fixture `putah_creek_mixed_flow_pressure`) |
| Example 9, Putah Creek Plan 2 flow sweep (`new_p2000`, `new_p2600`, `new_p4200`, `new_p6000`, MIXFLOW.g02/p02, 20 sections) | `0.018 / 0.046` ft (`2000` cfs, Class B low flow), `0.004 / 0.016` ft (`2600` cfs, sluice pressure), `0.007 / 0.023` ft (`4200` cfs, sluice + weir), `0.005 / 0.012` ft (`6000` cfs, sluice + weir with tailwater `1281.28 < 1282.0` ft low chord despite over-deck standard-step `BD = 1286.11` ft; RS `8` within `0.005` ft); fixtures `putah_creek_mixed_flow_pressure_2000` through `_6000` |
| Ladder A01, prismatic mild trapezoidal channel (`lad_A01_normal`, `lad_A01_backwater`, `lad_A01_drawdown`, 11 sections, 5 flows 150 to 7000 cfs) | 0.000 to 0.003 ft mean, 0.000 to 0.005 ft maximum across all 15 profiles (within 0.01 ft everywhere, including 0.1x to 2.0x scaled flows) |
| Ladder A00, exact steady section properties on high-end channels (`lad_A00_trapezoid`, `lad_A00_compound`, 11 sections, 6 flows 10 to 50,000 cfs) | 0.0000 ft mean, 0.0001 ft maximum across all 12 profiles (down from 0.017 ft on `lad_A00_compound` P3; A01 also drops to <= 0.0001 ft) |
| Ladder A16, HEC-RAS trial levels and stopping rule (`lad_A16_compound_{default,tight}`, `lad_A16_flat_{default,tight}`, 24 profiles across default 0.01 ft / 20 trials and tight 0.0001 ft / 40 trials) | 0.0000 ft mean, 0.0001 ft maximum across all 24 profiles (reproducing the 0.0160 ft default-vs-tight offset on `lad_A16_flat` P2; removes 26 exemptions in `tests/hecras_examples.rs`) |
| Ladder A02, engine downstream boundaries on mild trapezoid (`lad_A02_normal`, `lad_A02_normal_steep`, `lad_A02_critical`, `lad_A02_known`, 20 profiles 150 to 7000 cfs, plus all 51 earlier ladder profiles solved from `.f01` boundaries) | 0.0000 ft mean, 0.0011 ft maximum across all 20 A02 profiles (0.00002 ft on normal depth, 0.00108 ft on critical/steep-normal, 0.00089 ft on known WS) and <= 0.0004 ft across all 51 A01/A00/A16 profiles |
| Ladder A03, changing mild slopes, uneven reach lengths, and section-to-section varying n (`lad_A03_slope_breaks`, `lad_A03_varying_n`, `lad_A03_combined`, 12 to 15 sections, 15 profiles 150 to 7000 cfs, normal-depth BC) | 0.0000 ft mean, 0.00004 ft maximum across all 15 profiles (within 0.00004 ft everywhere) |
| Ladder A04, contraction and expansion in a narrowing/widening trapezoidal channel (`lad_A04_c01_e03`, `lad_A04_c03_e05`, `lad_A04_c00_e00`, `lad_A04_varying_ce`, 13 sections, 20 profiles 200 to 6000 cfs, normal-depth BC) | 0.0000 ft mean, 0.00002 ft maximum across all 20 profiles (up to 2.07 ft C&E loss; within 0.00002 ft everywhere) |
| Ladder A05, compound sections with distinct overbank n and unequal L/Ch/R reach lengths (`lad_A05_meander`, `lad_A05_asymmetric`, `lad_A05_drawdown_vary`, `lad_A05_rect_banks`, 11 sections, 24 profiles 100 to 20,000 cfs, normal-depth BC) | 0.0000 ft mean, 0.0004 ft maximum across all 24 profiles (vertical right-bank wall fix reduced `lad_A05_rect_banks` from 0.847 ft to 0.00005 ft; `CRIT_PAR` flow-based bank-height floor reduced `lad_A05_drawdown_vary` P6 from 0.0039 ft to 0.00006 ft and Q = 24,300 cfs RS 400 from -0.012 ft to +0.0004 ft) |
| Ladder A06, n changing inside the channel and overbanks (`lad_A06_overbank_n`, `lad_A06_chan_steep_comp`, `lad_A06_chan_flat_subdiv`, `lad_A06_threshold_mixed`, `lad_A06_curbs_and_pure`, 11 to 12 sections, 30 profiles 60 to 22,000 cfs, normal-depth BC) | 0.0000 ft mean, 0.00008 ft maximum across all 30 profiles (composite n on steep banks < 5H:1V, subdivided channel >= 5H:1V, multi-n overbanks on/off vertices, vertical curbs, pure channels, and overbank swales all match within 0.00008 ft and 0.0031% conveyance) |
| Ladder A07, friction slope methods on A05 compound channels (`lad_A07_avg_conv`, `lad_A07_avg_sf`, `lad_A07_geom`, `lad_A07_harm`, `lad_A07_auto`, `lad_A07_auto_backwater`, 11 sections, 36 profiles 100 to 18,000 cfs, normal-depth BC) | 0.0000 ft mean, 0.00035 ft maximum across all 36 profiles (methods differ by up to 1.146 ft; added HEC-RAS program-selected rule `friction_slope_method = 4`, cutting `lad_A07_auto` from 0.1153 ft to 0.00018 ft) |
| Ladder A08, ineffective flow areas (`lad_A08_normal_nonperm`, `lad_A08_normal_perm`, `lad_A08_blocks_nonperm`, `lad_A08_blocks_perm_mixed`, 11 sections, 28 profiles 300 to 20,000 cfs including trigger-crossing flows, normal-depth BC) | 0.0000 ft mean, 0.006 ft maximum across all 28 tight-tolerance profiles (0.001 ft max on 26 of 28) and 109 of 112 dense trigger-sweep profiles <= 0.006 ft (branch-locked `STDSTPBR` selecting minimum main-channel velocity-head change `|V_ch^2/(2g) - V_ch_dn^2/(2g)|` with top-branch residual tiebreak, plus `CRIT_SEC` `max(z_LB, z_RB)` and `0.20 * h_zone` split grid fixing `new_w1_2` P7 from 0.083/1.915 to 0.021/1.538 ft) |
| Ladder A09, levees and blocked obstructions (`lad_A09_levees_both`, `lad_A09_levees_low_ground`, `lad_A09_blocked_single`, `lad_A09_blocked_multi`, 11 sections, 27 profiles 300 to 22,000 cfs, normal-depth BC) | 0.000 to 0.001 ft mean, 0.0049 ft maximum across all 27 profiles (blocked-obstruction vertical side walls and physical vertical levee wall faces in WP, `CRIT_SEC` 1.0 ft multi-minimum energy margin, unconfined overtopped levee branches in subcritical/supercritical `STDSTPBR`, and Phase 2 subcritical flat-residual probe; also improves `ex_wail2` P3 from 0.017/0.928 to 0.004/0.125 ft, `new_w0_68` P3 to 0.002/0.026 ft, `new_w0_9` P3 from 0.207/4.580 to 0.020/1.340 ft, and `new_w1_5` P1 from 0.315/3.586 to 0.131/1.514 ft) |
| Ladder A10, natural irregular sections (`lad_A10_uneven`, `lad_A10_divided`, `lad_A10_overtopped`, `lad_A10_many_points`, 11 sections up to 495 points/XS, 27 profiles 120 to 50,000 cfs, normal-depth BC) | 0.0000 to 0.0019 ft mean, 0.0029 ft maximum across all 27 profiles (0.00006 ft max across all 21 profiles of `uneven`, `divided`, and `overtopped`, and <= 0.0017 ft across 28 scaled profiles 0.35x to 2.0x up to 100,000 cfs; matching HEC-RAS `STRWSE` overtopped upper-bracket expansion `hi = w_crit + 2^k * (w_crit - y_min)` cut `lad_A10_overtopped` RS 0 error from 0.0088 ft at 50,000 cfs / 0.017 ft at 100,000 cfs to <= 0.00017 ft) |
| Ladder A11, flow changes along the reach on A05 compound overbanks and coefficients (`lad_A11_increasing`, `lad_A11_decreasing`, `lad_A11_mixed_ce`, `lad_A11_auto_sf`, 11 sections, two flow changes per reach, 24 profiles 100 to 45,000 cfs, normal-depth BC) | 0.0000 to 0.0010 ft mean, 0.0042 ft maximum across all 24 profiles (<= 0.00004 ft on `increasing`/`decreasing`, 0.0024 ft on `mixed_ce`, 0.0042 ft on `auto_sf` critical-depth fallback; <= 0.0042 ft across 72 scaled profiles 0.35x to 1.45x and all five friction slope methods) |
| Ladder A12, critical depth on rectangular, trapezoidal, and compound sections including two energy minima (`lad_A12_rectangular`, `lad_A12_trapezoidal`, `lad_A12_compound`, `lad_A12_two_minima_sec`, and 8 clean 1-profile `Parabolic` cases across all 4 geometries; 11 sections, 34 profiles 50 to 20,000 cfs at `z_down = 10 ft`, steep normal-depth BC forcing critical depth) | 0.0000 to 0.005 ft mean, <= 0.01 ft maximum across all 34 base profiles (374/374 XS) and all 102 unseen scaled profiles (0.62x, 0.77x, 1.27x); adds HEC-RAS Secant Critical Depth (`critical_depth_method = 2`, 40/40 slice grid, 1.0 ft multi-minimum energy margin), `CRIT_PAR` `0.2 * bank_height` carried-depth floor, `start_depth <= 1.0 ft` section-midpoint seed, and `HV > 15 ft` `CRIT_PAR -> CRIT_SEC` fallback |
| Ladder A13, supercritical flow on steep prismatic, slope-break/C&E, and asymmetric compound channels (`lad_A13_known_ws`, `lad_A13_normal_and_crit_bc`, `lad_A13_slope_and_ce`, `lad_A13_compound_steep`, 11 sections, 24 profiles 200 to 20,000 cfs, upstream Known WS S2/S3, Normal Depth, and Critical Depth BCs) | 0.0000 to 0.0005 ft mean, <= 0.001 ft maximum across all 24 base profiles (264/264 XS) and all 72 unseen scaled profiles; adds `step_reach_to` so supercritical and reversed-subcritical steps read C&E coefficients from the computed section (`xs2`), cutting `lad_A13_slope_and_ce` from 0.106 ft to <= 0.001 ft |
| Ladder A14, mixed flow with hydraulic jumps on mild-steep-mild reaches (`lad_A14_trapezoid_jump` free S3 jump on lower mild reach, `lad_A14_compound_jump` wet-overbank jumps, `lad_A14_double_chute` two jumps with `MIX_NEXT` restart, `lad_A14_width_and_ce_jump` varying width/C&E and backwater tailwater; 19 to 25 sections, 22 profiles 200 to 12,000 cfs at `z_down = 0 ft`, `EG < 32 ft`) | 0.000 to 0.001 ft mean, <= 0.005 ft maximum across all 22 base profiles (460/460 XS) and <= 0.01 ft across all 66 unseen scaled profiles (0.62x, 0.77x, 1.27x) and all 360 earlier Stage A profiles (382/382 Stage A profiles pass, completing Stage A open-channel parity) |
| Ladder B01, bridge opening without piers, low flow, energy method on A05 compound channel (`lad_B01_channel_opening`, `lad_B01_wide_opening`, `lad_B01_tight_throat`, 10 sections + 4-section bridge with high deck, 18 profiles 150 to 18,000 cfs, Class A & Class B low flow) | 0.0000 ft mean, <= 0.001 ft maximum across all 18 base profiles (180/180 XS) and <= 0.01 ft across all 54 unseen scaled profiles (0.62x, 0.77x, 1.27x) and all 382 earlier Stage A profiles |
| Ladder B02, same A05 bridge with one constant-width pier, low flow, energy method (`lad_B02_center_pier`, `lad_B02_offset_wide_pier`, `lad_B02_heavy_pier`, 10 sections + 4-section bridge with 4 to 8 ft pier, 18 profiles 150 to 18,000 cfs) | 0.0000 ft mean, <= 0.001 ft maximum across all 18 base profiles (180/180 XS) and <= 0.01 ft across all 54 unseen scaled profiles and 400 earlier profiles; fixes `LowFlowChoice::Energy` Class B momentum handoff (`B_D_M`) and evaluates pier drag area `A_p` at upstream WSEL `w2` (HEC-RAS Ch. 5 Eq. 5-7), cutting `lad_B02_*` from 0.845 ft to <= 0.001 ft and improving mixed-flow examples from 52/113 to 53/113 |
| Ladder B03, one pier, momentum method with and without added friction and weight, drag coefficients 1.2 and 2.0 (`lad_B03_mom_cd20_fw`, `lad_B03_mom_cd12_fw`, `lad_B03_mom_cd20_nofw`, `lad_B03_mom_cd12_nowt`, 10 sections + 4-section bridge, 24 profiles 150 to 10,000 cfs) | 0.0000 ft mean, <= 0.001 ft maximum across all 24 base profiles (240/240 XS) and <= 0.01 ft across all 72 unseen scaled profiles and 418 earlier profiles; adds `bridge_momentum_add_friction` (`Bridge Culvert` field 1 `Add Friction`), cutting `lad_B03_mom_cd20_nofw` from 1.006 ft to <= 0.001 ft |
| Ladder B04, one pier, Yarnell method across pier shape coefficients K = 0.90, 1.05, and 1.25 (`lad_B04_yarnell_k090`, `lad_B04_yarnell_k125`, `lad_B04_yarnell_wide_k105`, 10 sections + 4-section bridge, 15 profiles 150 to 9,000 cfs) | 0.0000 ft mean, <= 0.001 ft maximum across all 15 base profiles (150/150 XS) and <= 0.01 ft across all 45 unseen scaled profiles and 442 earlier profiles; fixes Yarnell Eq. 5-8 `omega = alpha * V^2 / (2g * (A / T))` (hydraulic depth and velocity head) and adds Class B Momentum handoff under `LowFlowChoice::Yarnell`, cutting `lad_B04_*` from 0.101 ft (0.598 ft unseen) to <= 0.001 ft |
| Ladder B05, highest energy of Energy, Momentum, and Yarnell selected together (`lad_B05_highest_std`, `lad_B05_highest_mom_wins`, `lad_B05_highest_yarn_wins`, 10 sections + 4-section bridge, 18 profiles 150 to 16,000 cfs exercising Energy, Class A Momentum, Class B Momentum, and Yarnell winners) | 0.0000 ft mean, <= 0.001 ft maximum across all 18 base profiles (180/180 XS) and <= 0.01 ft across all 54 unseen scaled profiles and 457 earlier profiles |
| Ladder B06, several piers with width changing with height, piers in both overbanks, and different upstream/downstream stations (`lad_B06_stepped_piers`, `lad_B06_overbank_piers`, `lad_B06_shifted_stations`, 3 to 5 piers per bridge, 18 profiles 150 to 18,000 cfs) | 0.0000 ft mean, <= 0.001 ft maximum across all 18 base profiles (180/180 XS) and <= 0.01 ft across all 54 unseen scaled profiles and 475 earlier profiles |
| Ladder B07, left and right sloping abutments (symmetric, asymmetric/benched, and bank-toe Momentum) with constant and stepped piers (`lad_B07_sloping_energy`, `lad_B07_sloping_highest`, `lad_B07_sloping_narrow`, 18 profiles 150 to 15,000 cfs) | 0.0000 ft mean, <= 0.002 ft maximum across all 18 base profiles (180/180 XS) and <= 0.01 ft across all 54 unseen scaled profiles and 493 earlier profiles; integrates non-increasing pier profiles directly against sloping ground (`FacePier::as_obstructions`, cutting `lad_B07_sloping_energy` from 0.012 ft to 0.000 ft) and enforces HEC-RAS's 3-step `B_D_END` momentum energy-monotonicity fallback (`0.03 ft` step tolerance) plus encroaching abutment channel bed-weight terms (cutting `lad_B07_sloping_narrow` from 2.576 ft to 0.000 ft) |
| Ladder B08, Class B (narrow subcritical/mixed opening passing through critical depth) and Class C (steep supercritical Energy and Momentum with pier) bridge low flow (`lad_B08_class_b_subcrit`, `lad_B08_class_b_mixed`, `lad_B08_class_c_energy`, `lad_B08_class_c_momentum`, 20 profiles 200 to 7,000 cfs) | 0.000 to 0.002 ft mean, <= 0.006 ft maximum across all 20 base profiles (200/200 XS) and <= 0.01 ft across all 60 unseen scaled profiles and 511 earlier profiles; adds mixed-flow `B_D_M` direct `Bu = crit` when `Bd` hits critical, `B_D_S_MX` `MIX_CHCK` at `BD` plus energy-gain fallback to `B_STDSTP`, physical bottom-up supercritical energy-step root scan + `0.10 ft` `WSCHECK` minimum-error acceptance, and Class C Momentum upstream-WSEL pier drag area `A_p(w1)` + `mom.max(eng)` Highest Energy selection |
| Ladder B09, pressure flow — sluice gate (FHWA Figure 5-5 curve) and full submerged orifice with pier, triggered from upstream energy grade line vs water surface elevation (`lad_B09_sluice_eg`, `lad_B09_sluice_ws`, `lad_B09_orifice_eg`, `lad_B09_orifice_ws`, 20 profiles 400 to 5,500 cfs, +0.575 ft EG-vs-WSEL separation at 1,250 cfs) | 0.0000 ft mean, <= 0.002 ft maximum across all 20 base profiles (200/200 XS) and <= 0.01 ft across all 60 unseen scaled profiles and 531 earlier profiles; refines `sluice_coeff` knots across `Y3/Z = 1.05..1.10` to match HEC-RAS 7.0.2 `B_PR_SL` (cutting `lad_B09_sluice_eg` P2 from +0.029 ft to <= 0.002 ft) |
| Ladder B10, pressure and weir flow — level road and sagging multi-segment road with pier across low and high tailwater submergence (`lad_B10_level_free`, `lad_B10_level_submerged`, `lad_B10_sagging_free`, `lad_B10_sagging_submerged`, 20 profiles 1,500 to 14,000 cfs) | 0.0000 ft mean, <= 0.002 ft maximum across all 20 base profiles (200/200 XS) and <= 0.01 ft across all 60 unseen scaled profiles and 551 earlier profiles; matches HEC-RAS `B_WEIR` midpoint-head free-weir integration (`C * L * H_mid^1.5` per wetted segment, matching 551.21 cfs exactly and cutting `lad_B10_sagging_submerged` P1 from -0.011 ft to <= 0.001 ft) |
| Ladder B11, high flow by the energy method with submerged deck (`lad_B11_level_deck_energy`, `lad_B11_pier_and_abutments_energy`, `lad_B11_sagging_deck_energy`, 15 profiles 500 to 14,000 cfs across level deck, two piers with sloping abutments, and backwater sagging deck) | 0.0000 ft mean, <= 0.001 ft maximum across all 15 base profiles (150/150 XS) and <= 0.01 ft across all 45 unseen scaled profiles and 571 earlier profiles (also improving mixed-flow examples from 52/113 to 53/113); adds pressurized closed-band under-deck root check in `energy_step_flow`, splits overbank conveyance sub-parts across under-deck opening boundaries, assigns left/right vertical abutment walls to their owning conveyance part (`exposed_wall_sides`), and mirrors `STDSTPBR`'s `std_step_tol` residual tiebreak |
| Ladder B12, WSPRO contracted-opening low flow across all four Matthai abutment types, with and without piers (`lad_B12_wspro_type1_nopier`, `lad_B12_wspro_type2_piers`, `lad_B12_wspro_type3_sloping` with pile bent, `lad_B12_wspro_type4_wingwall` 45° with continuous piers; 20 profiles 300 to 2,300 cfs) | 0.000 to 0.002 ft mean, <= 0.008 ft maximum across all 20 base profiles (200/200 XS), 60/60 unseen scaled profiles (0.62x, 0.77x, 1.27x), and 586/586 earlier profiles; adds Type 1 Froude factor `k_F = 0.90 + 0.20*Fr(Sec 3)`, Type 2 depth factor `k_y` (Table D-7), Type 4 wingwall angle factor `k_theta` (Table D-16), `bridge_wspro_abutment_widths` / `bridge_wspro_wingwall_angles`, exact wetted opening width `b` and split-panel approach contraction `m`, and corrects the Schneider (1977) approach contraction parabola `x_p = y^2/b - b/4` with subdivided overbank `cum_k` |
| Ladder B13, skewed bridge — 20° deck skew low flow, 30° deck skew sagging-road pressure+weir overtopping, 15° pier skew momentum+energy, and combined 20° deck + two 10° skewed piers (`lad_B13_deck_skew_20_energy`, `lad_B13_deck_skew_30_highflow`, `lad_B13_pier_skew_15_momentum`, `lad_B13_combined_skew`; 20 profiles 300 to 14,000 cfs) | 0.000 to 0.002 ft mean, <= 0.003 ft maximum across all 20 base profiles (200/200 XS), 60/60 unseen scaled profiles (0.62x, 0.77x, 1.27x), and 606/606 earlier profiles (completing Stage B bridge parity: 13/13 steps, 626/626 base profiles <= 0.01 ft); implements HEC-RAS Ch. 5 deck (`cos(theta_d)` station projection) and per-pier (`w*cos(theta_p) + L*sin(theta_p)`) skew in `four_section_bridge` (`bridge_pier_skew_angles`), removes `.g01` skew double-projection in `compare_steady_project.py`, and fixes `integrate()` in `four_section.rs` so water-to-water ineffective flow boundaries never add phantom solid vertical wetted-perimeter walls |
| Audit H-4, HEC-RAS factory default tolerances (`Std Step Tol = 0.01 ft`, `Critical Tol = 0.01 ft`, `20` trials) across 30 representative Stage A & B models (`170` profiles, including deep normal depth `y_n = 25.5` to `34.8 ft`) | `169/170` profiles within `0.0080 ft` (deep normal depth `0.0000 ft` max); on `lad_deftol_A13_slope_and_ce` P3 (`Q = 1800 cfs`) RS `720`, the exact tight-tolerance (`0.0001 ft`) root in both engines is `30.4396 ft`, STREAM-1D stops at `30.4408 ft` (`+0.0012 ft` vs exact), while HEC-RAS at default `0.01 ft` tolerance stops early at iteration 9 (`30.4304 ft`, `-0.0092 ft` vs exact; diff `0.0104 ft`) — documented known HEC-RAS early-stop difference (Option A: secant stopping rule unchanged, gated against tight-tol exact root) |

Unsteady HEC-RAS example projects, all sections and hours. The volume error is 0.0000%:

| Project | Highest levels | All levels | Highest flow |
|---------|----------------|------------|--------------|
| Beaver Creek: 57 sections, bridge with pressure and weir flow | 0.04 ft mean, 0.09 ft maximum | 0.06 ft mean | within 0.1% |
| Beaver Creek with culverts | 0.06 ft mean, 0.19 ft maximum | 0.09 ft mean | equal |
| Fall River and Butte Creek: junction and bridge | 0.14 ft mean, 0.24 ft maximum | 0.13 ft mean | within 0.1% |
| Mixed flow: 153 sections | 0.06 ft mean | 0.18 ft mean | |
| Bald Eagle Creek above its dam: 76 sections, bridge, 149 h | 0.02 ft mean, 0.18 ft maximum | 0.02 ft mean | 0.5% mean |
| Bald Eagle Creek below its dam: 102 sections, 9 bridges | 0.30 ft mean, 2.7 ft maximum | 0.09 ft mean | 1.5% mean |

The dam's gates move during the flood, which STREAM-1D does not model, so both parts use the HEC-RAS level or flow at the dam. The 2.7 ft arise at one bridge (river station 36713): STREAM-1D goes over to pressure and weir flow at the peak, with 570.5 ft upstream, and HEC-RAS does not. Its curves for that bridge end at 570 ft (`BC HTab HWMax`), which is the likely reason; the stored curves are not available to confirm it.

Much of the difference comes from HEC-RAS's own lookup tables, which have rows 0.65 to 1 ft apart here: with the same spacing (`table_increment`), STREAM-1D gives nearly the same levels away from structures. Where a bridge changes from low flow to pressure flow, the level jumps; HEC-RAS spreads that jump over the spacing of its bridge curves, so levels there can differ by 1.6 ft for some minutes.

To compare another project: `python verification/oracle/compare_unsteady_project.py project.p01`.

Known differences:

- At a section with two critical depths, the two programs can choose different ones.
- Weir flow over a submerged road comes out 2 to 5% higher than in HEC-RAS (0.03 to 0.06 ft lower upstream at Baxter River).
- HEC-RAS reads the submergence of an ogee crest from a chart (EM 1110-2-1603, plate 3-5). The engine uses a formula that was fitted to Example 12.
- In the Baxter River flood, the levels that HEC-RAS stores at 25928 miss its own energy balance by 0.07 ft; most of the 0.09 ft maximum comes from there.
- At Napa Creek 0.3x flow (`br_napa_p01_0_3` / `br_napa_p02_0_3`, RS 1383, `-0.257` ft), HEC-RAS `B_M_ITR2` stops within its 0.1% momentum tolerance at bridges `1218.5` (`13.23` vs exact `13.235` ft) and `1350` (`13.34` vs exact `13.346` ft), creating a `-0.0001` to `-0.0014` ft energy dip that trips `B_D_M`'s retry with bed weight disabled. At all higher flows (0.45x to 2.2x) HEC-RAS keeps bed weight on and both engines agree within 0.003 to 0.016 ft mean.
- At Wailupe bridge `.595` in supercritical flow (`new_w0_75` P3, `new_w0_82` P3, `new_w0_9` P3, `new_w1_2` P2, `new_w1_5` P1), after `B_D_SUP` computes a supercritical level at `.59*` (`32.68` to `33.15` ft), HEC-RAS 7.0.2 is observed to leave `.59*` at its subcritical-pass level (`34.12` to `34.60` ft) and step on to `.58*` from the subcritical-pass energy (next section `EG + HL = 35.44` to `35.96` ft) rather than from the level it just computed in `B_D_SUP`. STREAM-1D continues from the supercritical level computed through the bridge.

To compare any solved steady HEC-RAS project: `python verification/oracle/compare_steady_project.py project.g01 project.p01.hdf`.

Permanent ineffective areas follow the HEC-RAS manual ("water is allowed to go over top of the ineffective flow area"). The manual gives no formula for the wetted perimeter of that upper water; STREAM-1D uses the ground below it. No HEC-RAS example covers this case.

See [`verification/oracle/README.md`](../verification/oracle/README.md).

## Practical guidance

- Supply reach geometry as `cross_sections` arrays; map HEC projects in the host app or oracle mappers.
- Set `densify_reach_modifier_policy: 1` when reach ineffective flow must apply on `max_spacing` interior nodes ([`equations.md`](reference/equations.md) §H1).

Host architecture: [`development/tech_spec.md`](development/tech_spec.md).
