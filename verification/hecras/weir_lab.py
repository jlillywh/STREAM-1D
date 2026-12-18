#!/usr/bin/env python3
"""Controlled HEC-RAS 7.0.2 bridge-road weir experiment (`weir_lab`).

Copies Beaver Creek (Example 2) to the temp work folder `weir_lab` (originals
under OneDrive are never modified), edits `BEAVCREK.g01` to create a perfectly
level rectangular bridge roadway weir of exact length L = 1000 ft (stations
200..1200, constant high chord = 217.0 ft on US and DS faces, ground raised to
250.0 ft outside [200, 1200] on bounding sections 5.41 and 5.39, WeirC = 2.6,
MaxSubmerge = 0.99, Pressure+Weir high-flow method), deletes stale `.g01.hdf`
so HEC-RAS rebuilds it, sweeps tailwater (`Dn Type = 1`, Known WS) across free
flow through ~99% submergence, and verifies HEC-RAS's exact submergence
definition and discharge reduction curve.

Modes:
  default       Primary `weir_lab` sweep (original Beaver Creek channel/plan
                tolerances, Q = 30,000 cfs, MaxSubmerge = 0.99, 25 profiles).
  --low-q       Invariance sweep on `weir_lab` at Q = 8,000 cfs (10x smaller
                HV_2, 22 profiles).
  --low-hv      Isolated low-velocity-head sweep in `weir_lab_lowhv` (deepened
                overbank box elev 180 ft, uniform n = 0.04, HV_2 ~ 0.007 ft,
                MaxSubmerge = 0.998, tight plan tol) to measure the pure 10-knot
                reduction curve through 0.996 submergence.
"""

from __future__ import annotations

import argparse
import csv
import re
import subprocess
import sys
from pathlib import Path

import h5py

HECRAS_DIR = Path(__file__).resolve().parent
RUN_HECRAS = HECRAS_DIR / "run_hecras.py"
SRC_PROJECT = Path(
    "/mnt/c/Users/jason/OneDrive/Documents/Hydraulics/HecRas Projects/"
    "Example_Projects_7_0/Applications Guide/Example 2 - Beaver Creek"
)
WORK_ROOT = Path("/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras")
PRJ_NAME = "BEAVCREK.prj"
PLAN_ID = "p01"
GEOM_NAME = "BEAVCREK.g01"
FLOW_NAME = "BEAVCREK.f01"
RIVER_NAME = "Beaver Creek"
REACH_NAME = "Kentwood"
BRIDGE_RS = "5.4"
US_XS_RS = "5.41"
DS_XS_RS = "5.39"

# Controlled clean weir geometry parameters
DECK_STA_L = 200.0
DECK_STA_R = 1200.0
WEIR_LENGTH = DECK_STA_R - DECK_STA_L  # 1000.0 ft
WEIR_CREST = 217.0
WEIR_COEF = 2.6
MAX_SUBMERGE = 0.99
WALL_ELEV = 250.0

# Original 10-point Figure 5-8 curve in task / engine (9th knot = 0.994, 0.40)
FIG58_TASK_POINTS: list[tuple[float, float]] = [
    (0.76, 1.0),
    (0.84, 0.985),
    (0.88, 0.96),
    (0.90, 0.93),
    (0.92, 0.88),
    (0.94, 0.82),
    (0.96, 0.72),
    (0.98, 0.575),
    (0.994, 0.40),
    (1.0, 0.0),
]

# Exact HEC-RAS 7.0.2 10-point piecewise-linear curve recovered in weir_lab
# (9th knot is (0.995, 0.350), giving exact slopes -15.0 on [0.98,0.995] and -70.0 on [0.995,1.0])
HECRAS_CURVE_POINTS: list[tuple[float, float]] = [
    (0.76, 1.0),
    (0.84, 0.985),
    (0.88, 0.96),
    (0.90, 0.93),
    (0.92, 0.88),
    (0.94, 0.82),
    (0.96, 0.72),
    (0.98, 0.575),
    (0.995, 0.35),
    (1.0, 0.0),
]

