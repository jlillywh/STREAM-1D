#!/usr/bin/env python3
"""Build synthetic HEC-RAS 7.0.2 verification models for the parity ladder.

Usage:
    python verification/ladder/models.py           # build all registered steps
    python verification/ladder/models.py A01       # build only step A01
    python verification/ladder/models.py --list    # list registered cases
"""

from __future__ import annotations

import argparse
import math
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Sequence

WORK_ROOT = Path("/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras")
CRLF = "\r\n"


def fmt8(val: float) -> str:
    """Format a number in HEC-RAS 8-character fixed-width field."""
    if abs(val - round(val)) < 1e-9:
        s = f"{int(round(val))}"
    else:
        for dec in (4, 3, 2, 1):
            s = f"{val:.{dec}f}".rstrip("0").rstrip(".")
            if len(s) <= 8:
                break
    if len(s) > 8:
        raise ValueError(f"Value {val!r} does not fit in 8-character HEC-RAS field")
    return f"{s:>8s}"


def fmt8_opt(val: float | None) -> str:
    """Format an optional number in an 8-character HEC-RAS fixed-width field."""
    if val is None:
        return " " * 8
    return fmt8(val)


def format_fixed8_lines(values: Sequence[float], per_line: int = 10) -> list[str]:
    lines: list[str] = []
    for i in range(0, len(values), per_line):
        chunk = values[i : i + per_line]
        lines.append("".join(fmt8(v) for v in chunk))
    return lines


def format_fixed8_opt_lines(values: Sequence[float | None], per_line: int = 9) -> list[str]:
    lines: list[str] = []
    for i in range(0, len(values), per_line):
        chunk = values[i : i + per_line]
        lines.append("".join(fmt8_opt(v) for v in chunk))
    return lines


