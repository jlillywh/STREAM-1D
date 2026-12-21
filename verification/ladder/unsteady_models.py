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
    BridgeSpec,
    CRLF,
    CrossSection,
    CulvertCrossingSpec,
    CulvertGroupSpec,
    IneffectiveArea,
    InlineGateSpec,
    InlineWeirSpec,
    LateralWeirSpec,
    PierSpec,
    WORK_ROOT,
    _format_bridge_lines,
    _format_culvert_lines,
    _format_inline_lines,
    _format_lateral_lines,
    fmt8,
    format_fixed8_lines,
    format_fixed8_opt_lines,
    write_crlf,
)


@dataclass(frozen=True)
class StorageAreaSpec:
    name: str
    vol_elev: tuple[tuple[float, float], ...]  # (elev_ft, vol_acft)
    initial_elev: float
    x: float = 100.0
    y: float = 3200.0


@dataclass(frozen=True)
class UnsteadyBoundary:
    river: str
    reach: str
    rm: str
    kind: str  # "Flow Hydrograph", "Stage Hydrograph", "Friction Slope", "Rating Curve", "Lateral Inflow Hydrograph", "Uniform Lateral Inflow Hydrograph", "Gate Openings"
    interval: str = "1HOUR"
    values: tuple[float, ...] = ()
    slope: float | None = None
    rating_wsel: tuple[float, ...] = ()
    rating_q: tuple[float, ...] = ()
    downstream_rm: str = ""
    gate_name: str = ""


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
    zsatol: float = 0.01
    warmup_steps: int = 0
    dt_ic: float = 0.0
    mixed_flow: bool = False
    froude_limit: float = 1.0
    froude_power: int = 10


def _format_storage_area_lines(sa: StorageAreaSpec) -> list[str]:
    flat_ve = [v for pair in sa.vol_elev for v in pair]
    return [
        f"Storage Area={sa.name:<16s},{sa.x:g},{sa.y:g}",
        "Storage Area Surface Line= 4 ",
        f"{sa.x - 50:8g}{sa.y - 200:8g}{sa.x + 50:8g}{sa.y - 200:8g}{sa.x + 50:8g}{sa.y + 200:8g}{sa.x - 50:8g}{sa.y + 200:8g}",
        "Storage Area Type= 0 ",
        "Storage Area Area=",
        "Storage Area Min Elev=",
        "Storage Area Is2D=0",
        f"Storage Area Vol Elev= {len(sa.vol_elev)} ",
        *format_fixed8_lines(flat_ve, per_line=10),
        "",
    ]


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
    htab_start_offset: float = 0.0,
    bridges: dict[int, BridgeSpec] | None = None,
    culverts: dict[int, CulvertCrossingSpec] | None = None,
    inline_weirs: dict[int, InlineWeirSpec] | None = None,
    lateral_weirs: dict[int, tuple[LateralWeirSpec, str | None]] | None = None,
    storage_areas: Sequence[StorageAreaSpec] = (),
    bc_htab: tuple[float, float, float] | None = None,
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
    for idx, xs in enumerate(sections):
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
        g_lines.append(f"XS HTab Starting El and Incr={bed + htab_start_offset:.4f},{htab_incr:g}, {htab_pts} ")
        g_lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        if xs.ineff:
            mode_flag = -1 if xs.ineff_blocks_mode else 0
            g_lines.append(f"#XS Ineff= {len(xs.ineff)} ,{mode_flag:2d} ")
            flat_ineff: list[float | None] = []
            for a in xs.ineff:
                flat_ineff.extend((a.left_sta, a.right_sta, a.elev))
            g_lines.extend(format_fixed8_opt_lines(flat_ineff, per_line=9))
            g_lines.append("Permanent Ineff=")
            perm_flags = [f"{('T' if a.permanent else 'F'):>8s}" for a in xs.ineff]
            for i in range(0, len(perm_flags), 10):
                g_lines.append("".join(perm_flags[i : i + 10]))
        g_lines.append("")
        if bridges and idx in bridges:
            bl = list(_format_bridge_lines(bridges[idx]))
            if bc_htab is not None:
                while bl and bl[-1] == "":
                    bl.pop()
                hw_max, tw_max, q_max = bc_htab
                bl.extend([
                    f"BC HTab HWMax={hw_max:g}",
                    f"BC HTab TWMax={tw_max:g}",
                    f"BC HTab MaxFlow={q_max:g}",
                    "",
                ])
            g_lines.extend(bl)
        if culverts and idx in culverts:
            cl = list(_format_culvert_lines(culverts[idx]))
            if bc_htab is not None:
                while cl and cl[-1] == "":
                    cl.pop()
                hw_max, tw_max, q_max = bc_htab
                cl.extend([
                    f"BC HTab HWMax={hw_max:g}",
                    f"BC HTab TWMax={tw_max:g}",
                    f"BC HTab MaxFlow={q_max:g}",
                    "",
                ])
            g_lines.extend(cl)
        if inline_weirs and idx in inline_weirs:
            g_lines.extend(_format_inline_lines(inline_weirs[idx]))
        if lateral_weirs and idx in lateral_weirs:
            lw, sa_name = lateral_weirs[idx]
            ll = list(_format_lateral_lines(lw))
            if sa_name:
                ll = [
                    f"Lateral Weir End=                ,                ,        ,{sa_name:<16s}"
                    if line.startswith("Lateral Weir End=")
                    else line
                    for line in ll
                ]
            g_lines.extend(ll)
    for sa in storage_areas:
        g_lines.extend(_format_storage_area_lines(sa))
    write_crlf(folder / f"{prefix}.g01", g_lines)

    # Unsteady Flow (.u01)
    u_lines: list[str] = [
        f"Flow Title={name}",
        "Program Version=7.02",
        "Use Restart= 0 ",
    ]
    for r_name, rc_name, rm, q0 in initial_flows:
        u_lines.append(f"Initial Flow Loc={r_name:<16s},{rc_name:<16s},{rm:<8s},{q0:g}")
    for sa in storage_areas:
        u_lines.append(f"Initial Storage Elev={sa.name:<16s},{sa.initial_elev:g}")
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
        elif b.kind == "Gate Openings":
            u_lines.append(f"Gate Name={b.gate_name:<12s}")
            u_lines.append(f"Gate Time Interval={b.interval}")
            u_lines.append(f"Gate Openings= {len(b.values)} ")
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
        f"UNET ZSATol= {plan.zsatol:g} ",
        "UNET MxIter= 40 ",
        "UNET Max Iter WO Improvement= 0 ",
        f"UNET MaxInSteps= {plan.warmup_steps} ",
        f"UNET DtIC= {plan.dt_ic:g} ",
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


