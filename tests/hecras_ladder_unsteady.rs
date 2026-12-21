//! Stage G unsteady-flow parity ladder against HEC-RAS 7.0.2.
//!
//! Every step compares STREAM-1D `try_solve_unsteady` against exact HEC-RAS 7.0.2
//! `.p01.hdf` output across all sections and output times (<= 0.01 ft WSEL,
//! <= 0.5% peak flow, <= 0.01% volume error).

use stream1d::geometry::{CrossSection, IneffectiveBlock, IneffectiveFlowAreas};
use stream1d::solvers::{try_solve_unsteady, Hydrograph, SteadyInputs, UnsteadyInputs};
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
    let res = try_solve_unsteady(inputs).expect("valid unsteady inputs");
    assert!(res.completed, "{label}: did not complete: {:?}", res.warnings);
    assert!(
        res.volume_error_percent.abs() <= VOL_ERR_LIMIT_PCT,
        "{label}: volume error {:.5}% exceeds {VOL_ERR_LIMIT_PCT}%",
        res.volume_error_percent
    );
    let reach = &res.reaches[0];
    let mut max_dz = 0.0f64;
    let mut worst = String::new();
    for &(hour, hec_ws) in expected_wsel {
        let got = &reach.wsel[hour];
        assert_eq!(got.len(), hec_ws.len(), "{label}: section count mismatch at hour {hour}");
        for (i, (&s, &h)) in got.iter().zip(hec_ws.iter()).enumerate() {
            let d = (s - h).abs();
            if d > max_dz {
                max_dz = d;
                worst = format!("h={hour} xs={i} stream={s:.4} hec={h:.4} dz={:+.4}", s - h);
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
            "{label}: xs={i} peak Q {got_q:.2} vs HEC-RAS {hec_q:.2} ({pct:.3}% > {PEAK_Q_LIMIT_PCT}%)"
        );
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