def write_crlf(path: Path, lines: Sequence[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes((CRLF.join(lines) + CRLF).encode("utf-8"))


@dataclass(frozen=True)
class IneffectiveArea:
    left_sta: float | None
    right_sta: float | None
    elev: float | None
    permanent: bool = False


@dataclass(frozen=True)
class BlockedObstruction:
    left_sta: float | None
    right_sta: float | None
    elev: float | None


@dataclass(frozen=True)
class LeveeSpec:
    left_sta: float | None = None
    left_elev: float | None = None
    right_sta: float | None = None
    right_elev: float | None = None


@dataclass(frozen=True)
class CrossSection:
    rm: str
    lengths: tuple[float, float, float]
    sta_elev: list[tuple[float, float]]
    mann: list[tuple[float, float]]
    banks: tuple[float, float]
    exp_contr: tuple[float, float] = (0.3, 0.1)
    description: str = ""
    horiz_n: bool = False
    ineff: tuple[IneffectiveArea, ...] = ()
    ineff_blocks_mode: bool = False
    blocked: tuple[BlockedObstruction, ...] = ()
    blocked_blocks_mode: bool = False
    levee: LeveeSpec | None = None


@dataclass(frozen=True)
class BoundarySpec:
    up_type: int = 0
    up_val: float | None = None
    dn_type: int = 3
    dn_val: float | None = None


@dataclass(frozen=True)
class PierSpec:
    up_sta: float
    dn_sta: float
    widths: tuple[float, ...]
    elevs: tuple[float, ...]
    skew: float | None = None


@dataclass(frozen=True)
class AbutmentSpec:
    stations: tuple[float, ...]
    elevs: tuple[float, ...]
    dn_stations: tuple[float, ...] | None = None
    dn_elevs: tuple[float, ...] | None = None
    skew: float | None = None


@dataclass(frozen=True)
class WsproSpec:
    abutment_type: int = 1
    slope: float | None = None
    abut_width: float | None = 40.0
    top_left: float | None = None
    top_right: float | None = None
    toe_left: float | None = None
    toe_right: float | None = None
    centroid: float | None = None
    piers_continuous: bool = True
    use_geom_mean_sf: bool = True
    use_tables: bool = True
    wing_len: float | None = None
    wing_angle: float | None = None


@dataclass(frozen=True)
class BridgeSpec:
    rm: str
    distance: float
    width: float
    deck_x: tuple[float, ...]
    deck_high: tuple[float, ...]
    deck_low: tuple[float, ...]
    deck_dn_x: tuple[float, ...] | None = None
    deck_dn_high: tuple[float, ...] | None = None
    deck_dn_low: tuple[float, ...] | None = None
    weir_coeff: float = 2.6
    skew: float = 0.0
    max_submergence: float = 0.95
    is_ogee: bool = False
    piers: tuple[PierSpec, ...] = ()
    abutments: tuple[AbutmentSpec, ...] = ()
    # Low-flow methods: energy, momentum, yarnell, wspro; low_select: 0=highest energy, 1=energy, 2=momentum, 3=wspro
    use_energy: bool = True
    use_momentum: bool = False
    use_yarnell: bool = False
    use_wspro: bool = False
    low_select: int = 1
    high_flow_energy: bool = False
    cd_sluice: float | None = 0.5
    cd_orifice: float = 0.8
    cd_pier: float | None = None
    yarnell_k: float | None = None
    wspro_c: float | None = None
    add_friction: bool = True
    add_weight: bool = True
    pressure_use_energy: bool = True
    wspro: WsproSpec | None = None


@dataclass(frozen=True)
class CulvertGroupSpec:
    """Single HEC-RAS culvert group (1 or more identical barrels)."""
    hec_shape: int  # 1=Circular, 2=Box, 3=Arch, 4=PipeArch, 5=Ellipse, 6=Horseshoe, 9=ConSpan
    rise: float
    span: float
    length: float
    roughness_n: float
    ke: float
    kexit: float
    chart: int
    scale: int
    z_up: float
    z_down: float
    barrel_stations: tuple[tuple[float, float], ...]  # ((us_sta, ds_sta), ...)
    name: str = "Culvert # 1"
    depth_blocked: float = 0.0
    dist_to_us: float = 10.0
    n_bottom: float | None = None
    depth_bottom_n: float = 0.0


@dataclass(frozen=True)
class CulvertCrossingSpec:
    """HEC-RAS Type-2 culvert crossing (roadway embankment + one or more culvert groups)."""
    rm: str
    distance: float
    width: float
    deck_x: tuple[float, ...]
    deck_high: tuple[float, ...]
    groups: tuple[CulvertGroupSpec, ...]
    weir_coeff: float = 2.6
    max_submergence: float = 0.95
    is_ogee: bool = False
    hw_max: float | None = None


@dataclass(frozen=True)
class InlineGateSpec:
    """Single HEC-RAS inline gate group (Type 0=Sluice, 1=Radial, 3=Overflow)."""
    name: str
    width: float
    height: float
    invert: float
    gate_coeff: float
    exp_trunnion: float
    exp_opening: float
    exp_head: float
    gate_type: int  # 0=Sluice, 1=Radial, 3=Open-top overflow
    weir_coeff: float
    is_ogee: bool
    spill_height: float
    design_head: float
    stations: tuple[float, ...]
    trunnion_height: float = 0.0
    orifice_coeff: float = 0.8


@dataclass(frozen=True)
class InlineWeirSpec:
    """HEC-RAS Type-5 inline structure (weir crest + optional gate groups)."""
    rm: str
    distance: float
    width: float
    weir_coeff: float
    crest_x: tuple[float, ...]
    crest_y: tuple[float, ...]
    skew: float = 0.0
    max_submergence: float = 0.95
    min_el: float | None = None
    is_ogee: bool = False
    spill_height: float = 0.0
    design_head: float = 0.0
    us_slope: float = 2.0
    ds_slope: float = 2.0
    gates: tuple[InlineGateSpec, ...] = ()
    description: str = "Inline Weir"


@dataclass(frozen=True)
class LateralWeirSpec:
    """HEC-RAS Type-6 lateral structure (weir crest, flow leaving the river)."""
    rm: str
    distance: float
    weir_coeff: float
    crest_x: tuple[float, ...]
    crest_y: tuple[float, ...]
    pos: int = 3  # 0=Left OB, 3=Right OB
    use_energy: bool = False  # False => WSCriteria=-1 (WS), True => WSCriteria=0 (EG)
    weir_width: float = 10.0
    weir_type: int = 0  # 0=Broad crested
    description: str = "Lateral Weir"


def write_prj(
    path: Path,
    title: str,
    *,
    default_exp: float = 0.3,
    default_contr: float = 0.1,
) -> None:
    lines = [
        f"Proj Title={title}",
        "Current Plan=p01",
        f"Default Exp/Contr={default_exp},{default_contr}",
        "English Units",
        "Geom File=g01",
        "Flow File=f01",
        "Plan File=p01",
        "Y Axis Title=Elevation",
        "X Axis Title(PF)=Main Channel Distance",
        "X Axis Title(XS)=Station",
        "BEGIN DESCRIPTION:",
        "",
        "END DESCRIPTION:",
        "DSS Start Date=",
        "DSS Start Time=",
        "DSS End Date=",
        "DSS End Time=",
        "DSS Export Filename=",
        "DSS Export Rating Curves= 0 ",
        "DSS Export Rating Curve Sorted= 0 ",
        "DSS Export Volume Flow Curves= 0 ",
        "DXF Filename=",
        "DXF OffsetX= 0 ",
        "DXF OffsetY= 0 ",
        "DXF ScaleX= 1 ",
        "DXF ScaleY= 10 ",
        "GIS Export Profiles= 0 ",
    ]
    write_crlf(path, lines)


def _format_bridge_lines(b: BridgeSpec) -> list[str]:
    up_x, up_hi, up_lo = b.deck_x, b.deck_high, b.deck_low
    dn_x = b.deck_dn_x if b.deck_dn_x is not None else up_x
    dn_hi = b.deck_dn_high if b.deck_dn_high is not None else up_hi
    dn_lo = b.deck_dn_low if b.deck_dn_low is not None else up_lo
    af = -1 if b.add_friction else 0
    aw = -1 if b.add_weight else 0
    pe = -1 if b.pressure_use_energy else 0
    og = -1 if b.is_ogee else 0
    lines = [
        f"Type RM Length L Ch R = 3 ,{b.rm:<8s},,,",
        f"Bridge Culvert-{af},{aw},{pe},-1, 0 ",
        "Deck Dist Width WeirC Skew NumUp NumDn MinLoCord MaxHiCord MaxSubmerge Is_Ogee",
        f"{b.distance:g},{b.width:g},{b.weir_coeff:g},{b.skew:g}, {len(up_x)}, {len(dn_x)}, , , {b.max_submergence:g}, {og}, 0,0,,",
    ]
    lines.extend(format_fixed8_lines(up_x, per_line=10))
    lines.extend(format_fixed8_lines(up_hi, per_line=10))
    lines.extend(format_fixed8_lines(up_lo, per_line=10))
    lines.extend(format_fixed8_lines(dn_x, per_line=10))
    lines.extend(format_fixed8_lines(dn_hi, per_line=10))
    lines.extend(format_fixed8_lines(dn_lo, per_line=10))
    for p in b.piers:
        sk = "" if p.skew is None else f"{p.skew:g}"
        n = len(p.widths)
        lines.append(f"Pier Skew, UpSta & Num, DnSta & Num= {sk} ,{p.up_sta:g}, {n} ,{p.dn_sta:g}, {n} , 0 , 0 , 0 ,,")
        lines.extend(format_fixed8_lines(p.widths, per_line=10))
        lines.extend(format_fixed8_lines(p.elevs, per_line=10))
        lines.extend(format_fixed8_lines(p.widths, per_line=10))
        lines.extend(format_fixed8_lines(p.elevs, per_line=10))
    for ab in b.abutments:
        sk = "" if ab.skew is None else f"{ab.skew:g}"
        dn_x = ab.dn_stations if ab.dn_stations is not None else ab.stations
        dn_z = ab.dn_elevs if ab.dn_elevs is not None else ab.elevs
        lines.append(f"Abutment Skew #Up #Dn= {sk} , {len(ab.stations)} , {len(dn_x)} ")
        lines.extend(format_fixed8_lines(ab.stations, per_line=10))
        lines.extend(format_fixed8_lines(ab.elevs, per_line=10))
        lines.extend(format_fixed8_lines(dn_x, per_line=10))
        lines.extend(format_fixed8_lines(dn_z, per_line=10))
    ef = -1 if b.use_energy else 0
    mf = -1 if b.use_momentum else 0
    yf = -1 if b.use_yarnell else 0
    wf = -1 if b.use_wspro else 0
    hf = -1 if b.high_flow_energy else 0
    yk = "" if b.yarnell_k is None else f"{b.yarnell_k:g}"
    wc = "" if b.wspro_c is None else f"{b.wspro_c:g}"
    cp = "" if b.cd_pier is None else f"{b.cd_pier:g}"
    cs = "" if b.cd_sluice is None else f"{b.cd_sluice:g}"
    lines.append(
        f"BR Coef={ef} , {mf} , {yf} ,{yk}, {wf} ,{wc},{cs},{b.cd_orifice:g},{hf},{cp},{b.low_select},"
    )
    if b.wspro is None:
        lines.append("WSPro=,,,, 1 ,,,, 0 ,,,, 0 ,,,,-1 ,-1 ,-1 , 0 , 0 , 0 , 0 , 0 ")
    else:
        w = b.wspro
        fmt = lambda v: "" if v is None else f"{v:g}"
        pc = -1 if w.piers_continuous else 0
        gs = -1 if w.use_geom_mean_sf else 0
        ut = -1 if w.use_tables else 0
        # Field 8=wingwall/rounding type (1=wingwall for Type 4), 10=wingwall angle
        ent = 1 if (w.abutment_type == 4 and w.wing_angle is not None) else 0
        wlen = fmt(w.wing_len) if ent == 1 else ""
        ang = fmt(w.wing_angle) if ent == 1 else ""
        lines.append(
            f"WSPro={fmt(w.top_left)},{fmt(w.top_right)},{fmt(w.toe_left)},{fmt(w.toe_right)},"
            f" {w.abutment_type} ,{fmt(w.slope)},{fmt(w.abut_width)},{fmt(w.centroid)},"
            f" {ent} ,{wlen},{ang},, 0 ,,,,{pc} ,{gs} ,{ut} , 0 , 0 , 0 , 0 , 0 "
        )
    lines.append("")
    return lines


def _format_culvert_lines(c: CulvertCrossingSpec) -> list[str]:
    og = -1 if c.is_ogee else 0
    min_crest = min(c.deck_high)
    hw_max = c.hw_max if c.hw_max is not None else max(c.deck_high) + 5.0
    blank_lo = " " * (8 * min(len(c.deck_x), 10))
    lines = [
        f"Type RM Length L Ch R = 2 ,{c.rm:<8s},,,",
        "Bridge Culvert-0,0,1,-1, 0 ",
        "Deck Dist Width WeirC Skew NumUp NumDn MinLoCord MaxHiCord MaxSubmerge Is_Ogee",
        f"{c.distance:g},{c.width:g},{c.weir_coeff:g},0, {len(c.deck_x)}, {len(c.deck_x)}, {min_crest:g}, , {c.max_submergence:g}, {og}, 2,2,,",
    ]
    lines.extend(format_fixed8_lines(c.deck_x, per_line=10))
    lines.extend(format_fixed8_lines(c.deck_high, per_line=10))
    lines.append(blank_lo)
    lines.extend(format_fixed8_lines(c.deck_x, per_line=10))
    lines.extend(format_fixed8_lines(c.deck_high, per_line=10))
    lines.append(blank_lo)
    for g in c.groups:
        n_bar = len(g.barrel_stations)
        span_tok = "" if g.hec_shape == 1 else f"{g.span:g}"
        if n_bar == 1:
            us_sta, ds_sta = g.barrel_stations[0]
            lines.append(
                f"Culvert={g.hec_shape},{g.rise:g},{span_tok},{g.length:g},{g.roughness_n:g},"
                f"{g.ke:g},{g.kexit:g},{g.chart},{g.scale},{g.z_up:g},{us_sta:g},{g.z_down:g},"
                f"{ds_sta:g},{g.name} , {g.depth_blocked:g} ,{g.dist_to_us:g}"
            )
        else:
            lines.append(
                f"Multiple Barrel Culv={g.hec_shape},{g.rise:g},{span_tok},{g.length:g},"
                f"{g.roughness_n:g},{g.ke:g},{g.kexit:g},{g.chart},{g.scale},{g.z_up:g},"
                f"{g.z_down:g},{n_bar},{g.name} , {g.depth_blocked:g} ,{g.dist_to_us:g}"
            )
            flat_sta = [v for pair in g.barrel_stations for v in pair]
            lines.extend(format_fixed8_lines(flat_sta, per_line=10))
        if g.n_bottom is not None:
            lines.append(f"Culvert Bottom n={g.n_bottom:g}")
        if g.depth_bottom_n > 0.0:
            lines.append(f"Culvert Bottom Depth={g.depth_bottom_n:g}")
    lines.extend(
        [
            "BC Design=,, 0 ,, 0 ,,,,,,",
            f"BC HTab HWMax={hw_max:g}",
            "BC Use User HTab Curves=0",
            "BC User HTab FreeFlow(D)= 0 ",
            "",
        ]
    )
    return lines


def _format_inline_lines(iw: InlineWeirSpec) -> list[str]:
    """Format a HEC-RAS Type-5 inline structure block."""
    if len(iw.crest_x) != len(iw.crest_y):
        raise ValueError("InlineWeirSpec crest_x/crest_y lengths must match")
    flat_se = [v for pair in zip(iw.crest_x, iw.crest_y) for v in pair]
    min_el_tok = f"{iw.min_el:g}" if iw.min_el is not None else ""
    ogee_tok = "-1 " if iw.is_ogee else " 0 "
    spill_tok = f"{iw.spill_height:g}" if iw.is_ogee else ""
    des_tok = f"{iw.design_head:g}" if iw.is_ogee else ""
    lines = [
        f"Type RM Length L Ch R = 5 ,{iw.rm:<8s},,,",
        "BEGIN DESCRIPTION:",
        iw.description,
        "END DESCRIPTION:",
        "IW Pilot Flow=0",
        f"#Inline Weir SE= {len(iw.crest_x)} ",
        *format_fixed8_lines(flat_se, per_line=10),
        "IW Dist,WD,Coef,Skew,MaxSub,Min_El,Is_Ogee,SpillHt,DesHd",
        (
            f"{iw.distance:g},{iw.width:g},{iw.weir_coeff:g},{iw.skew:g},"
            f"{iw.max_submergence:g},{min_el_tok},{ogee_tok},{spill_tok},"
            f"{des_tok},{iw.us_slope:g},{iw.ds_slope:g},"
        ),
    ]
    for g in iw.gates:
        g_ogee = "-1 " if g.is_ogee else " 0 "
        g_spill = f"{g.spill_height:g}" if g.is_ogee else ""
        g_des = f"{g.design_head:g}" if g.is_ogee else ""
        lines.append(
            "IW Gate Name Wd,H,Inv,GCoef,Exp_T,Exp_O,Exp_H,Type,WCoef,Is_Ogee,SpillHt,DesHd,#Openings"
        )
        lines.append(
            f"{g.name:<12s},{g.width:g},{g.height:g},{g.invert:g},{g.gate_coeff:g},"
            f"{g.exp_trunnion:g},{g.exp_opening:g},{g.exp_head:g}, {g.gate_type} ,"
            f"{g.weir_coeff:g},{g_ogee},{g_spill},{g_des}, {len(g.stations)} ,"
            f"{g.trunnion_height:g},{g.orifice_coeff:g}, 0 ,0.8,,0,0,0, 0 "
        )
        lines.extend(format_fixed8_lines(g.stations, per_line=10))
    lines.append("")
    return lines


def _format_lateral_lines(lw: LateralWeirSpec) -> list[str]:
    """Format a HEC-RAS Type-6 lateral weir block (flow leaving the system)."""
    if len(lw.crest_x) != len(lw.crest_y):
        raise ValueError("LateralWeirSpec crest_x/crest_y lengths must match")
    flat_se = [v for pair in zip(lw.crest_x, lw.crest_y) for v in pair]
    ws_crit = " 0 " if lw.use_energy else "-1 "
    return [
        f"Type RM Length L Ch R = 6 ,{lw.rm:<8s},,,",
        "BEGIN DESCRIPTION:",
        lw.description,
        "END DESCRIPTION:",
        f"Lateral Weir Pos= {lw.pos} ",
        "Lateral Weir End=                ,                ,        ,                ",
        f"Lateral Weir Distance={lw.distance:g}",
        "Lateral Weir TW Multiple XS=0",
        f"Lateral Weir WD={lw.weir_width:g}",
        f"Lateral Weir Coef={lw.weir_coeff:g}",
        f"Lateral Weir WSCriteria={ws_crit}",
        "Lateral Weir Flap Gates= 0 ",
        "Lateral Weir Hagers EQN= 0 ,,,,,",
        "Lateral Weir SS=0.05,0.05,",
        f"Lateral Weir Type= {lw.weir_type} ",
        "Lateral Weir Connection Pos and Dist= 1 ,",
        f"Lateral Weir SE= {len(lw.crest_x)} ",
        *format_fixed8_lines(flat_se, per_line=10),
        "LW Div RC= 0 ,False,",
        "",
    ]


def write_geometry(
    path: Path,
    title: str,
    river: str,
    reach: str,
    sections: Sequence[CrossSection],
    bridges: dict[int, BridgeSpec] | None = None,
    culverts: dict[int, CulvertCrossingSpec] | None = None,
    inline_weirs: dict[int, InlineWeirSpec] | None = None,
    lateral_weirs: dict[int, LateralWeirSpec] | None = None,
) -> None:
    lines = [
        f"Geom Title={title}",
        "Program Version=5.00",
        "Viewing Rectangle= 0 , 1 , 1 , 0 ",
        "",
        f"River Reach={river:<16s},{reach:<16s}",
        "Reach XY= 2 ",
        "             0.5             0.9             0.5             0.1",
        "Rch Text X Y=0.35,0.5",
        "Reverse River Text= 0 ",
        "",
    ]

    for idx, xs in enumerate(sections):
        l_len, ch_len, r_len = xs.lengths
        lines.append(
            f"Type RM Length L Ch R = 1 ,{xs.rm:<8s},{l_len:g},{ch_len:g},{r_len:g}"
        )
        if xs.description:
            lines.extend(["BEGIN DESCRIPTION:", xs.description, "END DESCRIPTION:"])
        flat_se = [v for pair in xs.sta_elev for v in pair]
        lines.append(f"#Sta/Elev= {len(xs.sta_elev)} ")
        lines.extend(format_fixed8_lines(flat_se, per_line=10))

        flat_mann = [v for sta, n in xs.mann for v in (sta, n, 0.0)]
        horiz_flag = -1 if xs.horiz_n else 0
        lines.append(f"#Mann= {len(xs.mann)} ,{horiz_flag:2d} , 0 ")
        lines.extend(format_fixed8_lines(flat_mann, per_line=9))

        if xs.ineff:
            mode_flag = -1 if xs.ineff_blocks_mode else 0
            lines.append(f"#XS Ineff= {len(xs.ineff)} ,{mode_flag:2d} ")
            flat_ineff: list[float | None] = []
            for blk in xs.ineff:
                flat_ineff.extend((blk.left_sta, blk.right_sta, blk.elev))
            lines.extend(format_fixed8_opt_lines(flat_ineff, per_line=9))
            lines.append("Permanent Ineff=")
            perm_flags = [f"{('T' if blk.permanent else 'F'):>8s}" for blk in xs.ineff]
            for i in range(0, len(perm_flags), 10):
                lines.append("".join(perm_flags[i : i + 10]))

        if xs.blocked:
            mode_flag = -1 if xs.blocked_blocks_mode else 0
            lines.append(f"#Block Obstruct= {len(xs.blocked)} ,{mode_flag:2d} ")
            flat_blk: list[float | None] = []
            for blk in xs.blocked:
                flat_blk.extend((blk.left_sta, blk.right_sta, blk.elev))
            lines.extend(format_fixed8_opt_lines(flat_blk, per_line=9))

        if xs.levee is not None:
            lv = xs.levee
            l_on = lv.left_sta is not None
            r_on = lv.right_sta is not None
            if l_on or r_on:
                l_flag = "-1" if l_on else "0"
                l_sta = f"{lv.left_sta:g}" if lv.left_sta is not None else ""
                l_el = f"{lv.left_elev:g}" if lv.left_elev is not None else ""
                r_flag = "-1" if r_on else "0"
                r_sta = f"{lv.right_sta:g}" if lv.right_sta is not None else ""
                r_el = f"{lv.right_elev:g}" if lv.right_elev is not None else ""
                lines.append(f"Levee={l_flag},{l_sta},{l_el},{r_flag},{r_sta},{r_el}")

        lines.append(f"Bank Sta={xs.banks[0]:g},{xs.banks[1]:g}")
        lines.append("XS Rating Curve= 0 ,0")
        lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        lines.append("")
        if bridges and idx in bridges:
            lines.extend(_format_bridge_lines(bridges[idx]))
        if culverts and idx in culverts:
            lines.extend(_format_culvert_lines(culverts[idx]))
        if inline_weirs and idx in inline_weirs:
            lines.extend(_format_inline_lines(inline_weirs[idx]))
        if lateral_weirs and idx in lateral_weirs:
            lines.extend(_format_lateral_lines(lateral_weirs[idx]))

    lines.extend(
        [
            "Chan Stop Cuts=-1 ",
            "Use User Specified Reach Order=0",
            "GIS Ratio Cuts To Invert=-1",
            "GIS Limit At Bridges=0",
        ]
    )
    write_crlf(path, lines)


def write_flow(
    path: Path,
    title: str,
    river: str,
    reach: str,
    profile_names: Sequence[str],
    flow_changes: Sequence[tuple[str, Sequence[float]]],
    boundaries: Sequence[BoundarySpec],
    gate_openings: Sequence[tuple[str, str, Sequence[tuple[float, int]]]] | None = None,
) -> None:
    if len(boundaries) != len(profile_names):
        raise ValueError("boundaries length must match profile_names length")

    lines = [
        f"Flow Title={title}",
        "Program Version=5.00",
        f"Number of Profiles= {len(profile_names)} ",
        f"Profile Names={','.join(profile_names)}",
    ]

    for rm, qs in flow_changes:
        if len(qs) != len(profile_names):
            raise ValueError(f"Flow list at RM {rm} does not match profile count")
        lines.append(f"River Rch & RM={river},{reach:<16s},{rm:<8s}")
        lines.extend(format_fixed8_lines(qs, per_line=10))

    for idx, bc in enumerate(boundaries, start=1):
        lines.append(
            f"Boundary for River Rch & Prof#={river},{reach:<16s}, {idx} "
        )
        lines.append(f"Up Type= {bc.up_type} ")
        if bc.up_type == 1:
            assert bc.up_val is not None
            lines.append(f"Up Known WS={bc.up_val:.4f}")
        elif bc.up_type == 3:
            assert bc.up_val is not None
            lines.append(f"Up Slope={bc.up_val:g}")

        lines.append(f"Dn Type= {bc.dn_type} ")
        if bc.dn_type == 1:
            assert bc.dn_val is not None
            lines.append(f"Dn Known WS={bc.dn_val:.4f}")
        elif bc.dn_type == 3:
            assert bc.dn_val is not None
            lines.append(f"Dn Slope={bc.dn_val:g}")

    if gate_openings:
        for rm, group_name, per_prof in gate_openings:
            if len(per_prof) != len(profile_names):
                raise ValueError(f"Gate opening count for {group_name} does not match profile count")
            lines.append(
                f"Gate Openings={river:<16s},{reach:<16s},{rm:<8s},{group_name:<16s}"
            )
            flat_open = [v for h, cnt in per_prof for v in (h, float(cnt))]
            lines.extend(format_fixed8_lines(flat_open, per_line=10))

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
    write_crlf(path, lines)


def write_plan(
    path: Path,
    title: str,
    short_id: str,
    *,
    regime: str = "Subcritical",
    friction_method: int = 1,
    critical_method: str = "Parabolic",
    std_step_tol: float = 0.0001,
    crit_tol: float = 0.0001,
    num_trials: int = 40,
    flow_tol_ratio: float = 0.00001,
    log_level: int = 6,
    split_flow_tol: float = 0.02,
    split_flow_ratio: float = 0.02,
    optimized_weirs: Sequence[tuple[str, str, str]] = (),
) -> None:
    regime_line = {
        "Subcritical": "Subcritical Flow",
        "Supercritical": "Supercritical Flow",
        "Mixed": "Mixed Flow",
    }[regime]
    crit_line = {
        "Parabolic": "Parabolic Critical Depth",
        "Secant": "Secant Critical Depth",
    }[critical_method]
    lines = [
        f"Plan Title={title}",
        "Program Version=5.00",
        f"Short Identifier={short_id:<64s}",
        "Simulation Date=,,,",
        "Geom File=g01",
        "Flow File=f01",
        regime_line,
        "K Sum by GR= 0 ",
        f"Std Step Tol= {std_step_tol:g} ",
        f"Critical Tol= {crit_tol:g} ",
        f"Num of Std Step Trials= {num_trials} ",
        "Max Error Tol= 0.3 ",
        f"Flow Tol Ratio= {flow_tol_ratio:g} ",
        "Split Flow NTrial= 30 ",
        f"Split Flow Tol= {split_flow_tol:g} ",
        f"Split Flow Ratio= {split_flow_ratio:g} ",
        f"Log Output Level= {log_level} ",
        f"Friction Slope Method= {friction_method} ",
        "Unsteady Friction Slope Method= 2 ",
        "Unsteady Bridges Friction Slope Method= 1 ",
        "Calc Critical at every XS",
        crit_line,
        "Global Vel Dist= 0 , 0 , 0 ",
        f"Global Log Level= {log_level} ",
        "CheckData=True",
        "Encroach Param=-1 ,0,0, 0 ",
        *[f"Optimized Weir={rv:<16s},{rc:<16s},{rm}" for rv, rc, rm in optimized_weirs],
        "Computation Interval=1HOUR",
        "Output Interval=1HOUR",
        "Instantaneous Interval=1HOUR",
        "Mapping Interval=1HOUR",
        "Run HTab= 0 ",
        "Run UNet= 0 ",
        "Run Sediment= 0 ",
        "Run PostProcess= 0 ",
        "Run WQNet= 0 ",
        "Run RASMapper= 0 ",
        "Echo Input=False",
        "Echo Parameters=False",
        "Echo Output=False",
        "Write Detailed= 0 ",
        "HDF Write Warmup=0",
        "HDF Write Time Slices=0",
        "HDF Flush=0",
        "HDF Compression= 1 ",
        "HDF Chunk Size= 1 ",
        "HDF Spatial Parts= 1 ",
        "HDF Use Max Rows=0",
        "HDF Fixed Rows= 1 ",
        "Write HDF5 File= 1 ",
        "Write DSS Sediment File= 0 ",
        "SV Curve= 0 ",
        "Specific Gage Flag= 0 ",
    ]
    write_crlf(path, lines)


def trapezoid_section(
    z0: float,
    *,
    bottom_width: float = 20.0,
    side_slope: float = 2.0,
    depth: float = 50.0,
) -> list[tuple[float, float]]:
    w_side = side_slope * depth
    return [
        (0.0, round(z0 + depth, 4)),
        (w_side, round(z0, 4)),
        (w_side + bottom_width, round(z0, 4)),
        (2.0 * w_side + bottom_width, round(z0 + depth, 4)),
    ]


def build_a01_case(
    folder_name: str,
    title: str,
    short_id: str,
    dn_slope: float,
    *,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A01 case: prismatic trapezoidal channel, mild slope (S0=0.0008, n=0.035)."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A01"

    river = "TrapChan"
    reach = "Main"
    n_sections = 11
    dx = 500.0
    s0 = 0.0008
    z_down = 100.0
    manning_n = 0.035
    bottom_width = 20.0
    side_slope = 2.0
    depth = 50.0
    total_width = bottom_width + 2.0 * side_slope * depth  # 220.0 ft

    sections: list[CrossSection] = []
    for k in range(n_sections):
        # Upstream (k=0) to downstream (k=n_sections-1)
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(
            z0,
            bottom_width=bottom_width,
            side_slope=side_slope,
            depth=depth,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, manning_n), (side_slope * depth, manning_n), (side_slope * depth + bottom_width, manning_n)],
                banks=(0.0, total_width),
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5"]
    flows = [150.0, 500.0, 1500.0, 3500.0, 7000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    # Remove stale HDFs if rebuilding
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a01(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A01: Trapezoidal channel, mild slope (normal, backwater, drawdown)."""
    return [
        build_a01_case(
            "lad_A01_normal",
            "A01 Trapezoidal Mild - Normal Depth",
            "A01_Normal",
            dn_slope=0.0008,
            work_root=work_root,
        ),
        build_a01_case(
            "lad_A01_backwater",
            "A01 Trapezoidal Mild - Backwater (M1)",
            "A01_Backwater",
            dn_slope=0.00015,
            work_root=work_root,
        ),
        build_a01_case(
            "lad_A01_drawdown",
            "A01 Trapezoidal Mild - Drawdown (M2)",
            "A01_Drawdown",
            dn_slope=0.0040,
            work_root=work_root,
        ),
    ]


def compound_section(
    z0: float,
    *,
    bottom_width: float = 20.0,
    ch_side_slope: float = 2.0,
    bank_height: float = 5.0,
    ob_width: float = 100.0,
    ob_rise: float = 1.0,
    wall_run: float = 20.0,
    total_depth: float = 100.0,
) -> tuple[list[tuple[float, float]], tuple[float, float]]:
    """8-point compound section with high ends: LOB, trapezoidal channel, ROB."""
    x_lb = wall_run + ob_width
    x_cl = x_lb + ch_side_slope * bank_height
    x_cr = x_cl + bottom_width
    x_rb = x_cr + ch_side_slope * bank_height
    x_ro = x_rb + ob_width
    x_end = x_ro + wall_run
    z_bank = round(z0 + bank_height, 4)
    z_ob = round(z0 + bank_height + ob_rise, 4)
    z_top = round(z0 + total_depth, 4)
    z_bed = round(z0, 4)
    pts = [
        (0.0, z_top),
        (wall_run, z_ob),
        (x_lb, z_bank),
        (x_cl, z_bed),
        (x_cr, z_bed),
        (x_rb, z_bank),
        (x_ro, z_ob),
        (x_end, z_top),
    ]
    return pts, (x_lb, x_rb)


def build_a00_trapezoid(work_root: Path = WORK_ROOT) -> Path:
    """Step A00 case 1: A01 trapezoidal channel with 4 points, 100 ft high ends, low to high Q."""
    folder_name = "lad_A00_trapezoid"
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A00_trap"
    title = "A00 Exact Properties - Trapezoid High Ends"
    short_id = "A00_Trap"

    river = "TrapChan"
    reach = "Main"
    n_sections = 11
    dx = 500.0
    s0 = 0.0008
    dn_slope = 0.0020
    z_down = 100.0
    manning_n = 0.035
    bottom_width = 20.0
    side_slope = 2.0
    depth = 100.0
    total_width = bottom_width + 2.0 * side_slope * depth  # 420.0 ft

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(
            z0,
            bottom_width=bottom_width,
            side_slope=side_slope,
            depth=depth,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[
                    (0.0, manning_n),
                    (side_slope * depth, manning_n),
                    (side_slope * depth + bottom_width, manning_n),
                ],
                banks=(0.0, total_width),
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5", "P6"]
    flows = [10.0, 50.0, 250.0, 1500.0, 10000.0, 50000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a00_compound(work_root: Path = WORK_ROOT) -> Path:
    """Step A00 case 2: 8-point compound section with 100 ft high ends, low to high Q."""
    folder_name = "lad_A00_compound"
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A00_comp"
    title = "A00 Exact Properties - Compound High Ends"
    short_id = "A00_Comp"

    river = "CompChan"
    reach = "Main"
    n_sections = 11
    dx = 500.0
    s0 = 0.0006
    dn_slope = 0.0015
    z_down = 100.0

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts, banks = compound_section(z0)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, 0.070), (banks[0], 0.035), (banks[1], 0.060)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5", "P6"]
    flows = [10.0, 150.0, 450.0, 1000.0, 8000.0, 50000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a00(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A00: Exact section properties in steady flow (trapezoid + compound, high ends)."""
    return [
        build_a00_trapezoid(work_root=work_root),
        build_a00_compound(work_root=work_root),
    ]


def build_a16_compound_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    tight: bool,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Step A16 compound channel (A00 compound geometry) with default or tight HEC-RAS tolerances."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A16_comp"

    river = "CompChan"
    reach = "Main"
    n_sections = 11
    dx = 500.0
    s0 = 0.0006
    dn_slope = 0.0015
    z_down = 100.0

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts, banks = compound_section(z0)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, 0.070), (banks[0], 0.035), (banks[1], 0.060)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5", "P6"]
    flows = [10.0, 150.0, 450.0, 1000.0, 8000.0, 50000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    if tight:
        write_plan(
            project_dir / f"{stem}.p01",
            title,
            short_id,
            std_step_tol=0.0001,
            crit_tol=0.0001,
            num_trials=40,
            flow_tol_ratio=0.00001,
        )
    else:
        write_plan(
            project_dir / f"{stem}.p01",
            title,
            short_id,
            std_step_tol=0.01,
            crit_tol=0.01,
            num_trials=20,
            flow_tol_ratio=0.001,
        )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a16_flat_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    tight: bool,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Step A16 flat-residual channel: low/moderate flows spilling over wide rough overbanks."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A16_flat"

    river = "FlatChan"
    reach = "Main"
    n_sections = 15
    dx = 60.0
    s0 = 0.0012
    dn_slope = 0.00025
    z_down = 100.0

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts, banks = compound_section(
            z0,
            bottom_width=16.0,
            ch_side_slope=1.5,
            bank_height=4.0,
            ob_width=600.0,
            ob_rise=0.4,
            wall_run=20.0,
            total_depth=50.0,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, 0.080), (banks[0], 0.025), (banks[1], 0.080)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5", "P6"]
    flows = [300.0, 600.0, 800.0, 1100.0, 2000.0, 5000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    if tight:
        write_plan(
            project_dir / f"{stem}.p01",
            title,
            short_id,
            std_step_tol=0.0001,
            crit_tol=0.0001,
            num_trials=40,
            flow_tol_ratio=0.00001,
        )
    else:
        write_plan(
            project_dir / f"{stem}.p01",
            title,
            short_id,
            std_step_tol=0.01,
            crit_tol=0.01,
            num_trials=20,
            flow_tol_ratio=0.001,
        )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a16(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A16: Trial levels and stopping rule (compound and flat-residual, default and tight)."""
    return [
        build_a16_compound_case(
            "lad_A16_compound_default",
            "A16 Compound Channel - Default Tolerances",
            "A16_CompDef",
            tight=False,
            work_root=work_root,
        ),
        build_a16_compound_case(
            "lad_A16_compound_tight",
            "A16 Compound Channel - Tight Tolerances",
            "A16_CompTight",
            tight=True,
            work_root=work_root,
        ),
        build_a16_flat_case(
            "lad_A16_flat_default",
            "A16 Flat Residual Wide Overbanks - Default Tolerances",
            "A16_FlatDef",
            tight=False,
            work_root=work_root,
        ),
        build_a16_flat_case(
            "lad_A16_flat_tight",
            "A16 Flat Residual Wide Overbanks - Tight Tolerances",
            "A16_FlatTight",
            tight=True,
            work_root=work_root,
        ),
    ]


def build_a02_case(
    folder_name: str,
    title: str,
    short_id: str,
    boundaries: Sequence[BoundarySpec],
    *,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A02 case: same A01 trapezoidal channel with explicit downstream BCs."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A02"

    river = "TrapChan"
    reach = "Main"
    n_sections = 11
    dx = 500.0
    s0 = 0.0008
    z_down = 100.0
    manning_n = 0.035
    bottom_width = 20.0
    side_slope = 2.0
    depth = 50.0
    total_width = bottom_width + 2.0 * side_slope * depth  # 220.0 ft

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = z_down + s0 * dist_from_ds
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(
            z0,
            bottom_width=bottom_width,
            side_slope=side_slope,
            depth=depth,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[
                    (0.0, manning_n),
                    (side_slope * depth, manning_n),
                    (side_slope * depth + bottom_width, manning_n),
                ],
                banks=(0.0, total_width),
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5"]
    flows = [150.0, 500.0, 1500.0, 3500.0, 7000.0]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a02(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A02: Engine downstream boundaries (normal depth, steep normal->critical, critical, known WS)."""
    n_prof = 5
    return [
        build_a02_case(
            "lad_A02_normal",
            "A02 Downstream BC - Normal Depth (S=0.0008)",
            "A02_Normal",
            [BoundarySpec(up_type=0, dn_type=3, dn_val=0.0008) for _ in range(n_prof)],
            work_root=work_root,
        ),
        build_a02_case(
            "lad_A02_normal_steep",
            "A02 Downstream BC - Steep Normal Depth (S=0.025 -> Critical)",
            "A02_NormStp",
            [BoundarySpec(up_type=0, dn_type=3, dn_val=0.025) for _ in range(n_prof)],
            work_root=work_root,
        ),
        build_a02_case(
            "lad_A02_critical",
            "A02 Downstream BC - Critical Depth",
            "A02_Crit",
            [BoundarySpec(up_type=0, dn_type=2) for _ in range(n_prof)],
            work_root=work_root,
        ),
        build_a02_case(
            "lad_A02_known",
            "A02 Downstream BC - Known WSEL (below yc, M2, M1)",
            "A02_Known",
            [
                BoundarySpec(up_type=0, dn_type=1, dn_val=100.80),
                BoundarySpec(up_type=0, dn_type=1, dn_val=104.00),
                BoundarySpec(up_type=0, dn_type=1, dn_val=112.00),
                BoundarySpec(up_type=0, dn_type=1, dn_val=111.00),
                BoundarySpec(up_type=0, dn_type=1, dn_val=125.00),
            ],
            work_root=work_root,
        ),
    ]


def build_a03_case(
    folder_name: str,
    title: str,
    short_id: str,
    reach_lengths: Sequence[float],
    bed_slopes: Sequence[float],
    manning_ns: Sequence[float],
    dn_slope: float,
    *,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A03 case: constant-width trapezoid with mild slope breaks, uneven spacing, and varying n."""
    n_sections = len(manning_ns)
    if len(reach_lengths) != n_sections - 1 or len(bed_slopes) != n_sections - 1:
        raise ValueError("reach_lengths and bed_slopes must have length len(manning_ns) - 1")

    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A03"

    river = "VarChan"
    reach = "Main"
    z_down = 100.0
    bottom_width = 20.0
    side_slope = 2.0
    depth = 50.0
    total_width = bottom_width + 2.0 * side_slope * depth  # 220.0 ft

    dists = [0.0] * n_sections
    inverts = [0.0] * n_sections
    inverts[-1] = z_down
    for k in range(n_sections - 2, -1, -1):
        dists[k] = dists[k + 1] + reach_lengths[k]
        inverts[k] = inverts[k + 1] + bed_slopes[k] * reach_lengths[k]

    sections: list[CrossSection] = []
    for k in range(n_sections):
        rm = f"{int(round(dists[k]))}"
        z0 = round(inverts[k], 4)
        dx = reach_lengths[k] if k < n_sections - 1 else 0.0
        n_val = manning_ns[k]
        pts = trapezoid_section(
            z0,
            bottom_width=bottom_width,
            side_slope=side_slope,
            depth=depth,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=(dx, dx, dx),
                sta_elev=pts,
                mann=[
                    (0.0, n_val),
                    (side_slope * depth, n_val),
                    (side_slope * depth + bottom_width, n_val),
                ],
                banks=(0.0, total_width),
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5"]
    flows = [150.0, 500.0, 1500.0, 3500.0, 7000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a03(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A03: Changing mild slopes, uneven reach lengths, varying n, constant channel width."""
    return [
        build_a03_case(
            "lad_A03_slope_breaks",
            "A03 Mild Slope Breaks and Uneven Spacing",
            "A03_SlpBrk",
            reach_lengths=[600.0, 450.0, 300.0, 150.0, 150.0, 300.0, 500.0, 200.0, 100.0, 150.0, 400.0, 900.0],
            bed_slopes=[0.0004, 0.0004, 0.0004, 0.0004, 0.0020, 0.0020, 0.0020, 0.0020, 0.00025, 0.00025, 0.00025, 0.00025],
            manning_ns=[0.035] * 13,
            dn_slope=0.00025,
            work_root=work_root,
        ),
        build_a03_case(
            "lad_A03_varying_n",
            "A03 Section-to-Section Varying n and Uneven Spacing",
            "A03_VarN",
            reach_lengths=[1200.0, 750.0, 300.0, 120.0, 80.0, 150.0, 400.0, 900.0, 250.0, 100.0, 600.0],
            bed_slopes=[0.0008] * 11,
            manning_ns=[0.030, 0.034, 0.042, 0.055, 0.052, 0.028, 0.026, 0.032, 0.045, 0.050, 0.038, 0.030],
            dn_slope=0.0008,
            work_root=work_root,
        ),
        build_a03_case(
            "lad_A03_combined",
            "A03 Combined Slope Breaks, Uneven Spacing, and Varying n",
            "A03_Comb",
            reach_lengths=[1500.0, 800.0, 250.0, 75.0, 50.0, 125.0, 400.0, 1100.0, 600.0, 150.0, 60.0, 180.0, 500.0, 1000.0],
            bed_slopes=[0.0018, 0.0018, 0.0018, 0.0003, 0.0003, 0.0003, 0.0003, 0.0022, 0.0022, 0.0022, 0.0005, 0.0005, 0.0005, 0.0005],
            manning_ns=[0.036, 0.032, 0.040, 0.050, 0.055, 0.044, 0.033, 0.028, 0.030, 0.042, 0.052, 0.046, 0.035, 0.029, 0.034],
            dn_slope=0.0005,
            work_root=work_root,
        ),
    ]


def build_a04_case(
    folder_name: str,
    title: str,
    short_id: str,
    exp_contr_list: Sequence[tuple[float, float]],
    *,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A04 case: mild trapezoidal channel that narrows and widens with specified Exp/Cntr."""
    bottom_widths = [60.0, 60.0, 35.0, 15.0, 15.0, 35.0, 75.0, 75.0, 40.0, 18.0, 18.0, 50.0, 50.0]
    n_sections = len(bottom_widths)
    if len(exp_contr_list) != n_sections:
        raise ValueError("exp_contr_list length must match number of sections")

    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A04"

    river = "CEChan"
    reach = "Main"
    dx = 200.0
    s0 = 0.0004
    dn_slope = 0.0004
    z_down = 100.0
    manning_n = 0.030
    side_slope = 1.0
    depth = 50.0

    sections: list[CrossSection] = []
    for k in range(n_sections):
        dist_from_ds = (n_sections - 1 - k) * dx
        rm = f"{int(round(dist_from_ds))}"
        z0 = round(z_down + s0 * dist_from_ds, 4)
        bw = bottom_widths[k]
        total_width = bw + 2.0 * side_slope * depth
        lengths = (dx, dx, dx) if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(
            z0,
            bottom_width=bw,
            side_slope=side_slope,
            depth=depth,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[
                    (0.0, manning_n),
                    (side_slope * depth, manning_n),
                    (side_slope * depth + bw, manning_n),
                ],
                banks=(0.0, total_width),
                exp_contr=exp_contr_list[k],
            )
        )

    profile_names = ["P1", "P2", "P3", "P4", "P5"]
    flows = [200.0, 600.0, 1500.0, 3000.0, 6000.0]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    default_exp, default_contr = exp_contr_list[0]
    write_prj(
        project_dir / f"{stem}.prj",
        title,
        default_exp=default_exp,
        default_contr=default_contr,
    )
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a04(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A04: Contraction and expansion (width narrows and widens; 0.1/0.3, 0.3/0.5, 0, and varying)."""
    n_sections = 13
    varying_ce = [
        (0.3, 0.1),  # 2400 (b=60)
        (0.3, 0.1),  # 2200 (b=60 -> 35 contraction)
        (0.5, 0.3),  # 2000 (b=35 -> 15 contraction)
        (0.5, 0.3),  # 1800 (b=15 -> 15 throat)
        (0.5, 0.3),  # 1600 (b=15 -> 35 expansion)
        (0.5, 0.3),  # 1400 (b=35 -> 75 expansion)
        (0.0, 0.0),  # 1200 (b=75 -> 75 pool)
        (0.0, 0.0),  # 1000 (b=75 -> 40 contraction)
        (0.5, 0.3),  #  800 (b=40 -> 18 contraction)
        (0.5, 0.3),  #  600 (b=18 -> 18 throat)
        (0.5, 0.3),  #  400 (b=18 -> 50 expansion)
        (0.3, 0.1),  #  200 (b=50 -> 50 exit)
        (0.3, 0.1),  #    0 (b=50 ds)
    ]
    return [
        build_a04_case(
            "lad_A04_c01_e03",
            "A04 Contraction and Expansion - 0.1/0.3",
            "A04_C01E03",
            [(0.3, 0.1)] * n_sections,
            work_root=work_root,
        ),
        build_a04_case(
            "lad_A04_c03_e05",
            "A04 Contraction and Expansion - 0.3/0.5",
            "A04_C03E05",
            [(0.5, 0.3)] * n_sections,
            work_root=work_root,
        ),
        build_a04_case(
            "lad_A04_c00_e00",
            "A04 Contraction and Expansion - 0.0/0.0",
            "A04_C00E00",
            [(0.0, 0.0)] * n_sections,
            work_root=work_root,
        ),
        build_a04_case(
            "lad_A04_varying_ce",
            "A04 Contraction and Expansion - Varying Per Section",
            "A04_VarCE",
            varying_ce,
            work_root=work_root,
        ),
    ]


def asymmetric_compound_section(
    z0: float,
    *,
    bottom_width: float = 24.0,
    ch_side_slope: float = 2.0,
    left_bank_height: float = 5.0,
    right_bank_height: float = 5.0,
    lob_width: float = 120.0,
    rob_width: float = 180.0,
    lob_rise: float = 1.5,
    rob_rise: float = 2.0,
    wall_run: float = 20.0,
    total_depth: float = 100.0,
) -> tuple[list[tuple[float, float]], tuple[float, float]]:
    """8-point compound section with independent left/right bank heights and overbank widths."""
    x_lb = wall_run + lob_width
    x_cl = x_lb + ch_side_slope * left_bank_height
    x_cr = x_cl + bottom_width
    x_rb = x_cr + ch_side_slope * right_bank_height
    x_ro = x_rb + rob_width
    x_end = x_ro + wall_run
    z_lb = round(z0 + left_bank_height, 4)
    z_rb = round(z0 + right_bank_height, 4)
    z_lob = round(z0 + left_bank_height + lob_rise, 4)
    z_rob = round(z0 + right_bank_height + rob_rise, 4)
    z_top = round(z0 + total_depth, 4)
    z_bed = round(z0, 4)
    pts = [
        (0.0, z_top),
        (wall_run, z_lob),
        (x_lb, z_lb),
        (x_cl, z_bed),
        (x_cr, z_bed),
        (x_rb, z_rb),
        (x_ro, z_rob),
        (x_end, z_top),
    ]
    return pts, (x_lb, x_rb)


def build_a05_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    reach_lengths: Sequence[tuple[float, float, float]],
    s0: float,
    dn_slope: float,
    n_lob: float,
    n_ch: float,
    n_rob: float,
    bottom_width: float,
    ch_side_slope: float,
    left_bank_height: float,
    right_bank_height: float,
    lob_widths: Sequence[float],
    rob_widths: Sequence[float],
    lob_rise: float,
    rob_rise: float,
    flows: Sequence[float],
    friction_method: int = 1,
    stem: str = "A05",
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A05 case: compound section with distinct overbank n and L/Ch/R reach lengths."""
    n_sections = len(reach_lengths) + 1
    if len(lob_widths) != n_sections or len(rob_widths) != n_sections:
        raise ValueError("lob_widths and rob_widths must have length len(reach_lengths) + 1")

    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)

    river = "CompOB"
    reach = "Main"
    z_down = 100.0

    ch_dists = [0.0] * n_sections
    inverts = [0.0] * n_sections
    inverts[-1] = z_down
    for k in range(n_sections - 2, -1, -1):
        l_ch = reach_lengths[k][1]
        ch_dists[k] = ch_dists[k + 1] + l_ch
        inverts[k] = inverts[k + 1] + s0 * l_ch

    sections: list[CrossSection] = []
    for k in range(n_sections):
        rm = f"{int(round(ch_dists[k]))}"
        z0 = round(inverts[k], 4)
        lengths = reach_lengths[k] if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=bottom_width,
            ch_side_slope=ch_side_slope,
            left_bank_height=left_bank_height,
            right_bank_height=right_bank_height,
            lob_width=lob_widths[k],
            rob_width=rob_widths[k],
            lob_rise=lob_rise,
            rob_rise=rob_rise,
            wall_run=20.0,
            total_depth=100.0,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_lob), (banks[0], n_ch), (banks[1], n_rob)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )

    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a05(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A05: Overbanks (compound section, distinct overbank n, unequal L/Ch/R reach lengths)."""
    return [
        build_a05_case(
            "lad_A05_meander",
            "A05 Overbanks - Meandering Compound Channel",
            "A05_Meander",
            reach_lengths=[
                (300.0, 500.0, 700.0),
                (250.0, 500.0, 750.0),
                (350.0, 500.0, 400.0),
                (650.0, 500.0, 280.0),
                (720.0, 500.0, 240.0),
                (420.0, 500.0, 320.0),
                (280.0, 500.0, 680.0),
                (320.0, 500.0, 620.0),
                (600.0, 500.0, 300.0),
                (350.0, 500.0, 450.0),
            ],
            s0=0.0006,
            dn_slope=0.0006,
            n_lob=0.080,
            n_ch=0.032,
            n_rob=0.060,
            bottom_width=24.0,
            ch_side_slope=2.0,
            left_bank_height=5.0,
            right_bank_height=5.0,
            lob_widths=[120.0] * 11,
            rob_widths=[180.0] * 11,
            lob_rise=1.5,
            rob_rise=2.0,
            flows=[150.0, 500.0, 1200.0, 3000.0, 8000.0, 20000.0],
            work_root=work_root,
        ),
        build_a05_case(
            "lad_A05_asymmetric",
            "A05 Overbanks - Asymmetric Banks and Backwater",
            "A05_Asym",
            reach_lengths=[
                (150.0, 500.0, 800.0),
                (200.0, 500.0, 750.0),
                (750.0, 500.0, 180.0),
                (800.0, 500.0, 160.0),
                (300.0, 600.0, 450.0),
                (650.0, 450.0, 220.0),
                (180.0, 550.0, 780.0),
                (700.0, 500.0, 200.0),
                (250.0, 450.0, 650.0),
                (160.0, 500.0, 720.0),
            ],
            s0=0.0005,
            dn_slope=0.00018,
            n_lob=0.100,
            n_ch=0.028,
            n_rob=0.055,
            bottom_width=20.0,
            ch_side_slope=2.0,
            left_bank_height=4.0,
            right_bank_height=7.0,
            lob_widths=[300.0] * 11,
            rob_widths=[200.0] * 11,
            lob_rise=1.0,
            rob_rise=2.0,
            flows=[100.0, 250.0, 600.0, 1500.0, 4500.0, 15000.0],
            work_root=work_root,
        ),
        build_a05_case(
            "lad_A05_drawdown_vary",
            "A05 Overbanks - Varying Widths and Drawdown",
            "A05_DrawVary",
            reach_lengths=[
                (700.0, 400.0, 180.0),
                (650.0, 400.0, 200.0),
                (200.0, 450.0, 700.0),
                (180.0, 400.0, 650.0),
                (550.0, 350.0, 250.0),
                (300.0, 450.0, 600.0),
                (680.0, 400.0, 170.0),
                (220.0, 400.0, 580.0),
                (500.0, 350.0, 220.0),
                (600.0, 400.0, 190.0),
            ],
            s0=0.0005,
            dn_slope=0.0025,
            n_lob=0.045,
            n_ch=0.030,
            n_rob=0.095,
            bottom_width=20.0,
            ch_side_slope=1.5,
            left_bank_height=5.0,
            right_bank_height=4.5,
            lob_widths=[220.0, 220.0, 120.0, 60.0, 60.0, 140.0, 260.0, 260.0, 100.0, 50.0, 180.0],
            rob_widths=[140.0, 140.0, 240.0, 80.0, 80.0, 200.0, 120.0, 120.0, 260.0, 90.0, 220.0],
            lob_rise=1.5,
            rob_rise=1.2,
            flows=[150.0, 500.0, 1200.0, 3000.0, 7500.0, 18000.0],
            work_root=work_root,
        ),
        build_a05_case(
            "lad_A05_rect_banks",
            "A05 Overbanks - Vertical Channel Banks and Tight Bends",
            "A05_RectBnk",
            reach_lengths=[
                (50.0, 400.0, 750.0),
                (50.0, 400.0, 700.0),
                (250.0, 400.0, 600.0),
                (700.0, 400.0, 50.0),
                (750.0, 400.0, 50.0),
                (550.0, 400.0, 200.0),
                (60.0, 400.0, 680.0),
                (300.0, 400.0, 500.0),
                (680.0, 400.0, 60.0),
                (350.0, 400.0, 450.0),
            ],
            s0=0.0005,
            dn_slope=0.0005,
            n_lob=0.075,
            n_ch=0.025,
            n_rob=0.065,
            bottom_width=24.0,
            ch_side_slope=0.0,
            left_bank_height=6.0,
            right_bank_height=6.0,
            lob_widths=[100.0] * 11,
            rob_widths=[140.0] * 11,
            lob_rise=1.5,
            rob_rise=1.5,
            flows=[150.0, 600.0, 1500.0, 3500.0, 8000.0, 18000.0],
            work_root=work_root,
        ),
    ]


def _write_a06_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    dn_slope: float,
) -> Path:
    """Write one A06 project (.prj, .g01, .f01, .p01) and clear stale HDFs."""
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A06"
    river = "VarNChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a06_overbank_n(work_root: Path = WORK_ROOT) -> Path:
    """A06 case 1: multiple n values in LOB and ROB (on/off vertices, terrace step), single channel n."""
    reach_lengths = [
        (320.0, 500.0, 660.0),
        (280.0, 500.0, 700.0),
        (580.0, 500.0, 340.0),
        (660.0, 500.0, 290.0),
        (400.0, 500.0, 520.0),
        (300.0, 500.0, 640.0),
        (620.0, 500.0, 310.0),
        (450.0, 500.0, 480.0),
        (340.0, 500.0, 620.0),
        (520.0, 500.0, 380.0),
    ]
    n_sec = len(reach_lengths) + 1
    s0 = 0.0005
    z_down = 100.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * 500.0
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = reach_lengths[k] if k < n_sec - 1 else (0.0, 0.0, 0.0)
        # LOB: wall 0..20, upper terrace 20..120, steep 1.5H:1V drop 120..123 (2 ft drop), lower LOB 123..260
        # Channel: banks 260..304 (2H:1V, depth 5, bottom width 24 -> 260, 270, 294, 304)
        # ROB: lower ROB 304..440, steep 1.5H:1V rise 440..443 (2 ft rise), upper terrace 443..574, wall 574..594
        pts = [
            (0.0, round(z0 + 80.0, 4)),
            (20.0, round(z0 + 8.5, 4)),
            (120.0, round(z0 + 7.8, 4)),
            (123.0, round(z0 + 5.8, 4)),
            (260.0, round(z0 + 5.0, 4)),
            (270.0, z0),
            (294.0, z0),
            (304.0, round(z0 + 5.0, 4)),
            (440.0, round(z0 + 5.8, 4)),
            (443.0, round(z0 + 7.8, 4)),
            (574.0, round(z0 + 8.6, 4)),
            (594.0, round(z0 + 80.0, 4)),
        ]
        # Include n-breaks both on vertices (120, 260, 304, 443) and mid-segment (185, 370, 505)
        mann = [
            (0.0, 0.045),
            (120.0, 0.110),
            (185.0, 0.065),
            (260.0, 0.030),
            (304.0, 0.055),
            (370.0, 0.125),
            (443.0, 0.080),
            (505.0, 0.042),
        ]
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=mann,
                banks=(260.0, 304.0),
                exp_contr=(0.3, 0.1),
                horiz_n=True,
            )
        )
    return _write_a06_project(
        work_root / "lad_A06_overbank_n",
        "A06 Multiple Overbank n Values",
        "A06_OBn",
        sections,
        flows=[150.0, 500.0, 1200.0, 3000.0, 8000.0, 20000.0],
        dn_slope=0.0005,
    )


def build_a06_chan_steep_comp(work_root: Path = WORK_ROOT) -> Path:
    """A06 case 2: multiple n values inside steep-sided main channel (composite n) and overbanks."""
    n_sec = 11
    dx = 450.0
    s0 = 0.0006
    z_down = 100.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        # Alternate between 1.5H:1V (4 channel n zones) and 2H:1V wide bed (2 channel n zones at mid-bed)
        if k % 2 == 0:
            # 1.5H:1V banks, bank height 6 ft (run 9 ft), bottom width 30 ft
            # LOB 0..20..180, Ch 180..189..219..228, ROB 228..388..408
            pts = [
                (0.0, round(z0 + 80.0, 4)),
                (20.0, round(z0 + 7.5, 4)),
                (180.0, round(z0 + 6.0, 4)),
                (189.0, z0),
                (219.0, z0),
                (228.0, round(z0 + 6.0, 4)),
                (388.0, round(z0 + 7.5, 4)),
                (408.0, round(z0 + 80.0, 4)),
            ]
            mann = [
                (0.0, 0.085),
                (100.0, 0.050),
                (180.0, 0.060),
                (189.0, 0.025),
                (204.0, 0.042),
                (219.0, 0.055),
                (228.0, 0.065),
                (310.0, 0.110),
            ]
            banks = (180.0, 228.0)
        else:
            # 2H:1V banks, bank height 6 ft (run 12 ft), wide bottom 44 ft -> bank-to-mid-bed = 34 ft > 5*6 = 30 ft!
            # LOB 0..20..180, Ch 180..192..236..248, ROB 248..408..428
            pts = [
                (0.0, round(z0 + 80.0, 4)),
                (20.0, round(z0 + 7.5, 4)),
                (180.0, round(z0 + 6.0, 4)),
                (192.0, z0),
                (236.0, z0),
                (248.0, round(z0 + 6.0, 4)),
                (408.0, round(z0 + 7.5, 4)),
                (428.0, round(z0 + 80.0, 4)),
            ]
            mann = [
                (0.0, 0.085),
                (100.0, 0.050),
                (180.0, 0.025),
                (214.0, 0.055),
                (248.0, 0.065),
                (330.0, 0.110),
            ]
            banks = (180.0, 248.0)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                horiz_n=True,
            )
        )
    return _write_a06_project(
        work_root / "lad_A06_chan_steep_comp",
        "A06 Steep Channel Banks - Composite n and Overbank n",
        "A06_Steep",
        sections,
        flows=[100.0, 400.0, 1000.0, 2500.0, 7000.0, 18000.0],
        dn_slope=0.0006,
    )


def build_a06_chan_flat_subdiv(work_root: Path = WORK_ROOT) -> Path:
    """A06 case 3: multiple n values inside flat-sided main channel (>5H:1V, subdivided) and overbanks."""
    n_sec = 11
    dx = 450.0
    s0 = 0.0005
    z_down = 100.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        # Left bank 7H:1V (rise 5 -> run 35), bottom 30, right bank 6H:1V (rise 5 -> run 30)
        # LOB 0..20..180, Ch 180..215..245..275, ROB 275..435..455
        pts = [
            (0.0, round(z0 + 80.0, 4)),
            (20.0, round(z0 + 6.5, 4)),
            (180.0, round(z0 + 5.0, 4)),
            (215.0, z0),
            (245.0, z0),
            (275.0, round(z0 + 5.0, 4)),
            (435.0, round(z0 + 6.5, 4)),
            (455.0, round(z0 + 80.0, 4)),
        ]
        mann = [
            (0.0, 0.090),
            (100.0, 0.055),
            (180.0, 0.060),
            (215.0, 0.024),
            (230.0, 0.045),
            (245.0, 0.055),
            (275.0, 0.050),
            (355.0, 0.100),
        ]
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=mann,
                banks=(180.0, 275.0),
                exp_contr=(0.3, 0.1),
                horiz_n=True,
            )
        )
    return _write_a06_project(
        work_root / "lad_A06_chan_flat_subdiv",
        "A06 Flat Channel Banks - Subdivided Channel n and Overbank n",
        "A06_Flat",
        sections,
        flows=[100.0, 400.0, 1200.0, 3500.0, 9000.0, 22000.0],
        dn_slope=0.0012,
    )


def build_a06_threshold_mixed(work_root: Path = WORK_ROOT) -> Path:
    """A06 case 4: 12 sections probing HEC-RAS 5H:1V composite-n trigger and n-break edge cases."""
    n_sec = 12
    dx = 350.0
    s0 = 0.0005
    z_down = 100.0
    sections: list[CrossSection] = []

    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        z_top = round(z0 + 80.0, 4)

        if k == 0:
            # Steep 2H:1V banks, wide flat bed (60 ft), single n-break at mid-bed (chord 8:1, bank 2:1)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (160.0, z0), (220.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.025), (190.0, 0.060), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 1:
            # Asymmetric banks: left 2H:1V (steep), right 8H:1V (flat)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (160.0, z0), (190.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.060), (160.0, 0.025), (190.0, 0.050), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 2:
            # Asymmetric banks: left 8H:1V (flat), right 2H:1V (steep)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (190.0, z0), (220.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.050), (190.0, 0.025), (220.0, 0.060), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 3:
            # Exact 5.0H:1V banks on both sides
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (175.0, z0), (205.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.060), (175.0, 0.025), (205.0, 0.055), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 4:
            # Just steeper than 5:1 (4.8H:1V banks: run 24, rise 5)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (174.0, z0), (206.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.060), (174.0, 0.025), (206.0, 0.055), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 5:
            # Just flatter than 5:1 (5.2H:1V banks: run 26, rise 5)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (176.0, z0), (204.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.060), (176.0, 0.025), (204.0, 0.055), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 6:
            # Flat outer banks (7H:1V) + steep inner low-flow notch (1.5H:1V) inside channel
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (171.0, round(z0 + 2.0, 4)), (174.0, z0), (206.0, z0),
                (209.0, round(z0 + 2.0, 4)), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.055), (174.0, 0.025), (206.0, 0.055), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 7:
            # Vertical channel banks (0H:1V) with multiple n values inside the channel
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (150.0, z0), (210.0, z0), (210.0, round(z0 + 5.0, 4)),
                (340.0, round(z0 + 6.5, 4)), (360.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.050), (180.0, 0.025), (210.0, 0.075)]
            banks = (150.0, 210.0)
        elif k == 8:
            # Two-tier bank: upper 3 ft is steep (1.5H:1V), lower 2.5 ft is flat (7H:1V)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 7.0, 4)), (150.0, round(z0 + 5.5, 4)),
                (154.5, round(z0 + 2.5, 4)), (172.0, z0), (208.0, z0),
                (225.5, round(z0 + 2.5, 4)), (230.0, round(z0 + 5.5, 4)),
                (360.0, round(z0 + 7.0, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.055), (172.0, 0.025), (208.0, 0.050), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 9:
            # Two-tier bank reversed: upper 3 ft is flat (7H:1V), lower 2.5 ft is steep (1.5H:1V)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 7.0, 4)), (150.0, round(z0 + 5.5, 4)),
                (171.0, round(z0 + 2.5, 4)), (174.75, z0), (205.25, z0),
                (209.0, round(z0 + 2.5, 4)), (230.0, round(z0 + 5.5, 4)),
                (360.0, round(z0 + 7.0, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.080), (150.0, 0.055), (190.0, 0.025), (230.0, 0.075)]
            banks = (150.0, 230.0)
        elif k == 10:
            # n-stations NOT coinciding with bank stations (150, 230)
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (160.0, z0), (220.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.085), (160.0, 0.028), (220.0, 0.050), (300.0, 0.095)]
            banks = (150.0, 230.0)
        else:
            # k == 11: Steep 2H:1V banks, n-breaks mid-segment in channel and overbanks
            pts = [
                (0.0, z_top), (20.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (160.0, z0), (220.0, z0), (230.0, round(z0 + 5.0, 4)),
                (360.0, round(z0 + 6.5, 4)), (380.0, z_top),
            ]
            mann = [(0.0, 0.090), (85.0, 0.055), (155.0, 0.026), (195.0, 0.044), (225.0, 0.062), (295.0, 0.105)]
            banks = (150.0, 230.0)

        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                horiz_n=True,
            )
        )

    return _write_a06_project(
        work_root / "lad_A06_threshold_mixed",
        "A06 Composite n Trigger Threshold and Edge Cases",
        "A06_Mixed",
        sections,
        flows=[60.0, 250.0, 800.0, 2200.0, 6000.0, 16000.0],
        dn_slope=0.00025,
    )


