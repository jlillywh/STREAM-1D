"""Build verification/fixtures/hecras_critical_creek_mixed.json from saved HEC-RAS 7.0.2 runs.

Reads Applications Guide Example 1 (Critical Creek, plan p02: Modified Geometry Conditions,
63 sections, Mixed Flow) under /mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/critical_creek
and writes the solver inputs plus HEC-RAS water surface, energy grade, and critical elevations.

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

DEFAULT_DIR = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/critical_creek"
DEFAULT_OUT = os.path.join(REPO_ROOT, "verification", "fixtures", "hecras_critical_creek_mixed.json")


def build_fixture(project_dir, out_path):
    geom_path = os.path.join(project_dir, "CRITCREK.g02")
    hdf_path = os.path.join(project_dir, "CRITCREK.p02.hdf")
    plan_path = os.path.join(project_dir, "CRITCREK.p02")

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
    p["friction_slope_method"] = csp.friction_method(plan_path)
    p["regime"] = csp.flow_regime(plan_path)
    p["upstream_wsel"] = float(levels[0])

    fixture = {
        "source": (
            "HEC-RAS 7.0.2 run of Applications Guide Example 1 (CRITCREK.prj, plan p02 "
            "Modified Geometry Conditions, 63 cross sections, Mixed Flow). Feet and cfs."
        ),
        "river": river,
        "reach": reach_name,
        "river_stations": [xs["rm"] for xs in reach["sections"]],
        "payload": p,
        "hecras_wsel": [round(float(w), 6) for w in levels],
        "hecras_eg": egs,
        "hecras_critical_wsel": [round(float(c), 6) for c in crits],
    }

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(fixture, fh, indent=2)
        fh.write("\n")
    print(f"Wrote {out_path} ({len(levels)} sections, {os.path.getsize(out_path)} bytes)")
    return fixture


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dir", default=DEFAULT_DIR, help="Directory holding CRITCREK.g02 / p02.hdf")
    parser.add_argument("--out", default=DEFAULT_OUT, help="Output JSON fixture path")
    args = parser.parse_args()
    build_fixture(args.dir, args.out)


if __name__ == "__main__":
    main()