def _compound_channel(
    n_xs: int = 11,
    lengths: tuple[float, float, float] = (500.0, 500.0, 500.0),
    slope: float = 0.0005,
    z_down: float = 10.0,
    ineff_spec: Callable[[int, float], tuple[IneffectiveArea, ...]] | None = None,
) -> list[CrossSection]:
    xs_list: list[CrossSection] = []
    dx = lengths[1]
    for idx in range(n_xs):
        dist_dn = (n_xs - 1 - idx) * dx
        bed = z_down + dist_dn * slope
        L = lengths if idx < n_xs - 1 else (0.0, 0.0, 0.0)
        # Wide compound section with gentle 1.5% overbank cross-slope:
        # LOB: x=0..114 (wall 0->14 rises to bed+26; bench 14..114 slopes bed+7.5 -> bed+6.0)
        # Ch:  x=114..166 (1:1 banks down to bed at 120..160)
        # ROB: x=166..280 (bench 166..266 slopes bed+6.0 -> bed+7.5; wall 266->280 rises to bed+26)
        pts = [
            (0.0, bed + 26.0),
            (14.0, bed + 7.5),
            (114.0, bed + 6.0),
            (120.0, bed),
            (160.0, bed),
            (166.0, bed + 6.0),
            (266.0, bed + 7.5),
            (280.0, bed + 26.0),
        ]
        ineff = ineff_spec(idx, bed) if ineff_spec else ()
        xs_list.append(
            CrossSection(
                rm=f"{int(round(dist_dn))}",
                lengths=L,
                sta_elev=pts,
                mann=[(0.0, 0.080), (114.0, 0.030), (166.0, 0.060)],
                banks=(114.0, 166.0),
                exp_contr=(0.0, 0.0),
                ineff=ineff,
            )
        )
    return xs_list