def build_a06_curbs_and_pure(work_root: Path = WORK_ROOT) -> Path:
    """A06 case 5: pure channels (steep composite vs flat subdivided), vertical curbs at n breaks, and overbank swales."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    sections: list[CrossSection] = []

    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        z_top = round(z0 + 80.0, 4)

        mode = k % 4
        if mode == 0:
            # Pure steep 1.5H:1V channel (no overbanks), 4 distinct n values -> composite n
            pts = [(0.0, round(z0 + 40.0, 4)), (60.0, z0), (110.0, z0), (170.0, round(z0 + 40.0, 4))]
            mann = [(0.0, 0.060), (60.0, 0.025), (85.0, 0.045), (110.0, 0.055)]
            banks = (0.0, 170.0)
        elif mode == 1:
            # Pure flat 6H:1V channel (no overbanks), 4 distinct n values -> subdivided channel
            pts = [(0.0, round(z0 + 40.0, 4)), (240.0, z0), (290.0, z0), (530.0, round(z0 + 40.0, 4))]
            mann = [(0.0, 0.060), (240.0, 0.025), (265.0, 0.045), (290.0, 0.055)]
            banks = (0.0, 530.0)
        elif mode == 2:
            # Vertical curbs inside channel (180, 210) and inside LOB/ROB (80, 310) with n changing at curbs
            pts = [
                (0.0, z_top), (20.0, round(z0 + 8.0, 4)), (80.0, round(z0 + 7.5, 4)),
                (80.0, round(z0 + 5.2, 4)), (150.0, round(z0 + 5.0, 4)),
                (180.0, round(z0 + 3.0, 4)), (180.0, z0), (210.0, z0),
                (210.0, round(z0 + 3.0, 4)), (240.0, round(z0 + 5.0, 4)),
                (310.0, round(z0 + 5.2, 4)), (310.0, round(z0 + 7.5, 4)),
                (370.0, round(z0 + 8.0, 4)), (390.0, z_top),
            ]
            mann = [
                (0.0, 0.110), (80.0, 0.050), (150.0, 0.060), (180.0, 0.025),
                (210.0, 0.055), (240.0, 0.048), (310.0, 0.105),
            ]
            banks = (150.0, 240.0)
        else:
            # Overbank swales (dry humps in LOB and ROB) + steep 2H:1V composite-n channel
            pts = [
                (0.0, z_top), (20.0, round(z0 + 7.5, 4)), (50.0, round(z0 + 5.2, 4)),
                (80.0, round(z0 + 5.2, 4)), (100.0, round(z0 + 6.5, 4)), (150.0, round(z0 + 5.0, 4)),
                (160.0, z0), (200.0, z0), (210.0, round(z0 + 5.0, 4)),
                (260.0, round(z0 + 6.5, 4)), (285.0, round(z0 + 5.3, 4)), (325.0, round(z0 + 7.5, 4)),
                (345.0, z_top),
            ]
            mann = [
                (0.0, 0.095), (65.0, 0.045), (125.0, 0.075), (150.0, 0.058),
                (160.0, 0.026), (180.0, 0.042), (200.0, 0.055), (210.0, 0.052), (275.0, 0.110),
            ]
            banks = (150.0, 210.0)

        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                horiz_n=True,
            )
        )

    return _write_a06_project(
        work_root / "lad_A06_curbs_and_pure",
        "A06 Pure Channels, Vertical Curbs, and Overbank Swales",
        "A06_CurbPur",
        sections,
        flows=[100.0, 500.0, 1500.0, 4000.0, 10000.0, 22000.0],
        dn_slope=0.0005,
    )


def build_a06(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A06: n changing inside the channel and the overbanks (composite n and subdivision)."""
    return [
        build_a06_overbank_n(work_root=work_root),
        build_a06_chan_steep_comp(work_root=work_root),
        build_a06_chan_flat_subdiv(work_root=work_root),
        build_a06_threshold_mixed(work_root=work_root),
        build_a06_curbs_and_pure(work_root=work_root),
    ]


