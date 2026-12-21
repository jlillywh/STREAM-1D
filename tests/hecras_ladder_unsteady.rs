//! Stage G unsteady-flow parity ladder against HEC-RAS 7.0.2.
//!
//! Every step compares STREAM-1D `try_solve_unsteady` against exact HEC-RAS 7.0.2
//! `.p01.hdf` output across all sections and output times (<= 0.01 ft WSEL,
//! <= 0.5% peak flow, <= 0.01% volume error).

use stream1d::geometry::{CrossSection, IneffectiveBlock, IneffectiveFlowAreas};
use stream1d::solvers::{
    try_solve_unsteady, GateGroup, Hydrograph, LateralInflow, LateralStructure, SteadyInputs,
    StorageArea, Tributary, UnsteadyInputs,
};
use stream1d::utils::UnitSystem;

const WSEL_LIMIT_FT: f64 = 0.01;
const PEAK_Q_LIMIT_PCT: f64 = 0.5;
const VOL_ERR_LIMIT_PCT: f64 = 0.01;

fn trap_channel(
    n_xs: usize,
    dx: f64,
    slope: f64,
    z_down: f64,
    bottom_w: f64,
    side: f64,
    height: f64,
    n_val: f64,
) -> SteadyInputs {
    let mut reach = SteadyInputs::default();
    let lb = side * height;
    let rb = lb + bottom_w;
    reach.cross_sections = (0..n_xs)
        .map(|idx| {
            let dist_dn = (n_xs - 1 - idx) as f64 * dx;
            let bed = z_down + dist_dn * slope;
            CrossSection {
                station: dist_dn,
                x: vec![0.0, lb, rb, rb + lb],
                y: vec![bed + height, bed, bed, bed + height],
                n_stations: vec![0.0, lb, rb],
                n_values: vec![n_val, n_val, n_val],
                is_overbank: Some(vec![true, false, false, true]),
                unit_system: UnitSystem::USCustomary,
                ..Default::default()
            }
        })
        .collect();
    reach.coeff_contraction = Some(0.0);
    reach.coeff_expansion = Some(0.0);
    reach
}

fn raised_cosine_hydrograph(
    kind: i32,
    base: f64,
    peak: f64,
    hours: usize,
    t_start: usize,
    t_end: usize,
) -> Hydrograph {
    let times: Vec<f64> = (0..=hours).map(|h| h as f64 * 3600.0).collect();
    let values: Vec<f64> = (0..=hours)
        .map(|h| {
            let v = if h >= t_start && h <= t_end {
                base + (peak - base)
                    * 0.5
                    * (1.0 - (2.0 * std::f64::consts::PI * (h - t_start) as f64 / (t_end - t_start) as f64).cos())
            } else {
                base
            };
            (v * 100.0).round() / 100.0
        })
        .collect();
    Hydrograph { kind, times, values }
}

fn assert_unsteady_parity(
    label: &str,
    inputs: &UnsteadyInputs,
    expected_wsel: &[(usize, &[f64])],
    expected_peak_q: &[f64],
) {
    assert_unsteady_parity_multi(label, inputs, &[(0, expected_wsel, expected_peak_q)]);
}

fn assert_unsteady_parity_multi(
    label: &str,
    inputs: &UnsteadyInputs,
    expected_reaches: &[(usize, &[(usize, &[f64])], &[f64])],
) {
    let res = try_solve_unsteady(inputs).expect("valid unsteady inputs");
    assert!(res.completed, "{label}: did not complete: {:?}", res.warnings);
    assert!(
        res.volume_error_percent.abs() <= VOL_ERR_LIMIT_PCT,
        "{label}: volume error {:.5}% exceeds {VOL_ERR_LIMIT_PCT}%",
        res.volume_error_percent
    );
    for &(reach_idx, expected_wsel, expected_peak_q) in expected_reaches {
        let reach = &res.reaches[reach_idx];
        let mut max_dz = 0.0f64;
        let mut worst = String::new();
        for &(hour, hec_ws) in expected_wsel {
            let got = &reach.wsel[hour];
            assert_eq!(got.len(), hec_ws.len(), "{label} reach {reach_idx}: section count mismatch at hour {hour}");
            for (i, (&s, &h)) in got.iter().zip(hec_ws.iter()).enumerate() {
                let d = (s - h).abs();
                if d > max_dz {
                    max_dz = d;
                    worst = format!("r={reach_idx} h={hour} xs={i} stream={s:.4} hec={h:.4} dz={:+.4}", s - h);
                }
            }
        }
        assert!(
            max_dz <= WSEL_LIMIT_FT,
            "{label}: max |dz| = {max_dz:.4} ft > {WSEL_LIMIT_FT} ft ({worst})"
        );
        for (i, &hec_q) in expected_peak_q.iter().enumerate() {
            let got_q = reach.flow.iter().map(|row| row[i].abs()).fold(0.0f64, f64::max);
            let pct = ((got_q / hec_q) - 1.0).abs() * 100.0;
            assert!(
                pct <= PEAK_Q_LIMIT_PCT,
                "{label} reach {reach_idx}: xs={i} peak Q {got_q:.2} vs HEC-RAS {hec_q:.2} ({pct:.3}% > {PEAK_Q_LIMIT_PCT}%)"
            );
        }
    }
}