def build_G02() -> list[Path]:
    q_wave = _raised_cosine_wave(300.0, 10000.0)
    bcs = [
        UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
        UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
    ]
    init = [("River", "Reach", "5000", 300.0)]
    out: list[Path] = []

    # 1. Compound overbanks (equal lengths, Courant-satisfying dt=10SEC, theta=0.6)
    out.append(
        write_unsteady_project(
            "lad_G02_compound_overbanks",
            "G02CB",
            _compound_channel(lengths=(500.0, 500.0, 500.0)),
            bcs,
            init,
            UnsteadyPlan(short_id="G02CB", comp_interval="10SEC", theta=0.6, unsteady_sf_method=2),
        )
    )
    # 2. Meandering compound channel (unequal L/Ch/R reach lengths 350/500/750 ft)
    out.append(
        write_unsteady_project(
            "lad_G02_meander_lengths",
            "G02ML",
            _compound_channel(lengths=(350.0, 500.0, 750.0)),
            bcs,
            init,
            UnsteadyPlan(short_id="G02ML", comp_interval="10SEC", theta=0.6, unsteady_sf_method=2),
        )
    )
    # 3. Permanent ineffective storage areas on both overbanks (trigger = bed + 12 ft)
    def perm_ineff(idx: int, bed: float) -> tuple[IneffectiveArea, ...]:
        if 2 <= idx <= 8:
            return (
                IneffectiveArea(None, 114.0, bed + 12.0, permanent=True),
                IneffectiveArea(166.0, None, bed + 12.0, permanent=True),
            )
        return ()

    out.append(
        write_unsteady_project(
            "lad_G02_ineff_permanent",
            "G02IP",
            _compound_channel(lengths=(500.0, 500.0, 500.0), ineff_spec=perm_ineff),
            bcs,
            init,
            UnsteadyPlan(short_id="G02IP", comp_interval="10SEC", theta=0.6, unsteady_sf_method=2),
        )
    )
    # 4. Non-permanent ineffective storage areas at middle 3 sections (trigger = bed + 8.525 ft, flood crosses trigger up & down)
    def nonperm_ineff(idx: int, bed: float) -> tuple[IneffectiveArea, ...]:
        if 4 <= idx <= 6:
            return (
                IneffectiveArea(None, 114.0, bed + 8.525, permanent=False),
                IneffectiveArea(166.0, None, bed + 8.525, permanent=False),
            )
        return ()

    out.append(
        write_unsteady_project(
            "lad_G02_ineff_nonperm",
            "G02IN",
            _compound_channel(lengths=(500.0, 500.0, 500.0), ineff_spec=nonperm_ineff),
            bcs,
            init,
            UnsteadyPlan(short_id="G02IN", comp_interval="10SEC", theta=0.6, unsteady_sf_method=2),
            htab_incr=0.05,
            htab_pts=500,
            htab_start_offset=0.10,
        )
    )
    return out


def build_G03() -> list[Path]:
    out: list[Path] = []
    q_wave = _raised_cosine_wave(500.0, 4000.0)
    mild = _trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030)

    # 1. Downstream Rating Curve (backwater above normal depth; dt=10SEC keeps HEC-RAS's 1-step rating-curve lag <= 0.006 ft)
    out.append(
        write_unsteady_project(
            "lad_G03_rating_curve",
            "G03RC",
            mild,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
                UnsteadyBoundary(
                    "River",
                    "Reach",
                    "0",
                    "Rating Curve",
                    rating_wsel=(10.5, 14.5, 16.5, 19.5, 22.5, 25.5, 29.0),
                    rating_q=(0.0, 500.0, 1200.0, 2500.0, 4200.0, 6200.0, 9000.0),
                ),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G03RC", comp_interval="10SEC", theta=1.0, unsteady_sf_method=2),
        )
    )

    # 2. Tidal Stage Hydrograph with strong flow reversal (flat estuary)
    estuary = _trap_channel(11, 500.0, 0.0001, 10.0, 60.0, 2.0, 25.0, 0.025)
    q_const = tuple(200.0 for _ in range(25))
    tide = tuple(round(17.0 + 3.0 * math.sin(2.0 * math.pi * h / 12.0), 3) for h in range(25))
    out.append(
        write_unsteady_project(
            "lad_G03_tidal_reversal",
            "G03TD",
            estuary,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_const),
                UnsteadyBoundary("River", "Reach", "0", "Stage Hydrograph", "1HOUR", tide),
            ],
            [("River", "Reach", "5000", 200.0)],
            UnsteadyPlan(short_id="G03TD", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2),
        )
    )

    # 3. Out-of-phase downstream Stage Hydrograph backwater (subcritical dynamic hysteresis)
    z_tail = _raised_cosine_wave(17.0, 24.0, hours=24, t_start=6, t_end=22)
    out.append(
        write_unsteady_project(
            "lad_G03_stage_backwater",
            "G03BW",
            mild,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_wave),
                UnsteadyBoundary("River", "Reach", "0", "Stage Hydrograph", "1HOUR", z_tail),
            ],
            [("River", "Reach", "5000", 500.0)],
            UnsteadyPlan(short_id="G03BW", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2),
        )
    )
    return out


