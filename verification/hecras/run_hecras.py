#!/usr/bin/env python3
"""Reusable WSL2 -> Windows HEC-RAS 7.0.2 CLI/COM runner and HDF reader.

Hard rules enforced by this tool:
1. Never modify anything under /mnt/c/Users/jason/OneDrive. Work only on copies
   inside the Windows temp work folder.
2. Copy ALL files of a project folder when copying (missing files trigger
   blocking HEC-RAS dialogs).
3. `Ras.exe -c` runs every plan listed in the `.prj`: before running, prune
   every `Plan File=` line in the copy except the single plan being run.
4. COM `Output_NodeOutput` is only called via `bridges.ps1` with `updn` 0 or 1
   at bridge nodes returned by `Output_GetNodes`.
5. Every `powershell.exe` invocation is wrapped in `timeout` (<= 600 s) with
   cwd `/mnt/c/Users/jason`.
6. Only stop `Ras`, `RasPlotDriver`, and `RasSteady` processes started after
   the pre-run Windows timestamp (by PID). Never kill all `Ras*` processes.
"""

from __future__ import annotations

import argparse
import csv
import os
import re
import shutil
import signal
import subprocess
import sys
from pathlib import Path
from typing import Sequence

WSL_WORK_DIR = Path("/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras")
WIN_WORK_DIR = r"C:\Users\jason\AppData\Local\Temp\stream1d_hecras"
POWERSHELL_CWD = Path("/mnt/c/Users/jason")
FORBIDDEN_WRITE_PREFIX = Path("/mnt/c/Users/jason/OneDrive")
PS1_SOURCE_DIR = Path(__file__).resolve().parent / "ps1"
MAX_TIMEOUT_SEC = 600
MISSING_SENTINEL_THRESHOLD = 1e30

COM_VAR_NAMES: dict[int, str] = {
    2: "WS",
    3: "EG",
    9: "Q_Total",
    94: "Q_Weir",
    95: "Weir_Flow_Area",
    96: "Weir_Sta_Lft",
    97: "Weir_Sta_Rgt",
    98: "Weir_Max_Depth",
    99: "Weir_Avg_Depth",
    100: "Weir_Submerg",
    102: "Weir_Top_Width",
    132: "Q_Bridge",
}


def _assert_safe_write_path(path: Path, *, require_in_work_dir: bool = False) -> Path:
    resolved = path.resolve()
    forbidden = FORBIDDEN_WRITE_PREFIX.resolve()
    if resolved == forbidden or forbidden in resolved.parents:
        raise ValueError(f"Refusing to modify protected OneDrive path: {resolved}")
    if require_in_work_dir:
        work_root = WSL_WORK_DIR.resolve()
        if resolved != work_root and work_root not in resolved.parents:
            raise ValueError(
                f"Refusing to operate outside work folder {work_root}: {resolved}"
            )
    return resolved


def _validate_project_name(name: str) -> Path:
    if not name or name in {".", ".."} or "/" in name or "\\" in name:
        raise ValueError(f"Invalid project copy name: {name!r}")
    target = WSL_WORK_DIR / name
    return _assert_safe_write_path(target, require_in_work_dir=True)


def _wsl_to_win(path: Path) -> str:
    resolved = path.resolve()
    work_root = WSL_WORK_DIR.resolve()
    rel = resolved.relative_to(work_root)
    return WIN_WORK_DIR + "\\" + "\\".join(rel.parts)


def deploy_ps1_helpers() -> None:
    """Copy PowerShell helper scripts from verification/hecras/ps1/ to work folder."""
    _assert_safe_write_path(WSL_WORK_DIR, require_in_work_dir=True)
    WSL_WORK_DIR.mkdir(parents=True, exist_ok=True)
    if not PS1_SOURCE_DIR.is_dir():
        raise FileNotFoundError(f"PS1 source directory not found: {PS1_SOURCE_DIR}")
    for src in sorted(PS1_SOURCE_DIR.glob("*.ps1")):
        dst = WSL_WORK_DIR / src.name
        _assert_safe_write_path(dst, require_in_work_dir=True)
        shutil.copy2(src, dst)


def _run_powershell_file(
    script_name: str,
    script_args: Sequence[str],
    *,
    timeout_sec: int,
) -> subprocess.CompletedProcess[str]:
    if timeout_sec < 1 or timeout_sec > MAX_TIMEOUT_SEC:
        raise ValueError(
            f"timeout must be between 1 and {MAX_TIMEOUT_SEC} seconds, got {timeout_sec}"
        )
    win_script = f"{WIN_WORK_DIR}\\{script_name}"
    cmd = [
        "timeout",
        str(timeout_sec),
        "powershell.exe",
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        win_script,
        *script_args,
    ]
    return subprocess.run(
        cmd,
        cwd=str(POWERSHELL_CWD),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )


