#!/usr/bin/env python3
"""Build synthetic HEC-RAS 7.0.2 verification models for the parity ladder.

Usage:
    python verification/ladder/models.py           # build all registered steps
    python verification/ladder/models.py A01       # build only step A01
    python verification/ladder/models.py --list    # list registered cases
"""

from __future__ import annotations

import argparse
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


def format_fixed8_lines(values: Sequence[float], per_line: int = 10) -> list[str]:
    lines: list[str] = []
    for i in range(0, len(values), per_line):
        chunk = values[i : i + per_line]
        lines.append("".join(fmt8(v) for v in chunk))
    return lines


def write_crlf(path: Path, lines: Sequence[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes((CRLF.join(lines) + CRLF).encode("utf-8"))


@dataclass(frozen=True)
class CrossSection:
    rm: str
    lengths: tuple[float, float, float]
    sta_elev: list[tuple[float, float]]
    mann: list[tuple[float, float]]
    banks: tuple[float, float]
    exp_contr: tuple[float, float] = (0.3, 0.1)
    description: str = ""


@dataclass(frozen=True)
class BoundarySpec:
    up_type: int = 0
    up_val: float | None = None
    dn_type: int = 3
    dn_val: float | None = None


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


def write_geometry(
    path: Path,
    title: str,
    river: str,
    reach: str,
    sections: Sequence[CrossSection],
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
        lines.append(f"#Mann= {len(xs.mann)} , 0 , 0 ")
        lines.extend(format_fixed8_lines(flat_mann, per_line=9))

        lines.append(f"Bank Sta={xs.banks[0]:g},{xs.banks[1]:g}")
        lines.append("XS Rating Curve= 0 ,0")
        lines.append(f"Exp/Cntr={xs.exp_contr[0]:g},{xs.exp_contr[1]:g}")
        lines.append("")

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
    std_step_tol: float = 0.0001,
    crit_tol: float = 0.0001,
    num_trials: int = 40,
    flow_tol_ratio: float = 0.00001,
    log_level: int = 6,
) -> None:
    regime_line = {
        "Subcritical": "Subcritical Flow",
        "Supercritical": "Supercritical Flow",
        "Mixed": "Mixed Flow",
    }[regime]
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
        "Split Flow Tol= 0.02 ",
        "Split Flow Ratio= 0.02 ",
        f"Log Output Level= {log_level} ",
        f"Friction Slope Method= {friction_method} ",
        "Unsteady Friction Slope Method= 2 ",
        "Unsteady Bridges Friction Slope Method= 1 ",
        "Calc Critical at every XS",
        "Parabolic Critical Depth",
        "Global Vel Dist= 0 , 0 , 0 ",
        f"Global Log Level= {log_level} ",
        "CheckData=True",
        "Encroach Param=-1 ,0,0, 0 ",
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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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
    work_root: Path = WORK_ROOT,
) -> Path:
    """Build one A05 case: compound section with distinct overbank n and L/Ch/R reach lengths."""
    n_sections = len(reach_lengths) + 1
    if len(lob_widths) != n_sections or len(rob_widths) != n_sections:
        raise ValueError("lob_widths and rob_widths must have length len(reach_lengths) + 1")

    project_dir = work_root / folder_name
    project_dir.mkdir(parents=True, exist_ok=True)
    stem = "A05"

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
    write_plan(project_dir / f"{stem}.p01", title, short_id)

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


STEPS: dict[str, Callable[[Path], list[Path]]] = {
    "A00": build_a00,
    "A01": build_a01,
    "A02": build_a02,
    "A03": build_a03,
    "A04": build_a04,
    "A05": build_a05,
    "A16": build_a16,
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