def _format_xs_lines(
    sections: Sequence[CrossSection],
    htab_incr: float = 0.1,
    htab_pts: int = 200,
    htab_start_offset: float = 0.0,
    bridges: dict[int, BridgeSpec] | None = None,
    culverts: dict[int, CulvertCrossingSpec] | None = None,
    bc_htab: tuple[float, float, float] | None = None,
) -> list[str]:
    g_lines: list[str] = []
    for idx, xs in enumerate(sections):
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
        g_lines.append(f"XS HTab Starting El and Incr={bed + htab_start_offset:.4f},{htab_incr:g}, {htab_pts} ")
        g_lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        if xs.ineff:
            mode_flag = -1 if xs.ineff_blocks_mode else 0
            g_lines.append(f"#XS Ineff= {len(xs.ineff)} ,{mode_flag:2d} ")
            flat_ineff: list[float | None] = []
            for a in xs.ineff:
                flat_ineff.extend((a.left_sta, a.right_sta, a.elev))
            g_lines.extend(format_fixed8_opt_lines(flat_ineff, per_line=9))
            g_lines.append("Permanent Ineff=")
            perm_flags = [f"{('T' if a.permanent else 'F'):>8s}" for a in xs.ineff]
            for i in range(0, len(perm_flags), 10):
                g_lines.append("".join(perm_flags[i : i + 10]))
        g_lines.append("")
        if bridges and idx in bridges:
            bl = list(_format_bridge_lines(bridges[idx]))
            if bc_htab is not None:
                while bl and bl[-1] == "":
                    bl.pop()
                hw_max, tw_max, q_max = bc_htab
                bl.extend([
                    f"BC HTab HWMax={hw_max:g}",
                    f"BC HTab TWMax={tw_max:g}",
                    f"BC HTab MaxFlow={q_max:g}",
                    "",
                ])
            g_lines.extend(bl)
        if culverts and idx in culverts:
            cl = list(_format_culvert_lines(culverts[idx]))
            if bc_htab is not None:
                while cl and cl[-1] == "":
                    cl.pop()
                hw_max, tw_max, q_max = bc_htab
                cl.extend([
                    f"BC HTab HWMax={hw_max:g}",
                    f"BC HTab TWMax={tw_max:g}",
                    f"BC HTab MaxFlow={q_max:g}",
                    "",
                ])
            g_lines.extend(cl)
    return g_lines


def write_unsteady_junction_project(
    name: str,
    prefix: str,
    reaches: Sequence[tuple[str, str, Sequence[CrossSection], tuple[float, float, float, float]]],
    junc_name: str,
    junc_up: Sequence[tuple[str, str]],
    junc_dn: tuple[str, str],
    junc_lengths: Sequence[float],
    boundaries: Sequence[UnsteadyBoundary],
    initial_flows: Sequence[tuple[str, str, str, float]],
    plan: UnsteadyPlan,
    *,
    htab_incr: float = 0.1,
    htab_pts: int = 200,
    junc_energy_mode: bool = False,
) -> Path:
    folder = WORK_ROOT / name
    folder.mkdir(parents=True, exist_ok=True)

    g_lines: list[str] = [
        f"Geom Title={name}",
        "Program Version=7.02",
        "Viewing Rectangle= 0 , 100 , 50 , 0 ",
        "",
        f"Junct Name={junc_name:<16s}",
        f"Junct Desc=Confluence, 0 , 0 , 0 ,{-1 if junc_energy_mode else 0}",
        "Junct X Y & Text X Y=0,2500,50,2500",
    ]
    for rv, rc in junc_up:
        g_lines.append(f"Up River,Reach={rv:<16s},{rc:<16s}")
    g_lines.append(f"Dn River,Reach={junc_dn[0]:<16s},{junc_dn[1]:<16s}")
    for jl in junc_lengths:
        g_lines.append(f"Junc L&A={jl:g},")
    g_lines.append("")

    for rv, rc, secs, (x1, y1, x2, y2) in reaches:
        g_lines += [
            f"River Reach={rv:<16s},{rc:<16s}",
            "Reach XY= 2 ",
            f"{x1:16.4g}{y1:16.4g}{x2:16.4g}{y2:16.4g}",
            f"Rch Text X Y={(x1 + x2) / 2.0:.4g},{(y1 + y2) / 2.0:.4g}",
            "Reverse River Text= 0 ",
            "",
        ]
        g_lines.extend(_format_xs_lines(secs, htab_incr=htab_incr, htab_pts=htab_pts))
    write_crlf(folder / f"{prefix}.g01", g_lines)

    # Reuse .u01, .p01, .prj generation via temporary write helper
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
    u_lines.append("")
    write_crlf(folder / f"{prefix}.u01", u_lines)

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
        "UNET MaxInSteps= 60 ",
        "UNET DtIC= 0.05 ",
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

    prj_lines: list[str] = [
        f"Proj Title={name}",
        "Current Plan=p01",
        "Default Exp/Contr=0,0",
        "English Units",
        "Geom File=g01",
        "Unsteady File=u01",
        "Plan File=p01",
        "",
    ]
    write_crlf(folder / f"{prefix}.prj", prj_lines)
    return folder