def _get_windows_utc_ticks() -> int:
    proc = _run_powershell_file("now.ps1", [], timeout_sec=30)
    if proc.returncode != 0:
        raise RuntimeError(
            f"Failed to read Windows timestamp (rc={proc.returncode}): "
            f"{proc.stdout.strip()} {proc.stderr.strip()}"
        )
    text = proc.stdout.strip().splitlines()[-1].strip()
    return int(text)


def _cleanup_own_ras_processes(since_ticks: int) -> list[str]:
    proc = _run_powershell_file(
        "cleanup.ps1",
        ["-sinceTicks", str(since_ticks)],
        timeout_sec=30,
    )
    lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    return lines


def _normalize_plan(project_dir: Path, prj_name: str, plan_arg: str) -> tuple[str, Path]:
    prj_stem = Path(prj_name).stem
    if "." in plan_arg:
        plan_path = project_dir / plan_arg
        plan_id = plan_path.suffix.lstrip(".")
    else:
        plan_id = plan_arg.lstrip(".")
        plan_path = project_dir / f"{prj_stem}.{plan_id}"
    if not plan_id:
        raise ValueError(f"Could not determine plan ID from {plan_arg!r}")
    if not plan_path.is_file():
        raise FileNotFoundError(f"Plan file not found: {plan_path}")
    return plan_id, plan_path


def prune_prj_to_plan(prj_path: Path, plan_id: str) -> None:
    """Prune all `Plan File=` lines except the target plan and set `Current Plan=`."""
    _assert_safe_write_path(prj_path, require_in_work_dir=True)
    raw = prj_path.read_bytes()
    newline = "\r\n" if b"\r\n" in raw else "\n"
    text = raw.decode("utf-8", errors="replace")
    lines = text.splitlines()

    new_lines: list[str] = []
    kept_plan = False
    found_current = False
    target_lower = plan_id.lower()

    for line in lines:
        if re.match(r"^\s*Plan File\s*=", line, flags=re.IGNORECASE):
            val = line.split("=", 1)[1].strip()
            if val.lower() == target_lower and not kept_plan:
                new_lines.append(f"Plan File={plan_id}")
                kept_plan = True
            # Drop all other Plan File= lines (Hard Rule 3)
            continue
        if re.match(r"^\s*Current Plan\s*=", line, flags=re.IGNORECASE):
            new_lines.append(f"Current Plan={plan_id}")
            found_current = True
            continue
        new_lines.append(line)

    if not found_current:
        insert_idx = 1 if new_lines else 0
        new_lines.insert(insert_idx, f"Current Plan={plan_id}")

    if not kept_plan:
        # Insert after Current Plan= if no matching Plan File= line existed
        inserted = False
        for i, line in enumerate(new_lines):
            if line.startswith("Current Plan="):
                new_lines.insert(i + 1, f"Plan File={plan_id}")
                inserted = True
                break
        if not inserted:
            new_lines.append(f"Plan File={plan_id}")

    out_text = newline.join(new_lines)
    if text.endswith(("\r\n", "\n")):
        out_text += newline
    prj_path.write_bytes(out_text.encode("utf-8"))


def _file_signature(path: Path) -> tuple[bool, int, int]:
    if not path.exists():
        return (False, 0, 0)
    st = path.stat()
    return (True, st.st_mtime_ns, st.st_size)


def cmd_copy(args: argparse.Namespace) -> int:
    src = Path(args.src_dir)
    if not src.exists():
        candidate = WSL_WORK_DIR / args.src_dir
        if candidate.is_dir():
            src = candidate
        else:
            print(f"ERROR: source directory not found: {args.src_dir}", file=sys.stderr)
            return 1
    src = src.resolve()
    if not src.is_dir():
        print(f"ERROR: source is not a directory: {src}", file=sys.stderr)
        return 1

    dst = _validate_project_name(args.name)
    if dst == src:
        print(f"ERROR: source and destination are identical: {dst}", file=sys.stderr)
        return 1

    if dst.exists():
        if not args.overwrite:
            print(
                f"ERROR: destination already exists: {dst} (pass --overwrite to replace)",
                file=sys.stderr,
            )
            return 1
        shutil.rmtree(dst)

    WSL_WORK_DIR.mkdir(parents=True, exist_ok=True)
    # Hard Rule 2: copy ALL files and subdirectories in the project folder
    shutil.copytree(src, dst)
    file_count = sum(1 for p in dst.rglob("*") if p.is_file())
    print(f"Copied {file_count} files: {src} -> {dst}")
    return 0


