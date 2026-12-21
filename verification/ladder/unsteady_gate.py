#!/usr/bin/env python3
"""Unsteady Stage G parity gate against HEC-RAS 7.0.2.

Usage:
    python verification/ladder/unsteady_gate.py G01 1

Checks every `lad_<step>_*` model (and unseen scaled hydrographs `ladx_<step>_*`,
plus all earlier `[x]` Stage G steps in CHECKLIST.md) against HEC-RAS 7.0.2 `.pXX.hdf`:
- completed == True
- |volume_error_percent| <= 0.01%
- max |WSEL_stream1d - WSEL_hecras| <= 0.0101 ft over all sections & output times
- max |peak_Q_stream1d / peak_Q_hecras - 1| <= 0.5%

Exit 0 = PASS, 2 = step fails, 3 = earlier Stage G step regressed, 4 = models missing.
"""

from __future__ import annotations

import glob
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np

WORK_ROOT = Path("/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras")
REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "verification" / "oracle"))
import compare_unsteady_project as cup  # noqa: E402

LIMIT_FT = 0.0101
LIMIT_VOL_PCT = 0.01
LIMIT_PEAK_Q_PCT = 0.5
HIDDEN = {
    1: (0.62, 0.77, 1.27),
    2: (0.71, 1.12, 1.48),
    3: (0.83, 0.94, 1.71),
}


def _find(folder: Path, pattern: str) -> Path | None:
    for f in sorted(folder.iterdir()):
        if re.fullmatch(pattern, f.name, re.I):
            return f
    return None


def _htab_increment(geom_path: Path) -> float | None:
    txt = geom_path.read_bytes().decode("latin1")
    for line in txt.splitlines():
        if line.startswith("XS HTab Starting El and Incr="):
            parts = line.split("=", 1)[1].split(",")
            if len(parts) >= 2:
                return float(parts[1].strip())
    return None