def build_G04() -> list[Path]:
    out: list[Path] = []
    mild = _trap_channel(11, 500.0, 0.0005, 10.0, 40.0, 2.0, 25.0, 0.030)
    q_up = _raised_cosine_wave(400.0, 2000.0, hours=24, t_start=2, t_end=14)
    q_lat = _raised_cosine_wave(0.0, 1500.0, hours=24, t_start=6, t_end=18)

    # 1. Point lateral inflow hydrograph at RS 3000 (offset peak)
    out.append(
        write_unsteady_project(
            "lad_G04_point_lateral_inflow",
            "G04PL",
            mild,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_up),
                UnsteadyBoundary("River", "Reach", "3000", "Lateral Inflow Hydrograph", "1HOUR", q_lat),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 400.0)],
            UnsteadyPlan(short_id="G04PL", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2),
        )
    )

    # 2. Uniform lateral inflow hydrograph spread from RS 4000 down to RS 1000
    out.append(
        write_unsteady_project(
            "lad_G04_uniform_lateral_inflow",
            "G04UL",
            mild,
            [
                UnsteadyBoundary("River", "Reach", "5000", "Flow Hydrograph", "1HOUR", q_up),
                UnsteadyBoundary("River", "Reach", "4000", "Uniform Lateral Inflow Hydrograph", "1HOUR", q_lat, downstream_rm="1000"),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0005),
            ],
            [("River", "Reach", "5000", 400.0)],
            UnsteadyPlan(short_id="G04UL", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2),
        )
    )

    # 3. Two-stream unsteady junction with offset flood peaks (Equal WS junction)
    def make_reach_xs(rms: Sequence[float], dx: float, slope: float, z_mouth: float, bw: float) -> list[CrossSection]:
        res: list[CrossSection] = []
        n = len(rms)
        for idx, rm_v in enumerate(rms):
            dist_from_end = (n - 1 - idx) * dx
            bed = z_mouth + dist_from_end * slope
            L = dx if idx < n - 1 else 0.0
            lb, rb = 50.0, 50.0 + bw
            pts = [(0.0, bed + 25.0), (lb, bed), (rb, bed), (rb + 50.0, bed + 25.0)]
            res.append(
                CrossSection(
                    rm=f"{int(round(rm_v))}",
                    lengths=(L, L, L),
                    sta_elev=pts,
                    mann=[(0.0, 0.030), (lb, 0.030), (rb, 0.030)],
                    banks=(lb, rb),
                    exp_contr=(0.0, 0.0),
                )
            )
        return res

    # Lower reach: RS 2500..0 (bed 11.25 -> 10.00), b=50
    lower_xs = make_reach_xs([2500, 2000, 1500, 1000, 500, 0], 500.0, 0.0005, 10.0, 50.0)
    # Upper reach: RS 5000..2500 (bed 12.50 -> 11.25 at junction!), b=40
    upper_xs = make_reach_xs([5000, 4500, 4000, 3500, 3000, 2500], 500.0, 0.0005, 11.25, 40.0)
    # Tributary: RS 2500..0 (bed 12.50 -> 11.25 at junction!), b=30
    trib_xs = make_reach_xs([2500, 2000, 1500, 1000, 500, 0], 500.0, 0.0005, 11.25, 30.0)

    q_main = _raised_cosine_wave(300.0, 2500.0, hours=24, t_start=1, t_end=13)
    q_trib = _raised_cosine_wave(200.0, 1800.0, hours=24, t_start=5, t_end=17)

    out.append(
        write_unsteady_junction_project(
            "lad_G04_unsteady_junction",
            "G04JN",
            [
                ("Main", "Upper", upper_xs, (0.0, 5000.0, 0.0, 2500.0)),
                ("Trib", "TribReach", trib_xs, (2000.0, 4500.0, 0.0, 2500.0)),
                ("Main", "Lower", lower_xs, (0.0, 2500.0, 0.0, 0.0)),
            ],
            "J1",
            [("Main", "Upper"), ("Trib", "TribReach")],
            ("Main", "Lower"),
            [0.0, 0.0],
            [
                UnsteadyBoundary("Main", "Upper", "5000", "Flow Hydrograph", "1HOUR", q_main),
                UnsteadyBoundary("Trib", "TribReach", "2500", "Flow Hydrograph", "1HOUR", q_trib),
                UnsteadyBoundary("Main", "Lower", "0", "Friction Slope", slope=0.0005),
            ],
            [
                ("Main", "Upper", "5000", 300.0),
                ("Trib", "TribReach", "2500", 200.0),
                ("Main", "Lower", "2500", 500.0),
            ],
            UnsteadyPlan(short_id="G04JN", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2),
        )
    )
    return out


