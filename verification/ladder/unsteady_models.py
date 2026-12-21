#!/usr/bin/env python3
"""Build synthetic HEC-RAS 7.0.2 unsteady verification models for Stage G of the parity ladder.

Usage:
    python verification/ladder/unsteady_models.py           # build all Stage G steps
    python verification/ladder/unsteady_models.py G01       # build only step G01
    python verification/ladder/unsteady_models.py --list    # list registered cases
"""

from __future__ import annotations

import argparse
import math
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Sequence

from models import (
    CRLF,
    CrossSection,
    WORK_ROOT,
    fmt8,
    format_fixed8_lines,
    write_crlf,
)


@dataclass(frozen=True)
class UnsteadyBoundary:
    river: str
    reach: str
    rm: str
    kind: str  # "Flow Hydrograph", "Stage Hydrograph", "Friction Slope", "Rating Curve", "Lateral Inflow Hydrograph", "Uniform Lateral Inflow Hydrograph"
    interval: str = "1HOUR"
    values: tuple[float, ...] = ()
    slope: float | None = None
    rating_wsel: tuple[float, ...] = ()
    rating_q: tuple[float, ...] = ()
    downstream_rm: str = ""


@dataclass(frozen=True)
class UnsteadyPlan:
    short_id: str
    sim_date: str = "01JAN2026,0000,02JAN2026,0000"
    comp_interval: str = "2MIN"
    output_interval: str = "1HOUR"
    mapping_interval: str = "1HOUR"
    theta: float = 1.0
    unsteady_sf_method: int = 2  # 1=avg conv, 2=avg sf, 3=geom, 4=harm
    steady_sf_method: int = 2
    ztol: float = 0.0001
    mixed_flow: bool = False
    froude_limit: float = 1.0
    froude_power: int = 10


