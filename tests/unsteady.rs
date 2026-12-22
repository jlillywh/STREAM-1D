//! Unsteady flow: cases that can be worked out by hand, random rivers, and HEC-RAS projects
//! (`verification/fixtures/hecras_unsteady.json`).
//!
//! `UNSTEADY_CASES` sets the number of random rivers (default 60).

use stream1d::geometry::CrossSection;
use stream1d::solvers::lateral::LateralStructure;
use stream1d::solvers::{
    solve_steady, try_solve_unsteady, Hydrograph, LateralInflow, SteadyInputs, StorageArea, Tributary,
    UnsteadyInputs, UnsteadyResult,
};
use stream1d::utils::UnitSystem;

struct Rng(u64);

impl Rng {
    fn range(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        a + (b - a) * ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn chance(&mut self, p: f64) -> bool {
        self.range(0.0, 1.0) < p
    }
}

/// A trapezoidal section with sides high enough for any level here.
fn section(station: f64, bed: f64, width: f64, side: f64, units: UnitSystem) -> CrossSection {
    let height = 40.0;
    CrossSection {
        station,
        x: vec![0.0, side * height, side * height + width, 2.0 * side * height + width],
        y: vec![bed + height, bed, bed, bed + height],
        n_stations: vec![0.0],
        n_values: vec![0.03],
        unit_system: units,
        ..Default::default()
    }
}

fn canal(count: usize, spacing: f64, slope: f64, width: f64, side: f64, units: UnitSystem) -> SteadyInputs {
    let mut reach = SteadyInputs::default();
    reach.cross_sections = (0..count)
        .rev()
        .map(|i| i as f64 * spacing)
        .map(|station| section(station, station * slope, width, side, units))
        .collect();
    reach
}

fn flow(times: &[f64], values: &[f64]) -> Hydrograph {
    Hydrograph { kind: 0, times: times.to_vec(), values: values.to_vec() }
}

fn level(times: &[f64], values: &[f64]) -> Hydrograph {
    Hydrograph { kind: 1, times: times.to_vec(), values: values.to_vec() }
}

fn run(inputs: &UnsteadyInputs) -> UnsteadyResult {
    let result = try_solve_unsteady(inputs).expect("inputs");
    assert!(result.completed, "{:?}", result.warnings);
    assert!(result.volume_error_percent.abs() < 0.01, "{} % of the water is missing", result.volume_error_percent);
    result
}

/// With constant flow nothing happens, and the levels are those of the steady profile.
#[test]
fn constant_flow_stays_at_the_steady_profile() {
    let mut reach = canal(31, 50.0, 0.0005, 20.0, 2.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(0);
    reach.downstream_wsel = Some(4.0);
    let mut steady = reach.clone();
    steady.flow_rate = 80.0;
    steady.friction_slope_method = Some(1);
    steady.num_slices = Some(2000);
    // The momentum equation has no expansion loss.
    steady.coeff_contraction = Some(0.0);
    steady.coeff_expansion = Some(0.0);
    let expected = solve_steady(&steady).wsel;
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 300.0,
        duration: 36000.0,
        upstream: vec![flow(&[0.0], &[80.0])],
        ..Default::default()
    });
    for (row, q) in result.reaches[0].wsel.iter().zip(&result.reaches[0].flow) {
        for i in 0..row.len() {
            assert!((row[i] - expected[i]).abs() < 0.002, "section {i}: {} instead of {}", row[i], expected[i]);
            assert!((q[i] - 80.0).abs() < 0.01, "section {i}: {} m3/s", q[i]);
        }
    }
}

/// A short deep canal with a closed end fills like a bath.
#[test]
fn a_closed_canal_fills_evenly() {
    let (length, width, inflow) = (1000.0, 50.0, 5.0);
    let mut reach = canal(11, length / 10.0, 0.0, width, 0.0, UnitSystem::Metric);
    reach.flow_rate = 1e-6;
    reach.downstream_bc_type = Some(0);
    reach.downstream_wsel = Some(10.0);
    let hours = 5.0;
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 60.0,
        duration: hours * 3600.0,
        upstream: vec![flow(&[0.0, 600.0], &[0.0, inflow])],
        downstream: Some(flow(&[0.0], &[0.0])),
        ..Default::default()
    });
    let volume = inflow * (hours * 3600.0 - 300.0);
    let expected = 10.0 + volume / (length * width);
    let last = result.reaches[0].wsel.last().unwrap();
    assert!(last.iter().all(|z| (z - expected).abs() < 0.005), "{last:?} instead of {expected}");
    // Half way along, half of the water passes on.
    let middle = result.reaches[0].flow.last().unwrap()[5];
    assert!((middle - 0.5 * inflow).abs() < 0.05, "{middle}");
    assert!((result.volume_in - volume).abs() < 0.01 * volume, "{}", result.volume_in);
}