#[test]
fn ladder_g01_open_channel_flood_wave() {
    let mut base_reach = trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030);
    base_reach.downstream_bc_type = Some(2);
    base_reach.downstream_bc_slope = Some(0.0005);
    base_reach.friction_slope_method = Some(0);

    let q_wave = raised_cosine_hydrograph(0, 500.0, 4000.0, 24, 2, 14);
    let z_wave = raised_cosine_hydrograph(1, 16.50, 24.50, 24, 2, 14);

    // 1. lad_G01_flood_theta1 (theta=1.0, avg friction slope)
    let g01_t1 = UnsteadyInputs {
        reach: base_reach.clone(),
        time_step: 120.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_wave.clone()],
        theta: Some(1.0),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G01_flood_theta1",
        &g01_t1,
        &[
            (0, &[16.5056, 16.2556, 16.0055, 15.7555, 15.5055, 15.2555, 15.0054, 14.7554, 14.5053, 14.2552, 14.0051]),
            (4, &[19.2483, 18.9605, 18.6743, 18.3903, 18.1089, 17.8307, 17.5564, 17.2867, 17.0226, 16.7649, 16.5147]),
            (8, &[24.8276, 24.5737, 24.3200, 24.0668, 23.8139, 23.5615, 23.3095, 23.0581, 22.8072, 22.5569, 22.3073]),
            (12, &[19.8762, 19.6660, 19.4529, 19.2367, 19.0171, 18.7938, 18.5663, 18.3341, 18.0967, 17.8532, 17.6029]),
            (16, &[16.5055, 16.2555, 16.0055, 15.7555, 15.5055, 15.2556, 15.0056, 14.7556, 14.5056, 14.2556, 14.0056]),
            (24, &[16.5053, 16.2553, 16.0053, 15.7553, 15.5053, 15.2553, 15.0053, 14.7553, 14.5053, 14.2553, 14.0053]),
        ],
        &[4000.00, 3995.26, 3990.52, 3985.77, 3981.01, 3976.26, 3971.49, 3966.73, 3961.96, 3957.19, 3952.42],
    );

    // 2. lad_G01_flood_theta06 (theta=0.6, avg friction slope)
    let g01_t06 = UnsteadyInputs { theta: Some(0.6), ..g01_t1.clone() };
    assert_unsteady_parity(
        "lad_G01_flood_theta06",
        &g01_t06,
        &[
            (0, &[16.5056, 16.2556, 16.0055, 15.7555, 15.5055, 15.2555, 15.0054, 14.7554, 14.5053, 14.2552, 14.0051]),
            (4, &[19.2487, 18.9609, 18.6748, 18.3907, 18.1093, 17.8312, 17.5569, 17.2872, 17.0230, 16.7653, 16.5151]),
            (8, &[24.8279, 24.5739, 24.3203, 24.0671, 23.8142, 23.5618, 23.3098, 23.0584, 22.8075, 22.5572, 22.3076]),
            (12, &[19.8776, 19.6674, 19.4544, 19.2383, 19.0189, 18.7956, 18.5680, 18.3359, 18.0984, 17.8550, 17.6046]),
            (16, &[16.5054, 16.2554, 16.0055, 15.7555, 15.5055, 15.2555, 15.0055, 14.7555, 14.5055, 14.2555, 14.0055]),
            (24, &[16.5053, 16.2553, 16.0053, 15.7553, 15.5053, 15.2553, 15.0053, 14.7553, 14.5053, 14.2553, 14.0053]),
        ],
        &[4000.00, 3995.28, 3990.55, 3985.83, 3981.09, 3976.36, 3971.61, 3966.87, 3962.12, 3957.37, 3952.63],
    );

    // 3. lad_G01_avg_conveyance (theta=1.0, avg conveyance)
    let g01_ac = UnsteadyInputs { friction_slope_method: Some(0), ..g01_t1.clone() };
    assert_unsteady_parity(
        "lad_G01_avg_conveyance",
        &g01_ac,
        &[
            (0, &[16.5056, 16.2556, 16.0055, 15.7555, 15.5055, 15.2555, 15.0054, 14.7554, 14.5053, 14.2552, 14.0051]),
            (4, &[19.2483, 18.9605, 18.6743, 18.3903, 18.1089, 17.8307, 17.5563, 17.2867, 17.0226, 16.7649, 16.5147]),
            (8, &[24.8276, 24.5737, 24.3200, 24.0668, 23.8139, 23.5615, 23.3095, 23.0581, 22.8072, 22.5569, 22.3073]),
            (12, &[19.8762, 19.6660, 19.4529, 19.2367, 19.0171, 18.7937, 18.5663, 18.3341, 18.0967, 17.8532, 17.6029]),
            (16, &[16.5055, 16.2555, 16.0055, 15.7555, 15.5055, 15.2556, 15.0056, 14.7556, 14.5056, 14.2556, 14.0056]),
            (24, &[16.5053, 16.2553, 16.0053, 15.7553, 15.5053, 15.2553, 15.0053, 14.7553, 14.5053, 14.2553, 14.0053]),
        ],
        &[4000.00, 3995.26, 3990.52, 3985.77, 3981.01, 3976.25, 3971.49, 3966.73, 3961.96, 3957.19, 3952.42],
    );

    // 4. lad_G01_upstream_stage (upstream stage hydrograph, theta=1.0)
    let mut stage_reach = base_reach;
    stage_reach.flow_rate = 500.0;
    let g01_stg = UnsteadyInputs {
        reach: stage_reach,
        upstream: vec![z_wave],
        ..g01_t1
    };
    assert_unsteady_parity(
        "lad_G01_upstream_stage",
        &g01_stg,
        &[
            (0, &[16.5056, 16.2556, 16.0055, 15.7555, 15.5055, 15.2555, 15.0054, 14.7554, 14.5053, 14.2552, 14.0051]),
            (4, &[18.5000, 18.2169, 17.9353, 17.6553, 17.3774, 17.1022, 16.8303, 16.5623, 16.2992, 16.0417, 15.7910]),
            (8, &[24.5000, 24.2443, 23.9891, 23.7344, 23.4803, 23.2268, 22.9740, 22.7218, 22.4705, 22.2201, 21.9706]),
            (12, &[18.5000, 18.2924, 18.0821, 17.8687, 17.6520, 17.4316, 17.2068, 16.9772, 16.7420, 16.5003, 16.2509]),
            (16, &[16.5000, 16.2500, 16.0000, 15.7500, 15.5000, 15.2500, 15.0000, 14.7500, 14.5000, 14.2500, 14.0000]),
            (24, &[16.5000, 16.2500, 16.0000, 15.7500, 15.5000, 15.2500, 15.0000, 14.7500, 14.5000, 14.2500, 14.0000]),
        ],
        &[3811.37, 3804.89, 3798.41, 3791.92, 3785.42, 3778.93, 3772.44, 3765.96, 3759.47, 3752.98, 3746.49],
    );
}

fn compound_channel(
    lengths: [f64; 3],
    ineff_spec: impl Fn(usize, f64) -> Option<IneffectiveFlowAreas>,
) -> SteadyInputs {
    let mut reach = SteadyInputs::default();
    let dx = lengths[1];
    let n_xs = 11;
    reach.cross_sections = (0..n_xs)
        .map(|idx| {
            let dist_dn = (n_xs - 1 - idx) as f64 * dx;
            let bed = 10.0 + dist_dn * 0.0005;
            CrossSection {
                station: dist_dn,
                x: vec![0.0, 14.0, 114.0, 120.0, 160.0, 166.0, 266.0, 280.0],
                y: vec![bed + 26.0, bed + 7.5, bed + 6.0, bed, bed, bed + 6.0, bed + 7.5, bed + 26.0],
                n_stations: vec![0.0, 114.0, 166.0],
                n_values: vec![0.080, 0.030, 0.060],
                is_overbank: Some(vec![true, true, false, false, false, false, true, true]),
                ineffective_flow_areas: ineff_spec(idx, bed),
                unit_system: UnitSystem::USCustomary,
                ..Default::default()
            }
        })
        .collect();
    if lengths[0] != lengths[1] || lengths[2] != lengths[1] {
        reach.reach_lengths_left = Some((0..n_xs).map(|i| if i + 1 < n_xs { lengths[0] } else { 0.0 }).collect());
        reach.reach_lengths_right = Some((0..n_xs).map(|i| if i + 1 < n_xs { lengths[2] } else { 0.0 }).collect());
    }
    reach.coeff_contraction = Some(0.0);
    reach.coeff_expansion = Some(0.0);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(0.0005);
    reach.friction_slope_method = Some(0);
    reach
}

