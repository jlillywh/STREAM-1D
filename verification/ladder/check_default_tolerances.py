#!/usr/bin/env python3
"""Audit H-4: Verify Stage A (A02-A14) and Stage B (B01-B13) ladder parity under HEC-RAS 7.0.2
default tolerances (Std Step Tol = 0.01 ft, Critical Tol = 0.01 ft, Num of Std Step Trials = 20,
Flow Tol Ratio = 0.001), including a deep (>= 25 ft) normal-depth A02 boundary case and
A13/A14 supercritical secant-switch cases.

Usage:
    source .agy/env.sh
    python verification/ladder/check_default_tolerances.py [--all | model1 model2 ...]
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

STREAM1D_ROOT = Path(__file__).resolve().parents[2]
WORK_ROOT = Path("/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras")
sys.path.insert(0, str(STREAM1D_ROOT / "verification" / "ladder"))
sys.path.insert(0, str(STREAM1D_ROOT / "verification" / "oracle"))

import models as ladder_models

DEFAULT_SUITE = [
    "lad_A02_normal",
    "lad_A02_critical",
    "lad_A03_combined",
    "lad_A04_c03_e05",
    "lad_A05_meander",
    "lad_A06_overbank_n",
    "lad_A07_auto",
    "lad_A08_normal_nonperm",
    "lad_A09_levees_both",
    "lad_A10_uneven",
    "lad_A11_mixed_ce",
    "lad_A12_compound",
    "lad_A13_slope_and_ce",
    "lad_A13_compound_steep",
    "lad_A14_trapezoid_jump",
    "lad_A14_compound_jump",
    "lad_B01_channel_opening",
    "lad_B02_center_pier",
    "lad_B03_mom_cd20_fw",
    "lad_B04_yarnell_k090",
    "lad_B05_highest_std",
    "lad_B06_stepped_piers",
    "lad_B07_sloping_energy",
    "lad_B08_class_b_mixed",
    "lad_B09_sluice_eg",
    "lad_B10_sagging_free",
    "lad_B11_level_deck_energy",
    "lad_B12_wspro_type1_nopier",
    "lad_B13_combined_skew",
]

LIMIT = 0.0101


def _rewrite_plan_to_defaults(plan_path: Path) -> None:
    raw = plan_path.read_bytes()
    nl = "\r\n" if b"\r\n" in raw else "\n"
    text = raw.decode("latin1")
    replacements = {
        r"^Std Step Tol=.*$": "Std Step Tol= 0.01 ",
        r"^Critical Tol=.*$": "Critical Tol= 0.01 ",
        r"^Num of Std Step Trials=.*$": "Num of Std Step Trials= 20 ",
        r"^Max Error Tol=.*$": "Max Error Tol= 0.3 ",
        r"^Flow Tol Ratio=.*$": "Flow Tol Ratio= 0.001 ",
    }
    lines = text.splitlines()
    out = []
    for ln in lines:
        s = ln.rstrip("\r")
        for pat, rep in replacements.items():
            if re.match(pat, s):
                s = rep
                break
        out.append(s)
    plan_path.write_bytes((nl.join(out) + nl).encode("latin1"))


def _build_deep_normal_a02() -> Path:
    """Build A02 trapezoidal normal-depth boundary case with depth >= 25 ft (26-34 ft)."""
    dst = WORK_ROOT / "lad_deftol_A02_deep_normal_25ft"
    if dst.exists():
        shutil.rmtree(dst)
    dst.mkdir(parents=True)
    # Wide 60 ft bottom, 2:1 side slopes, s0 = 0.0002, n = 0.030, Q = 18k..36k cfs => y_n = 25.5..34.8 ft
    sections = []
    n_sec = 11
    dx = 500.0
    s0 = 0.0002
    z_down = 10.0
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        z0 = round(z_down + s0 * dist, 4)
        # 50 ft tall trapezoidal channel (max depth 50 ft)
        pts = [
            (0.0, round(z0 + 50.0, 4)),
            (100.0, z0),
            (160.0, z0),
            (260.0, round(z0 + 50.0, 4)),
        ]
        sections.append(
            ladder_models.CrossSection(
                rm=f"{int(round(dist))}",
                lengths=(0.0, 0.0, 0.0) if k == n_sec - 1 else (dx, dx, dx),
                sta_elev=pts,
                mann=[(0.0, 0.030)],
                banks=(0.0, 260.0),
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [18000.0, 24000.0, 30000.0, 36000.0]
    pnames = [f"P{i + 1}" for i in range(len(flows))]
    bcs = [ladder_models.BoundarySpec(up_type=0, dn_type=3, dn_val=s0) for _ in flows]
    ladder_models.write_prj(dst / "A02D.prj", "A02 Deep Normal Depth >= 25 ft (Default Tol)")
    ladder_models.write_geometry(dst / "A02D.g01", "A02 Deep Normal Depth", "DeepTrap", "Main", sections)
    ladder_models.write_flow(dst / "A02D.f01", "A02 Deep Normal Depth", "DeepTrap", "Main", pnames, [(sections[0].rm, flows)], bcs)
    ladder_models.write_plan(dst / "A02D.p01", "A02 Deep Normal Depth", "A02_Deep")
    _rewrite_plan_to_defaults(dst / "A02D.p01")
    return dst


def _clone_with_defaults(src_name: str) -> Path:
    src = WORK_ROOT / src_name
    if not src.is_dir():
        raise FileNotFoundError(f"Missing base ladder folder: {src}")
    dst = WORK_ROOT / f"lad_deftol_{src_name[4:]}"
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(src, dst)
    for f in dst.iterdir():
        if re.search(r"\.(p\d\d\.hdf|o\d\d|r\d\d|log)$", f.name, re.I):
            f.unlink()
    plan = sorted(dst.glob("*.p01"))[0]
    _rewrite_plan_to_defaults(plan)
    return dst


def _solve_hecras(dst: Path) -> bool:
    prj = sorted(dst.glob("*.prj"))[0].name
    cmd = [
        sys.executable,
        str(STREAM1D_ROOT / "verification" / "hecras" / "run_hecras.py"),
        "run",
        dst.name,
        prj,
        "p01",
        "--timeout",
        "150",
    ]
    r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180)
    return r.returncode == 0 and any(dst.glob("*.p01.hdf"))


def _compare_dir(dst: Path) -> tuple[list[dict], str | None]:
    plan = sorted(dst.glob("*.p01"))[0]
    hdf = dst / f"{plan.name}.hdf"
    if not hdf.is_file():
        return [], "missing HDF"
    ptxt = plan.read_text(encoding="latin1")
    g_ext = re.search(r"Geom File=(\w+)", ptxt)[1]
    f_ext = re.search(r"Flow File=(\w+)", ptxt)[1]
    geo = sorted(dst.glob(f"*.{g_ext}"))[0]
    flow = sorted(dst.glob(f"*.{f_ext}"))[0]
    cmd = [
        sys.executable,
        "-I",
        str(STREAM1D_ROOT / "verification" / "oracle" / "compare_steady_project.py"),
        str(geo),
        str(hdf),
        "--flow",
        str(flow),
        "--list",
        "1",
    ]
    r = subprocess.run(cmd, capture_output=True, text=True)
    lines = r.stdout.splitlines()
    rows = []
    for i, ln in enumerate(lines):
        m = re.match(r"(.*, profile (\d+)): (\d+) sections.*mean ([\d.]+), max ([\d.]+)", ln)
        if m:
            worst = lines[i + 1].strip() if i + 1 < len(lines) else ""
            rows.append({
                "model": dst.name,
                "profile": int(m.group(2)),
                "sections": int(m.group(3)),
                "mean": float(m.group(4)),
                "max": float(m.group(5)),
                "worst": worst,
            })
    if not rows:
        return [], r.stderr.strip()[-300:] or "no comparison output"
    return rows, None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("models", nargs="*", help="Base lad_* names to run (default: representative A02-B13 suite)")
    parser.add_argument("--all", action="store_true", help="Run every lad_A* and lad_B* model")
    parser.add_argument("--out-json", type=Path, default=Path("/home/jason/Lillywhite_Consulting/scratch/h4_default_tol_report.json"))
    args = parser.parse_args()

    if args.all:
        targets = sorted(p.name for p in WORK_ROOT.glob("lad_[AB]*") if p.is_dir())
    elif args.models:
        targets = args.models
    else:
        targets = DEFAULT_SUITE

    all_rows = []
    failures = []
    total = 0

    # Always run the deep (>= 25 ft) normal-depth A02 boundary case first
    dirs: list[Path] = [_build_deep_normal_a02()]
    for name in targets:
        dirs.append(_clone_with_defaults(name))

    for dst in dirs:
        ok = _solve_hecras(dst)
        if not ok:
            print(f"FAIL {dst.name}: HEC-RAS failed to solve", flush=True)
            failures.append({"model": dst.name, "error": "HEC-RAS solve failed"})
            continue
        rows, err = _compare_dir(dst)
        if err:
            print(f"FAIL {dst.name}: {err}", flush=True)
            failures.append({"model": dst.name, "error": err})
            continue
        model_max = max(r["max"] for r in rows)
        bad = [r for r in rows if r["max"] > LIMIT]
        total += len(rows)
        all_rows.extend(rows)
        status = "PASS" if not bad else f"FAIL ({len(bad)}/{len(rows)})"
        print(f"{status:12s} {dst.name:38s} profiles={len(rows):2d} max={model_max:.4f} ft", flush=True)
        for b in bad:
            print(f"    P{b['profile']}: mean={b['mean']:.4f} max={b['max']:.4f} | {b['worst']}", flush=True)
            failures.append(b)

    passed = total - sum(1 for f in failures if "profile" in f)
    print(f"\nSUMMARY: {passed}/{total} profiles within 0.01 ft under HEC-RAS default tolerances (0.01 ft, 20 trials)")
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps({"total": total, "passed": passed, "failures": failures, "rows": all_rows}, indent=2))
    print(f"Saved report: {args.out_json}")
    return 0 if not failures else 2


if __name__ == "__main__":
    raise SystemExit(main())
