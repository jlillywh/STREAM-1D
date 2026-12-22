"""Build verification/fixtures/hecras_critical_creek_mixed.json from saved HEC-RAS 7.0.2 runs.

Reads Applications Guide Example 1 (Critical Creek) mixed-flow runs under
/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras:
  - critical_creek (p02, 63 sections, baseline flows 9000 -> 9500 cfs)
  - mx_q25, mx_q50, mx_q75, mx_q150 (p02, 63 sections, scaled flows)
  - hold_0_15, hold_0_35, hold_0_6, hold_0_9, hold_1_15, hold_1_3, hold_1_75, hold_2_2 (p02, 63 sections)
  - mx_coarse (p01 geometry, 12 sections, mixed flow)

Stores each unique geometry once in `base_payloads` and writes compact JSON (< 400 KB).

Usage:
    python verification/hecras/build_critical_creek_mixed_fixture.py
"""
import argparse
import json
import os
import sys

import h5py

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "oracle"))

import compare_steady_project as csp  # noqa: E402

DEFAULT_BASE = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras"
DEFAULT_OUT = os.path.join(REPO_ROOT, "verification", "fixtures", "hecras_critical_creek_mixed.json")

CASES = [
    ("critical_creek_p02_q100", "p02", "critical_creek", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_q25", "p02", "mx_q25", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_q50", "p02", "mx_q50", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_q75", "p02", "mx_q75", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_q150", "p02", "mx_q150", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_0_15", "p02", "hold_0_15", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_0_35", "p02", "hold_0_35", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_0_6", "p02", "hold_0_6", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_0_9", "p02", "hold_0_9", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_1_15", "p02", "hold_1_15", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_1_3", "p02", "hold_1_3", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_1_75", "p02", "hold_1_75", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p02_hold_2_2", "p02", "hold_2_2", "CRITCREK.g02", "CRITCREK.p02"),
    ("critical_creek_p01_coarse", "p01", "mx_coarse", "CRITCREK.g01", "CRITCREK.p01"),
]


def round_floats(obj, digits=6):
    if isinstance(obj, float):
        return round(obj, digits)
    if isinstance(obj, list):
        return [round_floats(v, digits) for v in obj]
    if isinstance(obj, dict):
        return {k: round_floats(v, digits) for k, v in obj.items()}
    return obj


def build_fixture(base_dir, out_path):
    base_payloads = {}
    river_stations = {}
    cases = []

    for name, geom_key, subdir, geom_file, plan_file in CASES:
        project_dir = os.path.join(base_dir, subdir)
        geom_path = os.path.join(project_dir, geom_file)
        plan_path = os.path.join(project_dir, plan_file)
        hdf_path = plan_path + ".hdf"

        reaches = csp.read_geometry(geom_path)
        (river, reach_name), reach = next(iter(reaches.items()))
        names, ras = csp.hecras_results(hdf_path)

        rows = [
            next(
                k
                for k, n in enumerate(names)
                if n[0] == river
                and n[1] == reach_name
                and csp.number(n[2].split()[0]) == csp.number(xs["rm"])
            )
            for xs in reach["sections"]
        ]
        levels = ras["wsel"][0][rows].astype(float)
        crits = ras["critical"][0][rows].astype(float)
        flows = [round(float(q), 2) for q in ras["q"][0][rows].astype(float)]

        with h5py.File(hdf_path, "r") as f:
            eg_all = f[csp.XS + "Energy Grade"][0]
            egs = [round(float(eg_all[k]), 6) for k in rows]

        p = csp.payload(reach, flows, float(levels[-1]), profile=0)
        fric = csp.friction_method(plan_path)
        regime = csp.flow_regime(plan_path)
        p["friction_slope_method"] = fric
        p["regime"] = regime
        p["upstream_wsel"] = float(levels[0])
        plan_tols = csp.plan_tolerances(plan_path)
        if plan_tols.get("calc_critical_always"):
            p["calc_critical_always"] = True

        if geom_key not in base_payloads:
            base_payloads[geom_key] = round_floats(p, 6)
            river_stations[geom_key] = [xs["rm"] for xs in reach["sections"]]

        cases.append(
            {
                "name": name,
                "geometry": geom_key,
                "flow_rate": flows[0],
                "flow_rates": flows,
                "downstream_wsel": round(float(levels[-1]), 6),
                "upstream_wsel": round(float(levels[0]), 6),
                "friction_slope_method": fric,
                "regime": regime,
                "hecras_wsel": [round(float(w), 6) for w in levels],
                "hecras_eg": egs,
                "hecras_critical_wsel": [round(float(c), 6) for c in crits],
            }
        )

    fixture = {
        "source": (
            "HEC-RAS 7.0.2 runs of Applications Guide Example 1 (Critical Creek, mixed flow): "
            "p02 (63 sections) at 0.15x, 0.25x, 0.35x, 0.5x, 0.6x, 0.75x, 0.9x, 1.0x, 1.15x, "
            "1.3x, 1.5x, 1.75x, and 2.2x discharge plus coarse p01 (12 sections). Shared geometry, feet and cfs."
        ),
        "base_payloads": base_payloads,
        "river_stations": river_stations,
        "cases": cases,
    }

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(fixture, fh, separators=(",", ":"))
        fh.write("\n")
    size = os.path.getsize(out_path)
    print(f"Wrote {out_path} ({len(cases)} cases, {size} bytes)")
    return fixture


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-dir", default=DEFAULT_BASE, help="Directory holding saved HEC-RAS runs")
    parser.add_argument("--out", default=DEFAULT_OUT, help="Output JSON fixture path")
    args = parser.parse_args()
    build_fixture(args.base_dir, args.out)


if __name__ == "__main__":
    main()