def build_a07(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A07: Friction slope methods (1..5) on the A05 compound channel."""
    drawdown_vary_kwargs = dict(
        reach_lengths=[
            (700.0, 400.0, 180.0),
            (650.0, 400.0, 200.0),
            (200.0, 450.0, 700.0),
            (180.0, 400.0, 650.0),
            (550.0, 350.0, 250.0),
            (300.0, 450.0, 600.0),
            (680.0, 400.0, 170.0),
            (220.0, 400.0, 580.0),
            (500.0, 350.0, 220.0),
            (600.0, 400.0, 190.0),
        ],
        s0=0.0005,
        dn_slope=0.0025,
        n_lob=0.045,
        n_ch=0.030,
        n_rob=0.095,
        bottom_width=20.0,
        ch_side_slope=1.5,
        left_bank_height=5.0,
        right_bank_height=4.5,
        lob_widths=[220.0, 220.0, 120.0, 60.0, 60.0, 140.0, 260.0, 260.0, 100.0, 50.0, 180.0],
        rob_widths=[140.0, 140.0, 240.0, 80.0, 80.0, 200.0, 120.0, 120.0, 260.0, 90.0, 220.0],
        lob_rise=1.5,
        rob_rise=1.2,
        flows=[150.0, 500.0, 1200.0, 3000.0, 7500.0, 18000.0],
        stem="A07",
        work_root=work_root,
    )
    asymmetric_kwargs = dict(
        reach_lengths=[
            (150.0, 500.0, 800.0),
            (200.0, 500.0, 750.0),
            (750.0, 500.0, 180.0),
            (800.0, 500.0, 160.0),
            (300.0, 600.0, 450.0),
            (650.0, 450.0, 220.0),
            (180.0, 550.0, 780.0),
            (700.0, 500.0, 200.0),
            (250.0, 450.0, 650.0),
            (160.0, 500.0, 720.0),
        ],
        s0=0.0005,
        dn_slope=0.00018,
        n_lob=0.100,
        n_ch=0.028,
        n_rob=0.055,
        bottom_width=20.0,
        ch_side_slope=2.0,
        left_bank_height=4.0,
        right_bank_height=7.0,
        lob_widths=[300.0] * 11,
        rob_widths=[200.0] * 11,
        lob_rise=1.0,
        rob_rise=2.0,
        flows=[100.0, 250.0, 600.0, 1500.0, 4500.0, 15000.0],
        stem="A07",
        work_root=work_root,
    )
    return [
        build_a05_case(
            "lad_A07_avg_conv",
            "A07 Friction Slope - Average Conveyance",
            "A07_AvgConv",
            friction_method=1,
            **drawdown_vary_kwargs,
        ),
        build_a05_case(
            "lad_A07_avg_sf",
            "A07 Friction Slope - Average Friction Slope",
            "A07_AvgSf",
            friction_method=2,
            **drawdown_vary_kwargs,
        ),
        build_a05_case(
            "lad_A07_geom",
            "A07 Friction Slope - Geometric Mean",
            "A07_Geom",
            friction_method=3,
            **drawdown_vary_kwargs,
        ),
        build_a05_case(
            "lad_A07_harm",
            "A07 Friction Slope - Harmonic Mean",
            "A07_Harm",
            friction_method=4,
            **drawdown_vary_kwargs,
        ),
        build_a05_case(
            "lad_A07_auto",
            "A07 Friction Slope - Program Selected (Drawdown Vary)",
            "A07_Auto",
            friction_method=0,
            **drawdown_vary_kwargs,
        ),
        build_a05_case(
            "lad_A07_auto_backwater",
            "A07 Friction Slope - Program Selected (Backwater)",
            "A07_AutoBW",
            friction_method=0,
            **asymmetric_kwargs,
        ),
    ]


def _a08_compound_section(
    z0: float,
    *,
    x_offset: float = 0.0,
    lob_mid_rise: float = 1.0,
    lob_outer_rise: float = 2.5,
    rob_mid_rise: float = 1.0,
    rob_outer_rise: float = 2.5,
) -> tuple[list[tuple[float, float]], tuple[float, float]]:
    """10-point compound section with wide sloping overbanks for A08 ineffective area tests."""
    pts = [
        (x_offset + 0.0, round(z0 + 50.0, 4)),
        (x_offset + 20.0, round(z0 + 5.0 + lob_outer_rise, 4)),
        (x_offset + 120.0, round(z0 + 5.0 + lob_mid_rise, 4)),
        (x_offset + 220.0, round(z0 + 5.0, 4)),
        (x_offset + 230.0, round(z0, 4)),
        (x_offset + 260.0, round(z0, 4)),
        (x_offset + 270.0, round(z0 + 5.0, 4)),
        (x_offset + 370.0, round(z0 + 5.0 + rob_mid_rise, 4)),
        (x_offset + 470.0, round(z0 + 5.0 + rob_outer_rise, 4)),
        (x_offset + 490.0, round(z0 + 50.0, 4)),
    ]
    return pts, (x_offset + 220.0, x_offset + 270.0)


def _write_a08_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    dn_slope: float,
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A08"
    river = "IneffChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id)

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_a08_normal_nonperm(work_root: Path = WORK_ROOT) -> Path:
    """A08 case 1: Normal-form non-permanent ineffective areas (both sides, one side, mid-OB, in-channel)."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (480.0, 400.0, 320.0),
        (480.0, 400.0, 320.0),
        (320.0, 400.0, 480.0),
        (320.0, 400.0, 480.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        pts, banks = _a08_compound_section(z0)
        mann = [(0.0, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (1, 2):
            # Left and right at banks, different triggers
            ineff = (
                IneffectiveArea(None, 220.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(270.0, None, round(z0 + 11.0, 4), False),
            )
        elif k in (3, 4):
            # Mid-overbank on both sides
            ineff = (
                IneffectiveArea(None, 140.0, round(z0 + 9.0, 4), False),
                IneffectiveArea(350.0, None, round(z0 + 10.5, 4), False),
            )
        elif k == 5:
            # Left-only normal ineffective
            ineff = (
                IneffectiveArea(None, 220.0, round(z0 + 9.5, 4), False),
                IneffectiveArea(None, None, None, False),
            )
        elif k == 6:
            # Right-only normal ineffective
            ineff = (
                IneffectiveArea(None, None, None, False),
                IneffectiveArea(270.0, None, round(z0 + 9.5, 4), False),
            )
        elif k in (7, 8):
            # Encroaching slightly inside channel banks
            ineff = (
                IneffectiveArea(None, 226.0, round(z0 + 8.0, 4), False),
                IneffectiveArea(264.0, None, round(z0 + 10.0, 4), False),
            )
        elif k == 9:
            ineff = (
                IneffectiveArea(None, 180.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(310.0, None, round(z0 + 11.0, 4), False),
            )
        elif k == 10:
            # Downstream boundary section also has normal ineffective areas
            ineff = (
                IneffectiveArea(None, 160.0, round(z0 + 9.0, 4), False),
                IneffectiveArea(330.0, None, round(z0 + 11.0, 4), False),
            )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                ineff=ineff,
                ineff_blocks_mode=False,
            )
        )
    return _write_a08_project(
        work_root / "lad_A08_normal_nonperm",
        "A08 Normal Ineffective Areas - Non-Permanent",
        "A08_NormNP",
        sections,
        flows=[300.0, 480.0, 1200.0, 1920.0, 2600.0, 4200.0, 8000.0, 18000.0],
        dn_slope=0.0005,
    )


def build_a08_normal_perm(work_root: Path = WORK_ROOT) -> Path:
    """A08 case 2: Normal-form permanent and mixed permanent/non-permanent ineffective areas."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (460.0, 400.0, 340.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (340.0, 400.0, 460.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        # Steeper overbank slope (rise 4.5 ft across 200 ft) so permanent triggers intersect ground
        pts, banks = _a08_compound_section(
            z0,
            lob_mid_rise=2.0,
            lob_outer_rise=4.5,
            rob_mid_rise=2.0,
            rob_outer_rise=4.5,
        )
        mann = [(0.0, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (1, 2):
            # Both permanent
            ineff = (
                IneffectiveArea(None, 220.0, round(z0 + 7.5, 4), True),
                IneffectiveArea(270.0, None, round(z0 + 9.0, 4), True),
            )
        elif k in (3, 4):
            # Left permanent, right non-permanent
            ineff = (
                IneffectiveArea(None, 160.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(330.0, None, round(z0 + 10.0, 4), False),
            )
        elif k in (5, 6):
            # Left non-permanent, right permanent
            ineff = (
                IneffectiveArea(None, 220.0, round(z0 + 9.5, 4), False),
                IneffectiveArea(270.0, None, round(z0 + 7.5, 4), True),
            )
        elif k in (7, 8):
            # Both permanent, encroaching into main channel slopes
            ineff = (
                IneffectiveArea(None, 225.0, round(z0 + 7.5, 4), True),
                IneffectiveArea(265.0, None, round(z0 + 8.5, 4), True),
            )
        elif k in (9, 10):
            # Both permanent, including downstream boundary section
            ineff = (
                IneffectiveArea(None, 200.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(290.0, None, round(z0 + 9.5, 4), True),
            )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                ineff=ineff,
                ineff_blocks_mode=False,
            )
        )
    return _write_a08_project(
        work_root / "lad_A08_normal_perm",
        "A08 Normal Ineffective Areas - Permanent and Mixed",
        "A08_NormP",
        sections,
        flows=[300.0, 1200.0, 2600.0, 4500.0, 9000.0, 20000.0],
        dn_slope=0.0005,
    )


def build_a08_blocks_nonperm(work_root: Path = WORK_ROOT) -> Path:
    """A08 case 3: Multiple-block non-permanent ineffective areas (outer, interior, multi-OB, overlapping, in-channel)."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (450.0, 400.0, 350.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (350.0, 400.0, 450.0),
        (470.0, 400.0, 330.0),
        (330.0, 400.0, 470.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        pts, banks = _a08_compound_section(z0)
        mann = [(0.0, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (1, 2):
            # Two outer blocks
            ineff = (
                IneffectiveArea(0.0, 180.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(310.0, 490.0, round(z0 + 10.5, 4), False),
            )
        elif k in (3, 4):
            # Two interior blocks leaving active flow on both sides in LOB and ROB
            ineff = (
                IneffectiveArea(60.0, 160.0, round(z0 + 9.0, 4), False),
                IneffectiveArea(330.0, 430.0, round(z0 + 10.5, 4), False),
            )
        elif k in (5, 6):
            # Three blocks: two separate blocks in LOB + one interior block in ROB
            ineff = (
                IneffectiveArea(0.0, 80.0, round(z0 + 11.0, 4), False),
                IneffectiveArea(130.0, 210.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(290.0, 410.0, round(z0 + 9.5, 4), False),
            )
        elif k in (7, 8):
            # Adjacent stepped blocks in LOB + block spanning right bank into channel
            ineff = (
                IneffectiveArea(0.0, 120.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(120.0, 220.0, round(z0 + 10.5, 4), False),
                IneffectiveArea(255.0, 360.0, round(z0 + 9.0, 4), False),
            )
        elif k == 9:
            # Interior block strictly inside main channel + outer LOB block
            ineff = (
                IneffectiveArea(0.0, 150.0, round(z0 + 10.0, 4), False),
                IneffectiveArea(235.0, 255.0, round(z0 + 8.0, 4), False),
            )
        elif k == 10:
            # Downstream boundary with outer blocks
            ineff = (
                IneffectiveArea(0.0, 180.0, round(z0 + 8.5, 4), False),
                IneffectiveArea(310.0, 490.0, round(z0 + 10.5, 4), False),
            )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                ineff=ineff,
                ineff_blocks_mode=True,
            )
        )
    return _write_a08_project(
        work_root / "lad_A08_blocks_nonperm",
        "A08 Block Ineffective Areas - Non-Permanent",
        "A08_BlkNP",
        sections,
        flows=[300.0, 1200.0, 1920.0, 2210.0, 2600.0, 4500.0, 9000.0, 18000.0],
        dn_slope=0.0005,
    )


def build_a08_blocks_perm_mixed(work_root: Path = WORK_ROOT) -> Path:
    """A08 case 4: Multiple-block permanent and mixed blocks, stepped/overlapping, negative/shifted stations."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (450.0, 400.0, 350.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (350.0, 400.0, 450.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        if k in (0, 1, 2):
            x_off = -100.0
        elif k in (3, 4):
            x_off = 100.0
        else:
            x_off = 0.0
        pts, banks = _a08_compound_section(
            z0,
            x_offset=x_off,
            lob_mid_rise=1.8,
            lob_outer_rise=4.0,
            rob_mid_rise=1.8,
            rob_outer_rise=4.0,
        )
        mann = [(x_off, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (1, 2):
            # Permanent outer blocks with negative stations
            ineff = (
                IneffectiveArea(-100.0, 120.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(170.0, 390.0, round(z0 + 9.5, 4), True),
            )
        elif k in (3, 4):
            # Permanent interior blocks with shifted positive starting station (x0=100)
            ineff = (
                IneffectiveArea(160.0, 260.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(430.0, 530.0, round(z0 + 9.5, 4), True),
            )
        elif k in (5, 6):
            # Adjacent stepped permanent blocks
            ineff = (
                IneffectiveArea(0.0, 110.0, round(z0 + 10.0, 4), True),
                IneffectiveArea(110.0, 220.0, round(z0 + 7.5, 4), True),
                IneffectiveArea(270.0, 380.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(380.0, 490.0, round(z0 + 10.5, 4), True),
            )
        elif k in (7, 8):
            # Adjacent permanent + non-permanent blocks in LOB and ROB
            ineff = (
                IneffectiveArea(0.0, 110.0, round(z0 + 7.5, 4), True),
                IneffectiveArea(110.0, 220.0, round(z0 + 10.0, 4), False),
                IneffectiveArea(270.0, 380.0, round(z0 + 10.5, 4), False),
                IneffectiveArea(380.0, 490.0, round(z0 + 8.0, 4), True),
            )
        elif k == 9:
            # Permanent block encroaching into channel + non-permanent outer LOB block
            ineff = (
                IneffectiveArea(0.0, 180.0, round(z0 + 9.5, 4), False),
                IneffectiveArea(245.0, 360.0, round(z0 + 7.5, 4), True),
            )
        elif k == 10:
            # Downstream boundary with permanent outer blocks
            ineff = (
                IneffectiveArea(0.0, 200.0, round(z0 + 8.0, 4), True),
                IneffectiveArea(290.0, 490.0, round(z0 + 9.5, 4), True),
            )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                ineff=ineff,
                ineff_blocks_mode=True,
            )
        )
    return _write_a08_project(
        work_root / "lad_A08_blocks_perm_mixed",
        "A08 Block Ineffective Areas - Permanent and Mixed",
        "A08_BlkPM",
        sections,
        flows=[300.0, 1200.0, 2600.0, 4500.0, 9000.0, 18000.0],
        dn_slope=0.0005,
    )


def build_a08(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A08: Ineffective areas (normal and block form, permanent and not, below and above trigger)."""
    return [
        build_a08_normal_nonperm(work_root=work_root),
        build_a08_normal_perm(work_root=work_root),
        build_a08_blocks_nonperm(work_root=work_root),
        build_a08_blocks_perm_mixed(work_root=work_root),
    ]


def _a09_depressed_levee_section(
    z0: float,
    *,
    x_offset: float = 0.0,
    lob_floor: float = 3.5,
    rob_floor: float = 3.5,
    bank_height: float = 5.0,
) -> tuple[list[tuple[float, float]], tuple[float, float]]:
    """12-point compound section with depressed floodplain pockets behind banks (classic levee geometry)."""
    pts = [
        (x_offset + 0.0, round(z0 + 50.0, 4)),
        (x_offset + 20.0, round(z0 + lob_floor + 1.5, 4)),
        (x_offset + 100.0, round(z0 + lob_floor, 4)),
        (x_offset + 180.0, round(z0 + lob_floor + 0.5, 4)),
        (x_offset + 220.0, round(z0 + bank_height, 4)),
        (x_offset + 230.0, round(z0, 4)),
        (x_offset + 260.0, round(z0, 4)),
        (x_offset + 270.0, round(z0 + bank_height, 4)),
        (x_offset + 310.0, round(z0 + rob_floor + 0.5, 4)),
        (x_offset + 390.0, round(z0 + rob_floor, 4)),
        (x_offset + 470.0, round(z0 + rob_floor + 1.5, 4)),
        (x_offset + 490.0, round(z0 + 50.0, 4)),
    ]
    return pts, (x_offset + 220.0, x_offset + 270.0)


def _write_a09_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    dn_slope: float,
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A09"
    river = "LevObsChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id)

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_a09_levees_both(work_root: Path = WORK_ROOT) -> Path:
    """A09 case 1: Left, right, and both levees on sloping compound overbanks; water below, between, and above crests."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (460.0, 400.0, 340.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (340.0, 400.0, 460.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        pts, banks = _a08_compound_section(z0)
        mann = [(0.0, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        levee: LeveeSpec | None = None
        if k in (1, 2):
            # Both levees at banks, left lower than right
            levee = LeveeSpec(220.0, round(z0 + 8.5, 4), 270.0, round(z0 + 11.0, 4))
        elif k in (3, 4):
            # Both levees mid-overbank, right lower than left
            levee = LeveeSpec(140.0, round(z0 + 10.5, 4), 350.0, round(z0 + 8.5, 4))
        elif k == 5:
            # Left levee only
            levee = LeveeSpec(200.0, round(z0 + 9.5, 4), None, None)
        elif k == 6:
            # Right levee only
            levee = LeveeSpec(None, None, 290.0, round(z0 + 9.5, 4))
        elif k in (7, 8):
            # Both levees at equal crest near banks
            levee = LeveeSpec(210.0, round(z0 + 9.0, 4), 280.0, round(z0 + 9.0, 4))
        elif k == 9:
            # Both levees with asymmetric placement
            levee = LeveeSpec(160.0, round(z0 + 8.5, 4), 310.0, round(z0 + 10.5, 4))
        elif k == 10:
            # Downstream boundary section with both levees
            levee = LeveeSpec(180.0, round(z0 + 8.5, 4), 310.0, round(z0 + 10.5, 4))
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                levee=levee,
            )
        )
    return _write_a09_project(
        work_root / "lad_A09_levees_both",
        "A09 Levees - Left, Right, and Both on Sloping Overbanks",
        "A09_LevBoth",
        sections,
        flows=[300.0, 1200.0, 2000.0, 2800.0, 4500.0, 9000.0, 18000.0],
        dn_slope=0.0005,
    )


def build_a09_levees_low_ground(work_root: Path = WORK_ROOT) -> Path:
    """A09 case 2: Depressed behind-levee floodplains (ground lower than levee crest), shifted stations, off-vertex levees."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (480.0, 400.0, 320.0),
        (480.0, 400.0, 320.0),
        (320.0, 400.0, 480.0),
        (320.0, 400.0, 480.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (430.0, 400.0, 370.0),
        (370.0, 400.0, 430.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        if k in (0, 1, 2):
            x_off = -100.0
        elif k in (3, 4):
            x_off = 100.0
        else:
            x_off = 0.0
        pts, banks = _a09_depressed_levee_section(z0, x_offset=x_off, lob_floor=3.0, rob_floor=3.0)
        mann = [(x_off, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        levee: LeveeSpec | None = None
        if k in (1, 2):
            # Negative-offset section with both levees at bank tops (crest = bank + 3 ft and + 5 ft)
            levee = LeveeSpec(x_off + 220.0, round(z0 + 8.0, 4), x_off + 270.0, round(z0 + 10.0, 4))
        elif k in (3, 4):
            # Positive-offset section with levees mid-overbank (off-vertex stations 150, 340)
            levee = LeveeSpec(x_off + 150.0, round(z0 + 8.5, 4), x_off + 340.0, round(z0 + 9.5, 4))
        elif k == 5:
            # Left levee only at bank crest (elevation = bank ground = z0 + 5.0 -> water stays out until > 5.0)
            levee = LeveeSpec(220.0, round(z0 + 7.5, 4), None, None)
        elif k == 6:
            # Right levee only at bank crest
            levee = LeveeSpec(None, None, 270.0, round(z0 + 7.5, 4))
        elif k in (7, 8):
            # Both levees protecting deep pockets with crest = z0 + 9.0
            levee = LeveeSpec(220.0, round(z0 + 9.0, 4), 270.0, round(z0 + 9.0, 4))
        elif k == 9:
            # Off-vertex levees near banks
            levee = LeveeSpec(205.0, round(z0 + 8.0, 4), 285.0, round(z0 + 9.5, 4))
        elif k == 10:
            # Downstream boundary with depressed pockets and levees
            levee = LeveeSpec(220.0, round(z0 + 8.0, 4), 270.0, round(z0 + 9.5, 4))
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                levee=levee,
            )
        )
    return _write_a09_project(
        work_root / "lad_A09_levees_low_ground",
        "A09 Levees - Depressed Behind-Levee Floodplains",
        "A09_LevLow",
        sections,
        flows=[300.0, 900.0, 1800.0, 2600.0, 4000.0, 8000.0, 16000.0],
        dn_slope=0.0005,
    )


def build_a09_blocked_single(work_root: Path = WORK_ROOT) -> Path:
    """A09 case 3: Single blocked obstructions (normal left/right/both, interior LOB/ROB/channel/bank-straddling)."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (450.0, 400.0, 350.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (350.0, 400.0, 450.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        pts, banks = _a08_compound_section(
            z0,
            lob_mid_rise=1.5,
            lob_outer_rise=3.5,
            rob_mid_rise=1.5,
            rob_outer_rise=3.5,
        )
        mann = [(0.0, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        blocked: tuple[BlockedObstruction, ...] = ()
        blocks_mode = True
        if k == 1:
            # Normal mode: left outer block only (blank start -> extends to left end)
            blocked = (
                BlockedObstruction(None, 180.0, round(z0 + 10.0, 4)),
                BlockedObstruction(None, None, None),
            )
            blocks_mode = False
        elif k == 2:
            # Normal mode: right outer block only (blank end -> extends to right end)
            blocked = (
                BlockedObstruction(None, None, None),
                BlockedObstruction(310.0, None, round(z0 + 10.5, 4)),
            )
            blocks_mode = False
        elif k == 3:
            # Normal mode: both left and right outer blocks (different heights, one low enough to submerge)
            blocked = (
                BlockedObstruction(None, 170.0, round(z0 + 9.0, 4)),
                BlockedObstruction(320.0, None, round(z0 + 14.0, 4)),
            )
            blocks_mode = False
        elif k == 4:
            # Single interior block in LOB (submerged at high flows, emergent at mid flows)
            blocked = (BlockedObstruction(80.0, 160.0, round(z0 + 10.0, 4)),)
            blocks_mode = True
        elif k == 5:
            # Single interior block in ROB, top crosses sloping ground
            blocked = (BlockedObstruction(340.0, 460.0, round(z0 + 7.5, 4)),)
            blocks_mode = True
        elif k == 6:
            # Single tall emergent block in LOB (stays above all flows)
            blocked = (BlockedObstruction(100.0, 190.0, round(z0 + 30.0, 4)),)
            blocks_mode = True
        elif k == 7:
            # Single block strictly inside main channel (pier/island fill; low top submerges at mid/high Q)
            blocked = (BlockedObstruction(238.0, 252.0, round(z0 + 7.0, 4)),)
            blocks_mode = True
        elif k == 8:
            # Single block straddling left bank into channel
            blocked = (BlockedObstruction(190.0, 226.0, round(z0 + 9.5, 4)),)
            blocks_mode = True
        elif k == 9:
            # Single block straddling right bank into channel, tall
            blocked = (BlockedObstruction(264.0, 310.0, round(z0 + 25.0, 4)),)
            blocks_mode = True
        elif k == 10:
            # Downstream boundary with a single interior ROB block
            blocked = (BlockedObstruction(310.0, 390.0, round(z0 + 10.0, 4)),)
            blocks_mode = True
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                blocked=blocked,
                blocked_blocks_mode=blocks_mode,
            )
        )
    return _write_a09_project(
        work_root / "lad_A09_blocked_single",
        "A09 Single Blocked Obstructions",
        "A09_BlkSng",
        sections,
        flows=[300.0, 1200.0, 2600.0, 5000.0, 10000.0, 20000.0],
        dn_slope=0.0005,
    )


def build_a09_blocked_multi(work_root: Path = WORK_ROOT) -> Path:
    """A09 case 4: Multiple blocked obstructions, stepped/overlapping, channel multi-n, shifted stations, combined with levees."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0005
    z_down = 100.0
    reach_lens = [
        (450.0, 400.0, 350.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (350.0, 400.0, 450.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        if k in (0, 1, 2):
            x_off = -100.0
        elif k in (3, 4):
            x_off = 100.0
        else:
            x_off = 0.0
        pts, banks = _a08_compound_section(
            z0,
            x_offset=x_off,
            lob_mid_rise=1.5,
            lob_outer_rise=3.5,
            rob_mid_rise=1.5,
            rob_outer_rise=3.5,
        )
        # Include an overbank n-change in LOB/ROB on several sections to test n interaction with blocks
        if k in (5, 6):
            mann = [
                (x_off, 0.075),
                (x_off + 120.0, 0.050),
                (banks[0], 0.030),
                (banks[1], 0.055),
                (x_off + 370.0, 0.080),
            ]
        else:
            mann = [(x_off, 0.055), (banks[0], 0.030), (banks[1], 0.065)]
        blocked: tuple[BlockedObstruction, ...] = ()
        levee: LeveeSpec | None = None
        if k in (1, 2):
            # Shifted negative stations including a block starting at exact station 0.0!
            blocked = (
                BlockedObstruction(-60.0, -20.0, round(z0 + 10.0, 4)),
                BlockedObstruction(0.0, 60.0, round(z0 + 12.0, 4)),
                BlockedObstruction(200.0, 270.0, round(z0 + 9.5, 4)),
            )
        elif k in (3, 4):
            # Shifted positive stations: 4 separate blocks (2 in LOB, 2 in ROB)
            blocked = (
                BlockedObstruction(140.0, 190.0, round(z0 + 14.0, 4)),
                BlockedObstruction(230.0, 280.0, round(z0 + 9.0, 4)),
                BlockedObstruction(400.0, 450.0, round(z0 + 9.5, 4)),
                BlockedObstruction(490.0, 540.0, round(z0 + 15.0, 4)),
            )
        elif k in (5, 6):
            # Adjacent stepped blocks straddling n-changes in LOB and ROB
            blocked = (
                BlockedObstruction(40.0, 120.0, round(z0 + 9.5, 4)),
                BlockedObstruction(120.0, 190.0, round(z0 + 13.0, 4)),
                BlockedObstruction(300.0, 370.0, round(z0 + 12.5, 4)),
                BlockedObstruction(370.0, 450.0, round(z0 + 9.0, 4)),
            )
        elif k in (7, 8):
            # Combined levees + multiple blocked obstructions (both inside and behind levees)
            levee = LeveeSpec(170.0, round(z0 + 9.5, 4), 320.0, round(z0 + 10.5, 4))
            blocked = (
                BlockedObstruction(60.0, 130.0, round(z0 + 13.0, 4)),
                BlockedObstruction(185.0, 210.0, round(z0 + 8.5, 4)),
                BlockedObstruction(280.0, 305.0, round(z0 + 9.0, 4)),
                BlockedObstruction(360.0, 430.0, round(z0 + 13.5, 4)),
            )
        elif k == 9:
            # Two blocks inside channel + one in LOB
            blocked = (
                BlockedObstruction(80.0, 150.0, round(z0 + 11.0, 4)),
                BlockedObstruction(232.0, 240.0, round(z0 + 8.0, 4)),
                BlockedObstruction(250.0, 258.0, round(z0 + 11.0, 4)),
            )
        elif k == 10:
            # Downstream boundary with multiple blocks + levees
            levee = LeveeSpec(180.0, round(z0 + 9.0, 4), 310.0, round(z0 + 10.0, 4))
            blocked = (
                BlockedObstruction(70.0, 140.0, round(z0 + 12.0, 4)),
                BlockedObstruction(350.0, 420.0, round(z0 + 12.0, 4)),
            )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
                blocked=blocked,
                blocked_blocks_mode=True,
                levee=levee,
            )
        )
    return _write_a09_project(
        work_root / "lad_A09_blocked_multi",
        "A09 Multiple Blocked Obstructions and Levees",
        "A09_BlkMul",
        sections,
        flows=[300.0, 1200.0, 2400.0, 4000.0, 7500.0, 13000.0, 22000.0],
        dn_slope=0.0005,
    )


def build_a09(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A09: Levees and blocked obstructions (left/right levees below/above, single and multiple blocks)."""
    return [
        build_a09_levees_both(work_root=work_root),
        build_a09_levees_low_ground(work_root=work_root),
        build_a09_blocked_single(work_root=work_root),
        build_a09_blocked_multi(work_root=work_root),
    ]


def _write_a10_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    dn_slope: float,
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A10"
    river = "NatChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id)

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_a10_uneven(work_root: Path = WORK_ROOT) -> Path:
    """A10 case 1: Natural irregular uneven ground (pools/riffles, terraces, vertical drops, shifted stations, varying n)."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0007
    z_down = 100.0
    # Local pool/riffle thalweg offsets so invert undulates naturally along the reach
    bed_offsets = [0.0, -0.55, 0.35, -0.70, 0.45, -0.35, 0.50, -0.60, 0.25, -0.40, 0.0]
    reach_lens = [
        (465.0, 400.0, 335.0),
        (430.0, 380.0, 340.0),
        (350.0, 420.0, 490.0),
        (330.0, 390.0, 455.0),
        (475.0, 410.0, 345.0),
        (440.0, 370.0, 315.0),
        (360.0, 430.0, 495.0),
        (385.0, 400.0, 425.0),
        (450.0, 390.0, 340.0),
        (370.0, 410.0, 460.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist + bed_offsets[k], 2)
        x_off = -120.0 if k in (1, 2) else (85.0 if k in (5, 6) else 0.0)
        # Asymmetric irregular valley with terraces, undulating benches, steep/gentle banks, and a vertical curb on k in (3,7)
        shift = 12.0 * math.sin(0.9 * k)
        w_scale = 1.0 + 0.14 * math.cos(0.75 * k)
        rel_pts: list[tuple[float, float]] = [
            (0.0, 38.0),
            (18.0, 22.4),
            (38.0, 15.8),
            (62.0, 12.2 + 0.4 * math.sin(k)),
            (88.0, 10.6 - 0.3 * math.cos(k)),
            (114.0, 11.1),
            (138.0, 9.2 + 0.3 * math.sin(2 * k)),
            (162.0, 8.1),
            (184.0, 7.6),
            (202.0, 6.4 + 0.35 * (k % 3)),  # Left bank
            (208.0, 4.1),
            (215.0, 2.3),
            (223.0 + 0.25 * shift, 0.8),
            (231.0 + 0.35 * shift, 0.0),  # Thalweg
            (240.0 + 0.25 * shift, 0.45),
            (248.0, 1.9),
            (256.0, 3.6),
            (265.0, 5.8 + 0.4 * ((k + 1) % 3)),  # Right bank
            (282.0, 7.2),
            (305.0, 7.2),  # Flat bench
            (332.0, 8.9 - 0.3 * math.sin(k)),
            (358.0, 9.8),
            (385.0, 11.4 + 0.4 * math.cos(k)),
            (415.0, 13.9),
            (442.0, 18.6),
            (468.0, 36.0),
        ]
        # Insert an intentional vertical masonry/terrace step in ROB on k in (3, 7)
        if k in (3, 7):
            rel_pts.insert(20, (305.0, 9.4))
        pts = [
            (round(x_off + x * w_scale, 2), round(z0 + dz, 2))
            for x, dz in rel_pts
        ]
        lb = round(x_off + 202.0 * w_scale, 2)
        rb = round(x_off + 265.0 * w_scale, 2)
        # Mix of uniform channel n, steep composite channel n, and multi-n overbanks
        if k in (2, 6):
            mann = [
                (pts[0][0], 0.082),
                (round(x_off + 114.0 * w_scale, 2), 0.056),
                (lb, 0.042),
                (round(x_off + 215.0 * w_scale, 2), 0.029),
                (round(x_off + 248.0 * w_scale, 2), 0.039),
                (rb, 0.052),
                (round(x_off + 358.0 * w_scale, 2), 0.074),
            ]
        elif k in (4, 8):
            mann = [
                (pts[0][0], 0.070),
                (round(x_off + 138.0 * w_scale, 2), 0.050),
                (lb, 0.033),
                (rb, 0.062),
                (round(x_off + 385.0 * w_scale, 2), 0.088),
            ]
        else:
            mann = [(pts[0][0], 0.062), (lb, 0.032), (rb, 0.068)]
        exp_contr = (0.4, 0.2) if k in (2, 5, 8) else (0.3, 0.1)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=(lb, rb),
                exp_contr=exp_contr,
            )
        )
    return _write_a10_project(
        work_root / "lad_A10_uneven",
        "A10 Natural Irregular Uneven Ground",
        "A10_Uneven",
        sections,
        flows=[150.0, 600.0, 1800.0, 4500.0, 10000.0, 22000.0],
        dn_slope=0.0007,
    )


def build_a10_divided(work_root: Path = WORK_ROOT) -> Path:
    """A10 case 2: High spots dividing flow (mid-channel islands, multi-island channel, overbank ridges and low swales)."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0006
    z_down = 100.0
    reach_lens = [
        (450.0, 400.0, 350.0),
        (440.0, 400.0, 360.0),
        (360.0, 400.0, 440.0),
        (430.0, 400.0, 370.0),
        (370.0, 400.0, 430.0),
        (460.0, 400.0, 340.0),
        (340.0, 400.0, 460.0),
        (450.0, 400.0, 350.0),
        (350.0, 400.0, 450.0),
        (420.0, 400.0, 380.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 2)
        if k == 0:
            # Upstream reference irregular compound section
            rel = [
                (0.0, 38.0), (25.0, 16.0), (70.0, 9.5), (140.0, 8.2), (200.0, 7.0),
                (212.0, 2.5), (225.0, 0.0), (245.0, 0.3), (260.0, 2.8), (275.0, 7.0),
                (335.0, 8.4), (405.0, 9.8), (455.0, 16.5), (480.0, 38.0),
            ]
            lb, rb = 200.0, 275.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.065)]
        elif k in (1, 2):
            if k == 1:
                # Single mid-channel bar/island strictly inside the main channel (crest z0 + 5.8 < bank 7.2), uniform channel n
                rel = [
                    (0.0, 38.0), (25.0, 16.0), (90.0, 9.2), (170.0, 7.8), (200.0, 7.2),
                    (208.0, 2.2), (218.0, 0.0), (228.0, 1.2), (235.0, 5.8), (245.0, 5.8),
                    (252.0, 1.8), (262.0, 0.6), (274.0, 2.5), (285.0, 7.2),
                    (340.0, 8.5), (410.0, 10.2), (455.0, 16.5), (480.0, 38.0),
                ]
                lb, rb = 200.0, 285.0
                mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.065)]
            else:
                # Wide flat-sloped (>=5H:1V) main channel with multiple n-values AND a mid-channel island dividing flow
                # Bank-to-n slopes: (200,7.0)->(240,1.0) is 6.7H:1V; (240,1.0)->(285,5.8) is 9.4H:1V; (285,5.8)->(325,7.0) is 33H:1V -> channel subdivides at n!
                rel = [
                    (0.0, 38.0), (25.0, 16.0), (90.0, 9.2), (170.0, 7.8), (200.0, 7.0),
                    (220.0, 2.8), (240.0, 0.0), (258.0, 1.0), (270.0, 5.8), (285.0, 5.8),
                    (298.0, 1.2), (312.0, 0.5), (325.0, 2.8), (345.0, 7.0),
                    (385.0, 8.5), (430.0, 10.4), (460.0, 16.5), (480.0, 38.0),
                ]
                lb, rb = 200.0, 345.0
                mann = [(0.0, 0.060), (lb, 0.030), (240.0, 0.048), (285.0, 0.034), (rb, 0.065)]
        elif k in (3, 4):
            # Wide main channel with TWO islands (crests 4.5 and 6.4) plus a high ridge in LOB
            rel = [
                (0.0, 38.0), (20.0, 15.0), (55.0, 7.4), (90.0, 6.2), (118.0, 10.2),
                (140.0, 10.0), (162.0, 7.0), (195.0, 7.0),
                (205.0, 1.5), (215.0, 0.0), (225.0, 4.5), (233.0, 4.5), (242.0, 0.8),
                (252.0, 1.0), (262.0, 6.4), (272.0, 6.4), (282.0, 1.2), (294.0, 2.0),
                (305.0, 7.0), (350.0, 8.2), (410.0, 10.0), (455.0, 16.0), (480.0, 38.0),
            ]
            lb, rb = 195.0, 305.0
            if k == 3:
                # Same n on both sides of the LOB ridge
                mann = [(0.0, 0.058), (lb, 0.033), (rb, 0.064)]
            else:
                # Different n on either side of the LOB ridge
                mann = [(0.0, 0.080), (130.0, 0.048), (lb, 0.033), (rb, 0.064)]
        elif k in (5, 6):
            # High natural levees/ridges in BOTH LOB and ROB with depressed outer swales lower than channel banks!
            rel = [
                (0.0, 38.0), (20.0, 15.0), (45.0, 4.2), (75.0, 3.8), (100.0, 5.2),
                (125.0, 9.8), (145.0, 9.6), (168.0, 6.4), (198.0, 6.6),
                (208.0, 2.0), (220.0, 0.0), (245.0, 0.2), (260.0, 2.4), (272.0, 6.6),
                (302.0, 6.3), (326.0, 10.4), (346.0, 10.2), (374.0, 4.6), (408.0, 3.6),
                (438.0, 5.5), (460.0, 15.5), (480.0, 38.0),
            ]
            lb, rb = 198.0, 272.0
            if k == 5:
                mann = [(0.0, 0.055), (lb, 0.031), (rb, 0.060)]
            else:
                mann = [(0.0, 0.072), (135.0, 0.050), (lb, 0.031), (rb, 0.052), (336.0, 0.078)]
        elif k in (7, 8):
            # Island straddling a bank + deep secondary overflow channel in the opposite overbank
            if k == 7:
                # Knoll right on left bank (crest 10.5) + deep ROB overflow swale (floor -0.5, lower than main channel!)
                rel = [
                    (0.0, 38.0), (20.0, 15.5), (65.0, 7.6), (125.0, 6.8), (175.0, 7.4),
                    (192.0, 10.5), (204.0, 10.2), (216.0, 3.0), (228.0, 0.0), (252.0, 0.4),
                    (268.0, 6.6), (295.0, 8.6), (320.0, 8.4), (345.0, -0.3), (370.0, -0.5),
                    (395.0, 7.8), (445.0, 13.0), (480.0, 38.0),
                ]
                lb, rb = 204.0, 268.0
            else:
                # Deep LOB overflow swale (floor 2.4) + knoll straddling right bank (crest 10.6)
                rel = [
                    (0.0, 38.0), (25.0, 14.0), (75.0, 7.5), (105.0, 2.4), (130.0, 2.6),
                    (155.0, 8.8), (182.0, 8.4), (202.0, 6.6), (216.0, 0.3), (242.0, 0.0),
                    (256.0, 3.2), (268.0, 10.6), (282.0, 10.3), (315.0, 7.2), (385.0, 7.8),
                    (445.0, 14.5), (480.0, 38.0),
                ]
                lb, rb = 202.0, 268.0
            mann = [(0.0, 0.058), (lb, 0.032), (rb, 0.062)]
        elif k == 9:
            # Braided multi-thread section: ridges in LOB, channel, and ROB at staggered crests (6.2, 8.2, 10.2)
            rel = [
                (0.0, 38.0), (20.0, 15.0), (50.0, 6.0), (80.0, 5.6), (112.0, 10.2),
                (136.0, 10.0), (165.0, 6.2), (195.0, 6.8),
                (206.0, 1.5), (218.0, 0.0), (234.0, 6.2), (246.0, 6.2), (260.0, 0.6),
                (274.0, 2.2), (286.0, 6.8),
                (315.0, 5.8), (345.0, 8.2), (368.0, 8.2), (398.0, 5.0), (430.0, 6.2),
                (458.0, 15.5), (480.0, 38.0),
            ]
            lb, rb = 195.0, 286.0
            mann = [(0.0, 0.064), (lb, 0.032), (rb, 0.060)]
        else:
            # k == 10 downstream boundary: mid-channel island (crest 5.2) + divided ROB pocket (ridge 9.2)
            rel = [
                (0.0, 38.0), (25.0, 15.5), (95.0, 8.6), (165.0, 7.6), (200.0, 7.0),
                (210.0, 1.8), (222.0, 0.0), (235.0, 5.2), (247.0, 5.2), (260.0, 0.5),
                (272.0, 2.4), (285.0, 7.0),
                (320.0, 7.8), (350.0, 9.2), (375.0, 9.0), (405.0, 5.4), (435.0, 6.5),
                (458.0, 15.5), (480.0, 38.0),
            ]
            lb, rb = 200.0, 285.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.062)]

        pts = [(round(x, 2), round(z0 + dz, 2)) for x, dz in rel]
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=(lb, rb),
                exp_contr=(0.3, 0.1),
            )
        )
    return _write_a10_project(
        work_root / "lad_A10_divided",
        "A10 High Spots Dividing Flow",
        "A10_Divided",
        sections,
        flows=[120.0, 400.0, 1000.0, 2200.0, 4500.0, 9000.0, 18000.0],
        dn_slope=0.0006,
    )


def build_a10_overtopped(work_root: Path = WORK_ROOT) -> Path:
    """A10 case 3: Sections overtopped at left end, right end, both ends, bank-end, pure channel, and truncated natural levees."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0006
    z_down = 100.0
    reach_lens = [
        (440.0, 400.0, 360.0),
        (430.0, 400.0, 370.0),
        (370.0, 400.0, 430.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (450.0, 400.0, 350.0),
        (400.0, 400.0, 400.0),
        (400.0, 400.0, 400.0),
        (400.0, 400.0, 400.0),
        (430.0, 400.0, 370.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 2)
        if k == 0:
            # High ends (reference upstream section)
            rel = [
                (0.0, 36.0), (40.0, 9.2), (110.0, 7.4), (160.0, 6.2),
                (172.0, 1.5), (185.0, 0.0), (205.0, 0.2), (218.0, 1.8),
                (230.0, 6.2), (280.0, 7.5), (350.0, 9.4), (390.0, 36.0),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.064)]
        elif k == 1:
            # Left end low (z0 + 8.8), right end high (z0 + 36.0)
            rel = [
                (0.0, 8.8), (60.0, 7.6), (120.0, 6.8), (160.0, 6.0),
                (172.0, 1.5), (185.0, 0.0), (205.0, 0.0), (218.0, 1.5),
                (230.0, 6.0), (280.0, 7.4), (345.0, 9.2), (390.0, 36.0),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.064)]
        elif k == 2:
            # Right end low (z0 + 8.8), left end high (z0 + 36.0)
            rel = [
                (0.0, 36.0), (45.0, 9.2), (110.0, 7.4), (160.0, 6.0),
                (172.0, 1.5), (185.0, 0.0), (205.0, 0.0), (218.0, 1.5),
                (230.0, 6.0), (275.0, 6.9), (330.0, 7.8), (390.0, 8.8),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.064)]
        elif k == 3:
            # Both ends low and symmetric (z0 + 9.0)
            rel = [
                (0.0, 9.0), (55.0, 7.8), (115.0, 6.8), (160.0, 6.0),
                (172.0, 1.5), (185.0, 0.0), (205.0, 0.0), (218.0, 1.5),
                (230.0, 6.0), (275.0, 6.8), (335.0, 7.8), (390.0, 9.0),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.064)]
        elif k == 4:
            # Both ends low and asymmetric (left 8.2, right 11.8)
            rel = [
                (0.0, 8.2), (55.0, 7.2), (115.0, 6.5), (160.0, 6.0),
                (172.0, 1.4), (185.0, 0.0), (205.0, 0.2), (218.0, 1.6),
                (230.0, 6.0), (275.0, 7.5), (335.0, 9.6), (390.0, 11.8),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.058), (lb, 0.032), (rb, 0.066)]
        elif k == 5:
            # Both ends low asymmetric (left 11.5, right 8.4) with multi-n overbanks
            rel = [
                (0.0, 11.5), (55.0, 9.4), (115.0, 7.2), (160.0, 6.0),
                (172.0, 1.4), (185.0, 0.0), (205.0, 0.1), (218.0, 1.6),
                (230.0, 6.0), (275.0, 6.8), (335.0, 7.6), (390.0, 8.4),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.085), (85.0, 0.052), (lb, 0.032), (rb, 0.054), (310.0, 0.082)]
        elif k == 6:
            # Left end IS the left bank station (no LOB); left bank overtopped at 7.8, right end at 10.2
            rel = [
                (160.0, 7.8), (170.0, 2.2), (185.0, 0.0), (205.0, 0.0), (220.0, 2.0),
                (230.0, 6.0), (280.0, 7.4), (340.0, 8.8), (390.0, 10.2),
            ]
            lb, rb = 160.0, 230.0
            mann = [(160.0, 0.032), (rb, 0.064)]
        elif k == 7:
            # Right end IS the right bank station (no ROB); right bank overtopped at 7.8, left end at 10.2
            rel = [
                (0.0, 10.2), (50.0, 8.8), (110.0, 7.4), (160.0, 6.0),
                (170.0, 2.0), (185.0, 0.0), (205.0, 0.0), (220.0, 2.2), (230.0, 7.8),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032)]
        elif k == 8:
            # Pure channel (no overbanks): both ends low (8.0 left, 9.5 right), stays subcritical through high flow
            rel = [
                (115.0, 8.0), (132.0, 3.0), (155.0, 0.5), (195.0, 0.0),
                (235.0, 0.4), (258.0, 3.2), (275.0, 9.5),
            ]
            lb, rb = 115.0, 275.0
            mann = [(115.0, 0.032)]
        elif k == 9:
            # Truncated natural levees: outer ends (7.6 left, 8.0 right) LOWER than interior ridges (10.4, 10.8)!
            rel = [
                (0.0, 7.6), (35.0, 8.8), (75.0, 10.4), (115.0, 7.2), (160.0, 6.0),
                (172.0, 1.6), (185.0, 0.0), (205.0, 0.0), (218.0, 1.6), (230.0, 6.0),
                (275.0, 7.4), (315.0, 10.8), (355.0, 9.0), (390.0, 8.0),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.062), (lb, 0.032), (rb, 0.065)]
        else:
            # k == 10 downstream boundary: both ends low (8.6 left, 9.8 right) -> BC overtops ends
            rel = [
                (0.0, 8.6), (55.0, 7.4), (115.0, 6.6), (160.0, 6.0),
                (172.0, 1.5), (185.0, 0.0), (205.0, 0.0), (218.0, 1.5),
                (230.0, 6.0), (275.0, 7.2), (335.0, 8.5), (390.0, 9.8),
            ]
            lb, rb = 160.0, 230.0
            mann = [(0.0, 0.060), (lb, 0.032), (rb, 0.064)]

        pts = [(round(x, 2), round(z0 + dz, 2)) for x, dz in rel]
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=(lb, rb),
                exp_contr=(0.3, 0.1),
            )
        )
    return _write_a10_project(
        work_root / "lad_A10_overtopped",
        "A10 Sections Overtopped at Ends",
        "A10_Overtop",
        sections,
        flows=[200.0, 800.0, 2000.0, 4000.0, 7500.0, 14000.0, 25000.0, 50000.0],
        dn_slope=0.0006,
    )


def _many_point_natural_section(
    k: int,
    z0: float,
    n_pts: int,
    *,
    low_ends: bool = False,
) -> tuple[list[tuple[float, float]], tuple[float, float], list[tuple[float, float]]]:
    """Deterministic lidar-like natural section with `n_pts` points (180..460), swales, bars, and multi-n."""
    # Valley span 0..600 ft, main channel between lb and rb
    lb_idx = int(round(0.38 * (n_pts - 1)))
    rb_idx = int(round(0.56 * (n_pts - 1)))
    width = 600.0
    phase = 0.7 * k + 0.3
    pts: list[tuple[float, float]] = []
    for j in range(n_pts):
        x = round(width * j / (n_pts - 1), 2)
        u = j / (n_pts - 1)
        u_lb = lb_idx / (n_pts - 1)
        u_rb = rb_idx / (n_pts - 1)
        if j < lb_idx:
            # Left overbank with swales, hummocks, and outer valley wall (or low end)
            t = (u_lb - u) / u_lb  # 0 at bank, 1 at left end
            base = 6.5 + 3.2 * t + (2.0 * (t ** 2) if low_ends else 18.0 * (t ** 4))
            swale = -2.2 * math.exp(-((t - 0.55) / 0.14) ** 2)
            ridge = 2.4 * math.exp(-((t - 0.30) / 0.10) ** 2)
            micro = (
                0.35 * math.sin(17.0 * t + phase)
                + 0.22 * math.cos(41.0 * t - 0.5 * phase)
                + 0.12 * math.sin(89.0 * t + 1.3 * phase)
            )
            dz = max(3.2, base + swale + ridge + micro)
        elif j > rb_idx:
            # Right overbank with swale, ridge, and outer wall (or low end)
            t = (u - u_rb) / (1.0 - u_rb)  # 0 at bank, 1 at right end
            base = 6.3 + 3.0 * t + (1.8 * (t ** 2) if low_ends else 17.0 * (t ** 4))
            swale = -2.0 * math.exp(-((t - 0.48) / 0.13) ** 2)
            ridge = 2.1 * math.exp(-((t - 0.24) / 0.09) ** 2)
            micro = (
                0.32 * math.cos(19.0 * t + 0.8 * phase)
                + 0.20 * math.sin(47.0 * t + phase)
                + 0.11 * math.cos(97.0 * t - 0.7 * phase)
            )
            dz = max(3.2, base + swale + ridge + micro)
        else:
            # Main channel with irregular bed and optional mid-channel bar
            s = (j - lb_idx) / (rb_idx - lb_idx)  # 0 at LB, 1 at RB
            # Steep bank walls near 0 and 1, irregular bed in middle
            bowl = 6.4 * ((2.0 * s - 1.0) ** 4)
            bar = 3.8 * math.exp(-((s - 0.54) / 0.14) ** 2) if k in (2, 4, 7, 9) else 0.0
            asym = 0.6 * math.sin(math.pi * s + 0.6 * k)
            micro = 0.18 * math.sin(23.0 * s + phase) + 0.10 * math.cos(53.0 * s - phase)
            dz = max(0.0, bowl + bar + asym + micro)
            if j == lb_idx:
                dz = 6.5
            elif j == rb_idx:
                dz = 6.3
        pts.append((x, round(z0 + dz, 2)))

    # Shift channel bed so minimum elevation is exactly z0
    min_ch = min(pts[j][1] for j in range(lb_idx + 1, rb_idx))
    if abs(min_ch - z0) > 1e-6:
        shift_z = z0 - min_ch
        pts = [(x, round(y + shift_z, 2)) for x, y in pts]

    lb = pts[lb_idx][0]
    rb = pts[rb_idx][0]
    mann = [
        (pts[0][0], 0.082),
        (round(0.14 * width, 2), 0.064),
        (round(0.26 * width, 2), 0.052),
        (lb, 0.036 if k % 2 == 0 else 0.031),
        (round(lb + 0.35 * (rb - lb), 2), 0.029),
        (round(lb + 0.70 * (rb - lb), 2), 0.035),
        (rb, 0.056),
        (round(0.74 * width, 2), 0.068),
        (round(0.88 * width, 2), 0.085),
    ]
    return pts, (lb, rb), mann


def build_a10_many_points(work_root: Path = WORK_ROOT) -> Path:
    """A10 case 4: Many-point (180..460 pts/XS) natural lidar-like irregular sections with bars, swales, multi-n, and low ends."""
    n_sec = 11
    dx = 400.0
    s0 = 0.0006
    z_down = 100.0
    point_counts = [180, 220, 260, 300, 340, 380, 420, 460, 495, 360, 280]
    reach_lens = [
        (450.0, 400.0, 350.0),
        (430.0, 400.0, 370.0),
        (365.0, 400.0, 435.0),
        (420.0, 400.0, 380.0),
        (380.0, 400.0, 420.0),
        (460.0, 400.0, 340.0),
        (350.0, 400.0, 450.0),
        (440.0, 400.0, 360.0),
        (375.0, 400.0, 425.0),
        (415.0, 400.0, 385.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 2)
        low_ends = k in (5, 6, 8, 9)
        pts, banks, mann = _many_point_natural_section(k, z0, point_counts[k], low_ends=low_ends)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=mann,
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )
    return _write_a10_project(
        work_root / "lad_A10_many_points",
        "A10 Many-Point Natural Irregular Sections",
        "A10_ManyPts",
        sections,
        flows=[250.0, 900.0, 2500.0, 6000.0, 13000.0, 26000.0],
        dn_slope=0.0006,
    )


def build_a10(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A10: Natural irregular sections (uneven ground, divided flow, overtopped ends, many points)."""
    return [
        build_a10_uneven(work_root=work_root),
        build_a10_divided(work_root=work_root),
        build_a10_overtopped(work_root=work_root),
        build_a10_many_points(work_root=work_root),
    ]


def build_a11_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    reach_lengths: Sequence[tuple[float, float, float]],
    s0: float,
    dn_slope: float,
    n_lob: float,
    n_ch: float,
    n_rob: float,
    bottom_width: float,
    ch_side_slope: float,
    left_bank_height: float,
    right_bank_height: float,
    lob_widths: Sequence[float],
    rob_widths: Sequence[float],
    lob_rise: float,
    rob_rise: float,
    flow_changes_by_idx: Sequence[tuple[int, Sequence[float]]],
    exp_contr_list: Sequence[tuple[float, float]] | None = None,
    friction_method: int = 1,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A11 case: A05 compound overbanks and coefficients with flow changes along the reach."""
    n_sections = len(reach_lengths) + 1
    if len(lob_widths) != n_sections or len(rob_widths) != n_sections:
        raise ValueError("lob_widths and rob_widths must have length len(reach_lengths) + 1")
    if exp_contr_list is not None and len(exp_contr_list) != n_sections:
        raise ValueError("exp_contr_list must match number of sections")

    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A11"
    river = "FlowChg"
    reach = "Main"
    z_down = 100.0

    ch_dists = [0.0] * n_sections
    inverts = [0.0] * n_sections
    inverts[-1] = z_down
    for k in range(n_sections - 2, -1, -1):
        l_ch = reach_lengths[k][1]
        ch_dists[k] = ch_dists[k + 1] + l_ch
        inverts[k] = inverts[k + 1] + s0 * l_ch

    sections: list[CrossSection] = []
    for k in range(n_sections):
        rm = f"{int(round(ch_dists[k]))}"
        z0 = round(inverts[k], 4)
        lengths = reach_lengths[k] if k < n_sections - 1 else (0.0, 0.0, 0.0)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=bottom_width,
            ch_side_slope=ch_side_slope,
            left_bank_height=left_bank_height,
            right_bank_height=right_bank_height,
            lob_width=lob_widths[k],
            rob_width=rob_widths[k],
            lob_rise=lob_rise,
            rob_rise=rob_rise,
            wall_run=20.0,
            total_depth=100.0,
        )
        ec = exp_contr_list[k] if exp_contr_list is not None else (0.3, 0.1)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_lob), (banks[0], n_ch), (banks[1], n_rob)],
                banks=banks,
                exp_contr=ec,
            )
        )

    n_profiles = len(flow_changes_by_idx[0][1])
    profile_names = [f"P{i + 1}" for i in range(n_profiles)]
    flow_changes = [(sections[idx].rm, qs) for idx, qs in flow_changes_by_idx]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in range(n_profiles)]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        flow_changes,
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        friction_method=friction_method,
    )

    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()

    return project_dir


