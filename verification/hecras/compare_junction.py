"""Compare STREAM-1D coupled junction solves against saved HEC-RAS 7.0.2 results.

Usage:
    python verification/hecras/compare_junction.py [JUNCTION_DIR]

Defaults to /mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/junction and compares
both p01 (Energy) and p02 (Momentum) across all 19 sections plus the isolated junction
jump from HEC-RAS's exact downstream WSEL. Also scans any populated sensitivity folders
(f_*, w_*, t_*, sw_*, n_*) under the parent directory.
"""
import argparse
import glob
import json
import math
import os
import sys

import numpy as np

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "oracle"))

import compare_steady_project as csp  # noqa: E402
import stream1d  # noqa: E402


DEFAULT_DIR = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/junction"
SENSITIVITY_PREFIXES = ("f_", "w_", "t_", "sw_", "n_")


def read_junction_info(geom_path):
    """Parse junction flags, upstream/downstream reaches, and L&A rows from a .g* file."""
    g = csp.Lines(geom_path)
    info = {"up": [], "dn": [], "la": [], "flags": (0, 0, 0)}
    for line in g.lines:
        if line.startswith("Junct Desc="):
            parts = [v.strip() for v in line.split("=", 1)[1].split(",")]
            if len(parts) >= 4:
                info["flags"] = tuple(int(v) for v in parts[-3:])
        elif line.startswith("Up River,Reach="):
            parts = [v.strip() for v in line.split("=", 1)[1].split(",")]
            info["up"].append((parts[0], parts[1]))
        elif line.startswith("Dn River,Reach="):
            parts = [v.strip() for v in line.split("=", 1)[1].split(",")]
            info["dn"].append((parts[0], parts[1]))
        elif line.startswith("Junc L&A="):
            parts = [v.strip() for v in line.split("=", 1)[1].split(",")]
            length = float(parts[0]) if parts[0] else 0.0
            angle = float(parts[1]) if len(parts) > 1 and parts[1] else 0.0
            info["la"].append((length, angle))
    return info


def read_normal_depth_slope(flow_path, default=0.001):
    """Read downstream normal depth slope from a steady .F* flow file."""
    if not flow_path or not os.path.exists(flow_path):
        return default
    for line in csp.Lines(flow_path).lines:
        if line.startswith("Dn Slope="):
            return float(line.split("=", 1)[1].strip())
    return default


def find_plan_files(folder, plan):
    """Locate (geom_path, hdf_path, flow_path, plan_path) for e.g. plan='p02'."""
    hdf = None
    for cand in sorted(glob.glob(os.path.join(folder, f"*.{plan}.hdf")) + glob.glob(os.path.join(folder, f"*.{plan.upper()}.hdf"))):
        hdf = cand
        break
    if not hdf:
        return None
    plan_path = hdf[:-4]
    geom_ext = None
    flow_ext = None
    for p_cand in (plan_path, plan_path[:-3] + plan.upper(), plan_path[:-3] + plan.lower()):
        if os.path.exists(p_cand):
            plan_path = p_cand
            for line in csp.Lines(p_cand).lines:
                if line.startswith("Geom File="):
                    geom_ext = line.split("=", 1)[1].strip().lower()
                elif line.startswith("Flow File="):
                    flow_ext = line.split("=", 1)[1].strip().lower()
            break
    geom = None
    flow = None
    for entry in sorted(os.listdir(folder)):
        low = entry.lower()
        if geom_ext and low.endswith("." + geom_ext):
            geom = os.path.join(folder, entry)
        if flow_ext and low.endswith("." + flow_ext):
            flow = os.path.join(folder, entry)
    if not geom:
        return None
    return geom, hdf, flow, plan_path