def evaluate_dir(folder: Path, *, skip: int = 0) -> tuple[bool, str]:
    plan = _find(folder, r".*\.p\d\d")
    if not plan:
        return False, "no plan file"
    hdf = Path(str(plan) + ".hdf")
    if not hdf.is_file():
        return False, "no HEC-RAS .hdf results"
    proj = cup.Project(str(plan), quiet=True)
    p = proj.payload
    if hasattr(proj, "stage"):
        p["downstream"] = proj.stage
    geom = _find(folder, r".*\." + re.search(r"Geom File=(\w+)", plan.read_text(errors="ignore"))[1])
    if geom:
        incr = _htab_increment(geom)
        if incr is not None:
            p["table_increment"] = incr
    plan_txt = plan.read_text(errors="ignore")
    if "UNET Froude Reduction=True" in plan_txt:
        p["mixed_flow"] = True
    res = cup.solve(p)
    if not res["completed"]:
        return False, f"did not complete: {res['warnings'][:2]}"
    vol_err = abs(res["volume_error_percent"])
    levels, flows = proj.hecras_hdf(str(hdf))

    max_dz = 0.0
    mean_dz_sum = 0.0
    mean_dz_n = 0
    max_pq_pct = 0.0
    worst_desc = ""
    for reach, keys, h_ws, h_q in zip(res["reaches"], proj.order, levels, flows):
        s_ws = np.array(reach["wsel"])
        s_q = np.array(reach["flow"])
        n = min(len(s_ws), len(h_ws))
        dz = (s_ws[:n] - h_ws[:n])[skip:]
        dq = (s_q[:n] - h_q[:n])[skip:]
        seen = ~np.isnan(dz).all(axis=0)
        if not seen.any():
            continue
        abs_dz = np.abs(dz[:, seen])
        mean_dz_sum += float(np.nanmean(abs_dz)) * abs_dz.size
        mean_dz_n += abs_dz.size
        local_max = float(np.nanmax(abs_dz))
        if local_max > max_dz:
            max_dz = local_max
            ti, xi = np.unravel_index(int(np.nanargmax(np.nan_to_num(np.abs(dz)))), dz.shape)
            worst_desc = (
                f"{keys[xi][0][1]} RS {keys[xi][1]} h={ti + skip}: "
                f"dz={dz[ti, xi]:+.4f} ft (STREAM={s_ws[ti + skip, xi]:.4f} HEC={h_ws[ti + skip, xi]:.4f}, "
                f"dq={dq[ti, xi]:+.1f} cfs)"
            )
        h_qmax = np.nanmax(np.abs(h_q[skip:n, seen]), axis=0)
        s_qmax = np.max(np.abs(s_q[skip:n, seen]), axis=0)
        valid_q = h_qmax > 1.0
        if valid_q.any():
            pq = float(np.max(np.abs(s_qmax[valid_q] / h_qmax[valid_q] - 1.0)) * 100.0)
            max_pq_pct = max(max_pq_pct, pq)

    if getattr(proj, "storage_order", None) and res.get("storage_area_wsel"):
        h_sa = proj.hecras_hdf_storage(str(hdf))
        if h_sa is not None:
            s_sa = np.array(res["storage_area_wsel"], dtype=float)
            n = min(len(s_sa), len(h_sa))
            dsa = (s_sa[:n] - h_sa[:n])[skip:]
            seen_sa = ~np.isnan(dsa).all(axis=0)
            if seen_sa.any():
                abs_dsa = np.abs(dsa[:, seen_sa])
                mean_dz_sum += float(np.nanmean(abs_dsa)) * abs_dsa.size
                mean_dz_n += abs_dsa.size
                sa_max = float(np.nanmax(abs_dsa))
                if sa_max > max_dz:
                    max_dz = sa_max
                    ti, si = np.unravel_index(int(np.nanargmax(np.nan_to_num(np.abs(dsa)))), dsa.shape)
                    worst_desc = (
                        f"SA {proj.storage_order[si]} h={ti + skip}: "
                        f"dz={dsa[ti, si]:+.4f} ft (STREAM={s_sa[ti + skip, si]:.4f} HEC={h_sa[ti + skip, si]:.4f})"
                    )

    mean_dz = mean_dz_sum / max(mean_dz_n, 1)
    ok = (max_dz <= LIMIT_FT) and (vol_err <= LIMIT_VOL_PCT) and (max_pq_pct <= LIMIT_PEAK_Q_PCT)
    summary = (
        f"mean {mean_dz:.4f} ft, max {max_dz:.4f} ft, peakQ {max_pq_pct:.3f}%, "
        f"volErr {vol_err:.4f}% | {worst_desc}"
    )
    return ok, summary


def _fmt8(v: float) -> str:
    if abs(v - round(v)) < 1e-9:
        s = f"{int(round(v))}"
    else:
        for d in (4, 3, 2, 1):
            s = f"{v:.{d}f}".rstrip("0").rstrip(".")
            if len(s) <= 8:
                break
    return f"{s:>8s}"