def build_a11(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A11: Flow change along the reach (two flow changes with A05 coefficients and overbanks)."""
    meander_lengths = [
        (300.0, 500.0, 700.0),
        (250.0, 500.0, 750.0),
        (350.0, 500.0, 400.0),
        (650.0, 500.0, 280.0),
        (720.0, 500.0, 240.0),
        (420.0, 500.0, 320.0),
        (280.0, 500.0, 680.0),
        (320.0, 500.0, 620.0),
        (600.0, 500.0, 300.0),
        (350.0, 500.0, 450.0),
    ]
    asym_lengths = [
        (150.0, 500.0, 800.0),
        (200.0, 500.0, 750.0),
        (750.0, 500.0, 180.0),
        (800.0, 500.0, 160.0),
        (300.0, 600.0, 450.0),
        (650.0, 450.0, 220.0),
        (180.0, 550.0, 780.0),
        (700.0, 500.0, 200.0),
        (250.0, 450.0, 650.0),
        (160.0, 500.0, 720.0),
    ]
    drawdown_lengths = [
        (700.0, 400.0, 180.0),
        (650.0, 400.0, 200.0),
        (200.0, 450.0, 700.0),
        (180.0, 400.0, 650.0),
        (550.0, 350.0, 250.0),
        (300.0, 450.0, 600.0),
        (680.0, 400.0, 170.0),
        (220.0, 400.0, 580.0),
        (500.0, 350.0, 220.0),
        (600.0, 400.0, 190.0),
    ]
    mixed_ce = [
        (0.3, 0.1),
        (0.3, 0.1),
        (0.5, 0.3),
        (0.5, 0.3),
        (0.5, 0.3),
        (0.3, 0.1),
        (0.5, 0.3),
        (0.5, 0.3),
        (0.5, 0.3),
        (0.3, 0.1),
        (0.3, 0.1),
    ]
    return [
        build_a11_case(
            "lad_A11_increasing",
            "A11 Flow Change - Two Inflows (A05 Meander)",
            "A11_Incr",
            reach_lengths=meander_lengths,
            s0=0.0006,
            dn_slope=0.0006,
            n_lob=0.080,
            n_ch=0.032,
            n_rob=0.060,
            bottom_width=24.0,
            ch_side_slope=2.0,
            left_bank_height=5.0,
            right_bank_height=5.0,
            lob_widths=[120.0] * 11,
            rob_widths=[180.0] * 11,
            lob_rise=1.5,
            rob_rise=2.0,
            flow_changes_by_idx=[
                (0, [100.0, 300.0, 800.0, 2000.0, 5000.0, 12000.0]),
                (3, [220.0, 650.0, 1800.0, 4500.0, 11000.0, 24000.0]),
                (7, [400.0, 1200.0, 3200.0, 8000.0, 18000.0, 38000.0]),
            ],
            work_root=work_root,
        ),
        build_a11_case(
            "lad_A11_decreasing",
            "A11 Flow Change - Two Diversions (A05 Asymmetric Backwater)",
            "A11_Decr",
            reach_lengths=asym_lengths,
            s0=0.0005,
            dn_slope=0.00018,
            n_lob=0.100,
            n_ch=0.028,
            n_rob=0.055,
            bottom_width=20.0,
            ch_side_slope=2.0,
            left_bank_height=4.0,
            right_bank_height=7.0,
            lob_widths=[300.0] * 11,
            rob_widths=[200.0] * 11,
            lob_rise=1.0,
            rob_rise=2.0,
            flow_changes_by_idx=[
                (0, [400.0, 1000.0, 2500.0, 6000.0, 14000.0, 30000.0]),
                (3, [220.0, 550.0, 1350.0, 3300.0, 7500.0, 16000.0]),
                (7, [100.0, 250.0, 600.0, 1500.0, 3500.0, 7500.0]),
            ],
            work_root=work_root,
        ),
        build_a11_case(
            "lad_A11_mixed_ce",
            "A11 Flow Change - Inflow then Diversion with Strong C&E (A05 Drawdown)",
            "A11_MixCE",
            reach_lengths=drawdown_lengths,
            s0=0.0005,
            dn_slope=0.0025,
            n_lob=0.045,
            n_ch=0.030,
            n_rob=0.095,
            bottom_width=20.0,
            ch_side_slope=1.5,
            left_bank_height=5.0,
            right_bank_height=4.5,
            lob_widths=[220.0, 220.0, 120.0, 60.0, 60.0, 140.0, 260.0, 260.0, 100.0, 50.0, 180.0],
            rob_widths=[140.0, 140.0, 240.0, 80.0, 80.0, 200.0, 120.0, 120.0, 260.0, 90.0, 220.0],
            lob_rise=1.5,
            rob_rise=1.2,
            flow_changes_by_idx=[
                (0, [200.0, 600.0, 1500.0, 3500.0, 8000.0, 16000.0]),
                (3, [550.0, 1650.0, 4200.0, 9500.0, 20000.0, 36000.0]),
                (7, [180.0, 550.0, 1400.0, 3200.0, 7000.0, 14000.0]),
            ],
            exp_contr_list=mixed_ce,
            work_root=work_root,
        ),
        build_a11_case(
            "lad_A11_auto_sf",
            "A11 Flow Change - Large Jumps with Program-Selected Sf (A05 Meander)",
            "A11_AutoSf",
            reach_lengths=meander_lengths,
            s0=0.0006,
            dn_slope=0.0006,
            n_lob=0.080,
            n_ch=0.032,
            n_rob=0.060,
            bottom_width=24.0,
            ch_side_slope=2.0,
            left_bank_height=5.0,
            right_bank_height=5.0,
            lob_widths=[120.0] * 11,
            rob_widths=[180.0] * 11,
            lob_rise=1.5,
            rob_rise=2.0,
            flow_changes_by_idx=[
                (0, [150.0, 500.0, 1400.0, 3500.0, 9000.0, 20000.0]),
                (3, [600.0, 2000.0, 5600.0, 14000.0, 30000.0, 45000.0]),
                (7, [180.0, 600.0, 1600.0, 4000.0, 10000.0, 22000.0]),
            ],
            friction_method=0,
            work_root=work_root,
        ),
    ]


def rectangular_section(
    z0: float,
    *,
    width: float = 20.0,
    depth: float = 50.0,
) -> list[tuple[float, float]]:
    return [
        (0.0, round(z0 + depth, 4)),
        (0.0, round(z0, 4)),
        (round(width, 4), round(z0, 4)),
        (round(width, 4), round(z0 + depth, 4)),
    ]


def _write_a12_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    dn_slope: float,
    *,
    critical_method: str = "Parabolic",
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A12"
    river = "CritChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        critical_method=critical_method,
    )
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def _a12_rect_sections() -> list[CrossSection]:
    widths = [25.0, 25.0, 20.0, 20.0, 15.0, 15.0, 20.0, 25.0, 30.0, 25.0, 20.0]
    dx = 150.0
    s0 = 0.015
    z_down = 10.0
    n_val = 0.025
    sections: list[CrossSection] = []
    for k, w in enumerate(widths):
        dist = (len(widths) - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < len(widths) - 1 else (0.0, 0.0, 0.0)
        pts = rectangular_section(z0, width=w, depth=30.0)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, w),
                exp_contr=(0.3, 0.1),
            )
        )
    return sections


def _a12_trap_sections() -> list[CrossSection]:
    specs = [
        (20.0, 2.0),
        (20.0, 2.0),
        (16.0, 1.5),
        (14.0, 1.0),
        (12.0, 1.0),
        (16.0, 2.0),
        (20.0, 2.5),
        (24.0, 3.0),
        (22.0, 2.5),
        (18.0, 1.5),
        (20.0, 2.0),
    ]
    dx = 250.0
    s0 = 0.03
    z_down = 10.0
    n_val = 0.025
    depth = 35.0
    sections: list[CrossSection] = []
    for k, (bw, ss) in enumerate(specs):
        dist = (len(specs) - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < len(specs) - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        total_w = bw + 2.0 * ss * depth
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=(0.3, 0.1),
            )
        )
    return sections


def _a12_comp_sections() -> list[CrossSection]:
    n_sec = 11
    dx = 150.0
    s0 = 0.015
    z_down = 10.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=20.0,
            ch_side_slope=1.5,
            left_bank_height=5.0,
            right_bank_height=7.0,
            lob_width=140.0,
            rob_width=180.0,
            lob_rise=6.0,
            rob_rise=8.0,
            wall_run=40.0,
            total_depth=60.0,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, 0.060), (banks[0], 0.024), (banks[1], 0.050)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )
    return sections


def _two_minima_sections(n_sec: int = 11, dx: float = 250.0, s0: float = 0.025) -> list[CrossSection]:
    z_down = 10.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=14.0,
            ch_side_slope=0.5,
            left_bank_height=10.0,
            right_bank_height=10.0,
            lob_width=500.0,
            rob_width=500.0,
            lob_rise=0.1,
            rob_rise=0.1,
            wall_run=20.0,
            total_depth=60.0,
        )
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, 0.080), (banks[0], 0.022), (banks[1], 0.080)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )
    return sections


def build_a12_rectangular(work_root: Path = WORK_ROOT) -> Path:
    """A12 case 1: Steep rectangular channel (widths 15..30 ft, Secant critical depth)."""
    return _write_a12_project(
        work_root / "lad_A12_rectangular",
        "A12 Critical Depth - Rectangular Channel (Secant)",
        "A12_Rect",
        _a12_rect_sections(),
        flows=[50.0, 200.0, 600.0, 1500.0, 3000.0, 5000.0],
        dn_slope=0.015,
        critical_method="Secant",
    )


def build_a12_trapezoidal(work_root: Path = WORK_ROOT) -> Path:
    """A12 case 2: Steep trapezoidal channel (varying b and side slope, Secant critical depth)."""
    return _write_a12_project(
        work_root / "lad_A12_trapezoidal",
        "A12 Critical Depth - Trapezoidal Channel (Secant)",
        "A12_Trap",
        _a12_trap_sections(),
        flows=[50.0, 250.0, 800.0, 2500.0, 6000.0, 12000.0],
        dn_slope=0.03,
        critical_method="Secant",
    )


def build_a12_compound(work_root: Path = WORK_ROOT) -> Path:
    """A12 case 3: Steep asymmetric compound channel (Secant critical depth)."""
    return _write_a12_project(
        work_root / "lad_A12_compound",
        "A12 Critical Depth - Asymmetric Compound Channel (Secant)",
        "A12_Comp",
        _a12_comp_sections(),
        flows=[100.0, 400.0, 1200.0, 3500.0, 8000.0, 20000.0],
        dn_slope=0.015,
        critical_method="Secant",
    )


def build_a12_two_minima_sec(work_root: Path = WORK_ROOT) -> Path:
    """A12 case 4: Two-energy-minima compound section under HEC-RAS Secant Critical Depth."""
    s0 = 0.025
    return _write_a12_project(
        work_root / "lad_A12_two_minima_sec",
        "A12 Critical Depth - Two Energy Minima (Secant)",
        "A12_2MinS",
        _two_minima_sections(n_sec=11, dx=250.0, s0=s0),
        flows=[600.0, 1800.0, 2100.0, 2400.0, 2700.0, 3000.0, 5000.0, 10000.0],
        dn_slope=s0,
        critical_method="Secant",
    )


def build_a12_parabolic_singles(work_root: Path = WORK_ROOT) -> list[Path]:
    """A12 case 5: Clean 1-profile Parabolic cases across all four geometries (no cross-profile DCH carry)."""
    rect = _a12_rect_sections()
    trap = _a12_trap_sections()
    comp = _a12_comp_sections()
    two = _two_minima_sections(n_sec=11, dx=250.0, s0=0.025)
    specs = [
        ("lad_A12_rect_par_2500", "A12 Rectangular Parabolic Q=2500", "A12_RP4", rect, 2500.0, 0.015),
        ("lad_A12_rect_par_5000", "A12 Rectangular Parabolic Q=5000", "A12_RP6", rect, 5000.0, 0.015),
        ("lad_A12_trap_par_12000", "A12 Trapezoidal Parabolic Q=12000", "A12_TP6", trap, 12000.0, 0.03),
        ("lad_A12_comp_par_3500", "A12 Compound Parabolic Q=3500", "A12_CP4", comp, 3500.0, 0.015),
        ("lad_A12_two_minima_par_1800", "A12 Two-Minima Parabolic Q=1800", "A12_2P2", two, 1800.0, 0.025),
        ("lad_A12_two_minima_par_2700", "A12 Two-Minima Parabolic Q=2700", "A12_2P5", two, 2700.0, 0.025),
        ("lad_A12_two_minima_par_3000", "A12 Two-Minima Parabolic Q=3000", "A12_2P6", two, 3000.0, 0.025),
        ("lad_A12_two_minima_par_5000", "A12 Two-Minima Parabolic Q=5000", "A12_2P7", two, 5000.0, 0.025),
    ]
    return [
        _write_a12_project(
            work_root / name,
            title,
            short_id,
            secs,
            flows=[q],
            dn_slope=slope,
            critical_method="Parabolic",
        )
        for name, title, short_id, secs, q, slope in specs
    ]


def build_a12(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A12: Critical depth on rectangular, trapezoidal, and compound sections including two energy minima."""
    return [
        build_a12_rectangular(work_root=work_root),
        build_a12_trapezoidal(work_root=work_root),
        build_a12_compound(work_root=work_root),
        build_a12_two_minima_sec(work_root=work_root),
        *build_a12_parabolic_singles(work_root=work_root),
    ]


def _write_a13_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    boundaries: Sequence[BoundarySpec],
    *,
    critical_method: str = "Secant",
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A13"
    river = "SuperChan"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        regime="Supercritical",
        critical_method=critical_method,
    )
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_a13_known_ws(work_root: Path = WORK_ROOT) -> Path:
    """A13 case 1: Steep trapezoidal chute with upstream Known WS (alternating S2 drawdown and S3 rising)."""
    n_sec = 11
    dx = 100.0
    s0 = 0.02
    z_down = 10.0
    bw, ss, depth, n_val = 20.0, 2.0, 25.0, 0.015
    total_w = bw + 2.0 * ss * depth
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=(0.3, 0.1),
            )
        )
    z_up = round(z_down + s0 * (n_sec - 1) * dx, 4)
    flows = [400.0, 900.0, 1800.0, 3200.0, 5500.0, 9000.0]
    up_depths = [1.45, 1.35, 3.60, 2.80, 6.80, 5.00]
    bcs = [BoundarySpec(up_type=1, up_val=round(z_up + d, 4), dn_type=0) for d in up_depths]
    return _write_a13_project(
        work_root / "lad_A13_known_ws",
        "A13 Supercritical - Upstream Known WS (S2 and S3)",
        "A13_Known",
        sections,
        flows,
        bcs,
    )