/// The front of a slow rise in a steep wide canal travels with 5/3 of the mean velocity.
#[test]
fn a_kinematic_wave_travels_at_its_own_speed() {
    let (spacing, count, slope, width, n) = (200.0, 101, 0.002, 200.0, 0.03);
    let mut reach = canal(count, spacing, slope, width, 0.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(slope);
    let times: Vec<f64> = (0..=144).map(|k| k as f64 * 300.0).collect();
    // A small bump on 300 m3/s.
    let values: Vec<f64> =
        times.iter().map(|t| 300.0 + 15.0 * (-((t - 10800.0) / 3600.0f64).powi(2)).exp()).collect();
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 60.0,
        duration: 43200.0,
        upstream: vec![flow(&times, &values)],
        theta: Some(0.6),
        ..Default::default()
    });
    let unit = 307.0 / width;
    let depth = (unit * n / slope.sqrt()).powf(0.6);
    let celerity = 5.0 / 3.0 * unit / depth;
    let peaks = &result.reaches[0].max_flow_time;
    let travelled = peaks[80] - peaks[20];
    let expected = 60.0 * spacing / celerity;
    assert!((travelled / expected - 1.0).abs() < 0.05, "{travelled} s instead of {expected}");
}

/// The tide at the mouth turns the flow round.
#[test]
fn rising_level_downstream_reverses_the_flow() {
    let mut reach = canal(21, 250.0, 0.0001, 60.0, 2.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(0);
    let times: Vec<f64> = (0..=96).map(|k| k as f64 * 900.0).collect();
    let tide: Vec<f64> = times.iter().map(|t| 4.0 - 1.5 * (t / 44700.0 * std::f64::consts::TAU).cos()).collect();
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 300.0,
        duration: 86400.0,
        upstream: vec![flow(&[0.0], &[10.0])],
        downstream: Some(level(&times, &tide)),
        ..Default::default()
    });
    let mouth: Vec<f64> = result.reaches[0].flow.iter().map(|q| q[20]).collect();
    assert!(mouth.iter().copied().fold(f64::INFINITY, f64::min) < -20.0, "{mouth:?}");
    assert!(mouth.iter().copied().fold(0.0, f64::max) > 40.0, "{mouth:?}");
}

/// A level or rating curve below critical depth at the outlet holds no water back.
#[test]
fn a_free_fall_passes_at_critical_depth() {
    let mut reach = canal(21, 100.0, 0.001, 20.0, 0.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(3);
    reach.downstream_bc_rating_q = Some(vec![0.0, 200.0]);
    reach.downstream_bc_rating_wsel = Some(vec![0.05, 0.5]);
    let mut inputs = UnsteadyInputs {
        reach,
        time_step: 120.0,
        duration: 48.0 * 3600.0,
        upstream: vec![flow(&[0.0, 7200.0, 36000.0, 72000.0], &[10.0, 10.0, 80.0, 5.0])],
        ..Default::default()
    };
    let check = |result: UnsteadyResult| {
        let last = result.reaches[0].flow.last().unwrap()[20];
        let depth = result.reaches[0].wsel.last().unwrap()[20];
        let critical = ((5.0f64 / 20.0).powi(2) / 9.81).cbrt();
        assert!((last - 5.0).abs() < 0.02, "{last}");
        assert!((depth - critical).abs() < 0.01, "{depth} instead of {critical}");
    };
    check(run(&inputs));
    inputs.downstream = Some(level(&[0.0], &[0.1]));
    check(run(&inputs));
    inputs.downstream = None;
    inputs.reach.downstream_bc_type = Some(1);
    check(run(&inputs));
}

/// Two equal reaches join: the flows add up and the levels agree.
#[test]
fn flows_add_up_at_a_junction() {
    let units = UnitSystem::USCustomary;
    let joining = canal(6, 500.0, 0.0005, 60.0, 2.0, units);
    let raise = |mut reach: SteadyInputs, dz: f64| {
        reach.cross_sections.iter_mut().for_each(|xs| xs.y.iter_mut().for_each(|y| *y += dz));
        reach
    };
    let mut reach = canal(11, 500.0, 0.0005, 100.0, 2.0, units);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(0.0005);
    reach.tributaries =
        Some(vec![Tributary { reach: Box::new(raise(joining, 1.25)), junction_station: 2500.0, ..Default::default() }]);
    let times: Vec<f64> = (0..=24).map(|k| k as f64 * 3600.0).collect();
    let main: Vec<f64> = times.iter().map(|t| 1000.0 + 1500.0 * (-((t - 21600.0) / 9000.0f64).powi(2)).exp()).collect();
    let side: Vec<f64> = times.iter().map(|t| 400.0 + 900.0 * (-((t - 32400.0) / 9000.0f64).powi(2)).exp()).collect();
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 300.0,
        duration: 86400.0,
        upstream: vec![flow(&times, &main), flow(&times, &side)],
        ..Default::default()
    });
    let [main, side] = &result.reaches[..] else { panic!("two reaches") };
    for t in 0..result.times.len() {
        let (above, joins, below) = (main.flow[t][4], side.flow[t][5], main.flow[t][5]);
        assert!((above + joins - below).abs() < 0.1, "{above} + {joins} is not {below}");
        assert!((side.wsel[t][5] - main.wsel[t][5]).abs() < 1e-3);
    }
}

