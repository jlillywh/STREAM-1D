//! Stage G unsteady-flow parity ladder against HEC-RAS 7.0.2.
//!
//! Every step compares STREAM-1D `try_solve_unsteady` against exact HEC-RAS 7.0.2
//! `.p01.hdf` output across all sections and output times (<= 0.01 ft WSEL,
//! <= 0.5% peak flow, <= 0.01% volume error).

use stream1d::geometry::CrossSection;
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
    for (i, (&got_q, &hec_q)) in reach.max_flow.iter().zip(expected_peak_q.iter()).enumerate() {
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