# Primary 25-profile sweep for `weir_lab` (Q = 30,000 cfs, MaxSubmerge = 0.99)
PRIMARY_PROFILES: list[tuple[str, float, float]] = [
    ("P01", 30000.0, 210.00),
    ("P02", 30000.0, 215.00),
    ("P03", 30000.0, 216.50),
    ("P04", 30000.0, 217.50),
    ("P05", 30000.0, 218.20),
    ("P06", 30000.0, 218.80),
    ("P07", 30000.0, 219.20),
    ("P08", 30000.0, 219.32),
    ("P09", 30000.0, 219.44),
    ("P10", 30000.0, 219.56),
    ("P11", 30000.0, 219.68),
    ("P12", 30000.0, 219.80),
    ("P13", 30000.0, 220.00),
    ("P14", 30000.0, 220.30),
    ("P15", 30000.0, 220.60),
    ("P16", 30000.0, 221.00),
    ("P17", 30000.0, 221.40),
    ("P18", 30000.0, 221.80),
    ("P19", 30000.0, 222.20),
    ("P20", 30000.0, 222.60),
    ("P21", 30000.0, 223.00),
    ("P22", 30000.0, 223.50),
    ("P23", 30000.0, 224.00),
    ("P24", 30000.0, 224.20),
    ("P25", 30000.0, 224.60),
]

# Supplementary Q = 8,000 cfs sweep on unchanged `weir_lab` geometry
LOW_Q_PROFILES: list[tuple[str, float, float]] = [
    (f"Q{k + 1:02d}", 8000.0, 216.54 + 0.18 * k) for k in range(20)
]

# Supplementary low-velocity-head sweep (`weir_lab_lowhv`, HV_2 ~ 0.007 ft)
LOW_HV_PROFILES: list[tuple[str, float, float]] = [
    (f"D{k + 1:02d}", 25000.0, w)
    for k, w in enumerate(
        [
            215.00, 217.50, 218.00, 218.50, 219.00,
            219.30, 219.60, 219.90, 220.20, 220.50,
            220.80, 221.10, 221.40, 221.70, 222.00,
            222.20, 222.50, 222.80, 223.10, 223.40,
            223.70, 224.00, 224.40, 224.80, 225.60,
        ]
    )
]


def interp_curve(sub: float, pts: list[tuple[float, float]]) -> float:
    if sub <= pts[0][0]:
        return pts[0][1]
    if sub >= pts[-1][0]:
        return pts[-1][1]
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        if x0 <= sub <= x1:
            t = (sub - x0) / (x1 - x0)
            return y0 + t * (y1 - y0)
    return pts[-1][1]


def f_fig58(sub: float) -> float:
    return interp_curve(sub, FIG58_TASK_POINTS)


def f_hecras(sub: float) -> float:
    return interp_curve(sub, HECRAS_CURVE_POINTS)


def hecras_tw_weight(s_eg2: float) -> float:
    """Exact HEC-RAS 7.0.2 weight w on WS_2 in TW_eff = EG_2 - w*(EG_2 - WS_2).

    When s_EG2 = (EG_2 - z_crest) / (EG_3 - z_crest) <= 0.95, w = 1 (pure WS_2).
    Above 0.95, w shrinks piecewise linearly/quadratically/cubically at
    breakpoints 0.95, 0.97, and 0.99, blending TW_eff smoothly toward EG_2.
    """
    if s_eg2 >= 1.0:
        return 0.0
    w = 1.0
    if s_eg2 > 0.95:
        w *= (1.0 - s_eg2) / 0.05
    if s_eg2 > 0.97:
        w *= (1.0 - s_eg2) / 0.03
    if s_eg2 > 0.99:
        w *= (1.0 - s_eg2) / 0.01
    return max(0.0, min(1.0, w))


def hecras_effective_submergence(
    eg3: float, ws2: float, eg2: float, crest: float
) -> tuple[float, float, float]:
    """Return (sub_eff, tw_eff, frac_hv2) matching HEC-RAS 7.0.2 bridge weir."""
    h = eg3 - crest
    if h <= 0.0:
        return 0.0, ws2, 0.0
    s_eg2 = (eg2 - crest) / h
    w = hecras_tw_weight(s_eg2)
    tw_eff = eg2 - w * (eg2 - ws2)
    sub_eff = max(0.0, (tw_eff - crest) / h)
    return sub_eff, tw_eff, 1.0 - w