def write_unsteady_project(
    name: str,
    prefix: str,
    sections: Sequence[CrossSection],
    boundaries: Sequence[UnsteadyBoundary],
    initial_flows: Sequence[tuple[str, str, str, float]],
    plan: UnsteadyPlan,
    *,
    htab_incr: float = 0.1,
    htab_pts: int = 200,
    river: str = "River",
    reach: str = "Reach",
    default_ec: tuple[float, float] = (0.0, 0.0),
) -> Path:
    folder = WORK_ROOT / name
    folder.mkdir(parents=True, exist_ok=True)

    # Geometry (.g01)
    total_len = sum(xs.lengths[1] for xs in sections[:-1])
    g_lines: list[str] = [
        f"Geom Title={name}",
        "Program Version=7.02",
        "Viewing Rectangle= 0 , 100 , 50 , 0 ",
        "",
        f"River Reach={river:<16s},{reach:<16s}",
        "Reach XY= 2 ",
        f"{0.0:16.4g}{0.0:16.4g}{0.0:16.4g}{total_len:16.4g}",
        f"Rch Text X Y=0,{total_len / 2.0:.4g}",
        "Reverse River Text= 0 ",
        "",
    ]
    for xs in sections:
        l_l, l_c, l_r = xs.lengths
        bed = min(y for _, y in xs.sta_elev)
        g_lines.append(
            f"Type RM Length L Ch R = 1 ,{xs.rm:<8s},{l_l:.4g},{l_c:.4g},{l_r:.4g}"
        )
        g_lines.append("Node Last Edited Time=Jan/01/2026 00:00:00")
        g_lines.append(f"#Sta/Elev= {len(xs.sta_elev)} ")
        flat_xy: list[float] = []
        for x, y in xs.sta_elev:
            flat_xy.extend((x, y))
        g_lines.extend(format_fixed8_lines(flat_xy, per_line=10))
        g_lines.append(f"#Mann= {len(xs.mann)} , {1 if xs.horiz_n else 0} , 0 ")
        flat_n: list[float] = []
        for s, n in xs.mann:
            flat_n.extend((s, n, 0.0))
        g_lines.extend(format_fixed8_lines(flat_n, per_line=9))
        g_lines.append(f"Bank Sta={xs.banks[0]:g},{xs.banks[1]:g}")
        g_lines.append("XS Rating Curve= 0 ,0")
        g_lines.append(f"XS HTab Starting El and Incr={bed:.4f},{htab_incr:g}, {htab_pts} ")
        g_lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        if xs.ineff:
            g_lines.append(f"#XS Ineff= {len(xs.ineff)} ,{1 if xs.ineff_blocks_mode else 0} ")
            vals: list[str] = []
            for a in xs.ineff:
                vals.append(fmt8(a.left_sta) if a.left_sta is not None else " " * 8)
                vals.append(fmt8(a.right_sta) if a.right_sta is not None else " " * 8)
                vals.append(fmt8(a.elev) if a.elev is not None else " " * 8)
            for i in range(0, len(vals), 9):
                g_lines.append("".join(vals[i : i + 9]))
            g_lines.append("Permanent Ineff=" + ",".join("T" if a.permanent else "F" for a in xs.ineff))
        g_lines.append("")
    write_crlf(folder / f"{prefix}.g01", g_lines)

    # Unsteady Flow (.u01)
    u_lines: list[str] = [
        f"Flow Title={name}",
        "Program Version=7.02",
        "Use Restart= 0 ",
    ]
    for r_name, rc_name, rm, q0 in initial_flows:
        u_lines.append(f"Initial Flow Loc={r_name:<16s},{rc_name:<16s},{rm:<8s},{q0:g}")
    for b in boundaries:
        u_lines.append(
            f"Boundary Location={b.river:<16s},{b.reach:<16s},{b.rm:<8s},{b.downstream_rm:<8s},                ,                ,                "
        )
        if b.kind in (
            "Flow Hydrograph",
            "Stage Hydrograph",
            "Lateral Inflow Hydrograph",
            "Uniform Lateral Inflow Hydrograph",
        ):
            u_lines.append(f"Interval={b.interval}")
            u_lines.append(f"{b.kind}= {len(b.values)} ")
            u_lines.extend(format_fixed8_lines(b.values, per_line=10))
            u_lines.append("Use DSS=False")
        elif b.kind == "Friction Slope":
            assert b.slope is not None
            u_lines.append(f"Friction Slope={b.slope:g}")
        elif b.kind == "Rating Curve":
            u_lines.append(f"Rating Curve= {len(b.rating_wsel)} ")
            pairs: list[float] = []
            for z, q in zip(b.rating_wsel, b.rating_q):
                pairs.extend((z, q))
            u_lines.extend(format_fixed8_lines(pairs, per_line=10))
        else:
            raise ValueError(f"Unsupported boundary kind: {b.kind}")
    u_lines.append("")
    write_crlf(folder / f"{prefix}.u01", u_lines)

    # Plan (.p01)
    p_lines: list[str] = [
        f"Plan Title={name}",
        "Program Version=7.02",
        f"Short Identifier={plan.short_id}",
        f"Simulation Date={plan.sim_date}",
        "Geom File=g01",
        "Flow File=u01",
        "Mixed Flow" if plan.mixed_flow else "Subcritical Flow",
        "K Sum by GR= 0 ",
        "Std Step Tol= 0.0001 ",
        "Critical Tol= 0.0001 ",
        "Num of Std Step Trials= 40 ",
        f"Friction Slope Method= {plan.steady_sf_method} ",
        f"Unsteady Friction Slope Method= {plan.unsteady_sf_method} ",
        f"Computation Interval={plan.comp_interval}",
        f"Output Interval={plan.output_interval}",
        f"Instantaneous Interval={plan.output_interval}",
        f"Mapping Interval={plan.mapping_interval}",
        "Run HTab= 1 ",
        "Run UNet= 1 ",
        "Run Sediment= 0 ",
        "Run PostProcess= 1 ",
        "Run WQNet= 0 ",
        "Run RASMapper= 0 ",
        f"UNET Theta= {plan.theta:g} ",
        f"UNET Theta Warmup= {plan.theta:g} ",
        f"UNET ZTol= {plan.ztol:g} ",
        "UNET ZSATol= 0.01 ",
        "UNET MxIter= 40 ",
        "UNET Max Iter WO Improvement= 0 ",
        "UNET MaxInSteps= 0 ",
        "UNET DtIC= 0 ",
        "UNET DtMin= 0 ",
        "UNET MaxCRTS= 20 ",
        "UNET WFStab= 1 ",
        "UNET SFStab= 1 ",
        "UNET WFX= 1 ",
        "UNET SFX= 1 ",
        "UNET DSS MLevel= 4 ",
        "UNET Pardiso=0",
        "UNET DZMax Abort= 100 ",
        "UNET Use Existing IB Tables=-1 ",
        f"UNET Froude Reduction={'True' if plan.mixed_flow else 'False'}",
        f"UNET Froude Limit= {plan.froude_limit:g} ",
        f"UNET Froude Power= {plan.froude_power} ",
        "UNET Time Slicing=0,0, 5 ",
        "UNET Junction Losses=0",
        "",
    ]
    write_crlf(folder / f"{prefix}.p01", p_lines)

    # Project (.prj)
    prj_lines: list[str] = [
        f"Proj Title={name}",
        "Current Plan=p01",
        f"Default Exp/Contr={default_ec[0]:g},{default_ec[1]:g}",
        "English Units",
        "Geom File=g01",
        "Unsteady File=u01",
        "Plan File=p01",
        "",
    ]
    write_crlf(folder / f"{prefix}.prj", prj_lines)
    return folder