/// A flood spills over a lateral weir into a pond; what leaves the river is what the pond holds.
#[test]
fn a_storage_area_takes_water_from_the_river() {
    let mut reach = canal(11, 500.0, 0.0005, 100.0, 2.0, UnitSystem::USCustomary);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(0.0005);
    let mut weir = LateralStructure::default();
    weir.upstream_station = 4000.0;
    weir.weir_stations = vec![0.0, 800.0];
    weir.weir_elevations = vec![9.0, 8.6];
    weir.weir_coeff = Some(2.0);
    reach.lateral_structures = Some(vec![weir]);
    let times: Vec<f64> = (0..=36).map(|k| k as f64 * 3600.0).collect();
    let values: Vec<f64> =
        times.iter().map(|t| 1500.0 + 6000.0 * (-((t - 36000.0) / 14000.0f64).powi(2)).exp()).collect();
    let mut inputs = UnsteadyInputs {
        reach,
        time_step: 60.0,
        duration: 36.0 * 3600.0,
        upstream: vec![flow(&times, &values)],
        storage_areas: vec![StorageArea {
            initial_wsel: 4.0,
            elevations: vec![2.0, 20.0],
            volumes: vec![0.0, 18.0 * 4e6],
            lateral_structures: vec![(0, 0)],
            inflow: None,
        }],
        ..Default::default()
    };
    let result = run(&inputs);
    let pond: Vec<f64> = result.storage_area_wsel.iter().map(|z| z[0]).collect();
    let spilled: f64 = result.reaches[0].lateral_flow.iter().skip(1).map(|q| q[0] * 60.0).sum();
    let stored = (pond.last().unwrap() - pond[0]) * 4e6;
    assert!(stored > 1e6, "{stored}");
    assert!((spilled - stored).abs() < 1e-3 * stored, "{spilled} over the weir, {stored} in the pond");
    let peak = |r: &UnsteadyResult| r.reaches[0].max_flow[10];
    let with_pond = peak(&result);
    inputs.storage_areas.clear();
    inputs.reach.lateral_structures = None;
    assert!(peak(&run(&inputs)) > with_pond + 100.0);
}

