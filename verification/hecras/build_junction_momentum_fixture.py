"""Build verification/fixtures/hecras_junction_momentum.json from saved HEC-RAS 7.0.2 runs.

Reads the 11 Example 10 p02 (momentum, weight and friction on) sensitivity runs under
/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras/chk_* and stores the shared base
geometry plus each run's junction inputs and HEC-RAS water, energy, and critical levels
from their HDF files.

Also provides --hand to reproduce the revQ and revQb junction levels by pure-Python
hand calculation (momentum excess check at critical depth plus standard-step energy
fallback) without invoking the Rust solver.

Usage:
    python verification/hecras/build_junction_momentum_fixture.py
    python verification/hecras/build_junction_momentum_fixture.py --hand
"""
import argparse
import json
import math
import os
import sys

import h5py

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "hecras"))
sys.path.insert(0, os.path.join(REPO_ROOT, "verification", "oracle"))

import compare_junction as cj  # noqa: E402
import compare_steady_project as csp  # noqa: E402

DEFAULT_ROOT = "/mnt/c/Users/jason/AppData/Local/Temp/stream1d_hecras"
DEFAULT_OUT = os.path.join(REPO_ROOT, "verification", "fixtures", "hecras_junction_momentum.json")
CASES = [
    "base",
    "ang00",
    "ang15",
    "ang30",
    "ang40",
    "ang60",
    "ang80",
    "long",
    "eqQ",
    "revQ",
    "revQb",
    "t1100_m400",
    "t1100_m400_70",
    "t1100_m700",
    "t1100_m700_30",
    "t1500_m1000",
    "t1400",
    "t1800",
    "t2200",
    "t2600",
]


def read_hdf_series(geom_path, hdf_path, profile=0):
    """Read aligned water surface, energy grade, and critical WSEL arrays from a HEC-RAS HDF."""
    reaches = csp.read_geometry(geom_path)
    jinfo = cj.read_junction_info(geom_path)
    dn_key = jinfo["dn"][0]
    up_keys = jinfo["up"]
    main_idx = next((k for k, r in enumerate(up_keys) if r[0] == dn_key[0]), 0)
    trib_idx = next(k for k in range(len(up_keys)) if k != main_idx)
    up_key = up_keys[main_idx]
    tr_key = up_keys[trib_idx]

    with h5py.File(hdf_path, "r") as f:
        cs = f["Results/Steady/Output/Output Blocks/Base Output/Steady Profiles/Cross Sections"]
        add = cs["Additional Variables"]
        attrs = f["Results/Steady/Output/Geometry Info/Cross Section Attributes"][:]
        names = [
            (
                row["River"].decode("latin1").strip(),
                row["Reach"].decode("latin1").strip(),
                row["Station"].decode("latin1").strip(),
            )
            for row in attrs
        ]
        ws_all = cs["Water Surface"][profile]
        eg_all = cs["Energy Grade"][profile]
        crit_all = add["Critical Water Surface"][profile]

    def pick(key, arr):
        river, reach_name = key
        out = []
        for xs in reaches[key]["sections"]:
            idx = next(
                k
                for k, n in enumerate(names)
                if n[0] == river
                and n[1] == reach_name
                and csp.number(n[2].split()[0]) == csp.number(xs["rm"])
            )
            out.append(round(float(arr[idx]), 6))
        return out

    return {
        "hecras_wsel": pick(up_key, ws_all) + pick(dn_key, ws_all),
        "hecras_eg": pick(up_key, eg_all) + pick(dn_key, eg_all),
        "hecras_critical_wsel": pick(up_key, crit_all) + pick(dn_key, crit_all),
        "hecras_tributary_wsel": pick(tr_key, ws_all),
        "hecras_tributary_eg": pick(tr_key, eg_all),
        "hecras_tributary_critical_wsel": pick(tr_key, crit_all),
    }