def build_a13_normal_and_crit_bc(work_root: Path = WORK_ROOT) -> Path:
    """A13 case 2: Steep trapezoidal chute with upstream Normal Depth (P1..P3) and Critical Depth (P4..P6) BCs."""
    n_sec = 11
    dx = 100.0
    s0 = 0.02
    z_down = 10.0
    bw, ss, depth, n_val = 20.0, 2.0, 25.0, 0.015
    total_w = bw + 2.0 * ss * depth
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * dx
        rm = f"{int(round(dist))}"
        z0 = round(z_down + s0 * dist, 4)
        lengths = (dx, dx, dx) if k < n_sec - 1 else (0.0, 0.0, 0.0)
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        sections.append(
            CrossSection(
                rm=rm,
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [400.0, 1800.0, 6000.0, 400.0, 1800.0, 6000.0]
    bcs = [
        BoundarySpec(up_type=3, up_val=s0, dn_type=0),
        BoundarySpec(up_type=3, up_val=s0, dn_type=0),
        BoundarySpec(up_type=3, up_val=s0, dn_type=0),
        BoundarySpec(up_type=2, dn_type=0),
        BoundarySpec(up_type=2, dn_type=0),
        BoundarySpec(up_type=2, dn_type=0),
    ]
    return _write_a13_project(
        work_root / "lad_A13_normal_and_crit_bc",
        "A13 Supercritical - Upstream Normal and Critical BCs",
        "A13_NormCr",
        sections,
        flows,
        bcs,
    )


def build_a13_slope_and_ce(work_root: Path = WORK_ROOT) -> Path:
    """A13 case 3: Steep varying-width and slope-break chute with contraction and expansion losses."""
    # Slopes between consecutive sections: steep 0.015 -> steeper 0.030 -> less steep 0.012
    reach_slopes = [0.015, 0.015, 0.015, 0.030, 0.030, 0.030, 0.030, 0.012, 0.012, 0.012]
    reach_lens = [100.0, 100.0, 80.0, 80.0, 100.0, 120.0, 120.0, 100.0, 100.0, 100.0]
    widths = [24.0, 24.0, 20.0, 16.0, 14.0, 16.0, 20.0, 24.0, 26.0, 24.0, 22.0]
    ns = [0.015, 0.015, 0.016, 0.016, 0.015, 0.015, 0.017, 0.018, 0.018, 0.017, 0.016]
    ec = [
        (0.3, 0.1), (0.3, 0.1), (0.5, 0.3), (0.5, 0.3), (0.5, 0.3),
        (0.5, 0.3), (0.5, 0.3), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1),
    ]
    n_sec = len(widths)
    dists = [0.0] * n_sec
    inverts = [10.0] * n_sec
    for k in range(n_sec - 2, -1, -1):
        dists[k] = dists[k + 1] + reach_lens[k]
        inverts[k] = inverts[k + 1] + reach_slopes[k] * reach_lens[k]

    ss, depth = 1.5, 25.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        bw = widths[k]
        L = reach_lens[k] if k < n_sec - 1 else 0.0
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        total_w = bw + 2.0 * ss * depth
        sections.append(
            CrossSection(
                rm=f"{int(round(dists[k]))}",
                lengths=(L, L, L),
                sta_elev=pts,
                mann=[(0.0, ns[k])],
                banks=(0.0, total_w),
                exp_contr=ec[k],
            )
        )
    flows = [300.0, 800.0, 1800.0, 3500.0, 6500.0, 10000.0]
    bcs = [BoundarySpec(up_type=3, up_val=reach_slopes[0], dn_type=0) for _ in flows]
    return _write_a13_project(
        work_root / "lad_A13_slope_and_ce",
        "A13 Supercritical - Slope Breaks and Contraction/Expansion",
        "A13_SlpCE",
        sections,
        flows,
        bcs,
    )


def build_a13_compound_steep(work_root: Path = WORK_ROOT) -> Path:
    """A13 case 4: Steep asymmetric compound channel with overbank n and unequal L/Ch/R reach lengths."""
    n_sec = 11
    s0 = 0.02
    z_down = 10.0
    reach_lens = [
        (115.0, 100.0, 85.0),
        (115.0, 100.0, 85.0),
        (110.0, 100.0, 90.0),
        (100.0, 100.0, 100.0),
        (90.0, 100.0, 110.0),
        (85.0, 100.0, 115.0),
        (85.0, 100.0, 115.0),
        (95.0, 100.0, 105.0),
        (105.0, 100.0, 95.0),
        (115.0, 100.0, 85.0),
        (0.0, 0.0, 0.0),
    ]
    sections: list[CrossSection] = []
    for k in range(n_sec):
        dist = (n_sec - 1 - k) * 100.0
        z0 = round(z_down + s0 * dist, 4)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=20.0,
            ch_side_slope=1.5,
            left_bank_height=4.0,
            right_bank_height=5.0,
            lob_width=80.0,
            rob_width=100.0,
            lob_rise=4.0,
            rob_rise=5.0,
            wall_run=20.0,
            total_depth=35.0,
        )
        sections.append(
            CrossSection(
                rm=f"{int(round(dist))}",
                lengths=reach_lens[k],
                sta_elev=pts,
                mann=[(0.0, 0.040), (banks[0], 0.015), (banks[1], 0.045)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [200.0, 600.0, 1500.0, 4000.0, 10000.0, 20000.0]
    bcs = [BoundarySpec(up_type=3, up_val=s0, dn_type=0) for _ in flows]
    return _write_a13_project(
        work_root / "lad_A13_compound_steep",
        "A13 Supercritical - Asymmetric Compound Channel",
        "A13_Comp",
        sections,
        flows,
        bcs,
    )


def build_a13(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A13: Supercritical flow on steep prismatic, slope-break/C&E, and compound channels."""
    return [
        build_a13_known_ws(work_root=work_root),
        build_a13_normal_and_crit_bc(work_root=work_root),
        build_a13_slope_and_ce(work_root=work_root),
        build_a13_compound_steep(work_root=work_root),
    ]


def _write_a14_project(
    project_dir: Path,
    title: str,
    short_id: str,
    sections: Sequence[CrossSection],
    flows: Sequence[float],
    boundaries: Sequence[BoundarySpec],
    *,
    critical_method: str = "Secant",
) -> Path:
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A14"
    river = "MixedJump"
    reach = "Main"
    profile_names = [f"P{i + 1}" for i in range(len(flows))]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections)
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        regime="Mixed",
        critical_method=critical_method,
    )
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_a14_trapezoid_jump(work_root: Path = WORK_ROOT) -> Path:
    """A14 case 1: Mild -> steep -> mild trapezoidal channel with a free S3 jump on the lower mild reach."""
    # 4 mild (0.0005, dx=150) + 6 steep (0.030, dx=80) + 10 mild (0.0010, dx=60) = 21 XS
    # z_down = 0.0 ft keeps EG < 32 ft so HEC-RAS 7.0.2 REAL*4 CRIT_SEC stays free of >0.01 ft ULP jitter.
    reach_slopes = [0.0005] * 4 + [0.030] * 6 + [0.0010] * 10
    reach_lens = [150.0] * 4 + [80.0] * 6 + [60.0] * 10
    n_sec = len(reach_slopes) + 1
    dists = [0.0] * n_sec
    inverts = [0.0] * n_sec
    for k in range(n_sec - 2, -1, -1):
        dists[k] = dists[k + 1] + reach_lens[k]
        inverts[k] = inverts[k + 1] + reach_slopes[k] * reach_lens[k]

    bw, ss, depth = 20.0, 2.0, 25.0
    total_w = bw + 2.0 * ss * depth
    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        L = reach_lens[k] if k < n_sec - 1 else 0.0
        n_val = 0.015 if 4 <= k <= 10 else 0.018
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        sections.append(
            CrossSection(
                rm=f"{int(round(dists[k]))}",
                lengths=(L, L, L),
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [250.0, 600.0, 1200.0, 2500.0, 5000.0, 8000.0]
    bcs = [BoundarySpec(up_type=3, up_val=0.0005, dn_type=3, dn_val=0.0010) for _ in flows]
    return _write_a14_project(
        work_root / "lad_A14_trapezoid_jump",
        "A14 Mixed Flow - Trapezoidal Mild-Steep-Mild Free S3 Jump",
        "A14_TrapJmp",
        sections,
        flows,
        bcs,
    )


def build_a14_compound_jump(work_root: Path = WORK_ROOT) -> Path:
    """A14 case 2: Mild -> steep -> mild asymmetric compound channel with wet-overbank hydraulic jump."""
    reach_slopes = [0.0005] * 4 + [0.025] * 6 + [0.0005] * 8
    ch_lens = [150.0] * 4 + [80.0] * 6 + [100.0] * 8
    lr_pairs = [
        (165.0, 135.0), (160.0, 140.0), (140.0, 160.0), (145.0, 155.0),
        (90.0, 70.0), (90.0, 70.0), (80.0, 80.0), (70.0, 90.0), (70.0, 90.0), (80.0, 80.0),
        (115.0, 85.0), (115.0, 85.0), (105.0, 95.0), (95.0, 105.0),
        (85.0, 115.0), (85.0, 115.0), (100.0, 100.0), (110.0, 90.0),
    ]
    n_sec = len(reach_slopes) + 1
    dists = [0.0] * n_sec
    inverts = [0.0] * n_sec
    for k in range(n_sec - 2, -1, -1):
        dists[k] = dists[k + 1] + ch_lens[k]
        inverts[k] = inverts[k + 1] + reach_slopes[k] * ch_lens[k]

    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        if k < n_sec - 1:
            lengths = (lr_pairs[k][0], ch_lens[k], lr_pairs[k][1])
        else:
            lengths = (0.0, 0.0, 0.0)
        if 4 <= k <= 10:
            n_lob, n_ch, n_rob = 0.045, 0.016, 0.050
        else:
            n_lob, n_ch, n_rob = 0.055, 0.026, 0.060
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=18.0,
            ch_side_slope=1.5,
            left_bank_height=4.0,
            right_bank_height=5.0,
            lob_width=80.0,
            rob_width=100.0,
            lob_rise=4.0,
            rob_rise=5.0,
            wall_run=20.0,
            total_depth=35.0,
        )
        sections.append(
            CrossSection(
                rm=f"{int(round(dists[k]))}",
                lengths=lengths,
                sta_elev=pts,
                mann=[(0.0, n_lob), (banks[0], n_ch), (banks[1], n_rob)],
                banks=banks,
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [200.0, 600.0, 1500.0, 3500.0, 7500.0, 12000.0]
    bcs = [BoundarySpec(up_type=3, up_val=0.0005, dn_type=3, dn_val=0.0005) for _ in flows]
    return _write_a14_project(
        work_root / "lad_A14_compound_jump",
        "A14 Mixed Flow - Asymmetric Compound Channel Hydraulic Jump",
        "A14_CompJmp",
        sections,
        flows,
        bcs,
    )


def build_a14_double_chute(work_root: Path = WORK_ROOT) -> Path:
    """A14 case 3: Mild -> steep -> mild -> steep -> mild (two jumps, MIX_NEXT supercritical restart)."""
    # 3 mild (0.0005, dx=150) + 4 steep1 (0.025, dx=75) + 6 mild_pool (0.0005, dx=100)
    # + 4 steep2 (0.028, dx=75) + 7 mild_tail (0.0005, dx=100) = 25 XS
    reach_slopes = [0.0005] * 3 + [0.025] * 4 + [0.0005] * 6 + [0.028] * 4 + [0.0005] * 7
    reach_lens = [150.0] * 3 + [75.0] * 4 + [100.0] * 6 + [75.0] * 4 + [100.0] * 7
    n_sec = len(reach_slopes) + 1
    dists = [0.0] * n_sec
    inverts = [0.0] * n_sec
    for k in range(n_sec - 2, -1, -1):
        dists[k] = dists[k + 1] + reach_lens[k]
        inverts[k] = inverts[k + 1] + reach_slopes[k] * reach_lens[k]

    bw, ss, depth = 20.0, 2.0, 25.0
    total_w = bw + 2.0 * ss * depth
    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        L = reach_lens[k] if k < n_sec - 1 else 0.0
        in_chute = (3 <= k <= 7) or (13 <= k <= 17)
        n_val = 0.016 if in_chute else 0.028
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        sections.append(
            CrossSection(
                rm=f"{int(round(dists[k]))}",
                lengths=(L, L, L),
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=(0.3, 0.1),
            )
        )
    flows = [300.0, 800.0, 1800.0, 3500.0, 6000.0]
    bcs = [BoundarySpec(up_type=3, up_val=0.0005, dn_type=3, dn_val=0.0005) for _ in flows]
    return _write_a14_project(
        work_root / "lad_A14_double_chute",
        "A14 Mixed Flow - Double Steep Chute and Two Hydraulic Jumps",
        "A14_DblJmp",
        sections,
        flows,
        bcs,
    )


def build_a14_width_and_ce_jump(work_root: Path = WORK_ROOT) -> Path:
    """A14 case 4: Mild -> steep -> mild with varying width, C&E coefficients, and backwater tailwater."""
    reach_slopes = [0.0005] * 4 + [0.025] * 6 + [0.0005] * 8
    reach_lens = [150.0] * 4 + [80.0] * 6 + [100.0] * 8
    widths = [
        26.0, 26.0, 24.0, 20.0,
        18.0, 16.0, 16.0, 18.0, 22.0, 24.0,
        26.0, 28.0, 28.0, 26.0, 24.0, 24.0, 26.0, 26.0, 26.0,
    ]
    ec = [
        (0.3, 0.1), (0.3, 0.1), (0.5, 0.3), (0.5, 0.3),
        (0.5, 0.3), (0.5, 0.3), (0.5, 0.3), (0.5, 0.3), (0.5, 0.3), (0.5, 0.3),
        (0.5, 0.3), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1), (0.3, 0.1),
    ]
    n_sec = len(widths)
    dists = [0.0] * n_sec
    inverts = [0.0] * n_sec
    for k in range(n_sec - 2, -1, -1):
        dists[k] = dists[k + 1] + reach_lens[k]
        inverts[k] = inverts[k + 1] + reach_slopes[k] * reach_lens[k]

    ss, depth = 1.5, 25.0
    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        bw = widths[k]
        L = reach_lens[k] if k < n_sec - 1 else 0.0
        n_val = 0.016 if 4 <= k <= 10 else 0.026
        pts = trapezoid_section(z0, bottom_width=bw, side_slope=ss, depth=depth)
        total_w = bw + 2.0 * ss * depth
        sections.append(
            CrossSection(
                rm=f"{int(round(dists[k]))}",
                lengths=(L, L, L),
                sta_elev=pts,
                mann=[(0.0, n_val)],
                banks=(0.0, total_w),
                exp_contr=ec[k],
            )
        )
    flows = [300.0, 900.0, 2000.0, 4000.0, 7000.0]
    # Milder downstream slope (0.0003) generates an M1 backwater tailwater pushing the jump upstream
    bcs = [BoundarySpec(up_type=3, up_val=0.0005, dn_type=3, dn_val=0.0003) for _ in flows]
    return _write_a14_project(
        work_root / "lad_A14_width_and_ce_jump",
        "A14 Mixed Flow - Varying Width, C&E, and Backwater Jump",
        "A14_WCEJmp",
        sections,
        flows,
        bcs,
    )


def build_a14(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step A14: Mixed flow with a hydraulic jump (mild to steep to mild)."""
    return [
        build_a14_trapezoid_jump(work_root=work_root),
        build_a14_compound_jump(work_root=work_root),
        build_a14_double_chute(work_root=work_root),
        build_a14_width_and_ce_jump(work_root=work_root),
    ]


def _build_b_a05_bridge_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    stem: str,
    open_left: float,
    open_right: float,
    low_chord_offset: float = 30.0,
    high_chord_offset: float = 33.0,
    deck_dist: float = 20.0,
    deck_width: float = 40.0,
    flows: Sequence[float] = (150.0, 500.0, 1200.0, 3000.0, 7000.0, 14000.0),
    piers: tuple[PierSpec, ...] = (),
    abutments: tuple[AbutmentSpec, ...] = (),
    use_energy: bool = True,
    use_momentum: bool = False,
    use_yarnell: bool = False,
    use_wspro: bool = False,
    low_select: int = 1,
    high_flow_energy: bool = False,
    cd_pier: float | None = None,
    cd_sluice: float | None = 0.5,
    yarnell_k: float | None = None,
    add_friction: bool = True,
    add_weight: bool = True,
    pressure_use_energy: bool = True,
    s0: float = 0.0006,
    dn_slope: float = 0.0006,
    up_slope: float | None = None,
    regime: str = "Subcritical",
    z_down: float = 10.0,
    reach_scale: float = 1.0,
    n_ch: float = 0.032,
    bridge_span_len: float = 80.0,
    deck_skew: float = 0.0,
    wspro: WsproSpec | None = None,
    custom_deck: tuple[tuple[float, ...], tuple[float, ...], tuple[float, ...]] | None = None,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build a Stage B bridge model on the A05 meandering compound channel."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    river = "BridgeCh"
    reach = "Main"

    # 10 sections with bridge between k=3 (Sec 3) and k=4 (Sec 2)
    base_lengths = [
        (420.0, 400.0, 380.0),  # k=0
        (380.0, 400.0, 420.0),  # k=1
        (220.0, 200.0, 180.0),  # k=2 (Sec 4 approach)
        (bridge_span_len, bridge_span_len, bridge_span_len),  # k=3 (Sec 3 upstream bounding -> Bridge -> Sec 2)
        (260.0, 250.0, 240.0),  # k=4 (Sec 2 downstream bounding)
        (340.0, 320.0, 300.0),  # k=5 (Sec 1 exit)
        (300.0, 320.0, 340.0),  # k=6
        (310.0, 310.0, 310.0),  # k=7
        (330.0, 320.0, 310.0),  # k=8
        (0.0, 0.0, 0.0),        # k=9
    ]
    reach_lengths = [
        (l * reach_scale, c * reach_scale, r * reach_scale) if k != 3 else (l, c, r)
        for k, (l, c, r) in enumerate(base_lengths)
    ]
    n_sec = len(reach_lengths)
    ch_dists = [0.0] * n_sec
    inverts = [z_down] * n_sec
    for k in range(n_sec - 2, -1, -1):
        l_ch = reach_lengths[k][1]
        ch_dists[k] = ch_dists[k + 1] + l_ch
        inverts[k] = inverts[k + 1] + s0 * l_ch

    # Bridge deck coordinates based on Sec 3 / Sec 2 invert
    z_br = round(0.5 * (inverts[3] + inverts[4]), 4)
    z_lo = round(z_br + low_chord_offset, 4)
    z_hi = round(z_br + high_chord_offset, 4)
    z_emb_base = round(z_br - 5.0, 4)
    x_end = 384.0
    if custom_deck is not None:
        deck_x = custom_deck[0]
        deck_high = tuple(round(z_br + dh, 4) for dh in custom_deck[1])
        deck_low = tuple(round(z_br + dl, 4) for dl in custom_deck[2])
        ineff_trig = round(min(deck_high) - 0.5, 4)
    else:
        deck_x = (0.0, open_left, open_left, open_right, open_right, x_end)
        deck_high = (z_hi, z_hi, z_hi, z_hi, z_hi, z_hi)
        deck_low = (z_emb_base, z_emb_base, z_lo, z_lo, z_emb_base, z_emb_base)
        ineff_trig = round(z_hi - 0.5, 4)

    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=24.0,
            ch_side_slope=2.0,
            left_bank_height=5.0,
            right_bank_height=5.0,
            lob_width=120.0,
            rob_width=180.0,
            lob_rise=1.5,
            rob_rise=2.0,
            wall_run=20.0,
            total_depth=60.0,
        )
        ec = (0.5, 0.3) if k in (2, 3, 4) else (0.3, 0.1)
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (3, 4):
            ineff = (
                IneffectiveArea(left_sta=None, right_sta=open_left, elev=ineff_trig, permanent=False),
                IneffectiveArea(left_sta=open_right, right_sta=None, elev=ineff_trig, permanent=False),
            )
        sections.append(
            CrossSection(
                rm=f"{int(round(ch_dists[k]))}",
                lengths=reach_lengths[k],
                sta_elev=pts,
                mann=[(0.0, 0.080), (banks[0], n_ch), (banks[1], 0.060)],
                banks=banks,
                exp_contr=ec,
                ineff=ineff,
            )
        )

    bridge = BridgeSpec(
        rm=f"{int(round(0.5 * (ch_dists[3] + ch_dists[4])))}",
        distance=deck_dist,
        width=deck_width,
        deck_x=deck_x,
        deck_high=deck_high,
        deck_low=deck_low,
        skew=deck_skew,
        piers=piers,
        abutments=abutments,
        use_energy=use_energy,
        use_momentum=use_momentum,
        use_yarnell=use_yarnell,
        use_wspro=use_wspro,
        low_select=low_select,
        high_flow_energy=high_flow_energy,
        cd_pier=cd_pier,
        cd_sluice=cd_sluice,
        yarnell_k=yarnell_k,
        add_friction=add_friction,
        add_weight=add_weight,
        pressure_use_energy=pressure_use_energy,
        wspro=wspro,
    )

    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    if regime == "Supercritical":
        boundaries = [BoundarySpec(up_type=3, up_val=up_slope or s0, dn_type=0) for _ in flows]
    elif regime == "Mixed":
        boundaries = [
            BoundarySpec(up_type=3, up_val=up_slope or s0, dn_type=3, dn_val=dn_slope) for _ in flows
        ]
    else:
        boundaries = [BoundarySpec(up_type=0, dn_type=3, dn_val=dn_slope) for _ in flows]
    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections, bridges={3: bridge})
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id, regime=regime)
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_b01(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B01: Bridge opening without piers, low flow, energy method (deck high above water)."""
    return [
        _build_b_a05_bridge_case(
            "lad_B01_channel_opening",
            "B01 Bridge Low Flow Energy - Main Channel Opening (No Piers)",
            "B01_Chan",
            stem="B01",
            open_left=140.0,
            open_right=184.0,
            flows=[150.0, 500.0, 1200.0, 3000.0, 6500.0, 11000.0],
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B01_wide_opening",
            "B01 Bridge Low Flow Energy - Wide Overbank Opening (No Piers)",
            "B01_Wide",
            stem="B01",
            open_left=100.0,
            open_right=234.0,
            flows=[150.0, 600.0, 1800.0, 4500.0, 10000.0, 18000.0],
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B01_tight_throat",
            "B01 Bridge Low Flow Energy - Contracted Throat Opening (No Piers)",
            "B01_Tight",
            stem="B01",
            open_left=144.0,
            open_right=180.0,
            flows=[150.0, 450.0, 1000.0, 2200.0, 4500.0, 7500.0],
            work_root=work_root,
        ),
    ]


def build_b02(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B02: Same bridge with a single pier of constant width, low flow, energy method."""
    return [
        _build_b_a05_bridge_case(
            "lad_B02_center_pier",
            "B02 Bridge One Pier Energy - Center 4 ft Pier",
            "B02_Ctr4",
            stem="B02",
            open_left=140.0,
            open_right=184.0,
            piers=(PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(5.0, 45.0)),),
            flows=[150.0, 500.0, 1200.0, 3000.0, 6000.0, 10000.0],
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B02_offset_wide_pier",
            "B02 Bridge One Pier Energy - Wide Opening Offset 6 ft Pier",
            "B02_Off6",
            stem="B02",
            open_left=100.0,
            open_right=234.0,
            piers=(PierSpec(up_sta=156.0, dn_sta=156.0, widths=(6.0, 6.0), elevs=(5.0, 45.0)),),
            flows=[150.0, 600.0, 1800.0, 4500.0, 10000.0, 18000.0],
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B02_heavy_pier",
            "B02 Bridge One Pier Energy - Heavy 8 ft Center Pier",
            "B02_Hvy8",
            stem="B02",
            open_left=140.0,
            open_right=184.0,
            piers=(PierSpec(up_sta=162.0, dn_sta=162.0, widths=(8.0, 8.0), elevs=(5.0, 45.0)),),
            flows=[150.0, 450.0, 1000.0, 2200.0, 4500.0, 7500.0],
            work_root=work_root,
        ),
    ]


def build_b03(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B03: One pier, momentum method, with/without added friction and weight, Cd=1.2 and 2.0."""
    pier = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(5.0, 45.0)),)
    flows = [150.0, 500.0, 1200.0, 3000.0, 6000.0, 10000.0]
    return [
        _build_b_a05_bridge_case(
            "lad_B03_mom_cd20_fw",
            "B03 Bridge One Pier Momentum - Cd=2.0, Friction + Weight",
            "B03_20FW",
            stem="B03",
            open_left=140.0,
            open_right=184.0,
            piers=pier,
            flows=flows,
            use_energy=False,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            add_friction=True,
            add_weight=True,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B03_mom_cd12_fw",
            "B03 Bridge One Pier Momentum - Cd=1.2, Friction + Weight",
            "B03_12FW",
            stem="B03",
            open_left=140.0,
            open_right=184.0,
            piers=pier,
            flows=flows,
            use_energy=False,
            use_momentum=True,
            low_select=0,
            cd_pier=1.2,
            add_friction=True,
            add_weight=True,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B03_mom_cd20_nofw",
            "B03 Bridge One Pier Momentum - Cd=2.0, No Friction / No Weight",
            "B03_20NoFW",
            stem="B03",
            open_left=140.0,
            open_right=184.0,
            piers=pier,
            flows=flows,
            use_energy=False,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            add_friction=False,
            add_weight=False,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B03_mom_cd12_nowt",
            "B03 Bridge One Pier Momentum - Cd=1.2, Friction Only (No Weight)",
            "B03_12F",
            stem="B03",
            open_left=140.0,
            open_right=184.0,
            piers=pier,
            flows=flows,
            use_energy=False,
            use_momentum=True,
            low_select=0,
            cd_pier=1.2,
            add_friction=True,
            add_weight=False,
            s0=0.0012,
            dn_slope=0.0012,
            work_root=work_root,
        ),
    ]


def build_b04(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B04: One pier, Yarnell method with different pier shape coefficients K."""
    pier4 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(5.0, 45.0)),)
    pier6 = (PierSpec(up_sta=156.0, dn_sta=156.0, widths=(6.0, 6.0), elevs=(5.0, 45.0)),)
    return [
        _build_b_a05_bridge_case(
            "lad_B04_yarnell_k090",
            "B04 Bridge One Pier Yarnell - Semicircular Pier K=0.90",
            "B04_K090",
            stem="B04",
            open_left=140.0,
            open_right=184.0,
            piers=pier4,
            flows=[150.0, 500.0, 1200.0, 2500.0, 4000.0],
            use_energy=False,
            use_momentum=False,
            use_yarnell=True,
            low_select=0,
            yarnell_k=0.90,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B04_yarnell_k125",
            "B04 Bridge One Pier Yarnell - Square Pier K=1.25",
            "B04_K125",
            stem="B04",
            open_left=140.0,
            open_right=184.0,
            piers=pier4,
            flows=[150.0, 500.0, 1200.0, 2500.0, 4000.0],
            use_energy=False,
            use_momentum=False,
            use_yarnell=True,
            low_select=0,
            yarnell_k=1.25,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B04_yarnell_wide_k105",
            "B04 Bridge One Pier Yarnell - Wide Opening K=1.05",
            "B04_K105",
            stem="B04",
            open_left=100.0,
            open_right=234.0,
            piers=pier6,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0],
            use_energy=False,
            use_momentum=False,
            use_yarnell=True,
            low_select=0,
            yarnell_k=1.05,
            work_root=work_root,
        ),
    ]