def build_coupled_payload(geom_path, hdf_path, flow_path=None, plan_path=None,
                          exact_dn_wsel=False, profile=0):
    """Build a coupled STREAM-1D SteadyInputs payload and aligned HEC-RAS target arrays."""
    reaches = csp.read_geometry(geom_path)
    jinfo = read_junction_info(geom_path)
    names, ras = csp.hecras_results(hdf_path)

    dn_key = jinfo["dn"][0]
    up_keys = jinfo["up"]
    # Main stem is the upstream reach on the same river as the downstream reach (else first).
    main_idx = next((k for k, r in enumerate(up_keys) if r[0] == dn_key[0]), 0)
    trib_idx = next(k for k in range(len(up_keys)) if k != main_idx)
    up_key = up_keys[main_idx]
    tr_key = up_keys[trib_idx]
    up_len, up_ang = jinfo["la"][main_idx]
    tr_len, tr_ang = jinfo["la"][trib_idx]

    def ras_rows(key):
        river, reach_name = key
        rows = []
        for xs in reaches[key]["sections"]:
            rows.append(next(
                k for k, n in enumerate(names)
                if n[0] == river and n[1] == reach_name and csp.number(n[2].split()[0]) == csp.number(xs["rm"])
            ))
        return rows

    def reach_series(key, var):
        return ras[var][profile][ras_rows(key)].astype(float)

    up_ws = reach_series(up_key, "wsel")
    dn_ws = reach_series(dn_key, "wsel")
    tr_ws = reach_series(tr_key, "wsel")
    up_q = reach_series(up_key, "q")
    dn_q = reach_series(dn_key, "q")
    tr_q = reach_series(tr_key, "q")

    dn_pay = csp.payload(reaches[dn_key], dn_q.tolist(), float(dn_ws[-1]))
    up_pay = csp.payload(reaches[up_key], up_q.tolist(), float(up_ws[-1]))
    tr_pay = csp.payload(reaches[tr_key], tr_q.tolist(), float(tr_ws[-1]))

    junction_station = dn_pay["cross_sections"][0]["station"]
    for xs in up_pay["cross_sections"]:
        xs["station"] += junction_station + up_len

    # Set overbank reach lengths at the last section of Upper Reach to the junction length.
    up_rl_left = list(up_pay["reach_lengths_left"])
    up_rl_right = list(up_pay["reach_lengths_right"])
    if up_rl_left[-1] == 0.0:
        up_rl_left[-1] = up_len
    if up_rl_right[-1] == 0.0:
        up_rl_right[-1] = up_len

    # Main stem carries its own flow (Q_up); junction solver adds tributary flow below junction.
    main_q = float(up_q[-1])
    trib_q = float(tr_q[-1])

    momentum_flag = jinfo["flags"][0]
    method = 2 if momentum_flag == -1 else 1
    friction = csp.friction_method(plan_path) if plan_path and os.path.exists(plan_path) else 0

    p = {
        "cross_sections": up_pay["cross_sections"] + dn_pay["cross_sections"],
        "flow_rate": main_q,
        "num_slices": 100,
        "regime": 0,
        "friction_slope_method": friction,
        "reach_lengths_left": up_rl_left + dn_pay["reach_lengths_left"],
        "reach_lengths_right": up_rl_right + dn_pay["reach_lengths_right"],
        "levee_left_stations": up_pay["levee_left_stations"] + dn_pay["levee_left_stations"],
        "levee_left_elevations": up_pay["levee_left_elevations"] + dn_pay["levee_left_elevations"],
        "levee_right_stations": up_pay["levee_right_stations"] + dn_pay["levee_right_stations"],
        "levee_right_elevations": up_pay["levee_right_elevations"] + dn_pay["levee_right_elevations"],
        "tributary_cross_sections": tr_pay["cross_sections"],
        "tributary_flow_rate": trib_q,
        "junction_main_station": junction_station,
        "junction_method": method,
        "junction_tributary_length": tr_len,
        "junction_tributary_angle": tr_ang,
        "junction_main_angle": up_ang,
    }
    if exact_dn_wsel:
        # Isolate the junction jump: keep the junction section plus a 1e-4 ft stub below it
        # so input validation sees a section below the junction while preserving exact WS_dn.
        n_up = len(up_pay["cross_sections"])
        j_xs = dn_pay["cross_sections"][0]
        stub_xs = dict(j_xs)
        stub_xs["station"] = j_xs["station"] - 0.02
        p["cross_sections"] = up_pay["cross_sections"] + [j_xs, stub_xs]
        for k in ("reach_lengths_left", "reach_lengths_right"):
            p[k] = p[k][:n_up] + [0.02, 0.0]
        for k in ("levee_left_stations", "levee_left_elevations",
                  "levee_right_stations", "levee_right_elevations"):
            p[k] = p[k][: n_up + 1] + [p[k][n_up]]
        p["downstream_bc_type"] = 0
        p["downstream_wsel"] = float(dn_ws[0])
    else:
        slope = read_normal_depth_slope(flow_path, default=0.001)
        p["downstream_bc_type"] = 2
        p["downstream_bc_slope"] = slope
        p["downstream_wsel"] = float(dn_ws[-1])

    meta = {
        "flags": jinfo["flags"],
        "method": method,
        "up_key": up_key,
        "dn_key": dn_key,
        "tr_key": tr_key,
        "up_rms": [xs["rm"] for xs in reaches[up_key]["sections"]],
        "dn_rms": [xs["rm"] for xs in reaches[dn_key]["sections"]],
        "tr_rms": [xs["rm"] for xs in reaches[tr_key]["sections"]],
        "up_ws": up_ws,
        "dn_ws": dn_ws,
        "tr_ws": tr_ws,
        "up_len": up_len,
        "tr_len": tr_len,
        "up_ang": up_ang,
        "tr_ang": tr_ang,
        "up_q": main_q,
        "tr_q": trib_q,
    }
    return p, meta