#[test]
fn ladder_g02_compound_meander_and_ineffective() {
    let q_wave = raised_cosine_hydrograph(0, 300.0, 10000.0, 24, 2, 14);
    let make_inputs = |reach: SteadyInputs, inc: f64| UnsteadyInputs {
        reach,
        time_step: 10.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_wave.clone()],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(inc),
        ..Default::default()
    };

    // 1. lad_G02_compound_overbanks
    assert_unsteady_parity(
        "lad_G02_compound_overbanks",
        &make_inputs(compound_channel([500.0, 500.0, 500.0], |_, _| None), 0.1),
        &[
            (0, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6653, 14.4153, 14.1653, 13.9152, 13.6651, 13.4151, 13.1649]),
            (4, &[21.4825, 21.1069, 20.7314, 20.3579, 19.9892, 19.6292, 19.2824, 18.9546, 18.6515, 18.3784, 18.1392]),
            (8, &[29.1755, 28.9188, 28.6626, 28.4071, 28.1523, 27.8982, 27.6448, 27.3924, 27.1408, 26.8902, 26.6406]),
            (12, &[23.0573, 22.8846, 22.7053, 22.5191, 22.3258, 22.1248, 21.9156, 21.6974, 21.4691, 21.2294, 20.9765]),
            (16, &[15.6660, 15.4162, 15.1664, 14.9166, 14.6668, 14.4170, 14.1672, 13.9173, 13.6675, 13.4176, 13.1676]),
            (24, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6654, 14.4154, 14.1654, 13.9154, 13.6654, 13.4154, 13.1654]),
        ],
        &[10000.00, 9980.70, 9961.34, 9941.93, 9922.49, 9902.99, 9883.47, 9863.91, 9844.34, 9824.76, 9805.17],
    );

    // 2. lad_G02_meander_lengths (L=350, Ch=500, R=750)
    assert_unsteady_parity(
        "lad_G02_meander_lengths",
        &make_inputs(compound_channel([350.0, 500.0, 750.0], |_, _| None), 0.1),
        &[
            (0, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6653, 14.4153, 14.1653, 13.9152, 13.6651, 13.4151, 13.1649]),
            (4, &[21.4972, 21.1058, 20.7141, 20.3241, 19.9387, 19.5620, 19.1989, 18.8557, 18.5389, 18.2543, 18.0062]),
            (8, &[29.2985, 29.0315, 28.7644, 28.4972, 28.2300, 27.9628, 27.6955, 27.4281, 27.1607, 26.8932, 26.6256]),
            (12, &[23.2010, 23.0289, 22.8492, 22.6614, 22.4652, 22.2599, 22.0449, 21.8189, 21.5809, 21.3289, 21.0606]),
            (16, &[15.6661, 15.4163, 15.1666, 14.9168, 14.6670, 14.4173, 14.1675, 13.9177, 13.6679, 13.4180, 13.1680]),
            (24, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6654, 14.4154, 14.1654, 13.9154, 13.6654, 13.4154, 13.1654]),
        ],
        &[10000.00, 9978.78, 9957.48, 9936.15, 9914.75, 9893.31, 9871.82, 9850.31, 9828.77, 9807.25, 9785.72],
    );

    // 3. lad_G02_ineff_permanent (permanent ineffective overbanks at idx 2..=8, trig = bed + 12.0)
    assert_unsteady_parity(
        "lad_G02_ineff_permanent",
        &make_inputs(
            compound_channel([500.0, 500.0, 500.0], |idx, bed| {
                (2..=8).contains(&idx).then(|| IneffectiveFlowAreas {
                    left_blocks: vec![
                        IneffectiveBlock { station: 114.0, elevation: bed + 12.0, permanent: true, start: None },
                        IneffectiveBlock { station: 280.0, elevation: bed + 12.0, permanent: true, start: Some(166.0) },
                    ],
                    right_blocks: vec![],
                })
            }),
            0.1,
        ),
        &[
            (0, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6653, 14.4153, 14.1653, 13.9152, 13.6651, 13.4151, 13.1649]),
            (4, &[21.7257, 21.4244, 20.8400, 20.4178, 20.0065, 19.6085, 19.2256, 18.8597, 18.5117, 18.3015, 18.0618]),
            (8, &[30.6208, 30.4463, 29.8217, 29.4063, 28.9674, 28.4987, 27.9908, 27.4292, 26.7882, 26.8981, 26.6485]),
            (12, &[24.2953, 24.1960, 23.8009, 23.4865, 23.1420, 22.7622, 22.3402, 21.8659, 21.3231, 21.3085, 21.0559]),
            (16, &[15.6662, 15.4164, 15.1666, 14.9168, 14.6671, 14.4173, 14.1676, 13.9178, 13.6680, 13.4181, 13.1681]),
            (24, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6654, 14.4154, 14.1654, 13.9154, 13.6654, 13.4154, 13.1654]),
        ],
        &[10000.00, 9982.07, 9964.20, 9946.33, 9928.39, 9910.33, 9892.07, 9873.46, 9854.23, 9834.73, 9815.38],
    );

    // 4. lad_G02_ineff_nonperm (non-permanent ineffective overbanks at idx 4..=6, trig = bed + 8.525)
    assert_unsteady_parity(
        "lad_G02_ineff_nonperm",
        &make_inputs(
            compound_channel([500.0, 500.0, 500.0], |idx, bed| {
                (4..=6).contains(&idx).then(|| IneffectiveFlowAreas {
                    left_blocks: vec![
                        IneffectiveBlock { station: 114.0, elevation: bed + 8.525, permanent: false, start: None },
                        IneffectiveBlock { station: 280.0, elevation: bed + 8.525, permanent: false, start: Some(166.0) },
                    ],
                    right_blocks: vec![],
                })
            }),
            0.05,
        ),
        &[
            (0, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6653, 14.4153, 14.1653, 13.9152, 13.6651, 13.4151, 13.1649]),
            (4, &[21.5502, 21.1998, 20.8623, 20.5433, 19.9911, 19.5707, 19.1541, 18.9097, 18.6086, 18.3365, 18.0970]),
            (8, &[29.1758, 28.9190, 28.6629, 28.4074, 28.1525, 27.8984, 27.6451, 27.3926, 27.1410, 26.8904, 26.6409]),
            (12, &[23.0574, 22.8847, 22.7054, 22.5193, 22.3260, 22.1250, 21.9158, 21.6975, 21.4692, 21.2295, 20.9766]),
            (16, &[15.6660, 15.4162, 15.1664, 14.9166, 14.6668, 14.4171, 14.1673, 13.9174, 13.6676, 13.4177, 13.1677]),
            (24, &[15.6654, 15.4154, 15.1654, 14.9154, 14.6654, 14.4154, 14.1654, 13.9154, 13.6654, 13.4154, 13.1654]),
        ],
        &[10000.00, 9980.70, 9961.35, 9941.95, 9922.49, 9902.99, 9883.47, 9863.92, 9844.34, 9824.77, 9805.17],
    );
}

#[test]
fn ladder_g03_downstream_boundaries_and_tidal_reversal() {
    let q_wave = raised_cosine_hydrograph(0, 500.0, 4000.0, 24, 2, 14);

    // 1. lad_G03_rating_curve
    let mut rc_reach = trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030);
    rc_reach.downstream_bc_type = Some(3);
    rc_reach.downstream_bc_rating_wsel = Some(vec![10.5, 14.5, 16.5, 19.5, 22.5, 25.5, 29.0]);
    rc_reach.downstream_bc_rating_q = Some(vec![0.0, 500.0, 1200.0, 2500.0, 4200.0, 6200.0, 9000.0]);
    rc_reach.friction_slope_method = Some(0);
    let g03_rc = UnsteadyInputs {
        reach: rc_reach,
        time_step: 10.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_wave.clone()],
        theta: Some(1.0),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G03_rating_curve",
        &g03_rc,
        &[
            (0, &[16.5665, 16.3320, 16.1013, 15.8752, 15.6544, 15.4400, 15.2330, 15.0346, 14.8456, 14.6672, 14.5000]),
            (3, &[17.3884, 17.1250, 16.8646, 16.6078, 16.3554, 16.1081, 15.8668, 15.6325, 15.4062, 15.1887, 14.9809]),
            (6, &[23.0708, 22.7910, 22.5116, 22.2325, 21.9537, 21.6753, 21.3973, 21.1199, 20.8430, 20.5667, 20.2911]),
            (9, &[24.4535, 24.1978, 23.9408, 23.6824, 23.4223, 23.1606, 22.8968, 22.6310, 22.3627, 22.0917, 21.8178]),
            (12, &[19.8043, 19.5856, 19.3630, 19.1362, 18.9047, 18.6681, 18.4255, 18.1763, 17.9195, 17.6538, 17.3778]),
            (16, &[16.5667, 16.3322, 16.1016, 15.8755, 15.6547, 15.4403, 15.2334, 15.0349, 14.8459, 14.6673, 14.5000]),
            (20, &[16.5666, 16.3322, 16.1016, 15.8754, 15.6547, 15.4403, 15.2333, 15.0348, 14.8458, 14.6673, 14.5000]),
            (24, &[16.5666, 16.3322, 16.1016, 15.8754, 15.6547, 15.4403, 15.2333, 15.0348, 14.8459, 14.6673, 14.5000]),
        ],
        &[4000.00, 3995.17, 3990.31, 3985.43, 3980.53, 3975.60, 3970.66, 3965.69, 3960.67, 3955.62, 3950.52],
    );

    // 2. lad_G03_tidal_reversal (sinusoidal 12h tide reversing flow to -81 cfs)
    let mut estuary = trap_channel(11, 500.0, 0.0001, 10.0, 60.0, 2.0, 25.0, 0.025);
    estuary.friction_slope_method = Some(0);
    let times: Vec<f64> = (0..=24).map(|h| h as f64 * 3600.0).collect();
    let tide = Hydrograph {
        kind: 1,
        times: times.clone(),
        values: (0..=24)
            .map(|h| ((17.0 + 3.0 * (2.0 * std::f64::consts::PI * h as f64 / 12.0).sin()) * 1000.0).round() / 1000.0)
            .collect(),
    };
    let g03_td = UnsteadyInputs {
        reach: estuary,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![Hydrograph { kind: 0, times: times.clone(), values: vec![200.0; 25] }],
        downstream: Some(tide),
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G03_tidal_reversal",
        &g03_td,
        &[
            (0, &[17.0206, 17.0183, 17.0161, 17.0139, 17.0117, 17.0097, 17.0076, 17.0057, 17.0037, 17.0018, 17.0000]),
            (3, &[19.9664, 19.9664, 19.9674, 19.9693, 19.9720, 19.9755, 19.9796, 19.9842, 19.9893, 19.9946, 20.0000]),
            (6, &[17.0567, 17.0532, 17.0492, 17.0447, 17.0398, 17.0344, 17.0285, 17.0222, 17.0153, 17.0079, 17.0000]),
            (9, &[14.1887, 14.1705, 14.1521, 14.1336, 14.1150, 14.0963, 14.0773, 14.0583, 14.0390, 14.0196, 14.0000]),
            (12, &[16.9842, 16.9834, 16.9834, 16.9841, 16.9854, 16.9872, 16.9894, 16.9918, 16.9945, 16.9973, 17.0000]),
            (16, &[19.5849, 19.5844, 19.5844, 19.5849, 19.5859, 19.5873, 19.5890, 19.5911, 19.5933, 19.5956, 19.5980]),
            (20, &[14.5920, 14.5778, 14.5625, 14.5463, 14.5291, 14.5109, 14.4915, 14.4710, 14.4493, 14.4263, 14.4020]),
            (24, &[16.9842, 16.9834, 16.9834, 16.9841, 16.9854, 16.9872, 16.9894, 16.9918, 16.9945, 16.9973, 17.0000]),
        ],
        &[200.00, 218.11, 236.29, 254.53, 272.81, 291.12, 309.47, 327.81, 346.15, 364.50, 382.85],
    );
    let td_res = try_solve_unsteady(&g03_td).unwrap();
    let min_mouth_q = td_res.reaches[0].flow.iter().map(|r| r[10]).fold(f64::INFINITY, f64::min);
    assert!((min_mouth_q - (-81.26)).abs() < 0.5, "tidal reversal flow mismatch: {min_mouth_q}");

    // 3. lad_G03_stage_backwater (out-of-phase subcritical backwater)
    let mut bw_reach = trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030);
    bw_reach.friction_slope_method = Some(0);
    let z_tail = raised_cosine_hydrograph(1, 17.0, 24.0, 24, 6, 22);
    let g03_bw = UnsteadyInputs {
        reach: bw_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_wave],
        downstream: Some(z_tail),
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G03_stage_backwater",
        &g03_bw,
        &[
            (0, &[17.5991, 17.5032, 17.4174, 17.3410, 17.2731, 17.2129, 17.1596, 17.1122, 17.0703, 17.0331, 17.0000]),
            (3, &[18.0908, 17.9360, 17.7924, 17.6600, 17.5383, 17.4267, 17.3248, 17.2319, 17.1472, 17.0701, 17.0000]),
            (6, &[22.5624, 22.2102, 21.8450, 21.4634, 21.0609, 20.6310, 20.1636, 19.6421, 19.0350, 18.2683, 17.0000]),
            (9, &[23.7364, 23.4001, 23.0514, 22.6878, 22.3061, 21.9021, 21.4697, 21.0000, 20.4790, 19.8822, 19.1600]),
            (12, &[23.2163, 23.1777, 23.1430, 23.1118, 23.0839, 23.0589, 23.0366, 23.0168, 22.9993, 22.9837, 22.9700]),
            (16, &[23.0304, 23.0232, 23.0164, 23.0098, 23.0034, 22.9973, 22.9915, 22.9858, 22.9804, 22.9751, 22.9700]),
            (20, &[18.4490, 18.3913, 18.3382, 18.2890, 18.2435, 18.2014, 18.1622, 18.1258, 18.0917, 18.0599, 18.0300]),
            (24, &[17.6005, 17.5044, 17.4186, 17.3421, 17.2740, 17.2137, 17.1601, 17.1127, 17.0706, 17.0332, 17.0000]),
        ],
        &[4000.00, 3995.91, 3991.83, 3987.78, 3983.75, 3979.72, 3975.68, 3971.61, 3967.43, 3962.95, 3956.79],
    );
}