def scale_unsteady_case(src: Path, factor: float) -> Path | None:
    """Create a scaled copy of an unsteady case (scaling Flow/Lateral hydrographs and initial flows;
    for Stage Hydrograph boundaries, scales the wave amplitude above t=0 stage)."""
    tag = str(factor).replace(".", "_")
    dst = WORK_ROOT / f"ladx_{src.name[4:]}_{tag}"
    if dst.is_dir():
        shutil.rmtree(dst)
    shutil.copytree(src, dst)
    for f in list(dst.iterdir()):
        if re.search(r"\.(p\d\d\.hdf|g\d\d\.hdf|u\d\d\.hdf|o\d\d|r\d\d|b\d\d|bco\d\d|c\d\d|x\d\d|ic\.o\d\d|dss|log)$", f.name, re.I):
            f.unlink()

    plan = _find(dst, r".*\.p\d\d")
    prj = _find(dst, r".*\.prj")
    assert plan and prj
    flow_ext = re.search(r"Flow File=(\w+)", plan.read_text(errors="ignore"))[1]
    ufile = _find(dst, r".*\." + flow_ext)
    assert ufile
    lines = ufile.read_bytes().decode("latin1").split("\n")
    out: list[str] = []
    i = 0
    has_stage_only = True
    while i < len(lines):
        raw = lines[i]
        s = raw.rstrip("\r")
        if s.startswith("Initial Flow Loc="):
            parts = s.split("=", 1)[1].split(",")
            if len(parts) >= 4:
                q0 = float(parts[3].strip())
                parts[3] = f"{q0 * factor:.2f}"
                out.append("Initial Flow Loc=" + ",".join(parts) + "\r")
                i += 1
                continue
        m = re.match(r"^(Flow Hydrograph|Lateral Inflow Hydrograph|Uniform Lateral Inflow Hydrograph|Stage Hydrograph)=\s*(\d+)", s)
        if m:
            kind, count = m.group(1), int(m.group(2))
            out.append(raw)
            i += 1
            vals: list[float] = []
            while len(vals) < count and i < len(lines):
                row = lines[i].rstrip("\r")
                vals.extend(float(row[j : j + 8]) for j in range(0, len(row), 8) if row[j : j + 8].strip())
                i += 1
            if kind == "Stage Hydrograph":
                base = vals[0]
                scaled = [round(base + (v - base) * factor, 3) for v in vals]
            else:
                has_stage_only = False
                scaled = [round(v * factor, 2) for v in vals]
            for j in range(0, len(scaled), 10):
                out.append("".join(_fmt8(v) for v in scaled[j : j + 10]) + "\r")
            continue
        out.append(raw)
        i += 1

    if has_stage_only:
        # Don't scale Initial Flow Loc when upstream is a Stage Hydrograph with fixed t=0 stage.
        fixed: list[str] = []
        orig_inits = [l for l in ufile.read_bytes().decode("latin1").split("\n") if l.startswith("Initial Flow Loc=")]
        idx = 0
        for l in out:
            if l.startswith("Initial Flow Loc=") and idx < len(orig_inits):
                fixed.append(orig_inits[idx])
                idx += 1
            else:
                fixed.append(l)
        out = fixed

    ufile.write_bytes("\n".join(out).encode("latin1"))
    plan_id = plan.suffix.lstrip(".")
    subprocess.run(
        [sys.executable, str(REPO_ROOT / "verification/hecras/run_hecras.py"), "run", dst.name, prj.name, plan_id, "--timeout", "120"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        check=False,
        timeout=150,
    )
    return dst


def run_group(dirs: list[Path], label: str) -> tuple[int, int]:
    bad = 0
    for d in dirs:
        ok, msg = evaluate_dir(d)
        status = "PASS" if ok else "FAIL"
        print(f"  {label} {status} {d.name}: {msg}")
        if not ok:
            bad += 1
    print(f"{label}: {len(dirs) - bad} of {len(dirs)} cases within {LIMIT_FT:.4f} ft & {LIMIT_VOL_PCT}% vol")
    return bad, len(dirs)


def main() -> None:
    if len(sys.argv) < 3:
        print("Usage: unsteady_gate.py <GXX> <attempt>")
        sys.exit(4)
    step, attempt = sys.argv[1], int(sys.argv[2])
    factors = HIDDEN[(attempt - 1) % 3 + 1]

    own = [Path(p) for p in sorted(glob.glob(str(WORK_ROOT / f"lad_{step}_*")))]
    if not own:
        print(f"no model folders lad_{step}_* found")
        sys.exit(4)

    bad, total = run_group(own, "step")
    if total < 2:
        print("step FAIL: fewer than 2 unsteady cases")
        bad += 1
    if bad == 0:
        unseen = [d for src in own for f in factors if (d := scale_unsteady_case(src, f)) is not None]
        bad += run_group(unseen, "unseen hydrographs")[0]

    checklist = (REPO_ROOT / "verification/ladder/CHECKLIST.md").read_text()
    done_g = [s for s in re.findall(r"- \[x\] (G\d+) ", checklist) if s != step]
    earlier = [Path(p) for s in done_g for p in sorted(glob.glob(str(WORK_ROOT / f"lad_{s}_*")))]
    worse = 0
    if earlier:
        worse, _ = run_group(earlier, "earlier Stage G")

    sys.exit(3 if worse else 2 if bad else 0)


if __name__ == "__main__":
    main()