def build_G05() -> list[Path]:
    out: list[Path] = []
    # 10-section prismatic compound channel with 4-section bridge reach:
    # Stations: 4500, 4000, 3500, 3000, 2500, [Bridge at 2450, L=100 ft -> RS 2400], 2400, 1900, 1400, 900, 400, 0
    # Wait: keep simple uniform spacing 500 ft except 80 ft across structure (2500 -> 2420)!
    rms = [4420, 3920, 3420, 2920, 2500, 2420, 1920, 1420, 920, 420, 0]
    slope = 0.0005
    z_down = 10.0

    def make_struct_channel(ec_at_bridge: tuple[float, float] = (0.3, 0.1)) -> list[CrossSection]:
        secs: list[CrossSection] = []
        for idx, rm_v in enumerate(rms):
            bed = z_down + rm_v * slope
            L = float(rm_v - rms[idx + 1]) if idx + 1 < len(rms) else 0.0
            # Trapezoidal channel b=50, m=2 (x=0..150), banks at 50, 100
            pts = [(0.0, bed + 25.0), (50.0, bed), (100.0, bed), (150.0, bed + 25.0)]
            ec = ec_at_bridge if idx in (3, 4, 5) else (0.0, 0.0)
            secs.append(
                CrossSection(
                    rm=f"{rm_v}",
                    lengths=(L, L, L),
                    sta_elev=pts,
                    mann=[(0.0, 0.030), (50.0, 0.030), (100.0, 0.030)],
                    banks=(50.0, 100.0),
                    exp_contr=ec,
                )
            )
        return secs

    # Bed at RS 2500 = 11.25 ft, at RS 2420 = 11.21 ft.
    # Bridge opening: abutments at x=50 and x=100 (50 ft opening), 1 center pier (width=4 ft at x=75), deck width=40 ft, dist=20 ft.
    # 1. Low-flow unsteady bridge (high deck low chord = 29.0, high chord = 32.0; never hits deck)
    br_low = BridgeSpec(
        rm="2460",
        distance=20.0,
        width=40.0,
        deck_x=(0.0, 50.0, 50.0, 100.0, 100.0, 150.0),
        deck_high=(32.0, 32.0, 32.0, 32.0, 32.0, 32.0),
        deck_low=(10.0, 10.0, 29.0, 29.0, 10.0, 10.0),
        weir_coeff=2.6,
        piers=(PierSpec(up_sta=75.0, dn_sta=75.0, widths=(4.0, 4.0), elevs=(10.0, 30.0)),),
        use_energy=True,
        low_select=1,
        high_flow_energy=False,
    )
    q_br = _raised_cosine_wave(500.0, 4500.0, hours=24, t_start=2, t_end=14)
    out.append(
        write_unsteady_project(
            "lad_G05_unsteady_bridge_low",
            "G05BL",
            make_struct_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_br),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
            ],
            [("River", "Reach", "4420", 500.0)],
            UnsteadyPlan(short_id="G05BL", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2, steady_sf_method=1),
            bridges={4: br_low},
            bc_htab=(32.0, 30.0, 10000.0),
        )
    )

    # 2. High-flow unsteady bridge (low flow -> pressure -> pressure + weir overtopping -> recession)
    # Deck low chord = 18.0 ft (6.8 ft above bed), high chord = 20.0 ft (road overtops around Q~2500 cfs)
    br_hi = BridgeSpec(
        rm="2460",
        distance=20.0,
        width=40.0,
        deck_x=(0.0, 50.0, 50.0, 100.0, 100.0, 150.0),
        deck_high=(20.0, 20.0, 20.0, 20.0, 20.0, 20.0),
        deck_low=(10.0, 10.0, 18.0, 18.0, 10.0, 10.0),
        weir_coeff=2.6,
        piers=(PierSpec(up_sta=75.0, dn_sta=75.0, widths=(4.0, 4.0), elevs=(10.0, 19.0)),),
        use_energy=True,
        low_select=1,
        high_flow_energy=False,
        cd_sluice=0.5,
        cd_orifice=0.8,
    )
    out.append(
        write_unsteady_project(
            "lad_G05_unsteady_bridge_highflow",
            "G05BH",
            make_struct_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_br),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
            ],
            [("River", "Reach", "4420", 500.0)],
            UnsteadyPlan(short_id="G05BH", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2, steady_sf_method=1),
            bridges={4: br_hi},
            bc_htab=(28.0, 26.0, 10000.0),
        )
    )

    # 3. Unsteady twin circular concrete culvert (2 x 6 ft dia, L=60 ft, road crest = 20.0 ft)
    # Exercises partly-full outlet -> full outlet -> road overtopping -> recession.
    culv = CulvertCrossingSpec(
        rm="2460",
        distance=10.0,
        width=60.0,
        deck_x=(0.0, 150.0),
        deck_high=(20.0, 20.0),
        weir_coeff=2.6,
        groups=(
            CulvertGroupSpec(
                name="Culv #1",
                hec_shape=1,
                rise=6.0,
                span=6.0,
                length=60.0,
                roughness_n=0.013,
                ke=0.5,
                kexit=1.0,
                chart=1,
                scale=1,
                z_up=11.25,
                z_down=11.21,
                barrel_stations=((68.0, 68.0), (82.0, 82.0)),
                dist_to_us=10.0,
            ),
        ),
    )
    q_cv = _raised_cosine_wave(80.0, 900.0, hours=24, t_start=2, t_end=14)
    out.append(
        write_unsteady_project(
            "lad_G05_unsteady_culvert",
            "G05CV",
            make_struct_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_cv),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
            ],
            [("River", "Reach", "4420", 80.0)],
            UnsteadyPlan(short_id="G05CV", comp_interval="30SEC", theta=0.6, unsteady_sf_method=2, steady_sf_method=1),
            culverts={4: culv},
            bc_htab=(26.0, 24.0, 3000.0),
        )
    )
    return out