#[test]
fn ladder_g04_lateral_inflows_and_unsteady_junction() {
    let mut mild = trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030);
    mild.downstream_bc_type = Some(2);
    mild.downstream_bc_slope = Some(0.0005);
    mild.friction_slope_method = Some(0);

    let q_up = raised_cosine_hydrograph(0, 400.0, 2000.0, 24, 2, 14);
    let q_lat = raised_cosine_hydrograph(0, 0.0, 1500.0, 24, 6, 18);

    // 1. lad_G04_point_lateral_inflow (point inflow at RS 3000)
    let g04_pl = UnsteadyInputs {
        reach: mild.clone(),
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_up.clone()],
        lateral_inflows: vec![LateralInflow {
            reach: 0,
            station: 3000.0,
            downstream_station: None,
            times: q_lat.times.clone(),
            flows: q_lat.values.clone(),
        }],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G04_point_lateral_inflow",
        &g04_pl,
        &[
            (0, &[16.0298, 15.7798, 15.5297, 15.2797, 15.0297, 14.7797, 14.5296, 14.2796, 14.0296, 13.7796, 13.5296]),
            (4, &[17.5555, 17.2769, 16.9992, 16.7227, 16.4477, 16.1748, 15.9045, 15.6376, 15.3749, 15.1173, 14.8661]),
            (8, &[21.6190, 21.4284, 21.2448, 21.0687, 20.9004, 20.5009, 20.2445, 19.9895, 19.7361, 19.4846, 19.2351]),
            (12, &[21.3871, 21.3574, 21.3299, 21.3044, 21.2809, 20.6486, 20.4033, 20.1570, 19.9095, 19.6606, 19.4102]),
            (16, &[17.3354, 17.2559, 17.1820, 17.1130, 17.0484, 16.7023, 16.4720, 16.2380, 15.9998, 15.7566, 15.5075]),
            (24, &[16.0298, 15.7798, 15.5298, 15.2798, 15.0298, 14.7798, 14.5298, 14.2798, 14.0298, 13.7798, 13.5298]),
        ],
        &[2000.00, 1991.92, 1983.37, 1974.32, 1964.75, 2716.18, 2714.34, 2712.50, 2710.66, 2708.82, 2706.98],
    );

    // 2. lad_G04_uniform_lateral_inflow (spread RS 4000 -> RS 1000)
    let g04_ul = UnsteadyInputs {
        lateral_inflows: vec![LateralInflow {
            reach: 0,
            station: 4000.0,
            downstream_station: Some(1000.0),
            times: q_lat.times.clone(),
            flows: q_lat.values.clone(),
        }],
        ..g04_pl
    };
    assert_unsteady_parity(
        "lad_G04_uniform_lateral_inflow",
        &g04_ul,
        &[
            (0, &[16.0298, 15.7798, 15.5297, 15.2797, 15.0297, 14.7797, 14.5296, 14.2796, 14.0296, 13.7796, 13.5296]),
            (4, &[17.5555, 17.2769, 16.9992, 16.7227, 16.4477, 16.1748, 15.9045, 15.6376, 15.3749, 15.1173, 14.8661]),
            (8, &[21.5909, 21.3976, 21.2112, 20.9941, 20.7674, 20.5302, 20.2811, 20.0182, 19.7393, 19.4878, 19.2383]),
            (12, &[21.1912, 21.1585, 21.1283, 21.0353, 20.9075, 20.7400, 20.5261, 20.2557, 19.9129, 19.6641, 19.4137]),
            (16, &[17.2344, 17.1490, 17.0698, 16.9564, 16.8211, 16.6613, 16.4734, 16.2519, 15.9884, 15.7453, 15.4962]),
            (24, &[16.0298, 15.7798, 15.5298, 15.2798, 15.0298, 14.7798, 14.5298, 14.2798, 14.0298, 13.7798, 13.5298]),
        ],
        &[2000.00, 1992.19, 1983.92, 2037.96, 2120.96, 2239.88, 2358.74, 2526.81, 2712.55, 2710.71, 2708.88],
    );

    // 3. lad_G04_unsteady_junction (Main Upper + Trib -> Main Lower, offset peaks)
    let make_xs = |station: f64, bed: f64, bw: f64| CrossSection {
        station,
        x: vec![0.0, 50.0, 50.0 + bw, 100.0 + bw],
        y: vec![bed + 25.0, bed, bed, bed + 25.0],
        n_stations: vec![0.0, 50.0, 50.0 + bw],
        n_values: vec![0.030, 0.030, 0.030],
        is_overbank: Some(vec![true, false, false, true]),
        unit_system: UnitSystem::USCustomary,
        ..Default::default()
    };
    // Combined main reach stations: Upper (5001, 4501, 4001, 3501, 3001, 2501) + Lower (2500, 2000, 1500, 1000, 500, 0)
    // matching compare_unsteady_project.py junction 1.0 ft gap
    let mut main_xs = Vec::new();
    for idx in 0..6 {
        let dist = (5 - idx) as f64 * 500.0;
        main_xs.push(make_xs(2501.0 + dist, 11.25 + dist * 0.0005, 40.0));
    }
    for idx in 0..6 {
        let dist = (5 - idx) as f64 * 500.0;
        main_xs.push(make_xs(dist, 10.0 + dist * 0.0005, 50.0));
    }
    let trib_xs: Vec<CrossSection> = (0..6)
        .map(|idx| {
            let dist = (5 - idx) as f64 * 500.0;
            make_xs(dist, 11.25 + dist * 0.0005, 30.0)
        })
        .collect();
    let mut trib_reach = SteadyInputs::default();
    trib_reach.cross_sections = trib_xs;
    trib_reach.coeff_contraction = Some(0.0);
    trib_reach.coeff_expansion = Some(0.0);
    trib_reach.friction_slope_method = Some(0);

    let mut main_reach = SteadyInputs::default();
    main_reach.cross_sections = main_xs;
    main_reach.coeff_contraction = Some(0.0);
    main_reach.coeff_expansion = Some(0.0);
    main_reach.downstream_bc_type = Some(2);
    main_reach.downstream_bc_slope = Some(0.0005);
    main_reach.friction_slope_method = Some(0);
    main_reach.tributaries = Some(vec![Tributary {
        reach: Box::new(trib_reach),
        junction_station: 2500.0,
        ..Default::default()
    }]);

    let q_main = raised_cosine_hydrograph(0, 300.0, 2500.0, 24, 1, 13);
    let q_trib = raised_cosine_hydrograph(0, 200.0, 1800.0, 24, 5, 17);
    let g04_jn = UnsteadyInputs {
        reach: main_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_main, q_trib],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity_multi(
        "lad_G04_unsteady_junction",
        &g04_jn,
        &[
            (
                0,
                &[
                    (0, &[15.6706, 15.4737, 15.2895, 15.1195, 14.9646, 14.8255, 14.8255, 14.5761, 14.3265, 14.0769, 13.8272, 13.5772]),
                    (4, &[19.2570, 18.9554, 18.6504, 18.3413, 18.0270, 17.7060, 17.7060, 17.4387, 17.1747, 16.9146, 16.6590, 16.4087]),
                    (8, &[22.3785, 22.1812, 21.9891, 21.8023, 21.6214, 21.4466, 21.4466, 21.1939, 20.9418, 20.6904, 20.4398, 20.1901]),
                    (12, &[19.6856, 19.6661, 19.6480, 19.6313, 19.6157, 19.6012, 19.6012, 19.3598, 19.1166, 18.8713, 18.6236, 18.3733]),
                    (16, &[16.1298, 16.0083, 15.8969, 15.7951, 15.7019, 15.6166, 15.6166, 15.3860, 15.1521, 14.9143, 14.6717, 14.4233]),
                    (24, &[15.6669, 15.4692, 15.2842, 15.1135, 14.9580, 14.8185, 14.8185, 14.5685, 14.3185, 14.0685, 13.8185, 13.5685]),
                ],
                &[2500.00, 2493.43, 2486.50, 2479.20, 2471.44, 2463.16, 3350.29, 3350.28, 3350.28, 3350.27, 3350.26, 3350.25],
            ),
            (
                1,
                &[
                    (0, &[15.5165, 15.3445, 15.1892, 15.0511, 14.9301, 14.8255]),
                    (4, &[17.7603, 17.7425, 17.7290, 17.7189, 17.7115, 17.7060]),
                    (8, &[21.7394, 21.6706, 21.6073, 21.5492, 21.4958, 21.4466]),
                    (12, &[21.1282, 20.8435, 20.5506, 20.2478, 19.9324, 19.6012]),
                    (16, &[16.4043, 16.2372, 16.0737, 15.9150, 15.7622, 15.6166]),
                    (24, &[15.5122, 15.3394, 15.1833, 15.0447, 14.9233, 14.8185]),
                ],
                &[1800.00, 1803.55, 1807.81, 1812.87, 1818.82, 1825.76],
            ),
        ],
    );
}