def _trap_channel(
    n_xs: int = 11,
    dx: float = 500.0,
    slope: float = 0.0005,
    z_down: float = 10.0,
    bottom_w: float = 40.0,
    side: float = 2.0,
    height: float = 25.0,
    n_val: float = 0.030,
) -> list[CrossSection]:
    xs_list: list[CrossSection] = []
    for idx in range(n_xs):
        dist_dn = (n_xs - 1 - idx) * dx
        bed = z_down + dist_dn * slope
        L = dx if idx < n_xs - 1 else 0.0
        lb = side * height
        rb = lb + bottom_w
        pts = [(0.0, bed + height), (lb, bed), (rb, bed), (rb + lb, bed + height)]
        xs_list.append(
            CrossSection(
                rm=f"{int(round(dist_dn))}",
                lengths=(L, L, L),
                sta_elev=pts,
                mann=[(0.0, n_val), (lb, n_val), (rb, n_val)],
                banks=(lb, rb),
                exp_contr=(0.0, 0.0),
            )
        )
    return xs_list


def _raised_cosine_wave(base: float, peak: float, hours: int = 24, t_start: int = 2, t_end: int = 14) -> tuple[float, ...]:
    vals: list[float] = []
    for h in range(hours + 1):
        if t_start <= h <= t_end:
            vals.append(round(base + (peak - base) * 0.5 * (1.0 - math.cos(2.0 * math.pi * (h - t_start) / (t_end - t_start))), 2))
        else:
            vals.append(round(base, 2))
    return tuple(vals)


def build_G01() -> list[Path]:
    sections = _trap_channel()
    q_wave = _raised_cosine_wave(500.0, 4000.0)
    # Normal depth at Q=500 cfs on S0=0.0005, b=40, m=2, n=0.03 is 4.005 ft; upstream bed = 12.5 ft -> 16.505 ft.
    z_wave = _raised_cosine_wave(16.505, 24.505)

    out: list[Path] = []
    # 1. Theta = 1.0, Average Friction Slope (default)
    out.append(
        write_unsteady_project(
            "lad_G01_flood_theta1",
            "G01T1",
            sections,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G01T1", theta=1.0, unsteady_sf_method=2),
        )
    )
    # 2. Theta = 0.6, Average Friction Slope
    out.append(
        write_unsteady_project(
            "lad_G01_flood_theta06",
            "G01T06",
            sections,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G01T06", theta=0.6, unsteady_sf_method=2),
        )
    )
    # 3. Theta = 1.0, Average Conveyance (Unsteady Friction Slope Method = 1)
    out.append(
        write_unsteady_project(
            "lad_G01_avg_conveyance",
            "G01AC",
            sections,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G01AC", theta=1.0, unsteady_sf_method=1, steady_sf_method=1),
        )
    )
    # 4. Upstream Stage Hydrograph, Theta = 1.0
    out.append(
        write_unsteady_project(
            "lad_G01_upstream_stage",
            "G01STG",
            sections,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Stage Hydrograph", "1HOUR", z_wave),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G01STG", theta=1.0, unsteady_sf_method=2),
        )
    )
    return out


BUILDERS: dict[str, Callable[[], list[Path]]] = {
    "G01": build_G01,
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("steps", nargs="*", help="Stage G step IDs to build (default: all)")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if args.list:
        for k in sorted(BUILDERS):
            print(k)
        return
    steps = args.steps or list(BUILDERS)
    for step in steps:
        paths = BUILDERS[step]()
        for p in paths:
            print(f"built {step}: {p}")


if __name__ == "__main__":
    main()