def build_fixture(root_dir, out_path):
    base_dir = os.path.join(root_dir, "chk_base")
    geom0, hdf0, flow0, plan0 = cj.find_plan_files(base_dir, "p02")
    base_payload, base_meta = cj.build_coupled_payload(geom0, hdf0, flow0, plan0, exact_dn_wsel=False)

    cases = []
    for name in CASES:
        folder = os.path.join(root_dir, "chk_" + name)
        files = cj.find_plan_files(folder, "p02")
        if not files:
            raise FileNotFoundError(f"Missing p02 files in {folder}")
        geom, hdf, flow, plan = files
        _, meta = cj.build_coupled_payload(geom, hdf, flow, plan, exact_dn_wsel=False)
        series = read_hdf_series(geom, hdf)
        cases.append(
            {
                "name": name,
                "flow_rate": meta["up_q"],
                "tributary_flow_rate": meta["tr_q"],
                "junction_upper_length": meta["up_len"],
                "junction_tributary_length": meta["tr_len"],
                "junction_main_angle": meta["up_ang"],
                "junction_tributary_angle": meta["tr_ang"],
                "add_weight": bool(meta["flags"][1] == -1),
                "add_friction": bool(meta["flags"][2] == -1),
                **series,
            }
        )

    fixture = {
        "source": (
            "HEC-RAS 7.0.2 runs of Applications Guide Example 10 (JUNCTION.prj, plan p02 "
            "momentum method with weight and friction enabled) across tributary angles, "
            "junction lengths, and flow splits. Feet and cfs."
        ),
        "n_upper_sections": len(base_meta["up_rms"]),
        "base_junction_upper_length": base_meta["up_len"],
        "upper_rms": base_meta["up_rms"],
        "lower_rms": base_meta["dn_rms"],
        "tributary_rms": base_meta["tr_rms"],
        "base_payload": base_payload,
        "cases": cases,
    }

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(fixture, fh, indent=2)
        fh.write("\n")
    print(f"Wrote {out_path} ({len(cases)} cases, {os.path.getsize(out_path)} bytes)")
    return fixture


def xs_props_us(xs, ws, q):
    """Exact trapezoidal section hydraulics in US units (g = 32.174 ft/s^2)."""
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
    alpha = sum(k ** 3 / zones[z][0] ** 2 for z, k in enumerate(k_z) if zones[z][0] > 0.0) * a_tot ** 2 / (k_tot ** 3)
    beta = sum(k ** 2 / zones[z][0] for z, k in enumerate(k_z) if zones[z][0] > 0.0) * a_tot / (k_tot ** 2)
    hv = alpha * (q / a_tot) ** 2 / (2.0 * 32.174)
    sf = beta * q * q / (32.174 * a_tot) + moment
    z_tot = ws - a_tot / tw_tot if tw_tot > 0.0 else min(y)
    return {
        "area": a_tot,
        "tw": tw_tot,
        "k": k_tot,
        "alpha": alpha,
        "beta": beta,
        "hv": hv,
        "eg": ws + hv,
        "sf": sf,
        "z_tot": z_tot,
    }


def parabolic_critical_ws(xs, q, start_fraction=0.9):
    """HEC-RAS CRIT_PAR parabolic minimum-energy search in US units."""
    y_min = min(xs["y"])
    banks = [xs["y"][i] for i, ob in enumerate(xs["is_overbank"]) if not ob]
    bank_min = min(banks[0], banks[-1])
    min_wsel = y_min + 0.01
    w1 = y_min + start_fraction * (bank_min - y_min) + 0.01
    e1 = xs_props_us(xs, w1, q)["eg"]
    ntry = 2
    while ntry < 60:
        htinc = max(0.05 * (w1 - min_wsel), 0.01)
        e2 = xs_props_us(xs, w1 + htinc, q)["eg"]
        e3 = xs_props_us(xs, w1 + 2.0 * htinc, q)["eg"]
        ntry += 2
        d1, d2 = e2 - e1, e3 - e2
        dd = d2 - d1
        if dd > 1e-12:
            u = max(-10.0, min(10.0, 0.5 - d1 / dd))
        else:
            u = 10.0 if d1 < 0.0 else -10.0
        w_new = max(min_wsel, w1 + u * htinc)
        for _ in range(21):
            if ntry >= 60:
                return w1
            e_new = xs_props_us(xs, w_new, q)["eg"]
            ntry += 1
            if abs(w_new - w1) < 0.02 and abs(e_new - e1) < 0.01:
                return w_new
            if e_new <= e1:
                w1, e1 = w_new, e_new
                break
            w_new = max(min_wsel, w_new + 0.7 * (w1 - w_new))
    return w1


def hand_solve_energy_step(xs_us, q_us, xs_ds, q_ds, ws_ds, length):
    """Pure-Python standard-step energy balance across a junction branch."""
    p_ds = xs_props_us(xs_ds, ws_ds, q_ds)
    cc = xs_us.get("coeff_contraction") or 0.1
    ce = xs_us.get("coeff_expansion") or 0.3
    wc = parabolic_critical_ws(xs_us, q_us)

    def resid(w):
        p_us = xs_props_us(xs_us, w, q_us)
        sf_bar = ((q_us + q_ds) / (p_us["k"] + p_ds["k"])) ** 2
        hf = length * sf_bar
        dhv = p_us["hv"] - p_ds["hv"]
        # Going downstream: hv_ds > hv_us is contraction (C_c); hv_us > hv_ds is expansion (C_e).
        he = (ce if dhv > 0.0 else cc) * abs(dhv)
        return p_us["eg"] - (p_ds["eg"] + hf + he)

    if resid(wc) > 0.0:
        return wc, True
    lo, hi = wc, wc + 15.0
    for _ in range(60):
        mid = 0.5 * (lo + hi)
        if resid(mid) < 0.0:
            lo = mid
        else:
            hi = mid
    return 0.5 * (lo + hi), False