#[test]
fn ladder_g05_unsteady_bridge_and_culvert() {
    let rms = [4420.0, 3920.0, 3420.0, 2920.0, 2500.0, 2420.0, 1920.0, 1420.0, 920.0, 420.0, 0.0];
    let slope = 0.0005;
    let z_down = 10.0;

    let make_reach = |ec_bridge: (f64, f64)| -> SteadyInputs {
        let mut r = SteadyInputs::default();
        r.cross_sections = rms
            .iter()
            .enumerate()
            .map(|(idx, &rm)| {
                let bed = z_down + rm * slope;
                let (ce, cc) = if (3..=5).contains(&idx) { ec_bridge } else { (0.0, 0.0) };
                CrossSection {
                    station: rm,
                    x: vec![0.0, 50.0, 100.0, 150.0],
                    y: vec![bed + 25.0, bed, bed, bed + 25.0],
                    n_stations: vec![0.0, 50.0, 100.0],
                    n_values: vec![0.030, 0.030, 0.030],
                    is_overbank: Some(vec![true, false, false, true]),
                    coeff_contraction: Some(cc),
                    coeff_expansion: Some(ce),
                    unit_system: UnitSystem::USCustomary,
                    ..Default::default()
                }
            })
            .collect();
        r.downstream_bc_type = Some(2);
        r.downstream_bc_slope = Some(slope);
        r.friction_slope_method = Some(0);
        r
    };

    let q_br = raised_cosine_hydrograph(0, 500.0, 4500.0, 24, 2, 14);
    let make_bridge = |deck_high: f64, deck_low_open: f64, pier_top: f64| -> SteadyInputs {
        let mut r = make_reach((0.3, 0.1));
        r.bridge_stations = Some(vec![2460.0]);
        r.bridge_computation_methods = Some(vec![1]);
        r.bridge_low_flow_methods = Some(vec![3]);
        r.bridge_high_flow_methods = Some(vec![0]);
        r.bridge_pressure_flow_use_energy = Some(vec![true]);
        r.bridge_pressure_flow_coeffs_inlet = Some(vec![0.5]);
        r.bridge_orifice_coeffs = Some(vec![0.8]);
        r.bridge_upstream_distances = Some(vec![20.0]);
        r.bridge_lengths = Some(vec![40.0]);
        r.bridge_weir_coeffs = Some(vec![2.6]);
        r.bridge_max_weir_submergence = Some(vec![0.95]);
        r.bridge_deck_stations = Some(vec![vec![0.0, 50.0, 50.0, 100.0, 100.0, 150.0]]);
        r.bridge_deck_high_elevations = Some(vec![vec![deck_high; 6]]);
        r.bridge_deck_low_elevations = Some(vec![vec![10.0, 10.0, deck_low_open, deck_low_open, 10.0, 10.0]]);
        r.bridge_deck_stations_downstream = r.bridge_deck_stations.clone();
        r.bridge_deck_high_elevations_downstream = r.bridge_deck_high_elevations.clone();
        r.bridge_deck_low_elevations_downstream = r.bridge_deck_low_elevations.clone();
        r.bridge_pier_stations = Some(vec![vec![75.0]]);
        r.bridge_pier_stations_downstream = Some(vec![vec![75.0]]);
        r.bridge_pier_width_elevations = Some(vec![vec![vec![10.0, pier_top]]]);
        r.bridge_pier_width_values = Some(vec![vec![vec![4.0, 4.0]]]);
        r
    };

    // 1. lad_G05_unsteady_bridge_low
    let g05_bl = UnsteadyInputs {
        reach: make_bridge(32.0, 29.0, 30.0),
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_br.clone()],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G05_unsteady_bridge_low",
        &g05_bl,
        &[
            (0, &[15.7975, 15.5530, 15.3102, 15.0694, 14.8689, 14.7781, 14.5280, 14.2778, 14.0276, 13.7773, 13.5670]),
            (4, &[18.6682, 18.3965, 18.1298, 17.8691, 17.6553, 17.4637, 17.1895, 16.9202, 16.6565, 16.3995, 16.1895]),
            (6, &[22.7654, 22.5220, 22.2829, 22.0485, 21.8556, 21.4658, 21.2054, 20.9477, 20.6928, 20.4411, 20.2324]),
            (8, &[24.5457, 24.3203, 24.0975, 23.8774, 23.6947, 23.2022, 22.9503, 22.6990, 22.4482, 22.1980, 21.9883]),
            (10, &[23.1576, 22.9414, 22.7256, 22.5105, 22.3303, 21.9521, 21.7087, 21.4637, 21.2168, 20.9678, 20.7569]),
            (12, &[19.2683, 19.0671, 18.8637, 18.6579, 18.4829, 18.3082, 18.0813, 17.8494, 17.6119, 17.3682, 17.1577]),
            (16, &[15.7986, 15.5546, 15.3122, 15.0720, 14.8724, 14.7785, 14.5285, 14.2785, 14.0285, 13.7785, 13.5685]),
            (24, &[15.7986, 15.5545, 15.3122, 15.0720, 14.8723, 14.7785, 14.5285, 14.2785, 14.0285, 13.7785, 13.5685]),
        ],
        &[4500.00, 4494.35, 4488.66, 4482.94, 4478.13, 4478.13, 4472.88, 4467.63, 4462.38, 4457.12, 4452.71],
    );

    // 2. lad_G05_unsteady_bridge_highflow (low -> pressure -> pressure+weir -> recession)
    let g05_bh = UnsteadyInputs {
        reach: make_bridge(20.0, 18.0, 19.0),
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_br],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G05_unsteady_bridge_highflow",
        &g05_bh,
        &[
            (0, &[15.7974, 15.5529, 15.3100, 15.0692, 14.8686, 14.7781, 14.5280, 14.2778, 14.0276, 13.7773, 13.5670]),
            (4, &[18.6682, 18.3964, 18.1296, 17.8687, 17.6548, 17.4640, 17.1897, 16.9203, 16.6566, 16.3995, 16.1895]),
            (6, &[23.3130, 23.1159, 22.9253, 22.7412, 22.5919, 21.4712, 21.2107, 20.9529, 20.6980, 20.4463, 20.2375]),
            (8, &[24.9045, 24.7047, 24.5087, 24.3166, 24.1584, 23.2062, 22.9544, 22.7030, 22.4522, 22.2020, 21.9923]),
            (10, &[23.6286, 23.4477, 23.2697, 23.0947, 22.9500, 21.9443, 21.7009, 21.4558, 21.2089, 20.9599, 20.7490]),
            (12, &[19.5603, 19.3858, 19.2099, 19.0326, 18.8822, 18.3725, 18.1452, 17.9131, 17.6756, 17.4316, 17.2211]),
            (16, &[15.7985, 15.5544, 15.3121, 15.0718, 14.8721, 14.7785, 14.5285, 14.2785, 14.0285, 13.7785, 13.5685]),
            (24, &[15.7985, 15.5544, 15.3120, 15.0718, 14.8721, 14.7785, 14.5285, 14.2785, 14.0285, 13.7785, 13.5685]),
        ],
        &[4500.00, 4494.98, 4489.99, 4485.04, 4480.91, 4480.91, 4475.67, 4470.43, 4465.19, 4459.95, 4455.54],
    );

    // 3. lad_G05_unsteady_culvert (twin 6 ft circular concrete + road overtopping)
    let mut cv_reach = make_reach((0.3, 0.1));
    cv_reach.culvert_stations = Some(vec![2460.0]);
    cv_reach.culvert_approach_reach_stations = Some(vec![2500.0]);
    cv_reach.culvert_departure_reach_stations = Some(vec![2420.0]);
    cv_reach.culvert_shape_types = Some(vec![0]);
    cv_reach.culvert_rises = Some(vec![6.0]);
    cv_reach.culvert_spans = Some(vec![6.0]);
    cv_reach.culvert_lengths = Some(vec![60.0]);
    cv_reach.culvert_roughness_ns = Some(vec![0.013]);
    cv_reach.culvert_entrance_loss_coeffs = Some(vec![0.5]);
    cv_reach.culvert_exit_loss_coeffs = Some(vec![1.0]);
    cv_reach.culvert_chart_numbers = Some(vec![1]);
    cv_reach.culvert_scale_numbers = Some(vec![1]);
    cv_reach.culvert_barrels = Some(vec![2]);
    cv_reach.culvert_z_ups = Some(vec![11.25]);
    cv_reach.culvert_z_downs = Some(vec![11.21]);
    cv_reach.culvert_crest_elevs = Some(vec![20.0]);
    cv_reach.culvert_weir_lengths = Some(vec![150.0]);
    cv_reach.culvert_weir_coeffs = Some(vec![2.6]);
    cv_reach.culvert_roadway_stations = Some(vec![vec![0.0, 150.0]]);
    cv_reach.culvert_roadway_elevations = Some(vec![vec![20.0, 20.0]]);
    let q_cv = raised_cosine_hydrograph(0, 80.0, 900.0, 24, 2, 14);
    let g05_cv = UnsteadyInputs {
        reach: cv_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_cv],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G05_unsteady_culvert",
        &g05_cv,
        &[
            (0, &[13.9422, 13.8787, 13.8341, 13.8027, 13.7830, 12.4360, 12.1860, 11.9360, 11.6860, 11.4359, 11.2258]),
            (4, &[15.8770, 15.8178, 15.7737, 15.7411, 15.7207, 13.3818, 13.0959, 12.8126, 12.5345, 12.2656, 12.0508]),
            (6, &[19.7577, 19.7316, 19.7100, 19.6924, 19.6801, 15.0937, 14.8301, 14.5686, 14.3099, 14.0547, 13.8439]),
            (8, &[21.0386, 21.0103, 20.9845, 20.9610, 20.9430, 16.1566, 15.9037, 15.6514, 15.3996, 15.1487, 14.9386]),
            (10, &[20.5170, 20.4961, 20.4769, 20.4592, 20.4453, 15.6457, 15.4043, 15.1615, 14.9168, 14.6698, 14.4602]),
            (12, &[17.2941, 17.2710, 17.2482, 17.2257, 17.2070, 14.3064, 14.0829, 13.8553, 13.6225, 13.3830, 13.1752]),
            (16, &[13.9494, 13.8867, 13.8425, 13.8111, 13.7918, 12.4414, 12.1924, 11.9434, 11.6944, 11.4452, 11.2354]),
            (24, &[13.9420, 13.8785, 13.8339, 13.8024, 13.7830, 12.4353, 12.1853, 11.9353, 11.6853, 11.4353, 11.2253]),
        ],
        &[900.00, 898.18, 896.35, 894.52, 892.98, 892.98, 891.29, 889.60, 887.90, 886.21, 884.78],
    );
}