/// A lateral inflow that is spread along the canal arrives downstream in full.
#[test]
fn lateral_inflow_is_spread_along_the_river() {
    let mut reach = canal(11, 100.0, 0.001, 20.0, 1.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(0.001);
    let result = run(&UnsteadyInputs {
        reach,
        time_step: 60.0,
        duration: 21600.0,
        upstream: vec![flow(&[0.0], &[20.0])],
        lateral_inflows: vec![LateralInflow {
            reach: 0,
            station: 800.0,
            downstream_station: Some(400.0),
            times: vec![0.0],
            flows: vec![12.0],
        }],
        ..Default::default()
    });
    let last = result.reaches[0].flow.last().unwrap();
    for (i, expected) in [(2, 20.0), (3, 23.0), (4, 26.0), (6, 32.0), (10, 32.0)] {
        assert!((last[i] - expected).abs() < 0.01, "section {i}: {} instead of {expected}", last[i]);
    }
}

#[test]
fn bad_inputs_are_named() {
    let mut reach = canal(5, 100.0, 0.001, 20.0, 1.0, UnitSystem::Metric);
    reach.downstream_bc_type = Some(2);
    reach.downstream_bc_slope = Some(0.001);
    let good = UnsteadyInputs {
        reach,
        time_step: 60.0,
        duration: 3600.0,
        upstream: vec![flow(&[0.0], &[20.0])],
        ..Default::default()
    };
    run(&good);
    let bad = |change: &dyn Fn(&mut UnsteadyInputs), words: &str| {
        let mut inputs = good.clone();
        change(&mut inputs);
        let message = try_solve_unsteady(&inputs).expect_err(words);
        assert!(message.contains(words), "{message:?} does not mention {words:?}");
    };
    bad(&|i| i.time_step = 0.0, "time step");
    bad(&|i| i.duration = f64::NAN, "duration");
    bad(&|i| i.duration = 1e12, "too many");
    bad(&|i| i.theta = Some(0.2), "Theta");
    bad(&|i| i.upstream.clear(), "0 upstream hydrographs were given for 1 reaches");
    bad(&|i| i.upstream[0].times = vec![0.0, 1.0], "Upstream hydrograph 1");
    bad(&|i| i.upstream[0].kind = 4, "kind 4");
    bad(&|i| i.downstream = Some(level(&[5.0, 1.0], &[1.0, 1.0])), "downstream hydrograph");
    bad(&|i| i.lateral_inflows = vec![LateralInflow { reach: 3, times: vec![0.0], flows: vec![1.0], ..Default::default() }], "no reach 3");
    bad(&|i| i.storage_areas = vec![StorageArea::default()], "Storage area 1");
    bad(&|i| i.reach.cross_sections.clear(), "section");
}

#[derive(serde::Deserialize)]
struct Project {
    name: String,
    inputs: UnsteadyInputs,
    /// Output times at the start that depend on the first state.
    skip: usize,
    wsel: Vec<Vec<Vec<Option<f64>>>>,
    flow: Vec<Vec<Vec<Option<f64>>>>,
    max_wsel: Vec<Vec<f64>>,
}

#[derive(serde::Deserialize)]
struct Projects {
    cases: Vec<Project>,
}

#[test]
fn hecras_unsteady_projects() {
    let json = include_str!("../verification/fixtures/hecras_unsteady.json");
    let projects: Projects = serde_json::from_str(json).expect("fixture");
    // Mean difference of all levels and of the highest levels (ft), and of the flows (% of the highest).
    let limits = [(0.040, 0.050, 0.45), (0.085, 0.040, 0.10)];
    for (case, limit) in projects.cases.iter().zip(limits) {
        let result = run(&case.inputs);
        let (mut levels, mut flows, mut peaks) = (Vec::new(), Vec::new(), Vec::new());
        for (r, reach) in result.reaches.iter().enumerate() {
            let highest = case.flow[r].iter().flatten().flatten().copied().fold(0.0, f64::max);
            for t in case.skip..reach.wsel.len() {
                for i in 0..reach.wsel[t].len() {
                    levels.extend(case.wsel[r][t][i].map(|z| (reach.wsel[t][i] - z).abs()));
                    flows.extend(case.flow[r][t][i].map(|q| 100.0 * (reach.flow[t][i] - q).abs() / highest));
                }
            }
            peaks.extend(reach.max_wsel.iter().zip(&case.max_wsel[r]).map(|(a, b)| (a - b).abs()));
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let found = (mean(&levels), mean(&peaks), mean(&flows));
        println!("{}: levels {:.3} ft, highest levels {:.3} ft, flows {:.2} %", case.name, found.0, found.1, found.2);
        assert!(found.0 < limit.0 && found.1 < limit.1 && found.2 < limit.2, "{}: {found:?}", case.name);
    }
}

/// Random rivers with random floods: every one must finish, keep its water, and stay put once the
/// flow is constant again.
#[test]
fn random_floods_keep_their_water() {
    let cases = std::env::var("UNSTEADY_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    let mut failures = Vec::new();
    for seed in 1..=cases {
        let mut r = Rng(seed);
        let units = if r.chance(0.5) { UnitSystem::Metric } else { UnitSystem::USCustomary };
        let scale = if units == UnitSystem::Metric { 1.0 } else { 3.28084 };
        let (width, side) = (r.range(5.0, 80.0), r.range(0.0, 3.0));
        let slope = 10f64.powf(r.range(-4.0, -2.0));
        let count = 5 + r.range(0.0, 30.0) as usize;
        let mut reach = canal(count, r.range(50.0, 400.0) * scale, slope, width * scale, side, units);
        for xs in &mut reach.cross_sections {
            let (dz, n) = (r.range(-0.2, 0.2) * scale, r.range(0.025, 0.045));
            xs.y.iter_mut().for_each(|y| *y += dz);
            xs.n_values = vec![n];
        }
        let normal = |depth: f64| {
            let area = (width + side * depth) * depth;
            area / 0.03 * (area / (width + 2.0 * depth * (1.0 + side * side).sqrt())).powf(2.0 / 3.0) * slope.sqrt()
                * scale.powi(3)
        };
        let (low, high) = (normal(r.range(0.2, 2.0)), normal(r.range(2.0, 8.0)));
        reach.downstream_bc_type = Some(2);
        reach.downstream_bc_slope = Some(slope);
        let (rise, fall) = (r.range(0.5, 12.0) * 3600.0, r.range(1.0, 24.0) * 3600.0);
        let times = [0.0, 3600.0, 3600.0 + rise, 3600.0 + rise + fall];
        let duration = 3600.0 + rise + fall + 48.0 * 3600.0;
        let inputs = UnsteadyInputs {
            reach,
            time_step: [60.0, 300.0, 900.0][r.range(0.0, 3.0) as usize],
            duration,
            output_interval: Some(3600.0),
            upstream: vec![flow(&times, &[low, low, high, low])],
            ..Default::default()
        };
        let mut check = |inputs: &UnsteadyInputs| -> bool {
            let result = match try_solve_unsteady(inputs) {
                Ok(result) => result,
                Err(message) => {
                    failures.push(format!("seed {seed}: {message}"));
                    return false;
                }
            };
            let name = format!("seed {seed}: slope {slope:.5}, mixed flow {}", inputs.mixed_flow);
            let reach = &result.reaches[0];
            let missing = result.volume_error_percent.abs();
            let drift = reach.flow.last().unwrap().iter().map(|q| (q / low - 1.0).abs()).fold(0.0, f64::max);
            let above = reach.max_flow.iter().map(|q| q / high - 1.0).fold(0.0, f64::max);
            let warned = result.warnings.iter().any(|w| w.contains("mixed flow option"));
            if !result.completed && warned && !inputs.mixed_flow {
                return true;
            }
            if !result.completed {
                failures.push(format!("{name}: {:?}", result.warnings.last()));
            } else if missing > 0.01 || drift > 0.02 || above > 0.02 && !warned {
                failures.push(format!("{name}: {missing:.4} % missing, {drift:.4} drift, {above:.4} above the inflow"));
            }
            warned
        };
        // Near critical flow the plain equations can make waves; the message then names the cure.
        if check(&inputs) {
            check(&UnsteadyInputs { mixed_flow: true, ..inputs.clone() });
        }
    }
    assert!(failures.is_empty(), "{} of {cases}\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// The HEC-RAS projects with other floods and time steps: the bridges go through every kind of flow.
#[test]
fn random_floods_through_bridges() {
    let cases = std::env::var("UNSTEADY_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
    let json = include_str!("../verification/fixtures/hecras_unsteady.json");
    let projects: Projects = serde_json::from_str(json).expect("fixture");
    let mut failures = Vec::new();
    for seed in 1..=cases {
        let mut r = Rng(seed);
        let mut inputs = projects.cases[seed as usize % 2].inputs.clone();
        inputs.time_step = [30.0, 120.0, 600.0][r.range(0.0, 3.0) as usize];
        inputs.theta = Some(r.range(0.6, 1.0));
        inputs.mixed_flow = r.chance(0.5);
        let name = format!("seed {seed}: step {} s, theta {:?}, mixed flow {}", inputs.time_step, inputs.theta, inputs.mixed_flow);
        for h in &mut inputs.upstream {
            let (scale, start) = (r.range(0.2, 2.5), h.values[0]);
            h.values.iter_mut().for_each(|q| *q = start + scale * (*q - start));
        }
        match try_solve_unsteady(&inputs) {
            Err(message) => failures.push(format!("{name}: {message}")),
            Ok(result) if !result.completed => failures.push(format!("{name}: {:?}", result.warnings)),
            Ok(result) if result.volume_error_percent.abs() > 0.1 => {
                failures.push(format!("{name}: {} % missing", result.volume_error_percent))
            }
            _ => {}
        }
    }
    assert!(failures.is_empty(), "{} of {cases}\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}