def build_G06() -> list[Path]:
    """G06: Unsteady inline weir, inline gates + spillway, and lateral weir + storage area."""
    out: list[Path] = []
    rms = [4420, 3920, 3420, 2920, 2500, 2420, 1920, 1420, 920, 420, 0]
    slope = 0.0005
    z_down = 10.0

    def make_channel(ec_mid: tuple[float, float] = (0.3, 0.1)) -> list[CrossSection]:
        secs: list[CrossSection] = []
        for idx, rm_v in enumerate(rms):
            bed = z_down + rm_v * slope
            L = float(rm_v - rms[idx + 1]) if idx + 1 < len(rms) else 0.0
            pts = [(0.0, bed + 25.0), (50.0, bed), (100.0, bed), (150.0, bed + 25.0)]
            ec = ec_mid if idx in (3, 4, 5) else (0.0, 0.0)
            secs.append(
                CrossSection(
                    rm=f"{rm_v}",
                    lengths=(L, L, L),
                    sta_elev=pts,
                    mann=[(0.0, 0.030), (50.0, 0.030), (100.0, 0.030)],
                    banks=(50.0, 100.0),
                    exp_contr=ec,
                )
            )
        return secs

    q_iw = _raised_cosine_wave(300.0, 2500.0, hours=24, t_start=2, t_end=14)
    # 1. Broad-crested inline weir (free -> high-head overflow -> recession)
    iw1 = InlineWeirSpec(
        rm="2460",
        distance=20.0,
        width=20.0,
        weir_coeff=2.8,
        crest_x=(0.0, 50.0, 50.0, 100.0, 100.0, 150.0),
        crest_y=(30.0, 30.0, 16.0, 16.0, 30.0, 30.0),
    )
    out.append(
        write_unsteady_project(
            "lad_G06_inline_weir",
            "G06IW",
            make_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_iw),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
            ],
            [("River", "Reach", "4420", 300.0)],
            UnsteadyPlan(
                short_id="G06IW",
                comp_interval="30SEC",
                theta=0.6,
                unsteady_sf_method=2,
                steady_sf_method=1,
                ztol=0.001,
                zsatol=0.001,
                warmup_steps=60,
                dt_ic=0.05,
            ),
            inline_weirs={4: iw1},
        )
    )

    # 2. Inline sluice gates (2 x 12 ft, constant 2.0 ft opening) + spillway overflow (crest = 19.0 ft)
    iw2 = InlineWeirSpec(
        rm="2460",
        distance=20.0,
        width=20.0,
        weir_coeff=2.8,
        crest_x=(0.0, 50.0, 50.0, 100.0, 100.0, 150.0),
        crest_y=(30.0, 30.0, 19.0, 19.0, 30.0, 30.0),
        gates=(
            InlineGateSpec(
                name="Gate1",
                width=12.0,
                height=6.0,
                invert=12.5,
                gate_coeff=0.6,
                exp_trunnion=0.0,
                exp_opening=1.0,
                exp_head=0.5,
                gate_type=0,
                weir_coeff=2.8,
                is_ogee=False,
                spill_height=0.0,
                design_head=0.0,
                stations=(65.0, 85.0),
                trunnion_height=0.0,
                orifice_coeff=0.8,
            ),
        ),
    )
    out.append(
        write_unsteady_project(
            "lad_G06_inline_gates",
            "G06IG",
            make_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_iw),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
                UnsteadyBoundary(
                    "River",
                    "Reach",
                    "2460",
                    "Gate Openings",
                    "1HOUR",
                    tuple([2.0] * 25),
                    gate_name="Gate1",
                ),
            ],
            [("River", "Reach", "4420", 300.0)],
            UnsteadyPlan(
                short_id="G06IG",
                comp_interval="30SEC",
                theta=0.6,
                unsteady_sf_method=2,
                steady_sf_method=1,
                ztol=0.001,
                zsatol=0.001,
                warmup_steps=60,
                dt_ic=0.05,
            ),
            inline_weirs={4: iw2},
        )
    )

    # 3. Lateral weir filling and draining a 20-acre storage area (Pond1: 14.0 -> 23.38 -> 17.34 ft)
    q_ls = _raised_cosine_wave(500.0, 4500.0, hours=24, t_start=2, t_end=14)
    lw = LateralWeirSpec(
        rm="3400",
        pos=3,
        distance=50.0,
        weir_width=15.0,
        weir_coeff=2.0,
        use_energy=False,
        weir_type=0,
        crest_x=(0.0, 400.0),
        crest_y=(17.5, 17.3),
        description="Lateral weir to Pond1",
    )
    sa = StorageAreaSpec(
        name="Pond1",
        vol_elev=((12.0, 0.0), (32.0, 400.0)),
        initial_elev=14.0,
    )
    out.append(
        write_unsteady_project(
            "lad_G06_lateral_storage_area",
            "G06LS",
            make_channel((0.3, 0.1)),
            [
                UnsteadyBoundary("River", "Reach", "4420", "Flow Hydrograph", "1HOUR", q_ls),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=slope),
            ],
            [("River", "Reach", "4420", 500.0)],
            UnsteadyPlan(
                short_id="G06LS",
                comp_interval="30SEC",
                theta=0.6,
                unsteady_sf_method=2,
                steady_sf_method=1,
                ztol=0.001,
                zsatol=0.001,
                warmup_steps=60,
                dt_ic=0.05,
            ),
            lateral_weirs={2: (lw, "Pond1")},
            storage_areas=(sa,),
        )
    )
    return out