def compare_plan(folder, plan, verbose=True):
    files = find_plan_files(folder, plan)
    if not files:
        return None
    geom, hdf, flow, plan_path = files

    p_full, meta = build_coupled_payload(geom, hdf, flow, plan_path, exact_dn_wsel=False)
    r_full = json.loads(stream1d._stream1d.solve_steady_json(json.dumps(p_full)))

    p_iso, _ = build_coupled_payload(geom, hdf, flow, plan_path, exact_dn_wsel=True)
    r_iso = json.loads(stream1d._stream1d.solve_steady_json(json.dumps(p_iso)))

    n_up = len(meta["up_rms"])
    eng_up = np.array(r_full["wsel"][:n_up])
    eng_dn = np.array(r_full["wsel"][n_up:])
    eng_tr = np.array(r_full["tributary_wsel"])

    ras_all = np.concatenate([meta["up_ws"], meta["dn_ws"], meta["tr_ws"]])
    eng_all = np.concatenate([eng_up, eng_dn, eng_tr])
    diffs = eng_all - ras_all

    iso_up = r_iso["wsel"][n_up - 1]
    iso_tr = r_iso["tributary_wsel"][-1]
    ras_jup = float(meta["up_ws"][-1])
    ras_jtr = float(meta["tr_ws"][-1])
    ras_jdn = float(meta["dn_ws"][0])

    summary = {
        "plan": plan,
        "method": "momentum" if meta["method"] == 2 else "energy",
        "flags": meta["flags"],
        "mean_abs": float(np.abs(diffs).mean()),
        "max_abs": float(np.abs(diffs).max()),
        "ras_jdn": ras_jdn,
        "ras_jup": ras_jup,
        "ras_jtr": ras_jtr,
        "iso_up": float(iso_up),
        "iso_tr": float(iso_tr),
        "iso_err_up": float(iso_up - ras_jup),
        "iso_err_tr": float(iso_tr - ras_jtr),
        "full_err_up": float(eng_up[-1] - ras_jup),
        "full_err_tr": float(eng_tr[-1] - ras_jtr),
        "full_err_dn": float(eng_dn[0] - ras_jdn),
        "warnings": r_full.get("warnings", []),
    }

    if verbose:
        print(f"=== {os.path.basename(folder)} {plan} ({summary['method']}, flags={meta['flags']}) ===")
        print(f"  Isolated junction (from RAS WS_dn={ras_jdn:.4f}):")
        print(f"    Upper mouth {meta['up_rms'][-1]}: RAS {ras_jup:.4f}, Engine {iso_up:.4f}, diff {iso_up - ras_jup:+.4f} ft")
        print(f"    Trib  mouth {meta['tr_rms'][-1]}: RAS {ras_jtr:.4f}, Engine {iso_tr:.4f}, diff {iso_tr - ras_jtr:+.4f} ft")
        print(f"  Full coupled ({len(diffs)} sections): mean |diff| = {summary['mean_abs']:.4f} ft, max |diff| = {summary['max_abs']:.4f} ft")
        print(f"    {'Reach':<14} {'RM':>8} {'RAS':>9} {'Engine':>9} {'Diff':>9}")
        for label, rms, r_arr, e_arr in (
            ("Spring Upper", meta["up_rms"], meta["up_ws"], eng_up),
            ("Spring Lower", meta["dn_rms"], meta["dn_ws"], eng_dn),
            ("Spruce Creek", meta["tr_rms"], meta["tr_ws"], eng_tr),
        ):
            for rm, rv, ev in zip(rms, r_arr, e_arr):
                print(f"    {label:<14} {rm:>8} {rv:9.4f} {ev:9.4f} {ev - rv:+9.4f}")
        for w in summary["warnings"]:
            print(f"    ! {w}")
    return summary