def cmd_run(args: argparse.Namespace) -> int:
    project_dir = _validate_project_name(args.name)
    if not project_dir.is_dir():
        print(f"ERROR: project copy not found: {project_dir}", file=sys.stderr)
        return 1

    prj_path = _assert_safe_write_path(project_dir / args.project_prj, require_in_work_dir=True)
    if not prj_path.is_file():
        print(f"ERROR: project file not found: {prj_path}", file=sys.stderr)
        return 1

    plan_id, plan_path = _normalize_plan(project_dir, prj_path.name, args.plan)
    hdf_path = project_dir / f"{prj_path.stem}.{plan_id}.hdf"

    timeout_sec = args.timeout
    if timeout_sec < 1 or timeout_sec > MAX_TIMEOUT_SEC:
        print(f"ERROR: --timeout must be 1..{MAX_TIMEOUT_SEC}", file=sys.stderr)
        return 1
    inner_timeout = max(1, timeout_sec - 15) if timeout_sec > 30 else timeout_sec

    deploy_ps1_helpers()
    prune_prj_to_plan(prj_path, plan_id)

    before_sig = _file_signature(hdf_path)
    win_prj = _wsl_to_win(prj_path)
    win_plan = _wsl_to_win(plan_path)

    since_ticks = _get_windows_utc_ticks()
    cleanup_notes: list[str] = []
    prev_sigterm = signal.getsignal(signal.SIGTERM)
    def _on_term(_signum: int, _frame: object) -> None:
        raise SystemExit(143)
    signal.signal(signal.SIGTERM, _on_term)
    try:
        proc = _run_powershell_file(
            "run2.ps1",
            ["-prj", win_prj, "-plan", win_plan, "-timeout", str(inner_timeout)],
            timeout_sec=timeout_sec,
        )
    finally:
        signal.signal(signal.SIGTERM, prev_sigterm)
        cleanup_notes = _cleanup_own_ras_processes(since_ticks)

    after_sig = _file_signature(hdf_path)
    hdf_rewritten = after_sig[0] and (after_sig != before_sig)

    ras_exit_code: int | None = None
    for line in proc.stdout.splitlines():
        m = re.match(r"^exit\s+(-?\d+)\s+after\s+", line.strip())
        if m:
            ras_exit_code = int(m.group(1))

    if proc.stdout.strip():
        print(proc.stdout.strip())
    if proc.stderr.strip():
        print(proc.stderr.strip(), file=sys.stderr)
    if cleanup_notes:
        print("cleanup: " + "; ".join(cleanup_notes))

    print(f"powershell_exit_code={proc.returncode}")
    if ras_exit_code is not None:
        print(f"ras_exit_code={ras_exit_code}")
    print(f"plan_hdf={hdf_path.name} rewritten={hdf_rewritten}")

    if proc.returncode != 0:
        return proc.returncode
    if ras_exit_code is not None and ras_exit_code != 0:
        return ras_exit_code
    return 0


def _clean_com_value(raw_val: str) -> str:
    s = raw_val.strip()
    if not s:
        return ""
    try:
        v = float(s)
    except ValueError:
        return s
    if abs(v) >= MISSING_SENTINEL_THRESHOLD:
        return ""
    return s