def _fmt8(val: float) -> str:
    """Format a number in HEC-RAS 8-character fixed-width field."""
    if abs(val - round(val)) < 1e-9:
        s = f"{int(round(val))}"
    else:
        s = f"{val:.3f}".rstrip("0").rstrip(".")
    if len(s) > 8:
        s = f"{val:.2f}"
    return f"{s:>8s}"


def _format_fixed8_lines(values: list[float], per_line: int = 10) -> list[str]:
    lines: list[str] = []
    for i in range(0, len(values), per_line):
        chunk = values[i : i + per_line]
        lines.append("".join(_fmt8(v) for v in chunk))
    return lines


def _parse_fixed8_pairs(lines: list[str]) -> list[tuple[float, float]]:
    nums: list[float] = []
    for line in lines:
        for i in range(0, len(line), 8):
            token = line[i : i + 8].strip()
            if token:
                nums.append(float(token))
    if len(nums) % 2 != 0:
        raise ValueError(f"Odd number of Sta/Elev values: {len(nums)}")
    return [(nums[i], nums[i + 1]) for i in range(0, len(nums), 2)]


def _interp_elev(pts: list[tuple[float, float]], sta: float) -> float:
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        if x0 <= sta <= x1:
            if abs(x1 - x0) < 1e-12:
                return y1
            t = (sta - x0) / (x1 - x0)
            return y0 + t * (y1 - y0)
    raise ValueError(f"Station {sta} outside range [{pts[0][0]}, {pts[-1][0]}]")


def _raise_ground_outside_deck(
    pts: list[tuple[float, float]],
    sta_l: float,
    sta_r: float,
    wall_elev: float,
) -> list[tuple[float, float]]:
    """Replace ground outside [sta_l, sta_r] with vertical walls up to wall_elev."""
    x_min = pts[0][0]
    x_max = pts[-1][0]
    y_l = round(_interp_elev(pts, sta_l), 2)
    y_r = round(_interp_elev(pts, sta_r), 2)
    interior = [(x, y) for (x, y) in pts if sta_l < x < sta_r]
    return [
        (x_min, wall_elev),
        (sta_l, wall_elev),
        (sta_l, y_l),
        *interior,
        (sta_r, y_r),
        (sta_r, wall_elev),
        (x_max, wall_elev),
    ]