def xs_hydraulics_us(xs, ws):
    """Exact trapezoidal section properties in US units (g=32.174) for term-level checks."""
    x, y = xs["x"], xs["y"]
    banks = [x[i] for i, ob in enumerate(xs["is_overbank"]) if not ob]
    lb, rb = banks[0], banks[-1]
    n_sta, n_val = xs["n_stations"], xs["n_values"]

    def get_n(xm):
        val = n_val[0]
        for s, nv in zip(n_sta, n_val):
            if xm >= s - 1e-9:
                val = nv
        return val

    zones = {0: [0.0, 0.0, 0.0], 1: [0.0, 0.0, 0.0], 2: [0.0, 0.0, 0.0]}
    moment = 0.0
    for i in range(1, len(x)):
        x1, x2, y1, y2 = x[i - 1], x[i], y[i - 1], y[i]
        d1, d2 = ws - y1, ws - y2
        if d1 <= 0.0 and d2 <= 0.0:
            continue
        if d1 < 0.0:
            t = -d1 / (d2 - d1)
            x1, d1 = x1 + t * (x2 - x1), 0.0
        elif d2 < 0.0:
            t = d1 / (d1 - d2)
            x2, d2 = x1 + t * (x2 - x1), 0.0
        dx = x2 - x1
        a = 0.5 * (d1 + d2) * dx
        wp = math.hypot(dx, d2 - d1)
        moment += dx * (d1 * d1 + d1 * d2 + d2 * d2) / 6.0
        xm = 0.5 * (x1 + x2)
        z = 1 if lb - 1e-9 <= xm <= rb + 1e-9 else (0 if xm < lb else 2)
        zones[z][0] += a
        zones[z][1] += wp
        zones[z][2] += dx

    a_tot = sum(z[0] for z in zones.values())
    tw_tot = sum(z[2] for z in zones.values())
    a_ch, _, tw_ch = zones[1]
    k_z = []
    for z in (0, 1, 2):
        a, wp, _ = zones[z]
        if a > 0.0 and wp > 0.0:
            xm = lb - 1.0 if z == 0 else (rb + 1.0 if z == 2 else 0.5 * (lb + rb))
            n = get_n(xm)
            k_z.append((1.4859186 / n) * a * (a / wp) ** (2.0 / 3.0))
        else:
            k_z.append(0.0)
    k_tot = sum(k_z)
    beta = sum(k * k / zones[z][0] for z, k in enumerate(k_z) if zones[z][0] > 0.0) * a_tot / (k_tot * k_tot)
    z_tot = ws - a_tot / tw_tot if tw_tot > 0.0 else min(y)
    z_ch = ws - a_ch / tw_ch if tw_ch > 0.0 else min(y)
    return {
        "area": a_tot, "tw": tw_tot, "k": k_tot, "moment": moment,
        "beta": beta, "z_tot": z_tot, "z_ch": z_ch,
    }