def build_b05(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B05: Highest energy of Energy, Momentum, and Yarnell selected together."""
    pier4 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(5.0, 45.0)),)
    pier6 = (PierSpec(up_sta=156.0, dn_sta=156.0, widths=(6.0, 6.0), elevs=(5.0, 45.0)),)
    pier8 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(8.0, 8.0), elevs=(5.0, 45.0)),)
    return [
        _build_b_a05_bridge_case(
            "lad_B05_highest_std",
            "B05 Highest Energy - Energy, Momentum (Cd=2.0), Yarnell (K=1.25)",
            "B05_Std",
            stem="B05",
            open_left=140.0,
            open_right=184.0,
            piers=pier4,
            flows=[150.0, 500.0, 1200.0, 3000.0, 6000.0, 10000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.0,
            yarnell_k=1.25,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B05_highest_mom_wins",
            "B05 Highest Energy - High Drag Momentum (Cd=2.5) vs Energy & Yarnell",
            "B05_Mom",
            stem="B05",
            open_left=100.0,
            open_right=234.0,
            deck_dist=15.0,
            deck_width=20.0,
            piers=pier6,
            flows=[150.0, 600.0, 1800.0, 4500.0, 10000.0, 16000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.5,
            yarnell_k=1.05,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B05_highest_yarn_wins",
            "B05 Highest Energy - High K Yarnell (K=1.50) vs Energy & Momentum",
            "B05_Yarn",
            stem="B05",
            open_left=100.0,
            open_right=234.0,
            piers=pier8,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=0.9,
            yarnell_k=1.50,
            work_root=work_root,
        ),
    ]


def build_b06(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B06: Several piers - width changing with height, piers in the overbank, different up/dn stations."""
    stepped_piers = (
        PierSpec(up_sta=124.0, dn_sta=124.0, widths=(5.0, 5.0, 3.0, 3.0), elevs=(8.0, 18.0, 18.5, 45.0)),
        PierSpec(up_sta=162.0, dn_sta=162.0, widths=(7.0, 7.0, 5.0, 5.0, 3.0, 3.0), elevs=(8.0, 14.0, 14.5, 20.0, 20.5, 45.0)),
        PierSpec(up_sta=204.0, dn_sta=204.0, widths=(6.0, 3.5, 3.5), elevs=(8.0, 20.0, 45.0)),
    )
    overbank_piers = (
        PierSpec(up_sta=90.0, dn_sta=90.0, widths=(4.0, 4.0, 2.5, 2.5), elevs=(10.0, 19.0, 19.5, 45.0)),
        PierSpec(up_sta=128.0, dn_sta=128.0, widths=(5.0, 3.0), elevs=(10.0, 30.0)),
        PierSpec(up_sta=162.0, dn_sta=162.0, widths=(6.0, 6.0, 3.5, 3.5), elevs=(8.0, 14.0, 14.5, 45.0)),
        PierSpec(up_sta=215.0, dn_sta=215.0, widths=(4.5, 4.5, 3.0, 3.0), elevs=(10.0, 19.0, 19.5, 45.0)),
        PierSpec(up_sta=265.0, dn_sta=265.0, widths=(5.0, 3.0), elevs=(10.0, 30.0)),
    )
    shifted_piers = (
        PierSpec(up_sta=120.0, dn_sta=126.0, widths=(5.0, 3.5, 3.5), elevs=(8.0, 19.0, 45.0)),
        PierSpec(up_sta=160.0, dn_sta=166.0, widths=(6.0, 6.0, 4.0, 4.0), elevs=(8.0, 14.5, 15.0, 45.0)),
        PierSpec(up_sta=208.0, dn_sta=202.0, widths=(5.0, 3.5, 3.5), elevs=(8.0, 19.0, 45.0)),
    )
    return [
        _build_b_a05_bridge_case(
            "lad_B06_stepped_piers",
            "B06 Several Piers - Variable Width With Height (3 Piers)",
            "B06_Step",
            stem="B06",
            open_left=100.0,
            open_right=234.0,
            piers=stepped_piers,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.0,
            yarnell_k=1.05,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B06_overbank_piers",
            "B06 Several Piers - Channel and Overbank Piers (5 Piers)",
            "B06_OB",
            stem="B06",
            open_left=60.0,
            open_right=310.0,
            piers=overbank_piers,
            flows=[150.0, 600.0, 2000.0, 5000.0, 10000.0, 18000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.0,
            yarnell_k=1.25,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B06_shifted_stations",
            "B06 Several Piers - Different Up and Downstream Stations (3 Piers)",
            "B06_Shft",
            stem="B06",
            open_left=90.0,
            open_right=244.0,
            piers=shifted_piers,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=False,
            low_select=0,
            cd_pier=2.0,
            work_root=work_root,
        ),
    ]


def build_b07(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B07: Sloping abutments (left and right, symmetric and asymmetric/benched) with piers."""
    abut_sym = (
        AbutmentSpec(stations=(100.0, 130.0), elevs=(41.0, 15.0)),
        AbutmentSpec(stations=(204.0, 234.0), elevs=(15.0, 41.0)),
    )
    piers_2 = (
        PierSpec(up_sta=152.0, dn_sta=152.0, widths=(4.0, 4.0), elevs=(8.0, 45.0)),
        PierSpec(up_sta=174.0, dn_sta=174.0, widths=(4.0, 4.0), elevs=(8.0, 45.0)),
    )
    abut_asym = (
        AbutmentSpec(stations=(90.0, 118.0), elevs=(41.0, 15.0)),
        AbutmentSpec(stations=(206.0, 224.0, 234.0, 250.0), elevs=(15.0, 22.0, 22.0, 41.0)),
    )
    piers_3 = (
        PierSpec(up_sta=136.0, dn_sta=136.0, widths=(4.0, 3.0), elevs=(10.0, 35.0)),
        PierSpec(up_sta=162.0, dn_sta=162.0, widths=(6.0, 6.0, 4.0, 4.0), elevs=(8.0, 14.5, 15.0, 45.0)),
        PierSpec(up_sta=192.0, dn_sta=192.0, widths=(4.0, 3.0), elevs=(10.0, 35.0)),
    )
    abut_narrow = (
        AbutmentSpec(stations=(116.0, 140.0), elevs=(41.0, 15.9)),
        AbutmentSpec(stations=(184.0, 208.0), elevs=(15.9, 41.0)),
    )
    pier_1 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(8.0, 45.0)),)
    return [
        _build_b_a05_bridge_case(
            "lad_B07_sloping_energy",
            "B07 Sloping Abutments - Left & Right With 2 Piers (Energy)",
            "B07_En",
            stem="B07",
            open_left=100.0,
            open_right=234.0,
            piers=piers_2,
            abutments=abut_sym,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0],
            use_energy=True,
            low_select=1,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B07_sloping_highest",
            "B07 Sloping Abutments - Asymmetric & Benched With 3 Piers (Highest)",
            "B07_Hi",
            stem="B07",
            open_left=90.0,
            open_right=250.0,
            piers=piers_3,
            abutments=abut_asym,
            flows=[150.0, 600.0, 1800.0, 4500.0, 9000.0, 15000.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.0,
            yarnell_k=1.25,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B07_sloping_narrow",
            "B07 Sloping Abutments - Bank-Toe Opening With Center Pier (Momentum)",
            "B07_Nar",
            stem="B07",
            open_left=116.0,
            open_right=208.0,
            piers=pier_1,
            abutments=abut_narrow,
            flows=[150.0, 500.0, 1200.0, 2800.0, 5500.0, 9000.0],
            use_energy=False,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            work_root=work_root,
        ),
    ]


def build_b08(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B08: Class B and C bridge low flow (narrow opening through critical depth; steep channel)."""
    pier4 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(0.0, 60.0)),)
    return [
        _build_b_a05_bridge_case(
            "lad_B08_class_b_subcrit",
            "B08 Class B Low Flow - Tight Throat Through Critical Depth (Subcritical)",
            "B08_BSub",
            stem="B08",
            open_left=150.0,
            open_right=174.0,
            flows=[200.0, 600.0, 1400.0, 2800.0, 5000.0],
            use_energy=True,
            low_select=1,
            s0=0.0006,
            dn_slope=0.0006,
            z_down=5.0,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B08_class_b_mixed",
            "B08 Class B Low Flow - Narrow Opening With Pier (Mixed Flow)",
            "B08_BMix",
            stem="B08",
            open_left=148.0,
            open_right=176.0,
            piers=pier4,
            flows=[300.0, 900.0, 1800.0, 3500.0, 6000.0],
            use_energy=True,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            s0=0.0008,
            dn_slope=0.0008,
            up_slope=0.0008,
            regime="Mixed",
            z_down=5.0,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B08_class_c_energy",
            "B08 Class C Low Flow - Steep Supercritical Channel (Energy)",
            "B08_CEn",
            stem="B08",
            open_left=140.0,
            open_right=184.0,
            flows=[500.0, 1000.0, 2000.0, 4000.0, 7000.0],
            use_energy=True,
            low_select=1,
            s0=0.020,
            up_slope=0.020,
            regime="Supercritical",
            z_down=0.0,
            reach_scale=0.35,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B08_class_c_momentum",
            "B08 Class C Low Flow - Steep Supercritical Channel With Pier (Momentum)",
            "B08_CMom",
            stem="B08",
            open_left=140.0,
            open_right=184.0,
            deck_dist=10.0,
            deck_width=20.0,
            bridge_span_len=40.0,
            piers=(
                PierSpec(up_sta=162.0, dn_sta=162.0, widths=(2.0, 2.0), elevs=(0.0, 80.0)),
            ),
            flows=[500.0, 1000.0, 2000.0, 4000.0, 7000.0],
            use_energy=True,
            use_momentum=True,
            low_select=0,
            cd_pier=1.5,
            s0=0.025,
            up_slope=0.025,
            n_ch=0.018,
            regime="Supercritical",
            z_down=0.0,
            reach_scale=0.35,
            work_root=work_root,
        ),
    ]


def build_b09(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B09: Pressure flow (sluice and full orifice; started from energy level and water surface)."""
    pier4 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),)
    return [
        _build_b_a05_bridge_case(
            "lad_B09_sluice_eg",
            "B09 Pressure Flow - Sluice Gate Triggered From Energy Level",
            "B09_SlEG",
            stem="B09",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=30.0,
            flows=[400.0, 1250.0, 2200.0, 3500.0, 5500.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            cd_sluice=None,
            pressure_use_energy=True,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B09_sluice_ws",
            "B09 Pressure Flow - Sluice Gate Triggered From Water Surface",
            "B09_SlWS",
            stem="B09",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=30.0,
            flows=[400.0, 1250.0, 2200.0, 3500.0, 5500.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            cd_sluice=None,
            pressure_use_energy=False,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B09_orifice_eg",
            "B09 Pressure Flow - Full Submerged Orifice With Pier (Energy Trigger)",
            "B09_OrEG",
            stem="B09",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=30.0,
            piers=pier4,
            flows=[400.0, 1200.0, 2200.0, 3500.0, 5500.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            pressure_use_energy=True,
            s0=0.0006,
            dn_slope=0.00008,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B09_orifice_ws",
            "B09 Pressure Flow - Full Submerged Orifice With Pier (WSEL Trigger)",
            "B09_OrWS",
            stem="B09",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=30.0,
            piers=pier4,
            flows=[400.0, 1200.0, 2200.0, 3500.0, 5500.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            pressure_use_energy=False,
            s0=0.0006,
            dn_slope=0.00008,
            work_root=work_root,
        ),
    ]


def build_b10(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B10: Pressure and weir flow (level and sagging road, low and high submergence)."""
    pier4 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),)
    # Sagging road: dips over LOB to +8.2 ft and ROB to +8.8 ft, rises to +10.5 ft across bridge.
    sag_deck = (
        (0.0, 40.0, 80.0, 120.0, 140.0, 140.0, 184.0, 184.0, 230.0, 290.0, 350.0, 384.0),
        (11.5, 9.6, 8.2, 9.4, 10.5, 10.5, 10.5, 10.5, 9.5, 8.8, 10.0, 12.0),
        (-5.0, -5.0, -5.0, -5.0, -5.0, 7.5, 7.5, -5.0, -5.0, -5.0, -5.0, -5.0),
    )
    return [
        _build_b_a05_bridge_case(
            "lad_B10_level_free",
            "B10 Pressure and Weir Flow - Level Road, Low Submergence",
            "B10_LvFr",
            stem="B10",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.0,
            flows=[1500.0, 3000.0, 5500.0, 9000.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B10_level_submerged",
            "B10 Pressure and Weir Flow - Level Road, High Submergence",
            "B10_LvSb",
            stem="B10",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.0,
            flows=[1500.0, 3000.0, 5500.0, 9000.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            s0=0.0006,
            dn_slope=0.00008,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B10_sagging_free",
            "B10 Pressure and Weir Flow - Sagging Road With Pier, Low Submergence",
            "B10_SgFr",
            stem="B10",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.5,
            custom_deck=sag_deck,
            piers=pier4,
            flows=[1500.0, 3000.0, 5500.0, 9000.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B10_sagging_submerged",
            "B10 Pressure and Weir Flow - Sagging Road With Pier, High Submergence",
            "B10_SgSb",
            stem="B10",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.5,
            custom_deck=sag_deck,
            piers=pier4,
            flows=[1500.0, 3000.0, 5500.0, 9000.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=False,
            s0=0.0006,
            dn_slope=0.00008,
            work_root=work_root,
        ),
    ]


def build_b11(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B11: High flow by the energy method (deck under water)."""
    pier1 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),)
    piers2 = (
        PierSpec(up_sta=152.0, dn_sta=152.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),
        PierSpec(up_sta=172.0, dn_sta=172.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),
    )
    abut = (
        AbutmentSpec(stations=(100.0, 130.0), elevs=(21.5, 15.0)),
        AbutmentSpec(stations=(204.0, 234.0), elevs=(15.0, 21.5)),
    )
    sag_deck = (
        (0.0, 40.0, 80.0, 120.0, 140.0, 140.0, 184.0, 184.0, 230.0, 290.0, 350.0, 384.0),
        (11.5, 9.6, 8.2, 9.4, 10.5, 10.5, 10.5, 10.5, 9.5, 8.8, 10.0, 12.0),
        (-5.0, -5.0, -5.0, -5.0, -5.0, 7.5, 7.5, -5.0, -5.0, -5.0, -5.0, -5.0),
    )
    return [
        _build_b_a05_bridge_case(
            "lad_B11_level_deck_energy",
            "B11 High Flow Energy Only - Submerged Level Deck",
            "B11_LvEn",
            stem="B11",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.0,
            flows=[500.0, 1500.0, 3500.0, 8000.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=True,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B11_pier_and_abutments_energy",
            "B11 High Flow Energy Only - Two Piers and Sloping Abutments Under Water",
            "B11_PrAb",
            stem="B11",
            open_left=100.0,
            open_right=234.0,
            low_chord_offset=7.5,
            high_chord_offset=10.5,
            piers=piers2,
            abutments=abut,
            flows=[500.0, 1500.0, 3500.0, 7500.0, 14000.0],
            use_energy=True,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            high_flow_energy=True,
            s0=0.0006,
            dn_slope=0.0006,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B11_sagging_deck_energy",
            "B11 High Flow Energy Only - Deeply Submerged Sagging Deck With Pier",
            "B11_SgEn",
            stem="B11",
            open_left=140.0,
            open_right=184.0,
            low_chord_offset=7.5,
            high_chord_offset=10.5,
            custom_deck=sag_deck,
            piers=pier1,
            flows=[500.0, 1500.0, 3500.0, 7500.0, 14000.0],
            use_energy=True,
            low_select=1,
            high_flow_energy=True,
            s0=0.0006,
            dn_slope=0.00015,
            work_root=work_root,
        ),
    ]


def build_b12(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B12: WSPRO contracted-opening low flow across abutment types 1-4, with and without piers."""
    z_br = 10.936
    z_top = round(z_br + 33.0, 4)
    z_toe = round(z_br + 5.0, 4)
    piers2 = (
        PierSpec(up_sta=152.0, dn_sta=152.0, widths=(3.0, 3.0), elevs=(0.0, 45.0)),
        PierSpec(up_sta=172.0, dn_sta=172.0, widths=(3.0, 3.0), elevs=(0.0, 45.0)),
    )
    pier1 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(4.0, 4.0), elevs=(0.0, 45.0)),)
    abut3 = (
        AbutmentSpec(stations=(100.0, 130.0), elevs=(round(z_br + 20.0, 4), z_toe)),
        AbutmentSpec(stations=(204.0, 234.0), elevs=(z_toe, round(z_br + 20.0, 4))),
    )
    flows = [300.0, 650.0, 1100.0, 1600.0, 2100.0]
    return [
        _build_b_a05_bridge_case(
            "lad_B12_wspro_type1_nopier",
            "B12 WSPRO Type 1 Vertical Abutments - No Piers",
            "B12_T1",
            stem="B12",
            open_left=140.0,
            open_right=184.0,
            flows=flows,
            use_energy=True,
            use_wspro=True,
            low_select=3,
            wspro=WsproSpec(
                abutment_type=1,
                top_left=z_top,
                top_right=z_top,
                toe_left=z_toe,
                toe_right=z_toe,
                centroid=162.0,
                piers_continuous=True,
            ),
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B12_wspro_type2_piers",
            "B12 WSPRO Type 2 Sloping Embankment Vertical Abutments - Two Piers",
            "B12_T2P",
            stem="B12",
            open_left=140.0,
            open_right=184.0,
            piers=piers2,
            flows=flows,
            use_energy=True,
            use_wspro=True,
            low_select=3,
            wspro=WsproSpec(
                abutment_type=2,
                slope=2.0,
                top_left=z_top,
                top_right=z_top,
                toe_left=z_toe,
                toe_right=z_toe,
                centroid=162.0,
                piers_continuous=True,
            ),
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B12_wspro_type3_sloping",
            "B12 WSPRO Type 3 Spill-Through Abutments - Pile Bent Pier",
            "B12_T3S",
            stem="B12",
            open_left=100.0,
            open_right=234.0,
            piers=pier1,
            abutments=abut3,
            flows=[900.0, 1250.0, 1600.0, 1950.0, 2300.0],
            use_energy=True,
            use_wspro=True,
            low_select=3,
            wspro=WsproSpec(
                abutment_type=3,
                slope=2.0,
                top_left=round(z_br + 20.0, 4),
                top_right=round(z_br + 20.0, 4),
                toe_left=z_toe,
                toe_right=z_toe,
                centroid=167.0,
                piers_continuous=False,
            ),
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B12_wspro_type4_wingwall",
            "B12 WSPRO Type 4 Wingwalls 45 deg - Two Continuous Piers",
            "B12_T4W",
            stem="B12",
            open_left=140.0,
            open_right=184.0,
            piers=piers2,
            flows=flows,
            use_energy=True,
            use_wspro=True,
            low_select=3,
            wspro=WsproSpec(
                abutment_type=4,
                slope=2.0,
                wing_len=15.0,
                wing_angle=45.0,
                top_left=z_top,
                top_right=z_top,
                toe_left=z_toe,
                toe_right=z_toe,
                centroid=162.0,
                piers_continuous=True,
            ),
            work_root=work_root,
        ),
    ]


def build_b13(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step B13: Skewed bridge (deck skew, pier skew, and combined deck + pier skew).

    Matches HEC-RAS Ch. 5 / Skew Bridge-Culvert Geometry Editor projections:
    - Deck/roadway opening and weir stations scale by cos(theta_deck) around opening center.
    - Pier stations scale by cos(theta_deck) and pier widths project as
      w_eff = w * cos(theta_pier) + L_deck * sin(theta_pier).
    """
    cos20 = math.cos(math.radians(20.0))
    cos30 = math.cos(math.radians(30.0))

    # Case 1: 20 deg deck skew, raw opening [140, 184] centered at 162
    c1 = 162.0
    ol1 = round(c1 + (140.0 - c1) * cos20, 4)
    or1 = round(c1 + (184.0 - c1) * cos20, 4)

    # Case 2: 30 deg deck skew, sagging road with valley tie-ins (low flow + pressure + weir)
    raw_x2 = (0.0, 20.0, 60.0, 100.0, 137.0, 137.0, 187.0, 187.0, 230.0, 290.0, 364.0, 384.0)
    raw_hi2 = (25.0, 12.0, 9.0, 9.8, 10.5, 10.5, 10.5, 10.5, 9.6, 8.8, 12.0, 25.0)
    raw_lo2 = (-5.0, -5.0, -5.0, -5.0, -5.0, 7.5, 7.5, -5.0, -5.0, -5.0, -5.0, -5.0)
    sk_x2 = [0.0] + [round(c1 + (x - c1) * cos30, 4) for x in raw_x2] + [384.0]
    sk_hi2 = [raw_hi2[0]] + list(raw_hi2) + [raw_hi2[-1]]
    sk_lo2 = [raw_lo2[0]] + list(raw_lo2) + [raw_lo2[-1]]
    ol2 = round(c1 + (137.0 - c1) * cos30, 4)
    or2 = round(c1 + (187.0 - c1) * cos30, 4)

    # Case 3: 15 deg pier skew on a 3 ft pier through a 20 ft deck (w_eff = 3*cos15 + 20*sin15)
    w_eff3 = round(3.0 * math.cos(math.radians(15.0)) + 20.0 * math.sin(math.radians(15.0)), 4)
    pier3 = (PierSpec(up_sta=162.0, dn_sta=162.0, widths=(w_eff3, w_eff3), elevs=(0.0, 45.0), skew=15.0),)

    # Case 4: Combined 20 deg deck skew (raw [134, 190]) + two 10 deg skewed piers (raw w=2.5, L=24)
    ol4 = round(c1 + (134.0 - c1) * cos20, 4)
    or4 = round(c1 + (190.0 - c1) * cos20, 4)
    p4_l = round(c1 + (152.0 - c1) * cos20, 4)
    p4_r = round(c1 + (172.0 - c1) * cos20, 4)
    w_eff4 = round(2.5 * math.cos(math.radians(10.0)) + 24.0 * math.sin(math.radians(10.0)), 4)
    piers4 = (
        PierSpec(up_sta=p4_l, dn_sta=p4_l, widths=(w_eff4, w_eff4), elevs=(0.0, 45.0), skew=10.0),
        PierSpec(up_sta=p4_r, dn_sta=p4_r, widths=(w_eff4, w_eff4), elevs=(0.0, 45.0), skew=10.0),
    )

    return [
        _build_b_a05_bridge_case(
            "lad_B13_deck_skew_20_energy",
            "B13 Skewed Bridge - 20 deg Deck Skew, Low Flow Energy",
            "B13_Dk20",
            stem="B13",
            open_left=ol1,
            open_right=or1,
            deck_skew=20.0,
            flows=[300.0, 1000.0, 2500.0, 5000.0, 8000.0],
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B13_deck_skew_30_highflow",
            "B13 Skewed Bridge - 30 deg Deck Skew, Pressure and Weir Overtopping",
            "B13_Dk30",
            stem="B13",
            open_left=ol2,
            open_right=or2,
            deck_skew=30.0,
            custom_deck=(tuple(sk_x2), tuple(sk_hi2), tuple(sk_lo2)),
            flows=[1500.0, 3000.0, 5500.0, 9000.0, 14000.0],
            high_flow_energy=False,
            cd_sluice=None,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B13_pier_skew_15_momentum",
            "B13 Skewed Bridge - 15 deg Pier Skew, Momentum and Energy",
            "B13_Pr15",
            stem="B13",
            open_left=140.0,
            open_right=184.0,
            deck_dist=30.0,
            deck_width=20.0,
            piers=pier3,
            flows=[300.0, 1000.0, 2500.0, 5000.0, 8000.0],
            use_energy=True,
            use_momentum=True,
            low_select=0,
            cd_pier=2.0,
            work_root=work_root,
        ),
        _build_b_a05_bridge_case(
            "lad_B13_combined_skew",
            "B13 Skewed Bridge - Combined 20 deg Deck and 10 deg Pier Skew",
            "B13_Comb",
            stem="B13",
            open_left=ol4,
            open_right=or4,
            deck_dist=28.0,
            deck_width=24.0,
            deck_skew=20.0,
            piers=piers4,
            flows=[300.0, 1000.0, 2500.0, 5000.0, 8500.0],
            use_energy=True,
            use_momentum=True,
            use_yarnell=True,
            low_select=0,
            cd_pier=2.0,
            yarnell_k=1.25,
            work_root=work_root,
        ),
    ]


def _build_c_culvert_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    stem: str,
    groups: Sequence[CulvertGroupSpec],
    flows: Sequence[float],
    deck_dist: float = 10.0,
    deck_width: float = 40.0,
    bridge_span_len: float = 80.0,
    crest_offset: float = 30.0,
    custom_deck_high: tuple[tuple[float, ...], tuple[float, ...]] | None = None,
    weir_coeff: float = 2.6,
    s0: float = 0.0005,
    z_down: float = 10.0,
    dn_type: int = 3,
    dn_val: float = 0.0005,
    n_ch: float = 0.032,
    open_left: float = 156.0,
    open_right: float = 168.0,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build a Stage C culvert model on the 10-section A05 compound channel with crossing at RM 1560."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    river = "CulvChan"
    reach = "Main"

    reach_lengths = [
        (440.0, 400.0, 360.0),
        (430.0, 400.0, 370.0),
        (220.0, 200.0, 180.0),
        (bridge_span_len, bridge_span_len, bridge_span_len),  # k=3 (Sec 3 -> Sec 2 across culvert)
        (260.0, 250.0, 240.0),
        (340.0, 320.0, 300.0),
        (300.0, 320.0, 340.0),
        (310.0, 310.0, 310.0),
        (330.0, 320.0, 310.0),
        (0.0, 0.0, 0.0),
    ]
    n_sec = len(reach_lengths)
    ch_dists = [0.0] * n_sec
    inverts = [z_down] * n_sec
    for k in range(n_sec - 2, -1, -1):
        l_ch = reach_lengths[k][1]
        ch_dists[k] = ch_dists[k + 1] + l_ch
        inverts[k] = inverts[k + 1] + s0 * l_ch

    z_br = round(0.5 * (inverts[3] + inverts[4]), 4)
    x_end = 384.0
    if custom_deck_high is not None:
        deck_x = custom_deck_high[0]
        deck_high = tuple(round(z_br + dh, 4) for dh in custom_deck_high[1])
    else:
        z_hi = round(z_br + crest_offset, 4)
        deck_x = (0.0, 120.0, 140.0, 184.0, 204.0, x_end)
        deck_high = (z_hi, z_hi, z_hi, z_hi, z_hi, z_hi)
    ineff_trig = round(min(deck_high) - 0.5, 4)

    sections: list[CrossSection] = []
    for k in range(n_sec):
        z0 = round(inverts[k], 4)
        pts, banks = asymmetric_compound_section(
            z0,
            bottom_width=24.0,
            ch_side_slope=2.0,
            left_bank_height=5.0,
            right_bank_height=5.0,
            lob_width=120.0,
            rob_width=180.0,
            lob_rise=1.5,
            rob_rise=2.0,
            wall_run=20.0,
            total_depth=60.0,
        )
        ec = (0.5, 0.3) if k in (2, 3, 4) else (0.3, 0.1)
        ineff: tuple[IneffectiveArea, ...] = ()
        if k in (3, 4):
            ineff = (
                IneffectiveArea(left_sta=None, right_sta=open_left, elev=ineff_trig, permanent=False),
                IneffectiveArea(left_sta=open_right, right_sta=None, elev=ineff_trig, permanent=False),
            )
        sections.append(
            CrossSection(
                rm=f"{int(round(ch_dists[k]))}",
                lengths=reach_lengths[k],
                sta_elev=pts,
                mann=[(0.0, 0.080), (banks[0], n_ch), (banks[1], 0.060)],
                banks=banks,
                exp_contr=ec,
                ineff=ineff,
            )
        )

    # Offset culvert inverts relative to z_br
    resolved_groups = tuple(
        CulvertGroupSpec(
            hec_shape=g.hec_shape,
            rise=g.rise,
            span=g.span,
            length=g.length,
            roughness_n=g.roughness_n,
            ke=g.ke,
            kexit=g.kexit,
            chart=g.chart,
            scale=g.scale,
            z_up=round(z_br + g.z_up, 4),
            z_down=round(z_br + g.z_down, 4),
            barrel_stations=g.barrel_stations,
            name=g.name,
            depth_blocked=g.depth_blocked,
            dist_to_us=g.dist_to_us,
            n_bottom=g.n_bottom,
            depth_bottom_n=g.depth_bottom_n,
        )
        for g in groups
    )
    crossing = CulvertCrossingSpec(
        rm=f"{int(round(0.5 * (ch_dists[3] + ch_dists[4])))}",
        distance=deck_dist,
        width=deck_width,
        deck_x=deck_x,
        deck_high=deck_high,
        groups=resolved_groups,
        weir_coeff=weir_coeff,
    )

    profile_names = [f"P{i + 1}" for i in range(len(flows))]
    boundaries = [BoundarySpec(up_type=0, dn_type=dn_type, dn_val=dn_val) for _ in flows]

    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(project_dir / f"{stem}.g01", title, river, reach, sections, culverts={3: crossing})
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        [(sections[0].rm, flows)],
        boundaries,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id)
    for stale in (project_dir / f"{stem}.g01.hdf", project_dir / f"{stem}.p01.hdf"):
        if stale.exists():
            stale.unlink()
    return project_dir


def build_c01(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C01: One circular pipe, outlet control (partly full, submerged full, and CMP)."""
    return [
        _build_c_culvert_case(
            "lad_C01_circ_outlet_partly_full",
            "C01 Circular Pipe Outlet Control - Partly Full (Concrete D=6 ft)",
            "C01_PF",
            stem="C01",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=6.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 80.0, 130.0, 190.0, 260.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=14.0,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C01_circ_outlet_full",
            "C01 Circular Pipe Outlet Control - Submerged Full (Concrete D=5 ft)",
            "C01_Full",
            stem="C01",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=80.0,
                    roughness_n=0.015,
                    ke=0.2,
                    kexit=1.0,
                    chart=1,
                    scale=2,
                    z_up=0.08,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[60.0, 120.0, 180.0, 240.0, 320.0],
            deck_dist=10.0,
            deck_width=80.0,
            bridge_span_len=100.0,
            s0=0.0004,
            dn_type=1,
            dn_val=17.5,
            open_left=149.5,
            open_right=174.5,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C01_circ_outlet_cmp",
            "C01 Circular Pipe Outlet Control - High-Friction CMP (D=6 ft)",
            "C01_CMP",
            stem="C01",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=6.0,
                    span=6.0,
                    length=70.0,
                    roughness_n=0.024,
                    ke=0.9,
                    kexit=1.0,
                    chart=2,
                    scale=3,
                    z_up=0.14,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 90.0, 150.0, 220.0, 300.0],
            deck_dist=10.0,
            deck_width=70.0,
            bridge_span_len=90.0,
            s0=0.0005,
            dn_type=1,
            dn_val=15.5,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
    ]


def build_c02(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C02: One circular pipe, inlet control (low unsubmerged and high submerged headwater)."""
    return [
        _build_c_culvert_case(
            "lad_C02_circ_inlet_conc_sq",
            "C02 Circular Pipe Inlet Control - Concrete Square Edge (Chart 1 Scale 1)",
            "C02_Sq",
            stem="C02",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=1.8,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[30.0, 75.0, 130.0, 200.0, 290.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.002,
            dn_type=3,
            dn_val=0.002,
            open_left=149.5,
            open_right=174.5,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C02_circ_inlet_conc_groove",
            "C02 Circular Pipe Inlet Control - Concrete Groove End (Chart 1 Scale 2)",
            "C02_Grv",
            stem="C02",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.2,
                    kexit=1.0,
                    chart=1,
                    scale=2,
                    z_up=1.8,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[35.0, 85.0, 145.0, 215.0, 310.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.002,
            dn_type=3,
            dn_val=0.002,
            open_left=149.5,
            open_right=174.5,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C02_circ_inlet_cmp_proj",
            "C02 Circular Pipe Inlet Control - CMP Projecting (Chart 2 Scale 3)",
            "C02_CMP",
            stem="C02",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=6.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.024,
                    ke=0.9,
                    kexit=1.0,
                    chart=2,
                    scale=3,
                    z_up=2.4,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[45.0, 110.0, 200.0, 310.0, 440.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.002,
            dn_type=3,
            dn_val=0.002,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
    ]


def build_c03(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C03: Box culvert (inlet and outlet control, two entrance types)."""
    return [
        _build_c_culvert_case(
            "lad_C03_box_outlet",
            "C03 Box Culvert - Outlet Control (8x5 ft Concrete Box, Chart 8 Scale 1)",
            "C03_Out",
            stem="C03",
            groups=(
                CulvertGroupSpec(
                    hec_shape=2,
                    rise=5.0,
                    span=8.0,
                    length=70.0,
                    roughness_n=0.013,
                    ke=0.4,
                    kexit=1.0,
                    chart=8,
                    scale=1,
                    z_up=0.07,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[80.0, 180.0, 300.0, 450.0, 620.0],
            deck_dist=10.0,
            deck_width=70.0,
            bridge_span_len=90.0,
            s0=0.0004,
            dn_type=1,
            dn_val=16.5,
            open_left=148.0,
            open_right=176.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C03_box_inlet_wingwall",
            "C03 Box Culvert - Inlet Control Flared Wingwalls (6x4 ft, Chart 8 Scale 2)",
            "C03_Wng",
            stem="C03",
            groups=(
                CulvertGroupSpec(
                    hec_shape=2,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=8,
                    scale=2,
                    z_up=1.8,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 100.0, 180.0, 280.0, 400.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.002,
            dn_type=3,
            dn_val=0.002,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C03_box_inlet_bevel",
            "C03 Box Culvert - Inlet Control Beveled Top Form 2 (6x4 ft, Chart 9 Scale 1)",
            "C03_Bev",
            stem="C03",
            groups=(
                CulvertGroupSpec(
                    hec_shape=2,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.2,
                    kexit=1.0,
                    chart=9,
                    scale=1,
                    z_up=1.8,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 100.0, 180.0, 280.0, 400.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.002,
            dn_type=3,
            dn_val=0.002,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
    ]


def build_c04(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C04: Several barrels and sizes — flow divided between them."""
    return [
        _build_c_culvert_case(
            "lad_C04_twin_circular",
            "C04 Twin Identical Circular Barrels (2x 5 ft Concrete)",
            "C04_Twin",
            stem="C04",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((157.0, 157.0), (167.0, 167.0)),
                    name="Culv #1",
                    dist_to_us=10.0,
                ),
            ),
            flows=[100.0, 200.0, 320.0, 440.0, 560.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=15.0,
            open_left=144.5,
            open_right=179.5,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C04_mixed_circ_and_box",
            "C04 Mixed Culvert Groups - 5 ft Circular + Perched 6x4 ft Box",
            "C04_Mix",
            stem="C04",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((155.0, 155.0),),
                    name="Culv #1",
                    dist_to_us=10.0,
                ),
                CulvertGroupSpec(
                    hec_shape=2,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.015,
                    ke=0.4,
                    kexit=1.0,
                    chart=8,
                    scale=1,
                    z_up=0.56,
                    z_down=0.50,
                    barrel_stations=((168.0, 168.0),),
                    name="Culv #2",
                    dist_to_us=10.0,
                ),
            ),
            flows=[60.0, 140.0, 250.0, 380.0, 520.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=14.5,
            open_left=142.5,
            open_right=181.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C04_triple_mixed_sizes",
            "C04 Multi-Barrel Mixed Sizes - 2x 4 ft + 1x 6 ft Circular",
            "C04_3Mix",
            stem="C04",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=4.0,
                    span=4.0,
                    length=70.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.07,
                    z_down=0.0,
                    barrel_stations=((154.0, 154.0), (160.0, 160.0)),
                    name="Culv #1",
                    dist_to_us=10.0,
                ),
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=6.0,
                    span=6.0,
                    length=70.0,
                    roughness_n=0.024,
                    ke=0.9,
                    kexit=1.0,
                    chart=2,
                    scale=3,
                    z_up=0.07,
                    z_down=0.0,
                    barrel_stations=((169.0, 169.0),),
                    name="Culv #2",
                    dist_to_us=10.0,
                ),
            ),
            flows=[100.0, 220.0, 360.0, 500.0, 640.0],
            deck_dist=10.0,
            deck_width=70.0,
            bridge_span_len=90.0,
            s0=0.0004,
            dn_type=1,
            dn_val=15.0,
            open_left=142.0,
            open_right=182.0,
            work_root=work_root,
        ),
    ]


def build_c05(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C05: Road overtopping — culvert and weir flow together (level, sagging, submerged)."""
    return [
        _build_c_culvert_case(
            "lad_C05_level_road_free",
            "C05 Road Overtopping - Level Road Free Weir (5 ft Circular)",
            "C05_LvlF",
            stem="C05",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[150.0, 350.0, 700.0, 1200.0, 1800.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            crest_offset=8.0,
            weir_coeff=2.6,
            s0=0.0008,
            dn_type=3,
            dn_val=0.0008,
            open_left=149.5,
            open_right=174.5,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C05_sag_road_free",
            "C05 Road Overtopping - Sagging Road Profile Free Weir (6x4 ft Box)",
            "C05_SagF",
            stem="C05",
            groups=(
                CulvertGroupSpec(
                    hec_shape=2,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=8,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[120.0, 320.0, 680.0, 1150.0, 1750.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            custom_deck_high=(
                (0.0, 60.0, 120.0, 150.0, 174.0, 210.0, 300.0, 384.0),
                (11.0, 9.5, 8.2, 7.0, 7.0, 8.4, 9.8, 11.5),
            ),
            weir_coeff=2.6,
            s0=0.0008,
            dn_type=3,
            dn_val=0.0008,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C05_level_road_submerged",
            "C05 Road Overtopping - Level Road Submerged Weir (5 ft Circular)",
            "C05_SubW",
            stem="C05",
            groups=(
                CulvertGroupSpec(
                    hec_shape=1,
                    rise=5.0,
                    span=5.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=1,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[150.0, 400.0, 800.0, 1300.0, 1900.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            crest_offset=7.5,
            weir_coeff=2.6,
            s0=0.0004,
            dn_type=1,
            dn_val=19.2,
            open_left=149.5,
            open_right=174.5,
            work_root=work_root,
        ),
    ]


def build_c06(work_root: Path = WORK_ROOT) -> list[Path]:
    """Step C06: Other shapes — ellipse, pipe arch, and arch."""
    return [
        _build_c_culvert_case(
            "lad_C06_ellipse_concrete",
            "C06 Horizontal Ellipse Concrete (4x6 ft, Chart 29 Scale 1)",
            "C06_Ell",
            stem="C06",
            groups=(
                CulvertGroupSpec(
                    hec_shape=4,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.013,
                    ke=0.5,
                    kexit=1.0,
                    chart=29,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[50.0, 110.0, 180.0, 250.0, 330.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=15.0,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C06_pipe_arch_cmp",
            "C06 Corrugated Metal Pipe Arch (4x5.68 ft, Chart 34 Scale 1)",
            "C06_PAr",
            stem="C06",
            groups=(
                CulvertGroupSpec(
                    hec_shape=3,
                    rise=4.0,
                    span=5.68,
                    length=60.0,
                    roughness_n=0.024,
                    ke=0.5,
                    kexit=1.0,
                    chart=34,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 90.0, 150.0, 210.0, 280.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=15.0,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
        _build_c_culvert_case(
            "lad_C06_arch_cmp",
            "C06 Corrugated Metal Arch (4x6 ft, Chart 41 Scale 1)",
            "C06_Arc",
            stem="C06",
            groups=(
                CulvertGroupSpec(
                    hec_shape=5,
                    rise=4.0,
                    span=6.0,
                    length=60.0,
                    roughness_n=0.024,
                    ke=0.5,
                    kexit=1.0,
                    chart=41,
                    scale=1,
                    z_up=0.06,
                    z_down=0.0,
                    barrel_stations=((162.0, 162.0),),
                    dist_to_us=10.0,
                ),
            ),
            flows=[40.0, 90.0, 150.0, 210.0, 280.0],
            deck_dist=10.0,
            deck_width=60.0,
            bridge_span_len=80.0,
            s0=0.0004,
            dn_type=1,
            dn_val=15.0,
            open_left=149.0,
            open_right=175.0,
            work_root=work_root,
        ),
    ]


def _build_d_inline_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    stem: str,
    inline_weir: InlineWeirSpec,
    flows: Sequence[float],
    dn_type: int,
    dn_val: float | Sequence[float],
    s0: float = 0.0005,
    z_down: float = 10.0,
    gate_openings: Sequence[tuple[str, str, Sequence[tuple[float, int]]]] | None = None,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build a Stage D inline structure model on a clean trapezoidal channel."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    river = "WeirChan"
    reach = "Main"
    stations = [2600.0, 2200.0, 1800.0, 1600.0, 1520.0, 1400.0, 1100.0, 800.0, 400.0, 0.0]
    sections: list[CrossSection] = []
    for idx, rm_val in enumerate(stations):
        dx = stations[idx] - stations[idx + 1] if idx + 1 < len(stations) else 0.0
        z = round(z_down + s0 * rm_val, 4)
        pts = trapezoid_section(z, bottom_width=40.0, side_slope=2.0, depth=40.0)
        sections.append(
            CrossSection(
                rm=f"{int(round(rm_val))}",
                lengths=(dx, dx, dx),
                sta_elev=pts,
                mann=[(0.0, 0.030), (80.0, 0.030), (120.0, 0.030)],
                banks=(80.0, 120.0),
                exp_contr=(0.3, 0.1),
            )
        )
    profile_names = [f"PF {i}" for i in range(1, len(flows) + 1)]
    dn_vals = [dn_val] * len(flows) if isinstance(dn_val, (int, float)) else list(dn_val)
    bcs = [BoundarySpec(dn_type=dn_type, dn_val=v) for v in dn_vals]
    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(
        project_dir / f"{stem}.g01",
        title,
        river,
        reach,
        sections,
        inline_weirs={3: inline_weir},
    )
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        flow_changes=[(f"{int(round(stations[0]))}", flows)],
        boundaries=bcs,
        gate_openings=gate_openings,
    )
    write_plan(project_dir / f"{stem}.p01", title, short_id)
    return project_dir


def build_d01(work_root: Path = WORK_ROOT) -> list[Path]:
    """D01: Inline weir — broad-crested and ogee, free and submerged."""
    flows = [150.0, 400.0, 800.0, 1400.0, 2200.0]
    # At RM 1600, bed z = 10.0 + 0.0005 * 1600 = 10.80 ft; crest at 19.80 ft (P = 9.0 ft)
    return [
        _build_d_inline_case(
            "lad_D01_broad_free",
            "D01 Broad-Crested Inline Weir, Free Flow",
            "D01_BrFr",
            stem="D01",
            inline_weir=InlineWeirSpec(
                rm="1560",
                distance=20.0,
                width=40.0,
                weir_coeff=2.6,
                crest_x=(0.0, 200.0),
                crest_y=(19.80, 19.80),
                is_ogee=False,
                description="Broad-crested level weir (free)",
            ),
            flows=flows,
            dn_type=3,
            dn_val=0.0005,
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D01_broad_submerged",
            "D01 Broad-Crested Notched Inline Weir, Submerged",
            "D01_BrSb",
            stem="D01",
            inline_weir=InlineWeirSpec(
                rm="1560",
                distance=20.0,
                width=40.0,
                weir_coeff=2.6,
                crest_x=(0.0, 50.0, 54.0, 146.0, 150.0, 200.0),
                crest_y=(23.80, 23.80, 19.80, 19.80, 23.80, 23.80),
                is_ogee=False,
                description="Broad-crested notched weir (submerged)",
            ),
            flows=flows,
            dn_type=1,
            dn_val=21.50,
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D01_ogee_free",
            "D01 Ogee Spillway Inline Weir, Free Flow",
            "D01_OgFr",
            stem="D01",
            inline_weir=InlineWeirSpec(
                rm="1560",
                distance=20.0,
                width=40.0,
                weir_coeff=3.90,
                crest_x=(0.0, 200.0),
                crest_y=(19.80, 19.80),
                is_ogee=True,
                spill_height=9.0,
                design_head=3.5,
                description="Ogee spillway level weir (free)",
            ),
            flows=flows,
            dn_type=3,
            dn_val=0.0005,
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D01_ogee_submerged",
            "D01 Ogee Spillway Inline Weir, Submerged",
            "D01_OgSb",
            stem="D01",
            inline_weir=InlineWeirSpec(
                rm="1560",
                distance=20.0,
                width=40.0,
                weir_coeff=3.90,
                crest_x=(0.0, 200.0),
                crest_y=(19.80, 19.80),
                is_ogee=True,
                spill_height=9.0,
                design_head=3.5,
                description="Ogee spillway level weir (submerged)",
            ),
            flows=flows,
            dn_type=1,
            dn_val=21.50,
            work_root=work_root,
        ),
    ]


def build_d02(work_root: Path = WORK_ROOT) -> list[Path]:
    """D02: Inline gates — sluice and radial, free/partly/fully submerged, single & multiple openings."""
    g_sluice = InlineGateSpec(
        name="Sluice1", width=20.0, height=12.0, invert=15.0,
        gate_coeff=0.60, exp_trunnion=0.0, exp_opening=1.0, exp_head=0.5,
        gate_type=0, weir_coeff=2.60, is_ogee=False, spill_height=0.0, design_head=0.0,
        stations=(100.0,), trunnion_height=0.0, orifice_coeff=0.80,
    )
    g_radial = InlineGateSpec(
        name="Radial1", width=20.0, height=12.0, invert=15.0,
        gate_coeff=0.80, exp_trunnion=0.16, exp_opening=0.72, exp_head=0.62,
        gate_type=1, weir_coeff=3.76, is_ogee=True, spill_height=10.0, design_head=10.0,
        stations=(100.0,), trunnion_height=10.0, orifice_coeff=0.80,
    )
    g_multi_sl = InlineGateSpec(
        name="SluiceGrp", width=12.0, height=10.0, invert=15.0,
        gate_coeff=0.60, exp_trunnion=0.0, exp_opening=1.0, exp_head=0.5,
        gate_type=0, weir_coeff=2.60, is_ogee=False, spill_height=0.0, design_head=0.0,
        stations=(82.0, 96.0), trunnion_height=0.0, orifice_coeff=0.80,
    )
    g_multi_rd = InlineGateSpec(
        name="RadialGrp", width=10.0, height=10.0, invert=15.0,
        gate_coeff=0.80, exp_trunnion=0.16, exp_opening=0.72, exp_head=0.62,
        gate_type=1, weir_coeff=3.76, is_ogee=True, spill_height=10.0, design_head=10.0,
        stations=(110.0, 122.0, 134.0), trunnion_height=10.0, orifice_coeff=0.80,
    )
    g_combo = InlineGateSpec(
        name="BayGates", width=12.0, height=8.0, invert=14.0,
        gate_coeff=0.60, exp_trunnion=0.0, exp_opening=1.0, exp_head=0.5,
        gate_type=0, weir_coeff=2.60, is_ogee=False, spill_height=0.0, design_head=0.0,
        stations=(90.0, 110.0), trunnion_height=0.0, orifice_coeff=0.80,
    )
    return [
        _build_d_inline_case(
            "lad_D02_sluice_single",
            "D02 Single Sluice Gate, Free / Partial / Full Submergence",
            "D02_Sl1",
            stem="D02",
            inline_weir=InlineWeirSpec(
                rm="1560", distance=20.0, width=40.0, weir_coeff=2.6,
                crest_x=(0.0, 200.0), crest_y=(38.0, 38.0), gates=(g_sluice,),
                description="Single sluice gate",
            ),
            flows=[350.0, 650.0, 950.0, 950.0, 950.0],
            dn_type=1,
            dn_val=[14.0, 14.0, 14.0, 21.8, 25.0],
            gate_openings=[("1560", "Sluice1", [(6.0, 1), (3.8, 1), (3.0, 1), (3.0, 1), (4.5, 1)])],
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D02_radial_single",
            "D02 Single Radial Gate (Ogee Sill), Free / Partial / Full Submergence",
            "D02_Rd1",
            stem="D02",
            inline_weir=InlineWeirSpec(
                rm="1560", distance=20.0, width=40.0, weir_coeff=2.6,
                crest_x=(0.0, 200.0), crest_y=(38.0, 38.0), gates=(g_radial,),
                description="Single radial gate on ogee sill",
            ),
            flows=[400.0, 800.0, 1200.0, 1200.0, 1200.0],
            dn_type=1,
            dn_val=[14.0, 14.0, 14.0, 20.5, 24.0],
            gate_openings=[("1560", "Radial1", [(8.0, 1), (4.8, 1), (4.0, 1), (4.0, 1), (6.0, 1)])],
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D02_multi_openings",
            "D02 Multi-Group Sluice + Radial Gates, Varying Openings",
            "D02_Mlt",
            stem="D02",
            inline_weir=InlineWeirSpec(
                rm="1560", distance=20.0, width=40.0, weir_coeff=2.6,
                crest_x=(0.0, 200.0), crest_y=(38.0, 38.0), gates=(g_multi_sl, g_multi_rd),
                description="Multi-group sluice + radial gates",
            ),
            flows=[600.0, 1100.0, 1700.0, 2200.0, 2200.0],
            dn_type=1,
            dn_val=[14.0, 14.0, 14.0, 20.5, 23.0],
            gate_openings=[
                ("1560", "SluiceGrp", [(3.0, 1), (3.0, 2), (4.0, 2), (4.0, 2), (5.0, 2)]),
                ("1560", "RadialGrp", [(3.0, 2), (3.0, 2), (4.0, 3), (4.0, 3), (5.0, 3)]),
            ],
            work_root=work_root,
        ),
        _build_d_inline_case(
            "lad_D02_gates_and_weir",
            "D02 Sluice Gates + Overtopping Broad-Crested Weir",
            "D02_GW",
            stem="D02",
            inline_weir=InlineWeirSpec(
                rm="1560", distance=20.0, width=40.0, weir_coeff=2.6,
                crest_x=(0.0, 200.0), crest_y=(21.5, 21.5), gates=(g_combo,),
                description="Sluice gates with broad-crested weir overtopping",
            ),
            flows=[400.0, 800.0, 1400.0, 2200.0, 3000.0],
            dn_type=3,
            dn_val=0.0005,
            gate_openings=[("1560", "BayGates", [(2.5, 2)] * 5)],
            work_root=work_root,
        ),
    ]


def _build_d_lateral_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    stem: str,
    lateral_weir: LateralWeirSpec,
    flows: Sequence[float],
    dn_type: int = 3,
    dn_val: float = 0.0006,
    s0: float = 0.0006,
    z_down: float = 10.0,
    bottom_width: float = 25.0,
    side_slope: float = 1.5,
    mann_n: float = 0.028,
    length_ratios: tuple[float, float, float] = (1.0, 1.0, 1.0),
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build a Stage D lateral weir model with split-flow optimization."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    river = "LatChan"
    reach = "Main"
    stations = [2400.0, 2000.0, 1600.0, 1400.0, 1200.0, 1000.0, 600.0, 200.0, 0.0]
    depth = 35.0
    lb = side_slope * depth
    rb = lb + bottom_width
    sections: list[CrossSection] = []
    for idx, rm_val in enumerate(stations):
        dx = stations[idx] - stations[idx + 1] if idx + 1 < len(stations) else 0.0
        z = round(z_down + s0 * rm_val, 4)
        pts = trapezoid_section(z, bottom_width=bottom_width, side_slope=side_slope, depth=depth)
        sections.append(
            CrossSection(
                rm=f"{int(round(rm_val))}",
                lengths=(round(dx * length_ratios[0], 3), round(dx * length_ratios[1], 3), round(dx * length_ratios[2], 3)),
                sta_elev=pts,
                mann=[(0.0, mann_n), (lb, mann_n), (rb, mann_n)],
                banks=(lb, rb),
                exp_contr=(0.3, 0.1),
            )
        )
    profile_names = [f"PF {i}" for i in range(1, len(flows) + 1)]
    bcs = [BoundarySpec(dn_type=dn_type, dn_val=dn_val) for _ in flows]
    write_prj(project_dir / f"{stem}.prj", title)
    write_geometry(
        project_dir / f"{stem}.g01",
        title,
        river,
        reach,
        sections,
        lateral_weirs={2: lateral_weir},
    )
    write_flow(
        project_dir / f"{stem}.f01",
        title,
        river,
        reach,
        profile_names,
        flow_changes=[(f"{int(round(stations[0]))}", flows)],
        boundaries=bcs,
    )
    write_plan(
        project_dir / f"{stem}.p01",
        title,
        short_id,
        split_flow_tol=0.002,
        split_flow_ratio=0.0005,
        optimized_weirs=[(river, reach, lateral_weir.rm)],
    )
    return project_dir


def build_d03(work_root: Path = WORK_ROOT) -> list[Path]:
    """D03: Lateral weir — water level and energy as the head; flow leaving the river."""
    return [
        _build_d_lateral_case(
            "lad_D03_ws_head",
            "D03 Lateral Weir, Water Surface Head (Right Bank)",
            "D03_WS",
            stem="D03",
            lateral_weir=LateralWeirSpec(
                rm="1500", distance=20.0, weir_coeff=2.0,
                crest_x=(0.0, 150.0), crest_y=(19.2, 19.2),
                pos=3, use_energy=False, description="Level lateral weir (WS head)",
            ),
            flows=[900.0, 1500.0, 2100.0, 2700.0, 3400.0],
            work_root=work_root,
        ),
        _build_d_lateral_case(
            "lad_D03_eg_head",
            "D03 Lateral Weir, Energy Grade Head (Right Bank)",
            "D03_EG",
            stem="D03",
            lateral_weir=LateralWeirSpec(
                rm="1500", distance=20.0, weir_coeff=2.0,
                crest_x=(0.0, 150.0), crest_y=(19.2, 19.2),
                pos=3, use_energy=True, description="Level lateral weir (EG head)",
            ),
            flows=[900.0, 1500.0, 2100.0, 2700.0, 3400.0],
            work_root=work_root,
        ),
        _build_d_lateral_case(
            "lad_D03_multi_xs_sloping",
            "D03 Multi-Section Sloping/Notched Lateral Weir (WS Head)",
            "D03_Slp",
            stem="D03",
            lateral_weir=LateralWeirSpec(
                rm="1500", distance=30.0, weir_coeff=2.0,
                crest_x=(0.0, 120.0, 260.0, 420.0, 500.0),
                crest_y=(20.8, 19.6, 19.0, 19.4, 20.8),
                pos=3, use_energy=False, description="Multi-XS sloping lateral weir",
            ),
            flows=[900.0, 1500.0, 2100.0, 2700.0, 3400.0],
            work_root=work_root,
        ),
        _build_d_lateral_case(
            "lad_D03_left_unequal_lengths",
            "D03 Left-Bank Lateral Weir with Unequal L/Ch/R Lengths (EG Head)",
            "D03_Lft",
            stem="D03",
            lateral_weir=LateralWeirSpec(
                rm="1500", distance=40.0, weir_coeff=2.2,
                crest_x=(0.0, 220.0, 400.0),
                crest_y=(20.6, 20.0, 19.8),
                pos=0, use_energy=True, description="Left-bank lateral weir (unequal L/Ch/R)",
            ),
            flows=[900.0, 1500.0, 2100.0, 2700.0, 3400.0],
            length_ratios=(1.3, 1.0, 0.8),
            work_root=work_root,
        ),
    ]


def _format_sections_lines(sections: Sequence[CrossSection]) -> list[str]:
    """Format cross-section lines for a reach."""
    lines: list[str] = []
    for xs in sections:
        l_len, ch_len, r_len = xs.lengths
        lines.append(
            f"Type RM Length L Ch R = 1 ,{xs.rm:<8s},{l_len:g},{ch_len:g},{r_len:g}"
        )
        if xs.description:
            lines.extend(["BEGIN DESCRIPTION:", xs.description, "END DESCRIPTION:"])
        flat_se = [v for pair in xs.sta_elev for v in pair]
        lines.append(f"#Sta/Elev= {len(xs.sta_elev)} ")
        lines.extend(format_fixed8_lines(flat_se, per_line=10))
        flat_mann = [v for sta, n in xs.mann for v in (sta, n, 0.0)]
        horiz_flag = -1 if xs.horiz_n else 0
        lines.append(f"#Mann= {len(xs.mann)} ,{horiz_flag:2d} , 0 ")
        lines.extend(format_fixed8_lines(flat_mann, per_line=9))
        lines.append(f"Bank Sta={xs.banks[0]:g},{xs.banks[1]:g}")
        lines.append("XS Rating Curve= 0 ,0")
        lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        lines.append("")
    return lines


def _build_e_junction_case(
    folder_name: str,
    title: str,
    short_id: str,
    *,
    stem: str,
    momentum: bool,
    main_flows: Sequence[float],
    trib_flows: Sequence[float],
    main_width: float = 30.0,
    trib_width: float = 30.0,
    lower_width: float = 50.0,
    main_junc_len: float = 100.0,
    trib_junc_len: float = 100.0,
    trib_angle: float = 0.0,
    s0: float = 0.0006,
    dn_type: int = 3,
    dn_val: float = 0.0006,
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build a Stage E 2-in-1-out junction model (Energy or Momentum method)."""
    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    main_riv, up_rch, dn_rch = "MainRiv", "Upper", "Lower"
    trib_riv, trib_rch = "TribRiv", "Trib"
    jname = "Conf1"
    depth = 35.0
    ss = 2.0

    def make_reach(rms: Sequence[float], bw: float, z_base: float, last_dx: float = 0.0) -> list[CrossSection]:
        lb = ss * depth
        rb = lb + bw
        out: list[CrossSection] = []
        for idx, rm_val in enumerate(rms):
            dx = rms[idx] - rms[idx + 1] if idx + 1 < len(rms) else last_dx
            z = round(z_base + s0 * rm_val, 4)
            pts = trapezoid_section(z, bottom_width=bw, side_slope=ss, depth=depth)
            out.append(
                CrossSection(
                    rm=f"{int(round(rm_val))}",
                    lengths=(dx, dx, dx),
                    sta_elev=pts,
                    mann=[(0.0, 0.030), (lb, 0.030), (rb, 0.030)],
                    banks=(lb, rb),
                    exp_contr=(0.3, 0.1),
                )
            )
        return out

    dn_rms = [1200.0, 900.0, 600.0, 300.0, 0.0]
    up_rms = [2500.0, 2200.0, 1900.0, 1600.0, 1300.0]
    tr_rms = [1200.0, 900.0, 600.0, 300.0, 0.0]
    z_dn = 10.0
    z_junc = z_dn + s0 * dn_rms[0]
    dn_xs = make_reach(dn_rms, lower_width, z_dn)
    up_xs = make_reach(up_rms, main_width, z_junc + s0 * main_junc_len - s0 * up_rms[-1])
    tr_xs = make_reach(tr_rms, trib_width, z_junc + s0 * trib_junc_len)

    flags = "-1 ,-1 ,-1 " if momentum else " 0 , 0 , 0 "
    ang_tok = f"{trib_angle:g}" if momentum else ""
    safe_desc = title.replace(",", "")
    g_lines = [
        f"Geom Title={title}",
        "Program Version=5.00",
        "Viewing Rectangle= 0 , 1 , 1 , 0 ",
        "",
        f"Junct Name={jname:<16s}",
        f"Junct Desc={safe_desc},{flags}",
        "Junct X Y & Text X Y=0.5,0.5,0.4,0.5",
        f"Up River,Reach={main_riv:<16s},{up_rch:<16s}",
        f"Up River,Reach={trib_riv:<16s},{trib_rch:<16s}",
        f"Dn River,Reach={main_riv:<16s},{dn_rch:<16s}",
        f"Junc L&A={main_junc_len:g},",
        f"Junc L&A={trib_junc_len:g},{ang_tok}",
        "",
        f"River Reach={main_riv:<16s},{up_rch:<16s}",
        f"Junct Up Dn=                ,{jname:<16s}",
        "Reach XY= 2 ",
        "             0.3             0.9             0.5             0.5",
        "Rch Text X Y=0.35,0.7",
        "Reverse River Text= 0 ",
        "",
        *_format_sections_lines(up_xs),
        f"River Reach={trib_riv:<16s},{trib_rch:<16s}",
        f"Junct Up Dn=                ,{jname:<16s}",
        "Reach XY= 2 ",
        "             0.7             0.9             0.5             0.5",
        "Rch Text X Y=0.65,0.7",
        "Reverse River Text= 0 ",
        "",
        *_format_sections_lines(tr_xs),
        f"River Reach={main_riv:<16s},{dn_rch:<16s}",
        f"Junct Up Dn={jname:<16s},                ",
        "Reach XY= 2 ",
        "             0.5             0.5             0.5             0.1",
        "Rch Text X Y=0.55,0.3",
        "Reverse River Text= 0 ",
        "",
        *_format_sections_lines(dn_xs),
        "Chan Stop Cuts=-1 ",
        "Use User Specified Reach Order=0",
        "GIS Ratio Cuts To Invert=-1",
        "GIS Limit At Bridges=0",
    ]
    write_prj(project_dir / f"{stem}.prj", title)
    write_crlf(project_dir / f"{stem}.g01", g_lines)

    n_prof = len(main_flows)
    lower_flows = [round(a + b, 3) for a, b in zip(main_flows, trib_flows)]
    f_lines = [
        f"Flow Title={title}",
        f"Number of Profiles= {n_prof} ",
        "Profile Names=" + ",".join(f"PF {i+1}" for i in range(n_prof)),
        f"River Rch & RM={main_riv:<16s},{up_rch:<16s},{up_xs[0].rm:<8s}",
        *format_fixed8_lines(main_flows, per_line=10),
        f"River Rch & RM={trib_riv:<16s},{trib_rch:<16s},{tr_xs[0].rm:<8s}",
        *format_fixed8_lines(trib_flows, per_line=10),
        f"River Rch & RM={main_riv:<16s},{dn_rch:<16s},{dn_xs[0].rm:<8s}",
        *format_fixed8_lines(lower_flows, per_line=10),
        f"Boundary for River Rch & Prof#={main_riv:<16s},{up_rch:<16s}, 1 ",
        "Up Type= 0 ",
        "Dn Type= 0 ",
        f"Boundary for River Rch & Prof#={trib_riv:<16s},{trib_rch:<16s}, 1 ",
        "Up Type= 0 ",
        "Dn Type= 0 ",
    ]
    for p_idx in range(n_prof):
        f_lines.extend([
            f"Boundary for River Rch & Prof#={main_riv:<16s},{dn_rch:<16s}, {p_idx+1} ",
            "Up Type= 0 ",
            f"Dn Type= {dn_type} ",
            f"Dn Known WS={dn_val:g}" if dn_type == 1 else f"Dn Slope={dn_val:g}",
        ])
    f_lines.extend([
        "DSS Import StartDate=",
        "DSS Import StartTime=",
        "DSS Import EndDate=",
        "DSS Import EndTime=",
        "DSS Import GetInterval= 0 ",
        "DSS Import Interval=",
        "DSS Import GetPeak= 0 ",
        "DSS Import FillOption= 0 ",
    ])
    write_crlf(project_dir / f"{stem}.f01", f_lines)
    write_plan(project_dir / f"{stem}.p01", title, short_id)
    return project_dir


def build_e01(work_root: Path = WORK_ROOT) -> list[Path]:
    """E01: Two streams join, energy method — equal and unequal flows."""
    return [
        _build_e_junction_case(
            "lad_E01_energy_equal",
            "E01 Energy Junction, Equal Flows",
            "E01_Eq",
            stem="E01",
            momentum=False,
            main_flows=[200.0, 500.0, 1000.0, 1800.0, 2800.0],
            trib_flows=[200.0, 500.0, 1000.0, 1800.0, 2800.0],
            work_root=work_root,
        ),
        _build_e_junction_case(
            "lad_E01_energy_unequal",
            "E01 Energy Junction, Unequal Flow Splits",
            "E01_Un",
            stem="E01",
            momentum=False,
            main_flows=[800.0, 1300.0, 700.0, 400.0, 3000.0],
            trib_flows=[200.0, 700.0, 1300.0, 1600.0, 1000.0],
            work_root=work_root,
        ),
        _build_e_junction_case(
            "lad_E01_energy_asymmetric_bw",
            "E01 Energy Junction, Asymmetric Widths and Backwater",
            "E01_As",
            stem="E01",
            momentum=False,
            main_flows=[300.0, 900.0, 1500.0, 2200.0, 3200.0],
            trib_flows=[150.0, 450.0, 900.0, 1100.0, 1400.0],
            main_width=40.0,
            trib_width=18.0,
            lower_width=55.0,
            main_junc_len=120.0,
            trib_junc_len=90.0,
            dn_type=1,
            dn_val=19.5,
            work_root=work_root,
        ),
    ]


def build_e02(work_root: Path = WORK_ROOT) -> list[Path]:
    """E02: Two streams join, momentum method — angles 0, 30, and 60 degrees."""
    main_q = [400.0, 1000.0, 1800.0, 800.0, 2600.0]
    trib_q = [400.0, 1000.0, 600.0, 1600.0, 1400.0]
    return [
        _build_e_junction_case(
            "lad_E02_mom_angle_0",
            "E02 Momentum Junction, 0-Degree Angle",
            "E02_A0",
            stem="E02",
            momentum=True,
            main_flows=main_q,
            trib_flows=trib_q,
            trib_angle=0.0,
            work_root=work_root,
        ),
        _build_e_junction_case(
            "lad_E02_mom_angle_30",
            "E02 Momentum Junction, 30-Degree Angle",
            "E02_A30",
            stem="E02",
            momentum=True,
            main_flows=main_q,
            trib_flows=trib_q,
            trib_angle=30.0,
            work_root=work_root,
        ),
        _build_e_junction_case(
            "lad_E02_mom_angle_60",
            "E02 Momentum Junction, 60-Degree Angle",
            "E02_A60",
            stem="E02",
            momentum=True,
            main_flows=main_q,
            trib_flows=trib_q,
            trib_angle=60.0,
            work_root=work_root,
        ),
    ]


STEPS: dict[str, Callable[[Path], list[Path]]] = {
    "A00": build_a00,
    "A01": build_a01,
    "A02": build_a02,
    "A03": build_a03,
    "A04": build_a04,
    "A05": build_a05,
    "A06": build_a06,
    "A07": build_a07,
    "A08": build_a08,
    "A09": build_a09,
    "A10": build_a10,
    "A11": build_a11,
    "A12": build_a12,
    "A13": build_a13,
    "A14": build_a14,
    "A16": build_a16,
    "B01": build_b01,
    "B02": build_b02,
    "B03": build_b03,
    "B04": build_b04,
    "B05": build_b05,
    "B06": build_b06,
    "B07": build_b07,
    "B08": build_b08,
    "B09": build_b09,
    "B10": build_b10,
    "B11": build_b11,
    "B12": build_b12,
    "B13": build_b13,
    "C01": build_c01,
    "C02": build_c02,
    "C03": build_c03,
    "C04": build_c04,
    "C05": build_c05,
    "C06": build_c06,
    "D01": build_d01,
    "D02": build_d02,
    "D03": build_d03,
    "E01": build_e01,
    "E02": build_e02,
}


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Build ladder HEC-RAS models.")
    parser.add_argument("steps", nargs="*", help="Step IDs to build (default: all).")
    parser.add_argument("--list", action="store_true", help="List available steps.")
    parser.add_argument("--work-root", type=Path, default=WORK_ROOT, help="Output work folder.")
    args = parser.parse_args(argv)

    if args.list:
        for step in STEPS:
            print(step)
        return 0

    selected = args.steps or list(STEPS.keys())
    for step in selected:
        if step not in STEPS:
            raise SystemExit(f"Unknown step: {step}")
        built = STEPS[step](args.work_root)
        for path in built:
            print(f"Built {step}: {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