#[test]
fn ladder_g06_inline_and_lateral_storage_area() {
    let rms = [4420.0, 3920.0, 3420.0, 2920.0, 2500.0, 2420.0, 1920.0, 1420.0, 920.0, 420.0, 0.0];
    let slope = 0.0005;
    let z_down = 10.0;

    let make_reach = || -> SteadyInputs {
        let mut r = SteadyInputs::default();
        r.cross_sections = rms
            .iter()
            .enumerate()
            .map(|(idx, &rm)| {
                let bed = z_down + rm * slope;
                let (ce, cc) = if (3..=5).contains(&idx) { (0.3, 0.1) } else { (0.0, 0.0) };
                CrossSection {
                    station: rm,
                    x: vec![0.0, 50.0, 100.0, 150.0],
                    y: vec![bed + 25.0, bed, bed, bed + 25.0],
                    n_stations: vec![0.0, 50.0, 100.0],
                    n_values: vec![0.030, 0.030, 0.030],
                    is_overbank: Some(vec![true, false, false, true]),
                    coeff_contraction: Some(cc),
                    coeff_expansion: Some(ce),
                    unit_system: UnitSystem::USCustomary,
                    ..Default::default()
                }
            })
            .collect();
        r.downstream_bc_type = Some(2);
        r.downstream_bc_slope = Some(slope);
        r.friction_slope_method = Some(0);
        r
    };

    let q_iw = raised_cosine_hydrograph(0, 300.0, 2500.0, 24, 2, 14);

    // 1. lad_G06_inline_weir (broad-crested inline weir, crest = 16 ft)
    let mut iw_reach = make_reach();
    iw_reach.inline_structure_stations = Some(vec![2460.0]);
    iw_reach.inline_structure_lengths = Some(vec![20.0]);
    iw_reach.inline_structure_weir_coeffs = Some(vec![2.8]);
    iw_reach.inline_structure_weir_shapes = Some(vec![0]);
    iw_reach.inline_structure_design_heads = Some(vec![0.0]);
    iw_reach.inline_structure_roadway_stations = Some(vec![vec![0.0, 50.0, 50.0, 100.0, 100.0, 150.0]]);
    iw_reach.inline_structure_roadway_elevations = Some(vec![vec![30.0, 30.0, 16.0, 16.0, 30.0, 30.0]]);
    iw_reach.inline_structure_crest_on_section = Some(vec![true]);
    iw_reach.inline_structure_gates = Some(vec![vec![]]);
    let g06_iw = UnsteadyInputs {
        reach: iw_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_iw.clone()],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G06_inline_weir",
        &g06_iw,
        &[
            (0, &[17.7074, 17.6903, 17.6756, 17.6628, 17.6533, 13.8674, 13.6173, 13.3672, 13.1171, 12.8671, 12.6571]),
            (4, &[19.3471, 19.2917, 19.2429, 19.1998, 19.1675, 15.7420, 15.4657, 15.1938, 14.9274, 14.6682, 14.4571]),
            (6, &[21.9130, 21.8165, 21.7270, 21.6440, 21.5791, 18.6521, 18.3900, 18.1305, 17.8740, 17.6209, 17.4113]),
            (8, &[23.0472, 22.9407, 22.8399, 22.7445, 22.6685, 19.9492, 19.6970, 19.4453, 19.1942, 18.9437, 18.7338]),
            (10, &[22.0813, 21.9895, 21.9024, 21.8197, 21.7536, 19.0449, 18.8026, 18.5586, 18.3126, 18.0645, 17.8542]),
            (12, &[19.6103, 19.5621, 19.5169, 19.4744, 19.4409, 16.3958, 16.1705, 15.9404, 15.7049, 15.4628, 15.2535]),
            (16, &[17.7076, 17.6905, 17.6757, 17.6629, 17.6535, 13.8680, 13.6180, 13.3680, 13.1180, 12.8680, 12.6580]),
            (24, &[17.7076, 17.6905, 17.6757, 17.6629, 17.6535, 13.8680, 13.6180, 13.3680, 13.1180, 12.8680, 12.6580]),
        ],
        &[2500.00, 2496.48, 2492.97, 2489.49, 2486.56, 2486.56, 2483.21, 2479.85, 2476.49, 2473.13, 2470.31],
    );

    // 2. lad_G06_inline_gates (2 x 12 ft sluice gates @ 2.0 ft opening + 19 ft spillway)
    let mut ig_reach = make_reach();
    ig_reach.inline_structure_stations = Some(vec![2460.0]);
    ig_reach.inline_structure_lengths = Some(vec![20.0]);
    ig_reach.inline_structure_weir_coeffs = Some(vec![2.8]);
    ig_reach.inline_structure_weir_shapes = Some(vec![0]);
    ig_reach.inline_structure_design_heads = Some(vec![0.0]);
    ig_reach.inline_structure_roadway_stations = Some(vec![vec![0.0, 50.0, 50.0, 100.0, 100.0, 150.0]]);
    ig_reach.inline_structure_roadway_elevations = Some(vec![vec![30.0, 30.0, 19.0, 19.0, 30.0, 30.0]]);
    ig_reach.inline_structure_crest_on_section = Some(vec![true]);
    ig_reach.inline_structure_gates = Some(vec![vec![GateGroup {
        gate_type: 0,
        width: 12.0,
        invert: 12.5,
        opening: 2.0,
        count: 2,
        discharge_coeff: 0.6,
        orifice_coeff: 0.8,
        weir_coeff: Some(2.8),
        weir_shape: 0,
        ..Default::default()
    }]]);
    let g06_ig = UnsteadyInputs {
        reach: ig_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_iw],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G06_inline_gates",
        &g06_ig,
        &[
            (0, &[15.2296, 15.0814, 14.9500, 14.8365, 14.7530, 13.8684, 13.6177, 13.3683, 13.1177, 12.8683, 12.6578]),
            (4, &[19.5680, 19.5288, 19.4973, 19.4716, 19.4534, 15.1996, 14.9080, 14.6234, 14.3473, 14.0817, 13.8688]),
            (6, &[23.1748, 23.1149, 23.0596, 23.0086, 22.9690, 18.6322, 18.3699, 18.1103, 17.8537, 17.6006, 17.3910]),
            (8, &[24.4034, 24.3364, 24.2734, 24.2141, 24.1671, 19.9458, 19.6936, 19.4419, 19.1908, 18.9403, 18.7304]),
            (10, &[23.3924, 23.3358, 23.2821, 23.2314, 23.1909, 19.0565, 18.8141, 18.5701, 18.3241, 18.0760, 17.8656]),
            (12, &[20.6364, 20.6063, 20.5777, 20.5504, 20.5283, 16.4473, 16.2209, 15.9900, 15.7538, 15.5113, 15.3019]),
            (16, &[15.2299, 15.0810, 14.9504, 14.8361, 14.7536, 13.8675, 13.6184, 13.3677, 13.1183, 12.8678, 12.6582]),
            (24, &[15.2299, 15.0810, 14.9504, 14.8361, 14.7536, 13.8675, 13.6184, 13.3676, 13.1183, 12.8677, 12.6582]),
        ],
        &[2500.00, 2496.05, 2492.09, 2488.14, 2484.82, 2484.82, 2481.47, 2478.11, 2474.74, 2471.38, 2468.55],
    );

    // 3. lad_G06_lateral_storage_area (lateral weir filling & draining Pond1)
    let mut ls_reach = make_reach();
    ls_reach.lateral_structures = Some(vec![LateralStructure {
        upstream_station: 3420.0,
        distance: 50.0,
        side: 2,
        weir_stations: vec![0.0, 400.0],
        weir_elevations: vec![17.5, 17.3],
        weir_coeff: Some(2.0),
        weir_shape: 0,
        use_energy: false,
        ..Default::default()
    }]);
    let q_ls = raised_cosine_hydrograph(0, 500.0, 4500.0, 24, 2, 14);
    let g06_ls = UnsteadyInputs {
        reach: ls_reach,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q_ls],
        storage_areas: vec![StorageArea {
            initial_wsel: 14.0,
            elevations: vec![12.0, 32.0],
            volumes: vec![0.0, 400.0 * 43560.0],
            lateral_structures: vec![(0, 0)],
            inflow: None,
        }],
        theta: Some(0.6),
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G06_lateral_storage_area",
        &g06_ls,
        &[
            (0, &[15.7784, 15.5284, 15.2784, 15.0284, 14.8184, 14.7784, 14.5284, 14.2784, 14.0284, 13.7784, 13.5684]),
            (4, &[18.4672, 18.1459, 17.8118, 17.5934, 17.3705, 17.3282, 17.0652, 16.8048, 16.5475, 16.2937, 16.0838]),
            (6, &[21.0867, 20.5589, 19.9569, 20.0760, 19.8397, 19.7951, 19.5194, 19.2495, 18.9865, 18.7310, 18.5228]),
            (8, &[23.9697, 23.6937, 23.4163, 23.2129, 22.9999, 22.9593, 22.7065, 22.4544, 22.2032, 21.9529, 21.7434]),
            (10, &[23.2572, 23.0505, 22.8455, 22.5289, 22.3246, 22.2856, 22.0409, 21.7949, 21.5473, 21.2981, 21.0874]),
            (12, &[20.1002, 19.9736, 19.8510, 19.4837, 19.2902, 19.2531, 19.0193, 18.7819, 18.5403, 18.2942, 18.0834]),
            (16, &[15.7941, 15.5486, 15.3043, 15.0534, 14.8437, 14.8038, 14.5542, 14.3045, 14.0548, 13.8049, 13.5950]),
            (24, &[15.7801, 15.5306, 15.2813, 15.0311, 14.8211, 14.7811, 14.5311, 14.2811, 14.0312, 13.7812, 13.5712]),
        ],
        &[4500.00, 4492.05, 4483.86, 4329.40, 4322.76, 4321.49, 4313.54, 4306.77, 4309.98, 4313.18, 4315.86],
    );
    let ls_res = try_solve_unsteady(&g06_ls).expect("lad_G06_lateral_storage_area");
    for &(h, expected_sa) in &[
        (0, 14.0000), (4, 14.0633), (6, 20.0075), (8, 23.3136), (9, 23.3806),
        (10, 22.6890), (12, 19.6727), (14, 17.5042), (18, 17.3732), (24, 17.3436),
    ] {
        let got = ls_res.storage_area_wsel[h][0];
        assert!(
            (got - expected_sa).abs() <= WSEL_LIMIT_FT,
            "lad_G06_lateral_storage_area SA Pond1 h={h}: got {got:.4} vs HEC-RAS {expected_sa:.4} (diff {:+.4})",
            got - expected_sa
        );
    }
}