def solve_term_case(xu, xt, xd, qu, qt, lu, lt, ang_deg, ws_dn, add_w, add_f, old_formula):
    """Solve single-junction balance (US units) with old or new momentum terms."""
    qd = qu + qt
    pd = xs_hydraulics_us(xd, ws_dn)
    sf_d = pd["beta"] * qd * qd / (32.174 * pd["area"]) + pd["moment"]
    zd = pd["z_ch"] if old_formula else pd["z_tot"]
    c = math.cos(math.radians(ang_deg))

    def excess(w):
        pu = xs_hydraulics_us(xu, w)
        pt = xs_hydraulics_us(xt, w)
        sf_u = pu["beta"] * qu * qu / (32.174 * pu["area"]) + pu["moment"]
        sf_t = pt["beta"] * qt * qt / (32.174 * pt["area"]) + pt["moment"]
        tot = sf_u + sf_t * c - sf_d
        for p, q, L, along in ((pu, qu, lu, 1.0), (pt, qt, lt, c)):
            if L <= 0.0:
                continue
            zi = p["z_ch"] if old_formula else p["z_tot"]
            share = q / qd
            if old_formula:
                vol = 0.5 * L * (p["area"] * along + pd["area"] * share)
                sf_bar = ((q + qd) / (p["k"] + pd["k"])) ** 2
            else:
                vol = L * (0.25 * p["area"] * along + 0.5 * pd["area"] * share)
                sf_bar = ((q + qd) / (0.5 * p["k"] + pd["k"])) ** 2
            s0 = (zi - zd) / L
            if add_w:
                tot += s0 * vol
            if add_f:
                tot -= sf_bar * vol
        return tot

    lo, hi = 71.5, 82.0
    for _ in range(60):
        mid = 0.5 * (lo + hi)
        if excess(mid) < 0.0:
            lo = mid
        else:
            hi = mid
    ws = 0.5 * (lo + hi)
    pu, pt = xs_hydraulics_us(xu, ws), xs_hydraulics_us(xt, ws)
    sf_u = pu["beta"] * qu * qu / (32.174 * pu["area"]) + pu["moment"]
    sf_t = pt["beta"] * qt * qt / (32.174 * pt["area"]) + pt["moment"]
    # Net external force implied at the root: W_x - F_f = SF_d - (SF_u + SF_t cos theta)
    net = sf_d - (sf_u + sf_t * c)
    return ws, net


