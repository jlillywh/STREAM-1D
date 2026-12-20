# From the simplest channel up: STREAM-1D against HEC-RAS

Made-up models, one new feature per step. A step passes when every section of every profile is within
0.01 ft of HEC-RAS 7.0.2, at the flows of the model and at other flows tried afterwards, and all earlier steps still
pass. Stage A has to pass in order. In the later stages a failed step holds up the rest of its own stage only.

## A. Open channel
- [x] A01 | Trapezoidal channel, mild slope | Prismatic, 11 sections, one n, equal spacing. Cases: downstream level at normal depth, above it (backwater) and below it (drawdown).
- [x] A00 | Exact section properties in steady flow | HEC-RAS computes area, wetted perimeter, conveyance, top width, velocity coefficient and the rest from the ground points at the trial level; we interpolate a table. Compute them exactly wherever the steady solver uses a level (water level, critical depth, specific force, bridges, culvert and weir sections), instead of refining the table; the A01 report found 0.00003 ft that way. Unsteady flow keeps its tables. Models: the A01 channel and a compound section, both with few ground points and high ends, from very low to very high flow. Jason's rule is the same method as HEC-RAS, so an old limit that only held because of the table does not count against this: the limit 0.07 ft at Wailupe g02_wailupe_lower_p1 RS 1.04 may go to 0.08 ft, with a comment giving the reason, and no other limit may be changed. Report the run time of the largest example before and after; keep it within 3 times.
- [x] A16 | Trial levels and stopping rule of HEC-RAS | With exact properties, what is left in the examples is often where HEC-RAS stops: it accepts a trial level when the computed one is within the water surface tolerance (0.01 ft by default) or keeps the best of 20 trials, while we solve to the balance. Use its own sequence of trial levels (STDSTPBR, WSCHECK, CRIT_PAR and CRIT_SEC in the level-6 logs; first level, 70% step, then secant) and its tolerances and trial limit as inputs with HEC-RAS's defaults, and report the same level it reports. The comparison tool passes on the plan's tolerances. Models: the A00 compound channel and one with flat residuals (low flow over wide overbanks), each with HEC-RAS's default tolerances and with the tight ones. The limits in tests/hecras_examples.rs that say HEC-RAS stops within 0.01 ft should come down; list them before and after.
- [x] A02 | The engine's own downstream boundary | Same channel; normal depth (friction slope), critical depth and known level computed by the engine instead of taken from the HEC-RAS results.
- [x] A03 | Changing slope and spacing | Breaks in slope (all mild), uneven reach lengths, n different from section to section, channel width constant.
- [x] A04 | Contraction and expansion | Width narrows and widens; loss coefficients 0.1/0.3, 0.3/0.5 and 0.
- [x] A05 | Overbanks | Compound section, n of the overbanks different from the channel, left, channel and right reach lengths different.
- [x] A06 | n changing inside the channel and the overbanks | Several n values, including inside the banks with steep side slopes (composite n of HEC-RAS).
- [x] A07 | Friction slope methods | Average conveyance, average friction slope, geometric mean, harmonic mean, and the program's own choice, on the A05 channel.
- [x] A08 | Ineffective areas | Normal and block form, permanent and not, flow levels below and above the trigger.
- [x] A09 | Levees and blocked obstructions | Left and right levee, water below and above them; single and multiple blocks.
- [x] A10 | Natural irregular sections | Uneven ground, high spots that divide the flow, sections overtopped at the ends, many points.
- [x] A11 | Flow change along the reach | Two flow changes, with the coefficients and overbanks of A05.
- [x] A12 | Critical depth | Critical depth itself on rectangular, trapezoidal and compound sections, including two energy minima.
- [ ] A13 | Supercritical flow | Steep slope, supercritical regime, upstream level given.
- [ ] A14 | Mixed flow with a hydraulic jump | Mild to steep to mild; mixed regime; jump between sections.

## B. Bridges (subcritical, on the A05 channel, unless the step says otherwise)
- [ ] B01 | Opening without piers, low flow, energy method | Deck high above the water.
- [ ] B02 | One pier, energy method | The same bridge with a single pier of constant width.
- [ ] B03 | One pier, momentum method | With and without added friction and weight; drag coefficients 1.2 and 2.0.
- [ ] B04 | One pier, Yarnell method | Two pier shape coefficients.
- [ ] B05 | Highest energy of the methods | Energy, momentum and Yarnell selected together.
- [ ] B06 | Several piers | Width changing with height, piers in the overbank, different stations up and downstream.
- [ ] B07 | Sloping abutments | Left and right, with piers.
- [ ] B08 | Class B and C flow | Narrow opening that goes through critical depth; steep channel.
- [ ] B09 | Pressure flow | Sluice and full orifice; started from the energy level and from the water surface.
- [ ] B10 | Pressure and weir flow | Level and sagging road, low and high submergence.
- [ ] B11 | High flow by the energy method | Deck under water.
- [ ] B12 | WSPRO | The abutment types, with and without piers.
- [ ] B13 | Skewed bridge | Deck and pier skew.

## C. Culverts
- [ ] C01 | One circular pipe, outlet control | Full and partly full.
- [ ] C02 | One circular pipe, inlet control | Low and high headwater.
- [ ] C03 | Box culvert | Inlet and outlet control, two entrance types.
- [ ] C04 | Several barrels and sizes | Flow divided between them.
- [ ] C05 | Road overtopping | Culvert and weir flow together.
- [ ] C06 | Other shapes | Arch, pipe arch, ellipse; only those the engine supports.

## D. Inline and lateral structures
- [ ] D01 | Inline weir | Broad crested and ogee, free and submerged.
- [ ] D02 | Inline gates | Sluice and radial, free, partly and fully submerged; one and more openings.
- [ ] D03 | Lateral weir | Water level and energy as the head; flow leaving the river.

## E. Junctions
- [ ] E01 | Two streams join, energy method | Equal and unequal flows.
- [ ] E02 | Two streams join, momentum method | Angles 0, 30 and 60 degrees.

## F. Back to HEC-RAS's own examples
- [ ] F01 | Bridge examples | Every profile of the bridge sweep over 0.01 ft (Beaver Creek, Bogue Chitto, Napa, Pine Creek).
- [ ] F02 | Critical Creek and the mixed flow examples | Every profile over 0.01 ft.
- [ ] F03 | Wailupe | Every profile over 0.01 ft, largest first.