def cmd_bridges(args: argparse.Namespace) -> int:
    project_dir = _validate_project_name(args.name)
    if not project_dir.is_dir():
        print(f"ERROR: project copy not found: {project_dir}", file=sys.stderr)
        return 1

    prj_path = _assert_safe_write_path(project_dir / args.project_prj, require_in_work_dir=True)
    if not prj_path.is_file():
        print(f"ERROR: project file not found: {prj_path}", file=sys.stderr)
        return 1

    if args.nprof < 1:
        print("ERROR: NPROF must be >= 1", file=sys.stderr)
        return 1
    if args.timeout < 1 or args.timeout > MAX_TIMEOUT_SEC:
        print(f"ERROR: --timeout must be 1..{MAX_TIMEOUT_SEC}", file=sys.stderr)
        return 1

    deploy_ps1_helpers()
    win_prj = _wsl_to_win(prj_path)

    since_ticks = _get_windows_utc_ticks()
    cleanup_notes: list[str] = []
    try:
        proc = _run_powershell_file(
            "bridges.ps1",
            [
                "-prj",
                win_prj,
                "-river",
                args.river,
                "-reaches",
                args.reaches,
                "-nprof",
                str(args.nprof),
            ],
            timeout_sec=args.timeout,
        )
    finally:
        cleanup_notes = _cleanup_own_ras_processes(since_ticks)

    if proc.stderr.strip():
        print(proc.stderr.strip(), file=sys.stderr)
    if cleanup_notes:
        print("cleanup: " + "; ".join(cleanup_notes), file=sys.stderr)

    rows: list[list[str]] = []
    info_lines: list[str] = []
    errors: list[str] = []

    for raw_line in proc.stdout.splitlines():
        line = raw_line.rstrip("\r\n")
        if not line:
            continue
        if line.startswith("ERR "):
            errors.append(line)
            continue
        if "\t" in line:
            parts = line.split("\t")
            if len(parts) < 5:
                continue
            reach = parts[0].strip()
            rs = parts[1].strip()
            updn = parts[2].strip()
            if updn.startswith("updn"):
                updn = updn[4:]
            var_id_str = parts[3].strip()
            try:
                var_id = int(var_id_str)
            except ValueError:
                var_id = -1
            var_name = COM_VAR_NAMES.get(var_id, f"var_{var_id_str}")
            vals = [_clean_com_value(v) for v in parts[4 : 4 + args.nprof]]
            while len(vals) < args.nprof:
                vals.append("")
            rows.append([reach, rs, updn, var_id_str, var_name, *vals])
        else:
            info_lines.append(line)

    for info in info_lines:
        print(info, file=sys.stderr)

    if proc.returncode != 0 or errors:
        for err in errors:
            print(err, file=sys.stderr)
        return proc.returncode if proc.returncode != 0 else 1

    header = ["reach", "rs", "updn", "var_id", "var_name"] + [
        f"p{i}" for i in range(1, args.nprof + 1)
    ]

    if args.out == "-":
        writer = csv.writer(sys.stdout, lineterminator="\n")
        writer.writerow(header)
        writer.writerows(rows)
    else:
        if args.out:
            out_path = _assert_safe_write_path(Path(args.out))
        else:
            out_path = _assert_safe_write_path(
                project_dir / f"{prj_path.stem}_bridges.csv",
                require_in_work_dir=True,
            )
        out_path.parent.mkdir(parents=True, exist_ok=True)
        with out_path.open("w", newline="", encoding="utf-8") as fh:
            writer = csv.writer(fh, lineterminator="\n")
            writer.writerow(header)
            writer.writerows(rows)
        print(f"Wrote {len(rows)} rows to {out_path}")
    return 0


def _decode_str(val: object) -> str:
    if isinstance(val, (bytes, bytearray)):
        return val.decode("utf-8", errors="replace").strip()
    return str(val).strip()