def run_reconstructed_sensitivity(folder):
    """Compare old vs new formulas on the sensitivity suite documented in junction_findings.md."""
    files = find_plan_files(folder, "p02")
    if not files:
        return
    geom, hdf, flow, plan_path = files
    p_iso, meta = build_coupled_payload(geom, hdf, flow, plan_path, exact_dn_wsel=True)
    n_up = len(meta["up_rms"])
    xu0 = p_iso["cross_sections"][n_up - 1]
    xd0 = p_iso["cross_sections"][n_up]
    xt0 = p_iso["tributary_cross_sections"][-1]
    ws_dn = float(meta["dn_ws"][0])

    def inbank(xs):
        out = json.loads(json.dumps(xs))
        out["y"] = [78.0 if (not ob and abs(y - 75.0) < 1e-6) else y
                    for y, ob in zip(out["y"], out["is_overbank"])]
        return out

    def shift_bed(xs, dz):
        out = json.loads(json.dumps(xs))
        out["y"] = [y + dz if y < 65.0 else y for y in out["y"]]
        return out

    def set_n(xs, nval):
        out = json.loads(json.dumps(xs))
        out["n_values"] = [nval for _ in out["n_values"]]
        return out

    xt_inb = inbank(xt0)

    # Weight-only cases from junction_findings.md Table 5.2B (Obs W_x in ft^3)
    w_cases = [
        ("w_tr_inb", xu0, xt_inb, xd0, 3000, 1100, 80, 70, 45, 127.01),
        ("w_inb_ang60", xu0, xt_inb, xd0, 3000, 1100, 80, 70, 60, 184.65),
        ("w_inb_up1", shift_bed(xu0, 1.0), xt_inb, xd0, 3000, 1100, 80, 70, 45, 257.31),
        ("w_inb_tr1", xu0, shift_bed(xt_inb, 1.0), xd0, 3000, 1100, 80, 70, 45, 172.63),
        ("w_inb_eqQ", xu0, xt_inb, xd0, 2050, 2050, 80, 70, 45, 142.55),
        ("t_wonly_45", xu0, xt0, xd0, 3000, 1100, 80, 70, 45, 215.45),
        ("w_ang42", xu0, xt0, xd0, 3000, 1100, 80, 70, 42, 202.08),
        ("a_wonly_60", xu0, xt0, xd0, 3000, 1100, 80, 70, 60, 292.99),
    ]
    print("\n=== Reconstructed Weight-Only Sensitivity Runs (junction_findings.md Table 5.2B) ===")
    print(f"  {'Case':<14} {'RAS W_x':>9} {'Old W_x':>9} {'Old Err':>9} {'New W_x':>9} {'New Err':>9}")
    old_errs, new_errs = [], []
    for name, xu, xt, xd, qu, qt, lu, lt, ang, obs in w_cases:
        _, w_old = solve_term_case(xu, xt, xd, qu, qt, lu, lt, ang, ws_dn, True, False, True)
        _, w_new = solve_term_case(xu, xt, xd, qu, qt, lu, lt, ang, ws_dn, True, False, False)
        old_errs.append(abs(w_old - obs))
        new_errs.append(abs(w_new - obs))
        print(f"  {name:<14} {obs:9.2f} {w_old:9.2f} {w_old - obs:+9.2f} {w_new:9.2f} {w_new - obs:+9.2f}")
    print(f"  Mean |Err| (ft^3): Old {np.mean(old_errs):.2f} -> New {np.mean(new_errs):.2f} | Max: Old {np.max(old_errs):.2f} -> New {np.max(new_errs):.2f}")

    # Friction-only cases from junction_findings.md Table 5.2C (Obs F_f in ft^3)
    f_cases = [
        ("f_80_0_45", xu0, xt0, xd0, 3000, 1100, 80, 0, 45, 40.51),
        ("n_up_05", set_n(xu0, 0.05), xt0, xd0, 3000, 1100, 80, 0, 45, 53.64),
        ("n_up_10", set_n(xu0, 0.10), xt0, xd0, 3000, 1100, 80, 0, 45, 62.90),
        ("n_dn_05", xu0, xt0, set_n(xd0, 0.05), 3000, 1100, 80, 0, 45, 97.57),
        ("f_Lu160", xu0, xt0, xd0, 3000, 1100, 160, 70, 45, 90.35),
        ("t_fonly_45", xu0, xt0, xd0, 3000, 1100, 80, 70, 45, 49.22),
        ("f_Lt700_45", xu0, xt0, xd0, 3000, 1100, 0, 700, 45, 96.71),
        ("f_Lt700_60", xu0, xt0, xd0, 3000, 1100, 0, 700, 60, 83.58),
        ("f_Lu400_eqQ", xu0, xt0, xd0, 2050, 2050, 400, 0, 45, 117.23),
        ("f_Lt400_eqQ", xu0, xt0, xd0, 2050, 2050, 0, 400, 45, 121.62),
    ]
    print("\n=== Reconstructed Friction-Only Sensitivity Runs (junction_findings.md Table 5.2C) ===")
    print(f"  {'Case':<14} {'RAS F_f':>9} {'Old F_f':>9} {'Old Err':>9} {'New F_f':>9} {'New Err':>9}")
    old_errs, new_errs = [], []
    for name, xu, xt, xd, qu, qt, lu, lt, ang, obs in f_cases:
        _, net_old = solve_term_case(xu, xt, xd, qu, qt, lu, lt, ang, ws_dn, False, True, True)
        _, net_new = solve_term_case(xu, xt, xd, qu, qt, lu, lt, ang, ws_dn, False, True, False)
        f_old, f_new = -net_old, -net_new
        old_errs.append(abs(f_old - obs))
        new_errs.append(abs(f_new - obs))
        print(f"  {name:<14} {obs:9.2f} {f_old:9.2f} {f_old - obs:+9.2f} {f_new:9.2f} {f_new - obs:+9.2f}")
    print(f"  Mean |Err| (ft^3): Old {np.mean(old_errs):.2f} -> New {np.mean(new_errs):.2f} | Max: Old {np.max(old_errs):.2f} -> New {np.max(new_errs):.2f}")

    # Live engine coupled angle sweep (W=1, F=1) showing guardrail drop W_x + EG_i >= EG_3 clamp
    print("\n=== Live Engine Angle Sweep (W=1, F=1, isolated from RAS WS_dn=75.0378) ===")
    print(f"  {'Angle':>6} {'WS_up':>9} {'WS_tr':>9} {'Note'}")
    for ang in (0, 15, 30, 35, 40, 42, 45, 50, 60):
        p = json.loads(json.dumps(p_iso))
        p["junction_tributary_angle"] = float(ang)
        r = json.loads(stream1d._stream1d.solve_steady_json(json.dumps(p)))
        wu, wt = r["wsel"][n_up - 1], r["tributary_wsel"][-1]
        note = "Spruce clamped to EG_3" if abs(wt - wu) > 1e-4 else ""
        print(f"  {ang:5d}d {wu:9.4f} {wt:9.4f} {note}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", default=DEFAULT_DIR)
    parser.add_argument("--no-sensitivity", action="store_true",
                        help="skip scanning sibling sensitivity folders")
    args = parser.parse_args()

    for plan in ("p01", "p02"):
        compare_plan(args.folder, plan, verbose=True)

    if args.no_sensitivity:
        return 0

    parent = os.path.dirname(os.path.abspath(args.folder))
    sens_dirs = sorted(
        d for d in os.listdir(parent)
        if os.path.isdir(os.path.join(parent, d)) and d.startswith(SENSITIVITY_PREFIXES)
    )
    if sens_dirs:
        print("\n=== Saved sensitivity folders (p02) ===")
        populated, empty = [], []
        for d in sens_dirs:
            s = compare_plan(os.path.join(parent, d), "p02", verbose=False)
            if s is None:
                empty.append(d)
            else:
                populated.append((d, s))

        if populated:
            print(f"  {'Folder':<16} {'Flags':<12} {'IsoUpErr':>9} {'IsoTrErr':>9} {'MeanAbs':>8} {'MaxAbs':>8}")
            for d, s in populated:
                print(f"  {d:<16} {str(s['flags']):<12} {s['iso_err_up']:+9.4f} {s['iso_err_tr']:+9.4f} {s['mean_abs']:8.4f} {s['max_abs']:8.4f}")
        if empty:
            print(f"  ({len(empty)} sensitivity folders have no saved .p02.hdf files on disk: {', '.join(empty)})")

    run_reconstructed_sensitivity(args.folder)
    return 0


if __name__ == "__main__":
    sys.exit(main())
