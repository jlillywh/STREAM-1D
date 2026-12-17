//! Damaged inputs must give a message or finite results, never a crash or a run without end.

#![recursion_limit = "512"]

use serde_json::Value;
use stream1d::solvers::{try_solve_steady, SteadyInputs};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Two-sided channel with overbanks, a culvert, a weir, a bridge and a tributary.
fn model() -> Value {
    let section = |station: f64| {
        let bed = station * 0.001;
        serde_json::json!({
            "station": station, "unit_system": "USCustomary",
            "x": [0.0, 20.0, 40.0, 45.0, 75.0, 80.0, 100.0, 120.0],
            "y": [bed + 20.0, bed + 8.0, bed + 7.0, bed, bed, bed + 7.0, bed + 8.0, bed + 20.0],
            "n_stations": [0.0, 40.0, 80.0], "n_values": [0.08, 0.035, 0.08],
            "is_overbank": [true, true, false, false, false, false, true, true],
            "blocked_obstructions": [{"stations": [10.0, 15.0], "elevations": [bed + 12.0, bed + 12.0]}],
            "ineffective_flow_areas": {"left_blocks": [{"station": 30.0, "elevation": bed + 9.0}], "right_blocks": []},
        })
    };
    let sections: Vec<Value> = [1200.0, 1100.0, 900.0, 800.0, 600.0, 500.0, 300.0, 0.0].map(section).to_vec();
    serde_json::json!({
        "cross_sections": sections, "flow_rate": 900.0, "flow_rates": vec![900.0; 8], "regime": 0,
        "num_slices": 50, "max_spacing": 100.0, "coeff_contraction": 0.1, "coeff_expansion": 0.3,
        "downstream_wsel": 6.0, "downstream_bc_type": 0, "downstream_bc_slope": 0.001,
        "downstream_bc_rating_q": [0.0, 2000.0], "downstream_bc_rating_wsel": [1.0, 9.0],
        "levee_left_stations": vec![25.0; 8], "levee_left_elevations": vec![12.0; 8],
        "reach_lengths_left": vec![120.0; 8],
        "culvert_stations": [1150.0], "culvert_shape_types": [1], "culvert_spans": [8.0], "culvert_rises": [6.0],
        "culvert_lengths": [60.0], "culvert_roughness_ns": [0.013], "culvert_barrels": [2],
        "culvert_crest_elevs": [10.0], "culvert_weir_coeffs": [2.6], "culvert_weir_lengths": [60.0],
        "culvert_roadway_stations": [[0.0, 50.0, 120.0]], "culvert_roadway_elevations": [[14.0, 10.0, 14.0]],
        "inline_structure_stations": [850.0], "inline_structure_crest_elevs": [4.0],
        "inline_structure_weir_coeffs": [3.0], "inline_structure_weir_lengths": [50.0],
        "bridge_stations": [550.0], "bridge_low_chords": [9.0], "bridge_high_chords": [11.0],
        "bridge_lengths": [40.0], "bridge_pier_widths": [2.0], "bridge_num_piers": [2],
        "bridge_deck_stations": [[0.0, 120.0]], "bridge_deck_low_elevations": [[9.0, 9.0]],
        "bridge_deck_high_elevations": [[11.0, 11.0]], "bridge_pier_stations": [[55.0, 65.0]],
        "bridge_computation_methods": [0], "bridge_low_flow_methods": [1],
    })
}

/// Paths of every value in the document.
fn paths(v: &Value, at: &str, out: &mut Vec<String>) {
    out.push(at.to_string());
    match v {
        Value::Array(a) => a.iter().enumerate().for_each(|(i, c)| paths(c, &format!("{at}/{i}"), out)),
        Value::Object(o) => o.iter().for_each(|(k, c)| paths(c, &format!("{at}/{k}"), out)),
        _ => {}
    }
}

fn damage(r: &mut Rng, v: &mut Value) -> String {
    let what = r.pick(12);
    match v {
        Value::Array(a) => match what {
            0..=2 => a.clear(),
            3..=5 => { a.pop(); }
            6..=8 => a.reverse(),
            9 => { let c = a.first().cloned(); a.extend(c); }
            _ => *v = Value::Null,
        },
        Value::Number(n) => {
            let old = n.as_f64().unwrap();
            let new = [0.0, -old, -1.0, 1e-9, 1e9, 1e300, old * 100.0, old + 1.0, 2.0, 3.0, 5.0, 7.0][what];
            *v = if n.is_f64() || new.fract() != 0.0 { new.into() } else { (new.clamp(-1e9, 1e9) as i64).into() };
        }
        _ => *v = Value::Null,
    }
    format!("{what}")
}

#[test]
fn damaged_inputs_never_crash() {
    let number = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let base = model();
    let mut all = Vec::new();
    paths(&base, "", &mut all);
    all.retain(|p| !p.is_empty());
    let mut bad = std::collections::BTreeMap::new();
    let (mut solved, mut refused) = (0, 0);
    if std::env::var("BAD_INPUT_TRACE").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let first = number("BAD_INPUT_SEED", 1);
    for seed in first..first + number("BAD_INPUT_CASES", 400) {
        let mut r = Rng(seed);
        let mut doc = base.clone();
        doc["regime"] = r.pick(3).into();
        doc["downstream_bc_type"] = r.pick(4).into();
        doc["bridge_computation_methods"] = vec![r.pick(2)].into();
        let mut done = String::new();
        for _ in 0..1 + r.pick(2) {
            let p = all[r.pick(all.len())].clone();
            if let Some(v) = doc.pointer_mut(&p) {
                done += &format!("{p} #{} ", damage(&mut r, v));
            }
        }
        let Ok(inputs) = serde_json::from_value::<SteadyInputs>(doc) else { continue };
        if std::env::var("BAD_INPUT_TRACE").is_ok() {
            eprintln!("{seed}: {done}");
        }
        let start = std::time::Instant::now();
        let problem = match std::panic::catch_unwind(|| try_solve_steady(&inputs)) {
            Err(e) => Some(format!("panic {:?}", e.downcast_ref::<String>().cloned()
                .or(e.downcast_ref::<&str>().map(|s| s.to_string())))),
            Ok(Err(_)) => { refused += 1; None }
            Ok(Ok(res)) => {
                solved += 1;
                let fields = [&res.wsel, &res.velocity, &res.area, &res.froude, &res.critical_wsel];
                (!fields.iter().all(|f| f.iter().all(|v| v.is_finite()))).then(|| "not finite".to_string())
            }
        };
        if let Some(p) = problem {
            bad.entry(p).or_insert_with(Vec::new).push(format!("{seed}: {done}"));
        }
        if start.elapsed().as_secs_f64() > 20.0 {
            bad.entry("slow".into()).or_insert_with(Vec::new).push(format!("{seed}: {done}"));
        }
    }
    let _ = std::panic::take_hook();
    println!("{solved} solved, {refused} refused");
    for (k, v) in &bad {
        println!("{} {k}\n   {}", v.len(), v[..v.len().min(4)].join("\n   "));
    }
    assert!(bad.is_empty());
}