def build_G07() -> list[Path]:
    """G07: Mixed-flow unsteady (LPI / Froude reduction) with moving hydraulic jumps."""
    out: list[Path] = []
    lb, rb, w, height, n_val = 40.0, 80.0, 120.0, 20.0, 0.025

    def make_profile_xs(stations: Sequence[int], beds: Sequence[float]) -> list[CrossSection]:
        secs: list[CrossSection] = []
        for i, (rm, bed) in enumerate(zip(stations, beds)):
            dx = float(stations[i] - stations[i + 1]) if i + 1 < len(stations) else 0.0
            secs.append(
                CrossSection(
                    rm=f"{rm}",
                    lengths=(dx, dx, dx),
                    sta_elev=[(0.0, bed + height), (lb, bed), (rb, bed), (w, bed + height)],
                    mann=[(0.0, n_val), (lb, n_val), (rb, n_val)],
                    banks=(lb, rb),
                    exp_contr=(0.0, 0.0),
                )
            )
        return secs

    # 1. Mild (0.0008) -> Steep (0.012, Fr > 1.3) -> Mild (0.0008), 31 sections @ 100 ft, theta=1.0
    sta1 = [3000 - 100 * i for i in range(31)]
    beds1 = [0.0] * 31
    beds1[-1] = 10.0
    for i in range(29, -1, -1):
        s = 0.0008 if sta1[i] <= 1100 else (0.012 if sta1[i] <= 2100 else 0.0008)
        beds1[i] = round(beds1[i + 1] + 100.0 * s, 4)
    q1 = _raised_cosine_wave(200.0, 1500.0, hours=24, t_start=2, t_end=14)
    out.append(
        write_unsteady_project(
            "lad_G07_mild_steep_mild",
            "G07M",
            make_profile_xs(sta1, beds1),
            [
                UnsteadyBoundary("River", "Reach", "3000", "Flow Hydrograph", "1HOUR", q1),
                UnsteadyBoundary("River", "Reach", "0", "Friction Slope", slope=0.0008),
            ],
            [("River", "Reach", "3000", 200.0)],
            UnsteadyPlan(
                short_id="G07M",
                comp_interval="30SEC",
                theta=1.0,
                unsteady_sf_method=2,
                steady_sf_method=2,
                ztol=0.001,
                warmup_steps=60,
                dt_ic=0.05,
                mixed_flow=True,
                froude_limit=1.0,
                froude_power=10,
            ),
        )
    )

    # 2. Steep (0.012, Fr > 1.3) -> Mild (0.0005) with rising/falling tailwater pushing jump up & down, theta=0.6
    sta2 = [3000 - 200 * i for i in range(16)]
    beds2 = [0.0] * 16
    beds2[-1] = 10.0
    for i in range(14, -1, -1):
        s = 0.0005 if sta2[i] <= 1600 else 0.012
        beds2[i] = round(beds2[i + 1] + 200.0 * s, 4)
    q2 = _raised_cosine_wave(300.0, 1200.0, hours=24, t_start=2, t_end=14)
    z2 = _raised_cosine_wave(13.0, 18.5, hours=24, t_start=6, t_end=18)
    out.append(
        write_unsteady_project(
            "lad_G07_steep_jump_tailwater",
            "G07T",
            make_profile_xs(sta2, beds2),
            [
                UnsteadyBoundary("River", "Reach", "3000", "Flow Hydrograph", "1HOUR", q2),
                UnsteadyBoundary("River", "Reach", "0", "Stage Hydrograph", "1HOUR", z2),
            ],
            [("River", "Reach", "3000", 300.0)],
            UnsteadyPlan(
                short_id="G07T",
                comp_interval="30SEC",
                theta=0.6,
                unsteady_sf_method=2,
                steady_sf_method=2,
                ztol=0.001,
                warmup_steps=60,
                dt_ic=0.05,
                mixed_flow=True,
                froude_limit=1.0,
                froude_power=10,
            ),
        )
    )
    return out


BUILDERS: dict[str, Callable[[], list[Path]]] = {
    "G01": build_G01,
    "G02": build_G02,
    "G03": build_G03,
    "G04": build_G04,
    "G05": build_G05,
    "G06": build_G06,
    "G07": build_G07,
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
