"""Build verification/fixtures/hecras_wailupe.json from saved HEC-RAS 7.0.2 runs.

Reads HEC-RAS Wailupe River mixed-flow runs under /mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras:
  - ex_wail1: WAILUPE.g01 / WAILUPE.p01.hdf (3 reaches, 3 profiles, no bridges)
  - ex_wail2: WAILUPE.g02 / WAILUPE.p02.hdf (3 reaches, 3 profiles, 3 bridges on lower reach)
  - new_w0_5 .. new_w1_5: WAILUPE.g02 / WAILUPE.p02.hdf at flow scales 0.5x, 0.75x, 0.9x, 1.2x, 1.5x

Stores each reach geometry once in `base_payloads` (shared by all g02 runs) and writes compact JSON.

Usage:
    python verification/hecras/build_wailupe_fixture.py
"""
import argparse
import json
import math
import os
import sys

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "oracle"))

import compare_steady_project as csp  # noqa: E402

DEFAULT_BASE = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras"
DEFAULT_OUT = os.path.join(REPO_ROOT, "verification", "fixtures", "hecras_wailupe.json")

# (case_prefix, geom_tag, subdir, geom_file, plan_file)
RUNS = [
    ("g01", "g01", "ex_wail1", "WAILUPE.g01", "WAILUPE.p01"),
    ("g02", "g02", "ex_wail2", "WAILUPE.g02", "WAILUPE.p02"),
    ("w0_5", "g02", "new_w0_5", "WAILUPE.g02", "WAILUPE.p02"),
    ("w0_75", "g02", "new_w0_75", "WAILUPE.g02", "WAILUPE.p02"),
    ("w0_9", "g02", "new_w0_9", "WAILUPE.g02", "WAILUPE.p02"),
    ("w1_2", "g02", "new_w1_2", "WAILUPE.g02", "WAILUPE.p02"),
    ("w1_5", "g02", "new_w1_5", "WAILUPE.g02", "WAILUPE.p02"),
]


def round_floats(obj, digits=6):
    if isinstance(obj, float):
        return round(obj, digits) if math.isfinite(obj) else None
    if isinstance(obj, list):
        return [round_floats(v, digits) for v in obj]
    if isinstance(obj, dict):
        return {k: round_floats(v, digits) for k, v in obj.items()}
    return obj


def build_fixture(base_dir, out_path):
    base_payloads = {}
    river_stations = {}
    cases = []

    for case_prefix, geom_tag, subdir, geom_file, plan_file in RUNS:
        project_dir = os.path.join(base_dir, subdir)
        geom_path = os.path.join(project_dir, geom_file)
        plan_path = os.path.join(project_dir, plan_file)
        hdf_path = plan_path + ".hdf"

        reaches = csp.read_geometry(geom_path)
        names, ras = csp.hecras_results(hdf_path)
        fric = csp.friction_method(plan_path)
        regime = csp.flow_regime(plan_path)

        for (river, reach_name), reach in reaches.items():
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
            reach_key = f"{river.lower().replace(' ', '_')}_{reach_name.lower().replace(' ', '_')}"
            geom_slug = f"{geom_tag}_{reach_key}"
            case_slug = f"{case_prefix}_{reach_key}"
            n_profiles = ras["wsel"].shape[0]
            for prof in range(n_profiles):
                levels = ras["wsel"][prof][rows].astype(float)
                crits = ras["critical"][prof][rows].astype(float)
                flows = [round(float(q), 2) for q in ras["q"][prof][rows].astype(float)]
                p = csp.payload(reach, flows, float(levels[-1]), profile=prof)
                p["friction_slope_method"] = fric
                p["regime"] = regime
                p["upstream_wsel"] = float(levels[0])

                if geom_slug not in base_payloads:
                    base_payloads[geom_slug] = round_floats(p, 6)
                    river_stations[geom_slug] = [xs["rm"] for xs in reach["sections"]]

                case_entry = {
                    "name": f"{case_slug}_p{prof + 1}",
                    "geometry": geom_slug,
                    "flow_rate": flows[0],
                    "flow_rates": flows,
                    "downstream_wsel": round(float(levels[-1]), 6),
                    "upstream_wsel": round(float(levels[0]), 6),
                    "friction_slope_method": fric,
                    "regime": regime,
                    "hecras_wsel": [round(float(w), 6) for w in levels],
                }
                if case_prefix in ("g01", "g02"):
                    case_entry["hecras_critical_wsel"] = [
                        round(float(c), 6) if math.isfinite(float(c)) else None for c in crits
                    ]
                cases.append(case_entry)

    fixture = {
        "source": (
            "HEC-RAS 7.0.2 runs of Wailupe River mixed-flow examples: "
            "WAILUPE.g01/p01 (3 reaches x 3 profiles, no bridges), "
            "WAILUPE.g02/p02 (3 reaches x 3 profiles, 3 bridges on lower reach), and "
            "five scaled-flow WAILUPE.g02/p02 runs (0.5x, 0.75x, 0.9x, 1.2x, 1.5x). "
            "Shared per-reach geometry, feet and cfs."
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