def cmd_xs(args: argparse.Namespace) -> int:
    try:
        import h5py
    except ImportError:
        print(
            "ERROR: h5py is required for the 'xs' command. "
            "Run with /tmp/claude-1000/s/143946279310/scratchpad/venv/bin/python.",
            file=sys.stderr,
        )
        return 1

    hdf_arg = Path(args.plan_hdf)
    if hdf_arg.is_absolute():
        hdf_path = hdf_arg
    else:
        project_dir = _validate_project_name(args.name)
        hdf_path = project_dir / args.plan_hdf

    if not hdf_path.is_file():
        print(f"ERROR: HDF file not found: {hdf_path}", file=sys.stderr)
        return 1

    with h5py.File(hdf_path, "r") as f:
        attrs = f["Geometry/Cross Sections/Attributes"][:]
        base = f["Results/Steady/Output/Output Blocks/Base Output/Steady Profiles"]
        cs = base["Cross Sections"]
        ws = cs["Water Surface"][:]
        eg = cs["Energy Grade"][:]
        flow = cs["Flow"][:]
        if "Profile Names" in base:
            profile_names = [_decode_str(p) for p in base["Profile Names"][:]]
        else:
            profile_names = [f"P{i + 1}" for i in range(ws.shape[0])]

    n_prof, n_xs = ws.shape
    out_rows: list[list[object]] = []
    for p_idx in range(n_prof):
        p_name = profile_names[p_idx] if p_idx < len(profile_names) else f"P{p_idx + 1}"
        if args.profile and args.profile not in {p_name, str(p_idx + 1)}:
            continue
        for x_idx in range(n_xs):
            river = _decode_str(attrs[x_idx]["River"])
            reach = _decode_str(attrs[x_idx]["Reach"])
            rs = _decode_str(attrs[x_idx]["RS"])
            if args.reach and reach != args.reach:
                continue
            out_rows.append(
                [
                    river,
                    reach,
                    rs,
                    p_idx + 1,
                    p_name,
                    f"{float(ws[p_idx, x_idx]):.4f}",
                    f"{float(eg[p_idx, x_idx]):.4f}",
                    f"{float(flow[p_idx, x_idx]):.4f}",
                ]
            )

    header = ["river", "reach", "rs", "profile_idx", "profile", "ws", "eg", "q"]
    if args.out and args.out != "-":
        out_path = _assert_safe_write_path(Path(args.out))
        out_path.parent.mkdir(parents=True, exist_ok=True)
        with out_path.open("w", newline="", encoding="utf-8") as fh:
            writer = csv.writer(fh, lineterminator="\n")
            writer.writerow(header)
            writer.writerows(out_rows)
        print(f"Wrote {len(out_rows)} rows to {out_path}")
    else:
        writer = csv.writer(sys.stdout, lineterminator="\n")
        writer.writerow(header)
        writer.writerows(out_rows)
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="run_hecras.py",
        description="Reusable WSL2 -> Windows HEC-RAS 7.0.2 runner and output extractor.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_copy = sub.add_parser("copy", help="Copy a full HEC-RAS project folder into the work folder.")
    p_copy.add_argument("src_dir", metavar="SRC_DIR", help="Source project folder (path or name in work folder).")
    p_copy.add_argument("name", metavar="NAME", help="Destination folder name inside the work folder.")
    p_copy.add_argument("--overwrite", action="store_true", help="Replace existing copy in work folder.")
    p_copy.set_defaults(func=cmd_copy)

    p_run = sub.add_parser("run", help="Prune .prj to PLAN, execute HEC-RAS via run2.ps1, and clean up own processes.")
    p_run.add_argument("name", metavar="NAME", help="Project copy name inside the work folder.")
    p_run.add_argument("project_prj", metavar="PROJECT.prj", help="Project filename (e.g. Baxter.prj).")
    p_run.add_argument("plan", metavar="PLAN", help="Plan ID (e.g. p01) or plan filename (e.g. Baxter.p01).")
    p_run.add_argument(
        "--timeout",
        type=int,
        default=600,
        help=f"Max timeout in seconds (1..{MAX_TIMEOUT_SEC}, default 600).",
    )
    p_run.set_defaults(func=cmd_run)

    p_br = sub.add_parser("bridges", help="Dump COM bridge/weir outputs via bridges.ps1 and write CSV.")
    p_br.add_argument("name", metavar="NAME", help="Project copy name inside the work folder.")
    p_br.add_argument("project_prj", metavar="PROJECT.prj", help="Project filename (e.g. Baxter.prj).")
    p_br.add_argument("river", metavar="RIVER", help="HEC-RAS river name (e.g. 'Baxter River').")
    p_br.add_argument("reaches", metavar="REACHES", help="Comma-separated reach names (e.g. 'Upper Reach,Lower Reach').")
    p_br.add_argument("nprof", metavar="NPROF", type=int, help="Number of profiles to dump.")
    p_br.add_argument("-o", "--out", default=None, help="Output CSV path (default: <work>/<NAME>/<stem>_bridges.csv; '-' for stdout).")
    p_br.add_argument(
        "--timeout",
        type=int,
        default=300,
        help=f"Max timeout in seconds (1..{MAX_TIMEOUT_SEC}, default 300).",
    )
    p_br.set_defaults(func=cmd_bridges)

    p_xs = sub.add_parser("xs", help="Print WS/EG/Q per cross section and profile from a plan HDF.")
    p_xs.add_argument("name", metavar="NAME", help="Project copy name inside the work folder.")
    p_xs.add_argument("plan_hdf", metavar="PLAN.hdf", help="Plan HDF filename (e.g. Baxter.p01.hdf).")
    p_xs.add_argument("-o", "--out", default="-", help="Output CSV path (default: stdout).")
    p_xs.add_argument("--reach", default=None, help="Optional reach filter.")
    p_xs.add_argument("--profile", default=None, help="Optional profile name or 1-based index filter.")
    p_xs.set_defaults(func=cmd_xs)

    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except BrokenPipeError:
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