def edit_geometry(
    geom_path: Path,
    *,
    max_submerge: float = MAX_SUBMERGE,
    low_hv_box: bool = False,
) -> dict[str, object]:
    """Edit BEAVCREK.g01 in-place (preserving CRLF) for the clean bridge weir."""
    raw = geom_path.read_bytes()
    newline = "\r\n" if b"\r\n" in raw else "\n"
    lines = raw.decode("utf-8", errors="replace").splitlines()

    out_lines: list[str] = []
    i = 0
    current_type: int | None = None
    current_rs: str | None = None
    edited_xs: list[str] = []
    edited_bridge = False

    while i < len(lines):
        line = lines[i]
        m_node = re.match(r"^Type RM Length L Ch R\s*=\s*(\d+)\s*,\s*([^,]+),", line)
        if m_node:
            current_type = int(m_node.group(1))
            current_rs = m_node.group(2).strip()
            out_lines.append(line)
            i += 1
            continue

        if (
            current_type == 1
            and current_rs in {US_XS_RS, DS_XS_RS}
            and line.startswith("#Sta/Elev=")
        ):
            count = int(line.split("=", 1)[1].strip())
            n_data_lines = (count + 4) // 5
            if low_hv_box:
                # Deepened overbank box (elev 180 ft) with unchanged opening [450, 647] at 204 ft
                new_pts = [
                    (0.0, WALL_ELEV),
                    (DECK_STA_L, WALL_ELEV),
                    (DECK_STA_L, 180.0),
                    (449.0, 180.0),
                    (450.0, 204.0),
                    (647.0, 204.0),
                    (648.0, 180.0),
                    (DECK_STA_R, 180.0),
                    (DECK_STA_R, WALL_ELEV),
                    (1850.0, WALL_ELEV),
                ]
            else:
                old_pts = _parse_fixed8_pairs(lines[i + 1 : i + 1 + n_data_lines])
                new_pts = _raise_ground_outside_deck(
                    old_pts, DECK_STA_L, DECK_STA_R, WALL_ELEV
                )
            flat = [v for pair in new_pts for v in pair]
            out_lines.append(f"#Sta/Elev= {len(new_pts)} ")
            out_lines.extend(_format_fixed8_lines(flat, per_line=10))
            edited_xs.append(current_rs)
            i += 1 + n_data_lines
            continue

        if (
            low_hv_box
            and current_type == 1
            and current_rs in {US_XS_RS, DS_XS_RS}
            and line.startswith("#Mann=")
        ):
            cnt = int(line.split("=", 1)[1].split(",")[0].strip())
            n_data_lines = (cnt + 2) // 3
            out_lines.append("#Mann= 3 , 0 , 0 ")
            out_lines.extend(
                _format_fixed8_lines([0, 0.04, 0, 450, 0.04, 0, 647, 0.04, 0], 9)
            )
            i += 1 + n_data_lines
            continue

        if (
            current_type == 3
            and current_rs == BRIDGE_RS
            and line.startswith("Deck Dist Width WeirC")
        ):
            out_lines.append(line)
            param_line = lines[i + 1]
            parts = param_line.split(",")
            num_up_old = int(parts[4].strip())
            num_dn_old = int(parts[5].strip())
            old_up_lines = 3 * ((num_up_old + 9) // 10)
            old_dn_lines = 3 * ((num_dn_old + 9) // 10)

            parts[2] = f"{WEIR_COEF}"
            parts[4] = " 6"
            parts[5] = " 6"
            parts[8] = f" {max_submerge}"
            parts[9] = " 0"
            out_lines.append(",".join(parts))

            deck_sta = [DECK_STA_L, 450.0, 450.0, 647.0, 647.0, DECK_STA_R]
            deck_hi = [WEIR_CREST] * 6
            deck_lo = [200.0, 200.0, 215.7, 215.7, 200.0, 200.0]
            for _face in range(2):
                out_lines.extend(_format_fixed8_lines(deck_sta, per_line=10))
                out_lines.extend(_format_fixed8_lines(deck_hi, per_line=10))
                out_lines.extend(_format_fixed8_lines(deck_lo, per_line=10))

            edited_bridge = True
            i += 2 + old_up_lines + old_dn_lines
            continue

        if current_type == 3 and current_rs == BRIDGE_RS and line.startswith("BC HTab HWMax="):
            out_lines.append("BC HTab HWMax=240")
            i += 1
            continue

        out_lines.append(line)
        i += 1

    if set(edited_xs) != {US_XS_RS, DS_XS_RS} or not edited_bridge:
        raise RuntimeError(
            f"Geometry edit incomplete: edited_xs={edited_xs}, edited_bridge={edited_bridge}"
        )

    geom_path.write_bytes((newline.join(out_lines) + newline).encode("utf-8"))
    return {
        "edited_xs": edited_xs,
        "edited_bridge": edited_bridge,
        "deck_sta": (DECK_STA_L, DECK_STA_R),
        "crest": WEIR_CREST,
        "weir_c": WEIR_COEF,
        "max_submerge": max_submerge,
        "low_hv_box": low_hv_box,
    }


def tighten_plan_tolerances(plan_path: Path) -> None:
    """Tighten steady-flow tolerances (preserving CRLF) for precision sweeps."""
    raw = plan_path.read_bytes().decode("utf-8", errors="replace")
    raw = re.sub(r"^Std Step Tol=.*$", "Std Step Tol= 0.0001 ", raw, flags=re.M)
    raw = re.sub(r"^Flow Tol Ratio=.*$", "Flow Tol Ratio= 0.00001 ", raw, flags=re.M)
    raw = re.sub(r"^Num of Std Step Trials=.*$", "Num of Std Step Trials= 40 ", raw, flags=re.M)
    plan_path.write_bytes(raw.replace("\r\n", "\n").replace("\n", "\r\n").encode("utf-8"))


def write_flow_file(flow_path: Path, profiles: list[tuple[str, float, float]]) -> None:
    """Write BEAVCREK.f01 with N profiles and Known WS downstream boundaries (CRLF)."""
    newline = "\r\n"
    names = ",".join(p[0] for p in profiles)
    qs = [p[1] for p in profiles]

    lines: list[str] = [
        "Flow Title=Weir Lab Controlled Submergence Sweep",
        "Program Version=4.20",
        f"Number of Profiles= {len(profiles)} ",
        f"Profile Names={names}",
        f"River Rch & RM={RIVER_NAME},{REACH_NAME:<16s},5.99    ",
    ]
    lines.extend(_format_fixed8_lines(qs, per_line=10))

    for idx, (_name, _q, dn_ws) in enumerate(profiles, start=1):
        lines.append(
            f"Boundary for River Rch & Prof#={RIVER_NAME},{REACH_NAME:<16s}, {idx} "
        )
        lines.append("Up Type= 0 ")
        lines.append("Dn Type= 1 ")
        lines.append(f"Dn Known WS={dn_ws:.3f}")

    lines.extend(
        [
            "DSS Import StartDate=",
            "DSS Import StartTime=",
            "DSS Import EndDate=",
            "DSS Import EndTime=",
            "DSS Import GetInterval= 0 ",
            "DSS Import Interval=",
            "DSS Import GetPeak= 0 ",
            "DSS Import FillOption= 0 ",
        ]
    )
    flow_path.write_bytes((newline.join(lines) + newline).encode("utf-8"))


def run_cmd(args: list[str]) -> str:
    proc = subprocess.run(args, capture_output=True, text=True, check=False)
    if proc.stdout.strip():
        print(proc.stdout.strip())
    if proc.stderr.strip():
        print(proc.stderr.strip(), file=sys.stderr)
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed (rc={proc.returncode}): {' '.join(args)}")
    return proc.stdout


def load_bridge_csv(csv_path: Path, nprof: int) -> dict[tuple[int, int], list[float | None]]:
    """Return {(updn, var_id): [val_p1, ..., val_pN]} for bridge RS 5.4."""
    data: dict[tuple[int, int], list[float | None]] = {}
    with csv_path.open("r", encoding="utf-8") as fh:
        reader = csv.DictReader(fh)
        for row in reader:
            if row["rs"].strip() != BRIDGE_RS:
                continue
            updn = int(row["updn"])
            var_id = int(row["var_id"])
            vals: list[float | None] = []
            for p in range(1, nprof + 1):
                s = row[f"p{p}"].strip()
                vals.append(float(s) if s != "" else None)
            data[(updn, var_id)] = vals
    return data


def load_xs_hdf(hdf_path: Path) -> dict[str, dict[str, list[float]]]:
    """Return {rs: {'ws': [...], 'eg': [...], 'q': [...]}} from plan HDF."""
    out: dict[str, dict[str, list[float]]] = {}
    with h5py.File(hdf_path, "r") as f:
        attrs = f["Geometry/Cross Sections/Attributes"][:]
        cs = f["Results/Steady/Output/Output Blocks/Base Output/Steady Profiles/Cross Sections"]
        ws = cs["Water Surface"][:]
        eg = cs["Energy Grade"][:]
        flow = cs["Flow"][:]
        for x_idx in range(len(attrs)):
            rs = attrs[x_idx]["RS"]
            if isinstance(rs, (bytes, bytearray)):
                rs = rs.decode("utf-8", errors="replace")
            rs = str(rs).strip()
            out[rs] = {
                "ws": [float(v) for v in ws[:, x_idx]],
                "eg": [float(v) for v in eg[:, x_idx]],
                "q": [float(v) for v in flow[:, x_idx]],
            }
    return out


def verify_rebuilt_geom_hdf(geom_hdf: Path) -> dict[str, object]:
    if not geom_hdf.is_file():
        raise RuntimeError(f"Expected rebuilt geometry HDF not found: {geom_hdf}")
    with h5py.File(geom_hdf, "r") as f:
        attr = f["Geometry/Structures/Attributes"][0]
        prof = f["Geometry/Structures/Profile Data"][:]
        tinfo = f["Geometry/Structures/Table Info"][0]
        us_i, us_n = int(tinfo["US BR Weir Profile (Index)"]), int(tinfo["US BR Weir Profile (Count)"])
        ds_i, ds_n = int(tinfo["DS BR Weir Profile (Index)"]), int(tinfo["DS BR Weir Profile (Count)"])
        return {
            "weir_coef": float(attr["Weir Coef"]),
            "max_submerge": float(attr["Weir Max Submergence"]),
            "weir_shape": attr["Weir Shape"].decode("utf-8", errors="replace").strip(),
            "us_weir_profile": prof[us_i : us_i + us_n].tolist(),
            "ds_weir_profile": prof[ds_i : ds_i + ds_n].tolist(),
        }


def analyze_results(
    profiles: list[tuple[str, float, float]],
    br: dict[tuple[int, int], list[float | None]],
    xs: dict[str, dict[str, list[float]]],
) -> list[dict[str, float | str | None]]:
    rows: list[dict[str, float | str | None]] = []
    for idx, (pname, q_in, dn_ws) in enumerate(profiles):
        eg3 = xs[US_XS_RS]["eg"][idx]
        ws3 = xs[US_XS_RS]["ws"][idx]
        ws2 = xs[DS_XS_RS]["ws"][idx]
        eg2 = xs[DS_XS_RS]["eg"][idx]

        ws_u0 = br[(0, 2)][idx]
        eg_u0 = br[(0, 3)][idx]
        ws_u1 = br[(1, 2)][idx]
        eg_u1 = br[(1, 3)][idx]
        q_weir = br[(0, 94)][idx]
        q_br = br[(0, 132)][idx]
        w_area = br[(0, 95)][idx]
        w_sta_l = br[(0, 96)][idx]
        w_sta_r = br[(0, 97)][idx]
        w_hmax = br[(0, 98)][idx]
        w_havg = br[(0, 99)][idx]
        sub_rep = br[(0, 100)][idx]
        w_tw = br[(0, 102)][idx]

        h_eg3 = eg3 - WEIR_CREST
        h_u0 = (eg_u0 - WEIR_CREST) if eg_u0 is not None else None
        h_u1 = (eg_u1 - WEIR_CREST) if eg_u1 is not None else None

        q_free_eg3 = WEIR_COEF * WEIR_LENGTH * (h_eg3**1.5) if h_eg3 > 0 else 0.0
        q_free_u1 = (
            WEIR_COEF * WEIR_LENGTH * (h_u1**1.5)
            if (h_u1 is not None and h_u1 > 0)
            else None
        )

        fac_eg3 = (q_weir / q_free_eg3) if (q_weir is not None and q_free_eg3 > 0) else None
        fac_u1 = (
            (q_weir / q_free_u1)
            if (q_weir is not None and q_free_u1 is not None and q_free_u1 > 0)
            else None
        )

        sub_ws2_eg3 = (ws2 - WEIR_CREST) / h_eg3 if h_eg3 > 0 else None
        sub_eg2_eg3 = (eg2 - WEIR_CREST) / h_eg3 if h_eg3 > 0 else None
        sub_u1_eg3 = (ws_u1 - WEIR_CREST) / h_eg3 if (ws_u1 is not None and h_eg3 > 0) else None
        sub_ws2_u1 = (ws2 - WEIR_CREST) / h_u1 if (h_u1 is not None and h_u1 > 0) else None
        sub_eg2_u1 = (eg2 - WEIR_CREST) / h_u1 if (h_u1 is not None and h_u1 > 0) else None

        sub_eff_u1, tw_eff_u1, frac_pred_u1 = (
            hecras_effective_submergence(eg_u1, ws2, eg2, WEIR_CREST)
            if eg_u1 is not None
            else (None, None, None)
        )
        sub_eff_eg3, tw_eff_eg3, frac_pred_eg3 = hecras_effective_submergence(
            eg3, ws2, eg2, WEIR_CREST
        )

        frac_meas_u1 = None
        if (
            sub_rep is not None
            and sub_ws2_u1 is not None
            and sub_eg2_u1 is not None
            and abs(sub_eg2_u1 - sub_ws2_u1) > 1e-9
        ):
            frac_meas_u1 = (sub_rep - sub_ws2_u1) / (sub_eg2_u1 - sub_ws2_u1)

        rows.append(
            {
                "profile": pname,
                "q_in": q_in,
                "dn_ws": dn_ws,
                "ws3": ws3,
                "eg3": eg3,
                "ws2": ws2,
                "eg2": eg2,
                "hv2": eg2 - ws2,
                "ws_u0": ws_u0,
                "eg_u0": eg_u0,
                "ws_u1": ws_u1,
                "eg_u1": eg_u1,
                "q_weir": q_weir,
                "q_br": q_br,
                "w_area": w_area,
                "w_sta_l": w_sta_l,
                "w_sta_r": w_sta_r,
                "w_hmax": w_hmax,
                "w_havg": w_havg,
                "w_tw": w_tw,
                "sub_rep": sub_rep,
                "h_eg3": h_eg3,
                "h_u0": h_u0,
                "h_u1": h_u1,
                "q_free_eg3": q_free_eg3,
                "fac_eg3": fac_eg3,
                "fac_u1": fac_u1,
                "sub_ws2_eg3": sub_ws2_eg3,
                "sub_eg2_eg3": sub_eg2_eg3,
                "sub_u1_eg3": sub_u1_eg3,
                "sub_ws2_u1": sub_ws2_u1,
                "sub_eg2_u1": sub_eg2_u1,
                "sub_eff_u1": sub_eff_u1,
                "sub_eff_eg3": sub_eff_eg3,
                "frac_meas_u1": frac_meas_u1,
                "frac_pred_u1": frac_pred_u1,
                "fig58_rep": f_fig58(sub_rep) if sub_rep is not None else None,
                "f_ras_rep": f_hecras(sub_rep) if sub_rep is not None else None,
                "f_ras_eg3": f_hecras(sub_eff_eg3),
            }
        )
    return rows


def print_summary(rows: list[dict[str, float | str | None]]) -> None:
    hdr = (
        f"{'Prof':4s} {'DnWS':6s} {'EG3':8s} {'EG_u1':8s} {'WS2':8s} {'HV2':6s} "
        f"{'Havg':6s} {'TW':7s} {'Qweir':8s} {'SubWS2':7s} {'SubEG2':7s} "
        f"{'SubRep':7s} {'SubMod':7s} {'FacEG3':7s} {'Fig58':7s} {'f_RAS':7s}"
    )
    print("\n" + hdr)
    print("-" * len(hdr))

    def fmt(v: object, w: int, d: int) -> str:
        if v is None:
            return f"{'---':>{w}s}"
        return f"{float(v):{w}.{d}f}"

    for r in rows:
        print(
            f"{str(r['profile']):4s} "
            f"{fmt(r['dn_ws'], 6, 2)} "
            f"{fmt(r['eg3'], 8, 4)} "
            f"{fmt(r['eg_u1'], 8, 4)} "
            f"{fmt(r['ws2'], 8, 4)} "
            f"{fmt(r['hv2'], 6, 4)} "
            f"{fmt(r['w_havg'], 6, 3)} "
            f"{fmt(r['w_tw'], 7, 2)} "
            f"{fmt(r['q_weir'], 8, 1)} "
            f"{fmt(r['sub_ws2_u1'], 7, 4)} "
            f"{fmt(r['sub_eg2_u1'], 7, 4)} "
            f"{fmt(r['sub_rep'], 7, 4)} "
            f"{fmt(r['sub_eff_u1'], 7, 4)} "
            f"{fmt(r['fac_eg3'], 7, 4)} "
            f"{fmt(r['fig58_rep'], 7, 4)} "
            f"{fmt(r['f_ras_eg3'], 7, 4)}"
        )


def run_sweep(
    *,
    work_name: str,
    profiles: list[tuple[str, float, float]],
    max_submerge: float = MAX_SUBMERGE,
    low_hv_box: bool = False,
    tight_tol: bool = False,
    skip_copy: bool = False,
    analyze_only: bool = False,
) -> list[dict[str, float | str | None]]:
    work_dir = WORK_ROOT / work_name
    py = sys.executable
    nprof = len(profiles)

    if not analyze_only:
        if not skip_copy:
            run_cmd([py, "-I", str(RUN_HECRAS), "copy", str(SRC_PROJECT), work_name, "--overwrite"])

        geom_path = work_dir / GEOM_NAME
        geom_hdf = work_dir / f"{GEOM_NAME}.hdf"
        plan_hdf = work_dir / f"BEAVCREK.{PLAN_ID}.hdf"
        plan_path = work_dir / f"BEAVCREK.{PLAN_ID}"
        flow_path = work_dir / FLOW_NAME

        edit_info = edit_geometry(
            geom_path, max_submerge=max_submerge, low_hv_box=low_hv_box
        )
        print(f"[{work_name}] Edited geometry:", edit_info)

        if tight_tol:
            tighten_plan_tolerances(plan_path)
            print(f"[{work_name}] Tightened tolerances in {plan_path.name}")

        for stale in (geom_hdf, plan_hdf):
            if stale.exists():
                stale.unlink()
                print(f"[{work_name}] Deleted stale HDF: {stale.name}")

        write_flow_file(flow_path, profiles)
        print(f"[{work_name}] Wrote {nprof} profiles to {flow_path.name}")

        run_cmd([py, "-I", str(RUN_HECRAS), "run", work_name, PRJ_NAME, PLAN_ID, "--timeout", "120"])
        rebuilt = verify_rebuilt_geom_hdf(geom_hdf)
        print(f"[{work_name}] Rebuilt geometry HDF verified:", rebuilt)

        run_cmd(
            [
                py,
                "-I",
                str(RUN_HECRAS),
                "bridges",
                work_name,
                PRJ_NAME,
                RIVER_NAME,
                REACH_NAME,
                str(nprof),
                "--timeout",
                "120",
            ]
        )

    br = load_bridge_csv(work_dir / "BEAVCREK_bridges.csv", nprof)
    xs = load_xs_hdf(work_dir / f"BEAVCREK.{PLAN_ID}.hdf")
    rows = analyze_results(profiles, br, xs)
    print_summary(rows)
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description="Controlled HEC-RAS bridge weir lab.")
    parser.add_argument("--low-q", action="store_true", help="Run Q=8,000 cfs invariance sweep in weir_lab_lowq.")
    parser.add_argument("--low-hv", action="store_true", help="Run low-HV box sweep in weir_lab_lowhv (MaxSubmerge=0.998, tight tol).")
    parser.add_argument("--skip-copy", action="store_true", help="Skip re-copying source project.")
    parser.add_argument("--analyze-only", action="store_true", help="Analyze existing outputs without re-running HEC-RAS.")
    args = parser.parse_args()

    if args.low_hv:
        run_sweep(
            work_name="weir_lab_lowhv",
            profiles=LOW_HV_PROFILES,
            max_submerge=0.998,
            low_hv_box=True,
            tight_tol=True,
            skip_copy=args.skip_copy,
            analyze_only=args.analyze_only,
        )
    elif args.low_q:
        run_sweep(
            work_name="weir_lab_lowq",
            profiles=LOW_Q_PROFILES,
            max_submerge=MAX_SUBMERGE,
            low_hv_box=False,
            tight_tol=False,
            skip_copy=args.skip_copy,
            analyze_only=args.analyze_only,
        )
    else:
        run_sweep(
            work_name="weir_lab",
            profiles=PRIMARY_PROFILES,
            max_submerge=MAX_SUBMERGE,
            low_hv_box=False,
            tight_tol=False,
            skip_copy=args.skip_copy,
            analyze_only=args.analyze_only,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