def run_hand_verification(fixture):
    """Reproduce all junction cases by hand calculation and check revQ/revQb."""
    n_up = fixture["n_upper_sections"]
    xu = fixture["base_payload"]["cross_sections"][n_up - 1]
    xd = fixture["base_payload"]["cross_sections"][n_up]
    xt = fixture["base_payload"]["tributary_cross_sections"][-1]

    print("=== Pure-Python Hand Calculation (isolated from HEC-RAS WS_dn) ===")
    print(f"  {'Case':<6} {'ex(yc,WF)':>10} {'Mode':<10} {'RAS_up':>8} {'Hand_up':>8} {'ErrU':>7} {'RAS_tr':>8} {'Hand_tr':>8} {'ErrT':>7}")
    for c in fixture["cases"]:
        qu, qt = c["flow_rate"], c["tributary_flow_rate"]
        qd = qu + qt
        lu, lt = c["junction_upper_length"], c["junction_tributary_length"]
        ang = c["junction_tributary_angle"]
        cos_a = math.cos(math.radians(ang))
        ws_dn = c["hecras_wsel"][n_up]
        ras_up = c["hecras_wsel"][n_up - 1]
        ras_tr = c["hecras_tributary_wsel"][-1]
        pd = xs_props_us(xd, ws_dn, qd)
        cu = parabolic_critical_ws(xu, qu)
        ct = parabolic_critical_ws(xt, qt)
        start = max(cu, ct)

        def excess(w, use_w=True):
            pu = xs_props_us(xu, w, qu)
            pt = xs_props_us(xt, w, qt)
            tot = pu["sf"] + pt["sf"] * cos_a - pd["sf"]
            for p, q, L, along in ((pu, qu, lu, 1.0), (pt, qt, lt, cos_a)):
                if L <= 0.0:
                    continue
                vol = L * (0.25 * p["area"] * along + 0.5 * pd["area"] * (q / qd))
                s0 = (p["z_tot"] - pd["z_tot"]) / L if use_w else 0.0
                sf_bar = ((q + qd) / (0.5 * p["k"] + pd["k"])) ** 2
                tot += (s0 - sf_bar) * vol
            return tot

        ex_start = excess(start, True)
        if ex_start >= 0.0:
            # Momentum with weight cannot balance above critical depth -> Energy fallback.
            hu, _ = hand_solve_energy_step(xu, qu, xd, qd, ws_dn, lu)
            ht, _ = hand_solve_energy_step(xt, qt, xd, qd, ws_dn, lt)
            mode = "energy"
        else:
            def root(use_w):
                lo, hi = start, 85.0
                for _ in range(60):
                    mid = 0.5 * (lo + hi)
                    if excess(mid, use_w) < 0.0:
                        lo = mid
                    else:
                        hi = mid
                return 0.5 * (lo + hi)

            w = root(True)
            if xs_props_us(xu, w, qu)["eg"] < pd["eg"] or xs_props_us(xt, w, qt)["eg"] < pd["eg"]:
                w = root(False)
                mode = "mom(noW)"
            else:
                mode = "momentum"

            def clamp_eg(xs, q, w0):
                if xs_props_us(xs, w0, q)["eg"] >= pd["eg"]:
                    return w0
                lo, hi = w0, pd["eg"]
                for _ in range(50):
                    mid = 0.5 * (lo + hi)
                    if xs_props_us(xs, mid, q)["eg"] >= pd["eg"]:
                        hi = mid
                    else:
                        lo = mid
                return 0.5 * (lo + hi)

            hu = clamp_eg(xu, qu, w)
            ht = clamp_eg(xt, qt, w)

        print(
            f"  {c['name']:<6} {ex_start:+10.2f} {mode:<10} "
            f"{ras_up:8.4f} {hu:8.4f} {hu - ras_up:+7.4f} "
            f"{ras_tr:8.4f} {ht:8.4f} {ht - ras_tr:+7.4f}"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=DEFAULT_ROOT, help="Directory holding chk_* folders")
    parser.add_argument("--out", default=DEFAULT_OUT, help="Output JSON fixture path")
    parser.add_argument("--hand", action="store_true", help="Run pure-Python hand verification")
    args = parser.parse_args()

    fixture = build_fixture(args.root, args.out)
    if args.hand:
        run_hand_verification(fixture)


if __name__ == "__main__":
    main()
