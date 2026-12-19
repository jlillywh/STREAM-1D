"""Tabulate all 20-trial (N=20) events and MIX_NEXT restarts across the 15 HEC-RAS 7.0.2 mixed-flow runs.

Reads the saved HEC-RAS 7.0.2 runs under /mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras
(cc_p02_log, mx_*, hold_*), compares each run against stream1d.solve_steady, and verifies
HEC-RAS WSCHECK decisions directly against the logged SUBCRITICAL/SUPERCRITICAL MOMENTUM values
and final HDF water surface elevations.

Usage:
    python verification/hecras/tabulate_mixed_logs.py
"""
import argparse
import math
import os
import re
import sys

import numpy as np
import stream1d

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "oracle"))

import compare_steady_project as csp  # noqa: E402

DEFAULT_BASE = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras"

RUNS = [
    ("cc_p02_log", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("mx_q25", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("mx_q50", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("mx_q75", "CRITCREK.g02", "CRITCREK.p02", None),
    ("mx_q150", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("mx_coarse", "CRITCREK.g01", "CRITCREK.p01", None),
    ("mx_beaver", "BEAVCREK.g01", "BEAVCREK.p01", "BEAVCREK.LOG"),
    ("hold_0_15", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_0_35", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_0_6", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_0_9", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_1_15", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_1_3", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_1_75", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
    ("hold_2_2", "CRITCREK.g02", "CRITCREK.p02", "CRITCREK.LOG"),
]

G_US = 32.1740485564
KN_US = 1.4859186


def norm_rs(rs):
    return rs.strip().rstrip("*")


def specific_force_us(xs, q, w):
    """Compute HEC-RAS specific force SF = beta*Q^2/(g*A) + A*ybar (ft^3) at elevation w (ft)."""
    pts = list(zip(xs["x"], xs["y"]))
    lb, rb = xs["banks"]
    ns, nv = xs["n_stations"], xs["n_values"]

    def n_at(x):
        val = nv[0]
        for s, v in zip(ns, nv):
            if x >= s - 1e-9:
                val = v
        return val

    breaks = sorted(set([lb, rb] + list(ns)))
    poly = [pts[0]]
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        if x1 > x0:
            for b in breaks:
                if x0 < b < x1:
                    poly.append((b, y0 + (y1 - y0) * (b - x0) / (x1 - x0)))
        poly.append((x1, y1))

    zones = {0: [0.0, 0.0, 0.0], 1: [0.0, 0.0, 0.0], 2: [0.0, 0.0, 0.0]}
    aybar = 0.0
    cur_a = 0.0
    cur_wp = 0.0
    cur_key = None

    def flush():
        nonlocal cur_a, cur_wp, cur_key
        if cur_a > 0.0 and cur_key is not None:
            z, nval = cur_key
            k = (KN_US / nval) * cur_a * ((cur_a / cur_wp) ** (2.0 / 3.0))
            zones[z][0] += cur_a
            zones[z][1] += cur_wp
            zones[z][2] += k
        cur_a = 0.0
        cur_wp = 0.0
        cur_key = None

    for (x0, y0), (x1, y1) in zip(poly, poly[1:]):
        if x1 <= x0:
            continue
        xm = 0.5 * (x0 + x1)
        key = (0 if xm < lb else (2 if xm > rb else 1), n_at(xm))
        if y0 >= w and y1 >= w:
            flush()
            continue
        if key != cur_key:
            flush()
            cur_key = key
        if y0 < w and y1 < w:
            d0, d1 = w - y0, w - y1
            dx = x1 - x0
            a = 0.5 * (d0 + d1) * dx
            cur_a += a
            cur_wp += math.hypot(dx, y1 - y0)
            aybar += (d0 * d0 + d0 * d1 + d1 * d1) * dx / 6.0
        elif y0 < w and y1 >= w:
            t = (w - y0) / (y1 - y0)
            xc = x0 + t * (x1 - x0)
            d0 = w - y0
            dx = xc - x0
            cur_a += 0.5 * d0 * dx
            cur_wp += math.hypot(dx, d0)
            aybar += (d0 * d0) * dx / 6.0
            flush()
        else:
            flush()
            cur_key = key
            t = (w - y0) / (y1 - y0)
            xc = x0 + t * (x1 - x0)
            d1 = w - y1
            dx = x1 - xc
            cur_a += 0.5 * d1 * dx
            cur_wp += math.hypot(dx, d1)
            aybar += (d1 * d1) * dx / 6.0
    flush()

    a_tot = sum(v[0] for v in zones.values())
    k_tot = sum(v[2] for v in zones.values())
    if a_tot <= 1e-9 or k_tot <= 1e-9:
        return float("nan")
    num = sum((v[2] * v[2]) / v[0] for v in zones.values() if v[0] > 0.0)
    beta = a_tot * num / (k_tot * k_tot)
    return beta * q * q / (G_US * a_tot) + aybar


def parse_warning_stations(warnings, phrase):
    """Extract station floats (ft) from warning lines containing phrase."""
    stations = set()
    for w in warnings:
        if phrase in w:
            tail = w.split("at station ", 1)[-1]
            for m in re.findall(r"\d+(?:\.\d+)?", tail):
                stations.add(round(float(m), 2))
    return stations


def parse_log(log_path):
    """Extract all N=20 events, MIX_NEXT restarts, and MIX_CHCK momentum records from a Level-6 log."""
    with open(log_path, "r", encoding="latin-1") as fh:
        lines = fh.readlines()

    pass_name = "SUB"
    cur_rs = None
    in_mix_next = False
    n20_events = []
    mix_next_events = []
    sub_summary = {}
    mix_momentum = {}

    trial_re = re.compile(
        r"^\s*(\d+)\s+(-?\d+\.\d+)\s+(-?\d+\.\d+)\s+(-?\d+\.\d+)\s+(-?\d+\.\d+)"
    )
    summary_re = re.compile(
        r"^(\S+)\s+(\d+\.\d+)\s+(\d+\.\d+)\s+(\d+)\s+(\d+\.\d+)\s+(\d+\.?\d*)"
    )

    i = 0
    while i < len(lines):
        line = lines[i]
        if "FLOW IS SUBCRITICAL?" in line:
            pass_name = "SUP" if line.strip().endswith("F") else "SUB"

        if "**** MIX_NEXT ****" in line:
            in_mix_next = True
        elif "**** EXIT MIX_NEXT ****" in line:
            in_mix_next = False

        if in_mix_next and "Downstream check found a critical water surface at" in line:
            if i + 1 < len(lines):
                m = re.search(r"cross section\s*([0-9.]+)\*?", lines[i + 1])
                if m:
                    mix_next_events.append(norm_rs(m.group(1)))

        if "At river station" in line:
            cur_rs = norm_rs(line.split("At river station", 1)[1].strip())

        if "SUBCRITICAL MOMENTUM AT THIS CROSS SECTION IS" in line and cur_rs is not None:
            m = re.search(r"IS\s+(\d+\.?\d*)", line)
            if m:
                mix_momentum.setdefault(cur_rs, {})["sub_m"] = float(m.group(1))
        if "SUPERCRITICAL MOMENTUM AT THIS CROSS SECTION IS" in line and cur_rs is not None:
            m = re.search(r"IS\s+(\d+\.?\d*)", line)
            if m:
                mix_momentum.setdefault(cur_rs, {})["sup_m"] = float(m.group(1))
        if "SUBCRITICAL FLOW CONTROLS" in line and cur_rs is not None:
            mix_momentum.setdefault(cur_rs, {})["control"] = "SUB"
        if "SUPERCRITICAL FLOW CONTROLS" in line and cur_rs is not None:
            mix_momentum.setdefault(cur_rs, {})["control"] = "SUP"

        m_sum = summary_re.match(line.strip())
        if m_sum and "." in m_sum.group(2) and "." in m_sum.group(3):
            rs = norm_rs(m_sum.group(1))
            ws_fin = float(m_sum.group(2))
            eg_fin = float(m_sum.group(3))
            ntrials = int(m_sum.group(4))
            err_fin = float(m_sum.group(5))
            if pass_name == "SUB":
                sub_summary[rs] = (ntrials, err_fin, ws_fin, eg_fin)
            if ntrials == 20:
                # Scan back to the start of STD_REAL and pick the trial matching err_fin.
                best_trial = None
                for k in range(i - 1, max(-1, i - 400), -1):
                    if "**** STD_REAL ****" in lines[k]:
                        break
                    if "ASSUMED    CALC" in lines[k] and k + 1 < i:
                        mt = trial_re.match(lines[k + 1])
                        if mt:
                            t_ws = float(mt.group(2))
                            c_ws = float(mt.group(3))
                            t_err = abs(float(mt.group(4)))
                            gap = abs(t_err - err_fin)
                            if best_trial is None or gap < best_trial[0]:
                                best_trial = (gap, t_ws, c_ws)
                trial_ws = best_trial[1] if best_trial else None
                calc_ws = best_trial[2] if best_trial else ws_fin
                n20_events.append(
                    {
                        "rs": rs,
                        "pass": pass_name,
                        "err": err_fin,
                        "trial": trial_ws,
                        "calc": calc_ws,
                        "summary_ws": ws_fin,
                        "summary_eg": eg_fin,
                    }
                )
        i += 1

    return n20_events, mix_next_events, sub_summary, mix_momentum


def classify_hecras_n20(ev, xs, q, hec_ws, hec_crit, mix_mom, sub_pass_mom):
    """Determine HEC-RAS WSCHECK decision (KEEP_MIN_ERR vs DEFAULT_CRIT) from log momentum + HDF."""
    rs = ev["rs"]
    calc = ev["calc"]
    if calc is None:
        calc = ev["summary_ws"]
    sf_calc = specific_force_us(xs, q, calc)
    sf_crit = specific_force_us(xs, q, hec_crit)

    mom = mix_mom.get(rs, {})
    if ev["pass"] == "SUB":
        if "sub_m" in mom:
            m_log = mom["sub_m"]
            if abs(m_log - sf_crit) < abs(m_log - sf_calc):
                return f"DEFAULT_CRIT (subM={m_log:.0f} vs crit {sf_crit:.0f}, calc {sf_calc:.0f})"
            return f"KEEP_MIN_ERR (subM={m_log:.0f} vs calc {sf_calc:.0f}, crit {sf_crit:.0f})"
        # No MIX_CHCK reached this section: compare HDF final WSEL directly.
        if abs(hec_ws - hec_crit) <= 0.005:
            return f"DEFAULT_CRIT (HDF={hec_ws:.4f} == crit)"
        return f"KEEP_MIN_ERR (HDF={hec_ws:.4f} vs calc {calc:.2f})"
    else:
        if "sup_m" in mom:
            m_log = mom["sup_m"]
            if abs(m_log - sf_crit) < abs(m_log - sf_calc):
                return f"DEFAULT_CRIT (supM={m_log:.0f} vs crit {sf_crit:.0f}, calc {sf_calc:.0f})"
            return f"KEEP_MIN_ERR (supM={m_log:.0f} vs calc {sf_calc:.0f}, crit {sf_crit:.0f})"
        if abs(hec_ws - hec_crit) <= 0.005:
            return f"DEFAULT_CRIT (HDF={hec_ws:.4f} == crit)"
        return f"KEEP_MIN_ERR (HDF={hec_ws:.4f} vs calc {calc:.2f})"


def classify_our_decision(
    ev, our_ws, our_crit, hec_ws, sub_ws, sub_min_st, sub_crit_st, mix_min_st, mix_crit_st, station_ft
):
    """Describe STREAM-1D's decision at this section."""
    st = round(station_ft, 2)
    if ev["pass"] == "SUB":
        if st in sub_crit_st or abs(sub_ws - our_crit) <= 1e-4:
            tag = "DEFAULT_CRIT"
        elif st in sub_min_st:
            tag = "KEEP_MIN_ERR"
        else:
            tag = "BALANCED"
        return f"{tag} (sub={sub_ws:.4f}, final={our_ws:.4f}, dWS={our_ws - hec_ws:+.4f})"
    if st in mix_min_st and our_ws < our_crit - 0.002:
        tag = "KEEP_MIN_ERR"
    elif abs(our_ws - our_crit) <= 0.002:
        tag = "DEFAULT_CRIT"
    elif our_ws > our_crit + 0.002:
        tag = "SUB_CONTROLS"
    else:
        tag = "SUPER_BALANCED"
    return f"{tag} (ws={our_ws:.4f}, dWS={our_ws - hec_ws:+.4f})"


def run_all(base_dir):
    all_n20 = []
    all_mix_next = []
    summaries = []
    outliers = []

    for run_name, geom_file, plan_file, log_file in RUNS:
        run_dir = os.path.join(base_dir, run_name)
        geom_path = os.path.join(run_dir, geom_file)
        plan_path = os.path.join(run_dir, plan_file)
        hdf_path = plan_path + ".hdf"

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
        flows = [float(q) for q in ras["q"][0][rows].astype(float)]

        p = csp.payload(reach, flows, float(levels[-1]), profile=0)
        p["friction_slope_method"] = csp.friction_method(plan_path)
        p["regime"] = csp.flow_regime(plan_path)
        p["upstream_wsel"] = float(levels[0])
        res = stream1d.solve_steady(p)
        p_sub = dict(p)
        p_sub["regime"] = 0
        res_sub = stream1d.solve_steady(p_sub)

        our_w = np.array(res["wsel"], dtype=float)
        our_c = np.array(res["critical_wsel"], dtype=float)
        sub_w = np.array(res_sub["wsel"], dtype=float)
        warnings = res.get("warnings", [])
        sub_warnings = res_sub.get("warnings", [])
        min_err_st = parse_warning_stations(warnings, "minimum-error water surface")
        crit_st = parse_warning_stations(warnings, "defaulted to critical depth")
        sub_min_st = parse_warning_stations(sub_warnings, "minimum-error water surface")
        sub_crit_st = parse_warning_stations(sub_warnings, "defaulted to critical depth")

        diff = our_w - levels
        abs_diff = np.abs(diff)
        run_outliers = []
        for idx, xs in enumerate(reach["sections"]):
            if abs_diff[idx] > 0.05:
                run_outliers.append(
                    (run_name, xs["rm"], float(levels[idx]), float(our_w[idx]), float(diff[idx]), float(crits[idx]), float(our_c[idx]))
                )
        outliers.extend(run_outliers)
        summaries.append(
            (run_name, len(levels), float(abs_diff.mean()), float(abs_diff.max()), len(run_outliers))
        )

        if log_file is None:
            continue
        log_path = os.path.join(run_dir, log_file)
        if not os.path.exists(log_path):
            continue

        n20_events, mix_next_events, sub_summary, mix_momentum = parse_log(log_path)
        rs_to_idx = {norm_rs(xs["rm"]): idx for idx, xs in enumerate(reach["sections"])}

        for ev in n20_events:
            idx = rs_to_idx[ev["rs"]]
            xs = reach["sections"][idx]
            st_ft = p["cross_sections"][idx]["station"]
            hec_dec = classify_hecras_n20(
                ev, xs, flows[idx], float(levels[idx]), float(crits[idx]), mix_momentum, sub_summary
            )
            our_dec = classify_our_decision(
                ev,
                float(our_w[idx]),
                float(our_c[idx]),
                float(levels[idx]),
                float(sub_w[idx]),
                sub_min_st,
                sub_crit_st,
                min_err_st,
                crit_st,
                st_ft,
            )
            all_n20.append(
                {
                    "run": run_name,
                    "rs": ev["rs"],
                    "pass": ev["pass"],
                    "err": ev["err"],
                    "trial": ev["trial"],
                    "calc": ev["calc"],
                    "crit": float(crits[idx]),
                    "hec_dec": hec_dec,
                    "our_dec": our_dec,
                }
            )

        for rs in mix_next_events:
            idx = rs_to_idx[rs]
            st_ft = round(p["cross_sections"][idx]["station"], 2)
            sub_info = sub_summary.get(rs)
            sub_note = f"SUB N={sub_info[0]} err={sub_info[1]:.4f}" if sub_info else "SUB defaulted"
            our_crit_flag = st_ft in sub_crit_st or abs(float(sub_w[idx]) - float(our_c[idx])) <= 1e-4
            all_mix_next.append(
                {
                    "run": run_name,
                    "rs": rs,
                    "crit": float(crits[idx]),
                    "hec_dec": f"RESTART ({sub_note})",
                    "our_dec": (
                        f"RESTART (ws={our_w[idx]:.4f}, dWS={our_w[idx] - levels[idx]:+.4f})"
                        if our_crit_flag
                        else f"SUB_VALID (ws={our_w[idx]:.4f}, dWS={our_w[idx] - levels[idx]:+.4f})"
                    ),
                }
            )

    return summaries, outliers, all_n20, all_mix_next


def format_markdown(summaries, outliers, all_n20, all_mix_next):
    out = []
    out.append("### Summary Across All 15 Mixed-Flow Runs")
    out.append("")
    out.append("| Run | Sections | Mean |dWS| (ft) | Max |dWS| (ft) | Sections > 0.05 ft |")
    out.append("|---|---:|---:|---:|---:|")
    for name, n, mean_d, max_d, n_out in summaries:
        out.append(f"| `{name}` | {n} | {mean_d:.4f} | {max_d:.4f} | {n_out} |")

    out.append("")
    out.append("### Sections With |dWS| > 0.05 ft Across All 15 Runs")
    out.append("")
    out.append("| Run | RS | HEC-RAS WS (ft) | STREAM-1D WS (ft) | dWS (ft) | HEC-RAS Crit (ft) | STREAM-1D Crit (ft) |")
    out.append("|---|---:|---:|---:|---:|---:|---:|")
    for name, rs, hw, ow, d, hc, oc in outliers:
        out.append(f"| `{name}` | {rs} | {hw:.4f} | {ow:.4f} | {d:+.4f} | {hc:.4f} | {oc:.4f} |")

    out.append("")
    out.append(f"### All 20-Trial (N=20) Events Across Logged Runs ({len(all_n20)} events)")
    out.append("")
    out.append("| Run | Section | Pass | Error (ft) | Trial (ft) | Computed (ft) | Critical (ft) | Comp - Crit (ft) | HEC-RAS Decision | STREAM-1D Decision |")
    out.append("|---|---:|:---:|---:|---:|---:|---:|---:|---|---|")
    for ev in all_n20:
        tr = f"{ev['trial']:.2f}" if ev["trial"] is not None else "n/a"
        ca = f"{ev['calc']:.2f}" if ev["calc"] is not None else "n/a"
        cc = f"{ev['calc'] - ev['crit']:+.4f}" if ev["calc"] is not None else "n/a"
        out.append(
            f"| `{ev['run']}` | {ev['rs']} | {ev['pass']} | {ev['err']:.4f} | {tr} | {ca} | {ev['crit']:.4f} | {cc} | {ev['hec_dec']} | {ev['our_dec']} |"
        )

    out.append("")
    out.append(f"### All MIX_NEXT Restarts Across Logged Runs ({len(all_mix_next)} restarts)")
    out.append("")
    out.append("| Run | Section | Critical (ft) | HEC-RAS Decision | STREAM-1D Decision |")
    out.append("|---|---:|---:|---|---|")
    for ev in all_mix_next:
        out.append(
            f"| `{ev['run']}` | {ev['rs']} | {ev['crit']:.4f} | {ev['hec_dec']} | {ev['our_dec']} |"
        )
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-dir", default=DEFAULT_BASE, help="Directory holding saved HEC-RAS runs")
    args = parser.parse_args()
    summaries, outliers, all_n20, all_mix_next = run_all(args.base_dir)
    print(format_markdown(summaries, outliers, all_n20, all_mix_next))


if __name__ == "__main__":
    main()