#[test]
fn ladder_g07_mixed_flow_lpi() {
    let make_profile = |stations: &[f64], beds: &[f64]| -> SteadyInputs {
        let mut r = SteadyInputs::default();
        r.cross_sections = stations
            .iter()
            .zip(beds)
            .map(|(&rm, &bed)| CrossSection {
                station: rm,
                x: vec![0.0, 40.0, 80.0, 120.0],
                y: vec![bed + 20.0, bed, bed, bed + 20.0],
                n_stations: vec![0.0, 40.0, 80.0],
                n_values: vec![0.025, 0.025, 0.025],
                is_overbank: Some(vec![true, false, false, true]),
                coeff_contraction: Some(0.0),
                coeff_expansion: Some(0.0),
                unit_system: UnitSystem::USCustomary,
                ..Default::default()
            })
            .collect();
        r.friction_slope_method = Some(0);
        r
    };

    // 1. lad_G07_mild_steep_mild (mild 0.0008 -> steep 0.012 -> mild 0.0008, theta=1.0, mixed_flow=true)
    let sta1: Vec<f64> = (0..31).map(|i| 3000.0 - 100.0 * i as f64).collect();
    let mut beds1 = vec![0.0_f64; 31];
    beds1[30] = 10.0;
    for i in (0..30).rev() {
        let s = if sta1[i] <= 1100.0 {
            0.0008
        } else if sta1[i] <= 2100.0 {
            0.012
        } else {
            0.0008
        };
        beds1[i] = ((beds1[i + 1] + 100.0 * s) * 1e4).round() / 1e4;
    }
    let mut reach1 = make_profile(&sta1, &beds1);
    reach1.downstream_bc_type = Some(2);
    reach1.downstream_bc_slope = Some(0.0008);
    let q1 = raised_cosine_hydrograph(0, 200.0, 1500.0, 24, 2, 14);
    let g07_m = UnsteadyInputs {
        reach: reach1,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q1],
        theta: Some(1.0),
        mixed_flow: true,
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G07_mild_steep_mild",
        &g07_m,
        &[
            (0, &[25.3943, 25.3004, 25.2032, 25.1016, 24.9944, 24.8789, 24.7513, 24.6033, 24.4140, 23.7204, 22.5205, 21.3203, 20.1208, 18.9197, 17.7224, 16.5157, 15.3331, 14.0938, 13.0333, 12.7430, 12.6631, 12.5831, 12.5031, 12.4231, 12.3431, 12.2631, 12.1831, 12.1032, 12.0232, 11.9432, 11.8632]),
            (4, &[26.5801, 26.4634, 26.3404, 26.2091, 26.0666, 25.9079, 25.7236, 25.4917, 25.1141, 24.3512, 23.1503, 21.9495, 20.7487, 19.5479, 18.3469, 17.1472, 15.9397, 14.7856, 14.0063, 14.0466, 13.9637, 13.8810, 13.7986, 13.7163, 13.6344, 13.5527, 13.4713, 13.3903, 13.3097, 13.2295, 13.1498]),
            (6, &[28.1214, 27.9794, 27.8274, 27.6624, 27.4793, 27.2696, 27.0157, 26.6689, 26.0731, 25.2428, 24.0422, 22.8416, 21.6410, 20.4404, 19.2405, 18.0514, 16.9526, 16.1343, 15.7489, 15.9326, 15.8508, 15.7693, 15.6881, 15.6071, 15.5264, 15.4459, 15.3655, 15.2854, 15.2054, 15.1256, 15.0460]),
            (8, &[28.7159, 28.5633, 28.3988, 28.2186, 28.0165, 27.7811, 27.4878, 27.0615, 26.4593, 25.6080, 24.4079, 23.2078, 22.0078, 20.8084, 19.6140, 18.4516, 17.4254, 16.6927, 16.5251, 16.7250, 16.6447, 16.5645, 16.4843, 16.4041, 16.3239, 16.2438, 16.1638, 16.0837, 16.0037, 15.9238, 15.8439]),
            (10, &[28.1363, 27.9956, 27.8447, 27.6805, 27.4980, 27.2886, 27.0345, 26.6863, 26.0889, 25.2584, 24.0589, 22.8593, 21.6597, 20.4602, 19.2617, 18.0759, 16.9870, 16.1836, 15.8646, 16.0434, 15.9644, 15.8853, 15.8060, 15.7267, 15.6473, 15.5677, 15.4881, 15.4083, 15.3283, 15.2482, 15.1679]),
            (12, &[26.6083, 26.4950, 26.3749, 26.2461, 26.1054, 25.9478, 25.7636, 25.5303, 25.1457, 24.3815, 23.1826, 21.9837, 20.7848, 19.5859, 18.3868, 17.1892, 15.9823, 14.8685, 14.1643, 14.2371, 14.1604, 14.0835, 14.0063, 13.9288, 13.8511, 13.7730, 13.6945, 13.6156, 13.5363, 13.4565, 13.3761]),
            (16, &[25.3943, 25.3004, 25.2032, 25.1016, 24.9944, 24.8789, 24.7513, 24.6033, 24.4140, 23.7204, 22.5205, 21.3203, 20.1208, 18.9197, 17.7224, 16.5157, 15.3331, 14.0938, 13.0332, 12.7429, 12.6629, 12.5829, 12.5029, 12.4229, 12.3429, 12.2629, 12.1829, 12.1029, 12.0229, 11.9429, 11.8629]),
            (24, &[25.3943, 25.3004, 25.2032, 25.1016, 24.9944, 24.8789, 24.7513, 24.6033, 24.4140, 23.7204, 22.5205, 21.3203, 20.1208, 18.9197, 17.7224, 16.5157, 15.3331, 14.0938, 13.0332, 12.7429, 12.6629, 12.5829, 12.5029, 12.4229, 12.3429, 12.2629, 12.1829, 12.1029, 12.0229, 11.9429, 11.8629]),
        ],
        &[1500.00, 1499.75, 1499.52, 1499.28, 1499.06, 1498.85, 1498.65, 1498.48, 1498.34, 1498.20, 1498.07, 1497.94, 1497.81, 1497.68, 1497.55, 1497.42, 1497.27, 1497.10, 1496.86, 1496.54, 1496.21, 1495.88, 1495.54, 1495.21, 1494.88, 1494.54, 1494.21, 1493.87, 1493.54, 1493.20, 1492.87],
    );

    // 2. lad_G07_steep_jump_tailwater (steep 0.012 -> mild 0.0005, out-of-phase tailwater stage pushing jump, theta=0.6)
    let sta2: Vec<f64> = (0..16).map(|i| 3000.0 - 200.0 * i as f64).collect();
    let mut beds2 = vec![0.0_f64; 16];
    beds2[15] = 10.0;
    for i in (0..15).rev() {
        let s = if sta2[i] <= 1600.0 { 0.0005 } else { 0.012 };
        beds2[i] = ((beds2[i + 1] + 200.0 * s) * 1e4).round() / 1e4;
    }
    let reach2 = make_profile(&sta2, &beds2);
    let q2 = raised_cosine_hydrograph(0, 300.0, 1200.0, 24, 2, 14);
    let z2 = raised_cosine_hydrograph(1, 13.0, 18.5, 24, 6, 18);
    let g07_t = UnsteadyInputs {
        reach: reach2,
        time_step: 30.0,
        duration: 24.0 * 3600.0,
        output_interval: Some(3600.0),
        upstream: vec![q2],
        downstream: Some(z2),
        theta: Some(0.6),
        mixed_flow: true,
        friction_slope_method: Some(1),
        table_increment: Some(0.1),
        ..Default::default()
    };
    assert_unsteady_parity(
        "lad_G07_steep_jump_tailwater",
        &g07_t,
        &[
            (0, &[28.6723, 26.2620, 23.8796, 21.4501, 19.1031, 16.6182, 14.3992, 13.6155, 13.5316, 13.4487, 13.3683, 13.2897, 13.2136, 13.1399, 13.0686, 13.0000]),
            (4, &[29.0855, 26.6794, 24.2889, 21.8661, 19.5133, 17.0173, 14.9206, 14.2629, 14.1329, 13.9987, 13.8589, 13.7126, 13.5576, 13.3909, 13.2079, 13.0000]),
            (6, &[29.7288, 27.3272, 24.9282, 22.5212, 20.1395, 17.6825, 15.8132, 15.4420, 15.2740, 15.0953, 14.9024, 14.6900, 14.4491, 14.1627, 13.7865, 13.0000]),
            (8, &[30.0006, 27.6003, 25.2004, 22.7991, 20.4028, 17.9885, 16.2459, 16.0777, 15.9178, 15.7498, 15.5721, 15.3820, 15.1759, 14.9481, 14.6891, 14.3800]),
            (10, &[29.7286, 27.3315, 24.9255, 22.5480, 20.0855, 18.0922, 17.2686, 17.3715, 17.3340, 17.2984, 17.2646, 17.2324, 17.2020, 17.1731, 17.1458, 17.1200]),
            (12, &[29.0881, 26.6783, 24.3047, 21.8560, 19.5821, 18.4805, 18.5146, 18.5333, 18.5282, 18.5234, 18.5189, 18.5147, 18.5107, 18.5069, 18.5033, 18.5000]),
            (16, &[28.6740, 26.2592, 23.8849, 21.4420, 19.1219, 16.5979, 14.7441, 14.5950, 14.5644, 14.5350, 14.5067, 14.4794, 14.4532, 14.4279, 14.4035, 14.3800]),
            (24, &[28.6722, 26.2621, 23.8795, 21.4503, 19.1028, 16.6185, 14.3988, 13.6159, 13.5310, 13.4488, 13.3681, 13.2898, 13.2135, 13.1398, 13.0686, 13.0000]),
        ],
        &[1200.00, 1199.81, 1199.62, 1199.42, 1199.24, 1199.03, 1198.69, 1197.94, 1196.84, 1195.66, 1194.37, 1192.94, 1191.32, 1189.46, 1187.23, 1184.38],
    );
}
