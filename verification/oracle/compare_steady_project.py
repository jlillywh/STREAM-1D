"""Compare STREAM-1D with the stored steady results of any HEC-RAS project.

    python compare_steady_project.py PROJECT.g01 PROJECT.p01.hdf [--dump FILE] [--list N]

Each river reach is solved on its own. Flows and the water level at the downstream end come from the
HEC-RAS results, so junctions, storage areas and lateral weirs do not need to be modeled. Needs h5py.
"""
import argparse
import json
import os
import sys

import numpy as np

XS = "Results/Steady/Output/Output Blocks/Base Output/Steady Profiles/Cross Sections/"
GEOMETRY = "Results/Steady/Output/Geometry Info/Cross Section Only"


def columns(line, width=8):
    return [line[i:i + width].strip() for i in range(0, len(line.rstrip()), width)]


def number(text, default=None):
    text = (text or "").strip()
    return float(text) if text else default


class Lines:
    def __init__(self, path):
        with open(path, encoding="latin1") as f:
            self.lines = f.read().replace("\r", "").split("\n")

    def values(self, at, count, per_row=10):
        """`count` numbers (blank ones are None) and the line after them."""
        out = []
        while len(out) < count:
            row = columns(self.lines[at])
            out += (row + [""] * per_row)[:per_row]
            at += 1
        return [number(v) for v in out[:count]], at


def read_section(g, i):
    """Cross section from its `Type RM` line on."""
    head = [v.strip() for v in g.lines[i].split("=", 1)[1].split(",")]
    xs = {"rm": head[1].rstrip("*"), "lengths": [number(v, 0.0) for v in (head[2:5] + [""] * 3)[:3]]}
    ineffective, permanent = [], []
    while i + 1 < len(g.lines) and not g.lines[i + 1].startswith(("Type RM", "River Reach", "Junct")):
        i += 1
        line = g.lines[i]
        key, _, rest = line.partition("=")
        args = [v.strip() for v in rest.split(",")]
        if key == "#Sta/Elev":
            v, _ = g.values(i + 1, 2 * int(args[0]))
            xs["x"], xs["y"] = v[0::2], v[1::2]
        elif key == "#Mann":
            v, _ = g.values(i + 1, 3 * int(args[0]), 9)
            points = []
            for station, n in zip(v[0::3], v[1::3]):
                if station is None or not n:
                    continue
                # Some files repeat the list; the last one counts.
                if points and station <= points[0][0]:
                    points = []
                points.append((station, n))
            xs["n_stations"], xs["n_values"] = [p[0] for p in points], [p[1] for p in points]
        elif key == "Bank Sta":
            xs["banks"] = (float(args[0]), float(args[1]))
        elif key == "#XS Ineff":
            v, _ = g.values(i + 1, 3 * int(args[0]), 9)
            ineffective = [v[k:k + 3] for k in range(0, len(v), 3)]
        elif key == "Permanent Ineff":
            permanent = [f == "T" for f in columns(g.lines[i + 1])]
        elif key == "#Block Obstruct":
            v, _ = g.values(i + 1, 3 * int(args[0]), 9)
            xs["blocked"] = [v[k:k + 3] for k in range(0, len(v), 3)]
        elif key == "Levee":
            xs["levee"] = [number(v, 0.0) for v in (args + [""] * 6)[:6]]
        elif key == "Exp/Cntr":
            xs["expansion"], xs["contraction"] = float(args[0]), float(args[1])
    xs["ineffective"] = [b + [k < len(permanent) and permanent[k]] for k, b in enumerate(ineffective)]
    return xs


def read_bridge(g, i):
    head = [v.strip() for v in g.lines[i].split("=", 1)[1].split(",")]
    b = {"rm": head[1], "piers": [], "abutments": []}
    while i + 1 < len(g.lines) and not g.lines[i + 1].startswith(("Type RM", "River Reach", "Junct")):
        i += 1
        line = g.lines[i]
        if line.startswith("Deck Dist"):
            f = g.lines[i + 1].split(",")
            b.update(distance=float(f[0]), width=float(f[1]), weir=float(f[2]), skew=number(f[3], 0.0),
                     min_weir=number(f[6], 0.0), submergence=number(f[8], 0.98),
                     weir_shape=1 if len(f) > 9 and number(f[9], 0.0) != 0.0 else 0,
                     embank_slope=number(f[10], 0.0) if len(f) > 10 else 0.0)
            at = i + 2
            for side, count in (("up", int(f[4])), ("down", int(f[5]))):
                x, at = g.values(at, count)
                high, at = g.values(at, count)
                low, at = g.values(at, count)
                b[side] = (x, high, [v if v is not None else 0.0 for v in low])
        elif line.startswith("Pier Skew"):
            f = line.split("=")[1].split(",")
            w, at = g.values(i + 1, int(f[2]))
            z, at = g.values(at, int(f[2]))
            b["piers"].append((float(f[1]), w, z, float(f[3])))
        elif line.startswith("Abutment Skew"):
            count = int(line.split("=")[1].split(",")[1])
            x, at = g.values(i + 1, count)
            z, at = g.values(at, count)
            b["abutments"].append((x, z))
        elif line.startswith("BR Coef="):
            b["coef"] = [number(v) for v in line.split("=")[1].split(",")] + [None] * 12
        elif line.startswith("WSPro="):
            f = [number(v) for v in line.split("=")[1].split(",")] + [None] * 24
            ent_type = int(f[8]) if f[8] is not None else 0
            b["wspro"] = {
                "top_left": f[0],
                "top_right": f[1],
                "toe_left": f[2],
                "toe_right": f[3],
                "abutment_type": int(f[4]) if f[4] is not None else 1,
                "slope": b["embank_slope"] if "embank_slope" in b else (f[5] if f[5] is not None else 1.0),
                "abut_width": f[6],
                "centroid": f[7],
                "wingwall_angle": f[10] if ent_type == 1 else None,
                "piers_continuous": bool(f[16]) if f[16] is not None else False,
                "use_geom_mean_sf": bool(f[17]) if f[17] is not None else True,
                "use_tables": bool(f[18]) if f[18] is not None else True,
            }
        elif line.startswith("Bridge Culvert-"):
            f = line[len("Bridge Culvert-"):].split(",")
            b["add_friction"] = bool(number(f[0], 1)) if len(f) > 0 else True
            b["add_weight"] = bool(number(f[1], 1)) if len(f) > 1 else True
            b["pressure_use_energy"] = bool(number(f[2], -1)) if len(f) > 2 else True
    return b


_HEC_CULVERT_SHAPES = {
    "1": 0,  # Circular
    "2": 1,  # Box
    "3": 4,  # Pipe Arch
    "4": 5,  # Ellipse
    "5": 2,  # Arch
    "9": 3,  # ConSpan Arch
}


def read_culverts(g, i):
    """Culvert crossing: the road and its supported culvert shapes."""
    road, culverts = read_bridge(g, i), []
    while i + 1 < len(g.lines) and not g.lines[i + 1].startswith(("Type RM", "River Reach", "Junct")):
        i += 1
        key, _, rest = g.lines[i].partition("=")
        f = [v.strip() for v in rest.split(",")]
        if key in ("Culvert", "Multiple Barrel Culv") and f[0] in _HEC_CULVERT_SHAPES:
            several = key != "Culvert"
            culverts.append({
                "shape_types": _HEC_CULVERT_SHAPES[f[0]], "rises": float(f[1]), "spans": number(f[2], float(f[1])),
                "lengths": float(f[3]), "roughness_ns": float(f[4]), "entrance_loss_coeffs": float(f[5]),
                "exit_loss_coeffs": float(f[6]), "chart_numbers": int(f[7]), "scale_numbers": int(f[8]),
                "z_ups": float(f[9]), "z_downs": float(f[10 if several else 11]),
                "barrels": int(f[11]) if several else 1,
            })
        elif key == "Culvert Bottom n" and culverts:
            culverts[-1]["roughness_n_bottoms"] = float(f[0])
    return {"rm": road["rm"], "road": road, "culverts": culverts}


def culvert_fields(crossings, at):
    """`at` holds the stations of the sections."""
    flat = [(k, c["road"], v) for k, c in crossings for v in c["culverts"]]
    if not flat:
        return {}
    all_keys = list(dict.fromkeys(k for _, _, v in flat for k in v))
    out = {}
    for key in all_keys:
        if key == "roughness_n_bottoms":
            out["culvert_" + key] = [v.get(key, v["roughness_ns"]) for _, _, v in flat]
        else:
            out["culvert_" + key] = [v[key] for _, _, v in flat]
    roads = [r for _, r, _ in flat]
    out.update({
        "culvert_stations": [0.5 * (at[k] + at[k + 1]) for k, _, _ in flat],
        "culvert_approach_reach_stations": [at[k] for k, _, _ in flat],
        "culvert_departure_reach_stations": [at[k + 1] for k, _, _ in flat],
        "culvert_crest_elevs": [min(r["up"][1]) for r in roads],
        "culvert_weir_coeffs": [r["weir"] for r in roads],
        "culvert_roadway_stations": [r["up"][0] for r in roads],
        "culvert_roadway_elevations": [r["up"][1] for r in roads],
    })
    return out


def read_inline(g, i):
    """Inline structure with its gate groups; the openings are in the flow file."""
    head = [v.strip() for v in g.lines[i].split("=", 1)[1].split(",")]
    w = {"rm": head[1], "gates": [], "x": [], "y": []}
    while i + 1 < len(g.lines) and not g.lines[i + 1].startswith(("Type RM", "River Reach", "Junct")):
        i += 1
        line = g.lines[i]
        if line.startswith("#Inline Weir SE="):
            v, _ = g.values(i + 1, 2 * int(line.split("=")[1]))
            w["x"], w["y"] = v[0::2], v[1::2]
        elif line.startswith("IW Dist"):
            f = [v.strip() for v in g.lines[i + 1].split(",")]
            w.update(distance=float(f[0]), width=float(f[1]), weir=float(f[2]), shape=1 if f[6] == "-1" else 0,
                     design_head=number(f[8], 0.0))
        elif line.startswith("IW Gate Name"):
            w["gates"].append(gate_group(g.lines[i + 1]))
    return w


def read_lateral(g, i, above):
    """Lateral structure below the section `above`; `side` as in the engine."""
    head = [v.strip() for v in g.lines[i].split("=", 1)[1].split(",")]
    s = {"rm": head[1], "above": above, "gates": []}
    while i + 1 < len(g.lines) and not g.lines[i + 1].startswith(("Type RM", "River Reach", "Junct")):
        i += 1
        line = g.lines[i]
        key, _, rest = line.partition("=")
        if key == "Lateral Weir Pos":
            s["side"] = {0: 0, 3: 2}.get(int(rest), 1)
        elif key == "Lateral Weir End":
            parts = [v.strip() for v in rest.split(",")]
            if len(parts) >= 4 and parts[3]:
                s["storage_area"] = parts[3]
        elif key == "Lateral Weir Distance":
            s["distance"] = number(rest, 0.0)
        elif key == "Lateral Weir Coef":
            s["weir_coeff"] = number(rest, 2.0)
        elif key == "Lateral Weir WSCriteria":
            s["use_energy"] = int(rest) != -1
        elif key == "Lateral Weir Type":
            s["weir_shape"] = int(rest)
        elif key == "Lateral Weir SE":
            v, _ = g.values(i + 1, 2 * int(rest))
            s["weir_stations"], s["weir_elevations"] = v[0::2], v[1::2]
        elif line.startswith("LW Gate Name"):
            gate = gate_group(g.lines[i + 1])
            at, _ = g.values(i + 2, int(g.lines[i + 1].split(",")[13]))
            s["gates"].append(gate | {"station": sum(at) / len(at)})
    return s


def gate_group(line):
    f = [v.strip() for v in line.split(",")]
    ogee = f[10] == "-1"
    return {
        "name": f[0], "width": float(f[1]), "height": float(f[2]), "invert": float(f[3]),
        "discharge_coeff": float(f[4]), "trunnion_exponent": number(f[5], 0.0),
        "opening_exponent": number(f[6], 1.0), "head_exponent": number(f[7], 0.5),
        "gate_type": int(f[8]), "weir_coeff": number(f[9], 2.6), "weir_shape": 1 if ogee else 0,
        "design_head": number(f[12], 0.0), "num_openings": int(f[13]), "trunnion_height": number(f[14], 0.0),
        "orifice_coeff": number(f[15], 0.8),
    }


def lateral_fields(structures, at, openings, profile, tailwater):
    """Engine inputs; `at` holds the stations of the sections, `tailwater` a level per structure."""
    out = []
    for s in structures:
        gates = []
        for g in s["gates"]:
            height, count = openings[s["rm"], g["name"]][profile]
            gates.append({k: v for k, v in g.items() if k not in ("name", "height", "num_openings")}
                         | {"count": int(count), "opening": height})
        out.append({k: v for k, v in s.items() if k not in ("rm", "above", "storage_area")}
                   | {"upstream_station": at[s["above"]], "gates": gates, "tailwater": tailwater.get(s["rm"])})
    return {"lateral_structures": out}


def read_gate_openings(path):
    """`{(river station, gate group): [(height, gates open) per profile]}` from a steady flow file."""
    g, out = Lines(path), {}
    for i, line in enumerate(g.lines):
        if line.startswith("Gate Openings="):
            f = [v.strip() for v in line.split("=", 1)[1].split(",")]
            at, values = i + 1, []
            while g.lines[at][:1] == " ":
                values += [number(v, 0.0) for v in columns(g.lines[at])]
                at += 1
            out[f[2], f[3]] = list(zip(values[0::2], values[1::2]))
    return out


def read_boundaries(path):
    """`{(river, reach, profile_1based): {"up_type": int, ...}}` from a steady flow file."""
    g, out = Lines(path), {}
    for i, line in enumerate(g.lines):
        if line.startswith("Boundary for River Rch & Prof#="):
            f = [v.strip() for v in line.split("=", 1)[1].split(",")]
            key = (f[0], f[1], int(number(f[2], 0)))
            bc = {}
            j = i + 1
            while j < len(g.lines) and not g.lines[j].startswith((
                "Boundary for River", "DSS Import", "Observed WS", "Gate Openings",
                "Storage Area", "River Rch & RM",
            )):
                k, _, rest = g.lines[j].partition("=")
                k = k.strip()
                if k == "Up Type":
                    bc["up_type"] = int(number(rest, 0))
                elif k == "Up Known WS":
                    bc["up_ws"] = number(rest)
                elif k == "Up Slope":
                    bc["up_slope"] = number(rest)
                elif k == "Dn Type":
                    bc["dn_type"] = int(number(rest, 0))
                elif k == "Dn Known WS":
                    bc["dn_ws"] = number(rest)
                elif k == "Dn Slope":
                    bc["dn_slope"] = number(rest)
                j += 1
            out[key] = bc
    return out


def apply_flow_boundary(p, bc, regime):
    """Apply HEC-RAS steady flow file boundary conditions (1=Known WS, 2=Critical, 3=Normal)."""
    dn_type = bc.get("dn_type", 0)
    if dn_type == 1 and bc.get("dn_ws") is not None:
        p["downstream_bc_type"] = 0
        p["downstream_wsel"] = bc["dn_ws"]
    elif dn_type == 2:
        p["downstream_bc_type"] = 1
        p.pop("downstream_wsel", None)
    elif dn_type == 3 and bc.get("dn_slope") is not None:
        p["downstream_bc_type"] = 2
        p["downstream_bc_slope"] = bc["dn_slope"]
        p.pop("downstream_wsel", None)

    if regime in (1, 2):
        up_type = bc.get("up_type", 0)
        if up_type == 1 and bc.get("up_ws") is not None:
            p["upstream_bc_type"] = 0
            p["upstream_wsel"] = bc["up_ws"]
        elif up_type == 2:
            p["upstream_bc_type"] = 1
            p.pop("upstream_wsel", None)
        elif up_type == 3 and bc.get("up_slope") is not None:
            p["upstream_bc_type"] = 2
            p["upstream_bc_slope"] = bc["up_slope"]
            p.pop("upstream_wsel", None)


def inline_fields(structures, station, openings, profile):
    b = [w for _, w in structures]
    gates = []
    for w in b:
        group = []
        for g in w["gates"]:
            height, count = openings[w["rm"], g["name"]][profile]
            group.append({k: v for k, v in g.items() if k not in ("name", "height", "num_openings")}
                         | {"count": int(count), "opening": height})
        gates.append(group)
    return {
        "inline_structure_stations": [station(k, w) for k, w in structures],
        "inline_structure_lengths": [w["width"] for w in b],
        "inline_structure_weir_coeffs": [w["weir"] for w in b],
        "inline_structure_weir_shapes": [w["shape"] for w in b],
        "inline_structure_design_heads": [w["design_head"] for w in b],
        "inline_structure_roadway_stations": [w["x"] for w in b],
        "inline_structure_roadway_elevations": [w["y"] for w in b],
        "inline_structure_crest_on_section": [True] * len(b),
        "inline_structure_gates": gates,
    }


def read_junctions(path):
    """Parse `Junct Name=` blocks from a HEC-RAS `.g01` file."""
    g = Lines(path)
    juncts = []
    for i, line in enumerate(g.lines):
        if not line.startswith("Junct Name="):
            continue
        j = {
            "name": line.split("=", 1)[1].strip(),
            "momentum": False,
            "add_friction": False,
            "add_weight": False,
            "up": [],
            "dn": [],
            "la": [],
        }
        k = i + 1
        while k < len(g.lines) and not g.lines[k].startswith(("River Reach=", "Junct Name=")):
            ln = g.lines[k]
            if ln.startswith("Junct Desc="):
                toks = [v.strip() for v in ln.split("=", 1)[1].split(",")]
                if len(toks) >= 4:
                    j["momentum"] = toks[-3] == "-1"
                    j["add_friction"] = toks[-2] == "-1"
                    j["add_weight"] = toks[-1] == "-1"
            elif ln.startswith("Up River,Reach="):
                f = [v.strip() for v in ln.split("=", 1)[1].split(",")]
                j["up"].append((f[0], f[1]))
            elif ln.startswith("Dn River,Reach="):
                f = [v.strip() for v in ln.split("=", 1)[1].split(",")]
                j["dn"].append((f[0], f[1]))
            elif ln.startswith("Junc L&A="):
                f = [v.strip() for v in ln.split("=", 1)[1].split(",")]
                j["la"].append((number(f[0], 0.0), number(f[1], 0.0) if len(f) > 1 else 0.0))
            k += 1
        juncts.append(j)
    return juncts


def read_geometry(path):
    """Reaches as `{(river, reach): {"sections": [...], "bridges": [(index of section above, bridge)]}}`."""
    g = Lines(path)
    reaches, now = {}, None
    for i, line in enumerate(g.lines):
        if line.startswith("River Reach="):
            key = tuple(v.strip() for v in line.split("=", 1)[1].split(",")[:2])
            now = reaches[key] = {"sections": [], "bridges": [], "inline": [], "lateral": [], "culverts": [],
                                   "skipped": []}
        elif line.startswith("Type RM Length L Ch R"):
            kind = int(line.split("=", 1)[1].split(",")[0])
            if kind == 1:
                now["sections"].append(read_section(g, i))
            elif kind == 2:
                now["culverts"].append((len(now["sections"]) - 1, read_culverts(g, i)))
            elif kind == 3:
                now["bridges"].append((len(now["sections"]) - 1, read_bridge(g, i)))
            elif kind == 5:
                now["inline"].append((len(now["sections"]) - 1, read_inline(g, i)))
            elif kind == 6:
                now["lateral"].append(read_lateral(g, i, len(now["sections"]) - 1))
            else:
                now["skipped"].append((kind, line.split(",")[1].strip()))
    return reaches


def bridge_fields(bridges, station):
    """Four-section bridge inputs; `station` gives the position of a bridge on the reach."""
    c = [[v or 0 for v in b["coef"]] for _, b in bridges]
    # Momentum, Yarnell, and WSPRO are computed whenever their flag is non-zero (1 or -1 in HEC-RAS).
    # HEC-RAS method 3 is WSPRO (4 in engine); method 2 is left as momentum (2) without saved proof.
    def method(v):
        code = int(v[10])
        if code == 0:
            en = bool(v[0])
            bits = (1 if v[1] else 0) + (2 if v[2] else 0) + (4 if v[4] else 0)
            if not en:
                if bits == 1:
                    return 2
                if bits == 2:
                    return 1
                if bits == 4:
                    return 4
            return 3 if bits == 0 else 4 + bits
        return {1: 3, 2: 2, 3: 4}[code]
    out = {
        "bridge_stations": [station(k, b) for k, b in bridges],
        "bridge_computation_methods": [1] * len(bridges),
        "bridge_low_flow_methods": [method(v) for v in c],
        "bridge_high_flow_methods": [0 if v[8] == 0 else 1 for v in c],
        "bridge_pressure_flow_use_energy": [x.get("pressure_use_energy", True) for _, x in bridges],
        "bridge_momentum_add_friction": [x.get("add_friction", True) for _, x in bridges],
        "bridge_momentum_add_weight": [x.get("add_weight", True) for _, x in bridges],
        "bridge_pressure_flow_coeffs_inlet": [v[6] for v in c],
        "bridge_orifice_coeffs": [v[7] for v in c],
        "bridge_pier_drag_coeffs": [v[9] for v in c],
        "bridge_yarnell_coeffs": [v[3] for v in c],
        "bridge_wspro_coeffs": [
            0.0 if x.get("wspro", {}).get("use_tables", True) else v[5]
            for (_, x), v in zip(bridges, c)
        ],
    }
    b = [b for _, b in bridges]
    if any(x.get("weir_shape", 0) != 0 for x in b):
        out["bridge_weir_shapes"] = [x.get("weir_shape", 0) for x in b]
    if any("wspro" in x for x in b):
        ws = [x.get("wspro", {}) for x in b]
        out["bridge_wspro_abutment_types"] = [w.get("abutment_type", 1) for w in ws]
        out["bridge_wspro_embankment_slopes"] = [w.get("slope", 1.0) for w in ws]
        out["bridge_wspro_piers_continuous"] = [w.get("piers_continuous", False) for w in ws]
        out["bridge_wspro_use_geom_mean_sf"] = [w.get("use_geom_mean_sf", True) for w in ws]
        for field, key in (
            ("bridge_wspro_top_elevations_left", "top_left"),
            ("bridge_wspro_top_elevations_right", "top_right"),
            ("bridge_wspro_toe_elevations_left", "toe_left"),
            ("bridge_wspro_toe_elevations_right", "toe_right"),
            ("bridge_wspro_abutment_widths", "abut_width"),
            ("bridge_wspro_wingwall_angles", "wingwall_angle"),
            ("bridge_wspro_approach_centroids", "centroid"),
        ):
            if any(w.get(key) is not None for w in ws):
                out[field] = [w.get(key) for w in ws]
    # Note: HEC-RAS `.g01` files store deck, abutment, and pier coordinates already projected
    # perpendicular to flow by the Geometry Editor (`Skew Bridge/Culvert`), and `RasSteady` ignores
    # `.g01` Skew metadata at solve time; do not pass `.g01` skew to avoid double-projecting.
    for name, key in (("upstream_distances", "distance"), ("lengths", "width"), ("weir_coeffs", "weir"),
                      ("max_weir_submergence", "submergence"), ("min_weir_elevations", "min_weir")):
        out["bridge_" + name] = [x[key] for x in b]
    for side, tail in (("up", ""), ("down", "_downstream")):
        for k, name in enumerate(("stations", "high_elevations", "low_elevations")):
            out[f"bridge_deck_{name}{tail}"] = [x[side][k] for x in b]
    if any(x["abutments"] for x in b):
        # The side of an abutment is the side on which it is highest.
        for side in ("left", "right"):
            own = [[a for a in x["abutments"] if (a[1][0] >= a[1][-1]) == (side == "left")] for x in b]
            for k, name in enumerate(("stations", "elevations")):
                out[f"bridge_abutment_{side}_top_profile_{name}"] = [a[0][k] if a else [] for a in own]
    out["bridge_pier_stations"] = [[p[0] for p in x["piers"]] for x in b]
    out["bridge_pier_stations_downstream"] = [[p[3] for p in x["piers"]] for x in b]
    out["bridge_pier_width_elevations"] = [[p[2] for p in x["piers"]] for x in b]
    out["bridge_pier_width_values"] = [[p[1] for p in x["piers"]] for x in b]
    return out


def payload(reach, flows, level, units="USCustomary", openings=None, profile=0, optimize_lateral=None):
    """Engine inputs for one reach."""
    sections = reach["sections"]
    station, at = 0.0, []
    for k, xs in reversed(list(enumerate(sections))):
        station += xs["lengths"][1] if k < len(sections) - 1 else 0.0
        at.insert(0, station)
    out, levees = [], []
    for xs, s in zip(sections, at):
        left, right = xs["banks"]
        # A blank start means the left end of the section; a blank end, or one not right of the
        # start, means the right end of the section.
        blocks = []
        for b in xs["ineffective"]:
            if b[0] is None and b[1] is None:
                continue
            if b[0] is None:
                start, end = None, b[1]
            elif b[1] is None or b[1] <= b[0]:
                start, end = b[0], xs["x"][-1]
            else:
                start, end = b[0], b[1]
            blk = {"station": end, "elevation": b[2] if b[2] is not None else 1e6, "permanent": b[3]}
            if start is not None:
                blk["start"] = start
            blocks.append(blk)
        blocked = []
        for b in xs.get("blocked", []):
            if (b[0] is None and b[1] is None) or b[2] is None:
                continue
            start = xs["x"][0] if b[0] is None else b[0]
            end = xs["x"][-1] if b[1] is None else b[1]
            if end > start:
                blocked.append({"stations": [start, end], "elevations": [b[2], b[2]]})
        out.append({
            "station": s, "x": xs["x"], "y": xs["y"], "unit_system": units,
            "n_stations": xs["n_stations"], "n_values": xs["n_values"],
            "is_overbank": [not left <= x <= right for x in xs["x"]],
            "coeff_contraction": xs["contraction"], "coeff_expansion": xs["expansion"],
            "ineffective_flow_areas": {"left_blocks": blocks, "right_blocks": []} if blocks else None,
            "blocked_obstructions": blocked or None,
        })
        levees.append(xs.get("levee", [0.0] * 6))
    p = {
        "cross_sections": out, "flow_rate": flows[0], "flow_rates": list(flows), "regime": 0,
        "downstream_wsel": level,
        "reach_lengths_left": [xs["lengths"][0] for xs in sections],
        "reach_lengths_right": [xs["lengths"][2] for xs in sections],
        "levee_left_stations": [v[1] if v[0] else 0.0 for v in levees],
        "levee_left_elevations": [v[2] if v[0] else 0.0 for v in levees],
        "levee_right_stations": [v[4] if v[3] else 0.0 for v in levees],
        "levee_right_elevations": [v[5] if v[3] else 0.0 for v in levees],
    }
    if reach["bridges"]:
        p.update(bridge_fields(reach["bridges"], lambda k, b: 0.5 * (at[k] + at[k + 1])))
    if reach.get("culverts"):
        p.update(culvert_fields(reach["culverts"], at))
    if reach["inline"] and openings is not None:
        p.update(inline_fields(reach["inline"], lambda k, w: 0.5 * (at[k] + at[k + 1]), openings, profile))
    if reach.get("lateral") and optimize_lateral:
        opt = [s for s in reach["lateral"] if s["rm"] in optimize_lateral]
        if opt:
            p.update(lateral_fields(opt, at, openings or {}, profile, tailwater={}))
    return p


def optimized_weirs(path):
    """Set of `(river, reach, rm)` with split-flow lateral weir optimization enabled in `.p01`."""
    out = set()
    for line in Lines(path).lines:
        if line.startswith("Optimized Weir="):
            parts = [v.strip() for v in line.split("=", 1)[1].split(",")]
            if len(parts) >= 3:
                out.add((parts[0], parts[1], parts[2]))
    return out


def friction_method(path):
    """Engine value of the friction slope method in a plan file.

    HEC-RAS plan codes: 0 = Program Selects Appropriate Method (engine 4),
    1 = Average Conveyance (0), 2 = Average Friction Slope (1),
    3 = Geometric Mean (2), 4 = Harmonic Mean (3).
    """
    for line in Lines(path).lines:
        if line.startswith("Friction Slope Method="):
            code = int(line.split("=")[1])
            return 4 if code == 0 else max(code - 1, 0)
    return 0


def flow_regime(path):
    """Engine value of the steady flow regime in a plan file (0=Subcritical, 1=Supercritical, 2=Mixed)."""
    for line in Lines(path).lines:
        s = line.strip()
        if s == "Subcritical Flow":
            return 0
        if s == "Supercritical Flow":
            return 1
        if s == "Mixed Flow":
            return 2
    return 0


def plan_tolerances(path):
    """Steady standard-step and critical-depth tolerances from a HEC-RAS plan file."""
    out = {}
    keys = {
        "Std Step Tol": ("std_step_tol", float),
        "Critical Tol": ("critical_tol", float),
        "Num of Std Step Trials": ("max_std_step_trials", lambda v: int(round(v))),
        "Max Error Tol": ("max_error_tol", float),
    }
    for line in Lines(path).lines:
        stripped = line.strip()
        if stripped == "Calc Critical at every XS":
            out["calc_critical_always"] = True
            continue
        if stripped == "Secant Critical Depth":
            out["critical_depth_method"] = 2
            continue
        key, _, rest = line.partition("=")
        if key not in keys:
            continue
        val = number(rest)
        if val is not None:
            field, conv = keys[key]
            out[field] = conv(val)
    return out


def hecras_results(path):
    """Values per (river, reach, section) for every profile."""
    import h5py  # only needed here, so reading geometry works without it

    f = h5py.File(path, "r")
    names = []
    for row in f[GEOMETRY][:]:
        text = row.decode("latin1")
        names.append((text[:16].strip(), text[16:33].strip(), text[33:].strip().rstrip("*")))
    data = {"wsel": f[XS + "Water Surface"][:], "q": f[XS + "Flow"][:]}
    for name, key in (("critical", "Critical Water Surface"), ("velocity", "Velocity Total"),
                      ("area", "Area Flow Total"), ("top", "Top Width Total including Ineffective"),
                      ("slope", "EG Slope"), ("alpha", "Alpha"), ("conveyance", "Conveyance Total")):
        if XS + "Additional Variables/" + key in f:
            data[name] = f[XS + "Additional Variables/" + key][:]
    return names, data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("geometry")
    parser.add_argument("results")
    parser.add_argument("--dump", help="write the inputs and the HEC-RAS levels as JSON")
    parser.add_argument("--flow", help="steady flow file, for the gate openings of inline structures")
    parser.add_argument("--list", type=int, default=5, help="sections with the largest difference to show")
    args = parser.parse_args()
    import stream1d

    reaches = read_geometry(args.geometry)
    junctions = read_junctions(args.geometry) if args.flow else []
    names, ras = hecras_results(args.results)
    openings = read_gate_openings(args.flow) if args.flow else None
    boundaries = read_boundaries(args.flow) if args.flow else {}
    plan = args.results.removesuffix(".hdf")
    friction = friction_method(plan) if os.path.exists(plan) else 0
    regime = flow_regime(plan) if os.path.exists(plan) else 0
    tolerances = plan_tolerances(plan) if os.path.exists(plan) else {}
    opt_weirs = optimized_weirs(plan) if os.path.exists(plan) else set()
    cases = []

    # Coupled 2-in-1-out junction solve (when --flow is supplied and .g01 defines a single junction)
    if len(junctions) == 1 and len(junctions[0]["up"]) == 2 and len(junctions[0]["dn"]) == 1:
        j = junctions[0]
        dn_key = j["dn"][0]
        up_keys = j["up"]
        # Pick the upstream branch sharing the downstream river name as main upper (or first branch)
        main_idx = 1 if up_keys[1][0] == dn_key[0] and up_keys[0][0] != dn_key[0] else 0
        trib_idx = 1 - main_idx
        up_key, trib_key = up_keys[main_idx], up_keys[trib_idx]
        main_len, main_ang = j["la"][main_idx] if main_idx < len(j["la"]) else (0.0, 0.0)
        trib_len, trib_ang = j["la"][trib_idx] if trib_idx < len(j["la"]) else (0.0, 0.0)
        j_method = 2 if j["momentum"] else 1

        def reach_rows(key):
            rv, rc = key
            return [next(k for k, n in enumerate(names)
                         if n[0] == rv and n[1] == rc and number(n[2].split()[0]) == number(xs["rm"]))
                    for xs in reaches[key]["sections"]]

        up_rows, trib_rows, dn_rows = reach_rows(up_key), reach_rows(trib_key), reach_rows(dn_key)
        for profile in range(ras["wsel"].shape[0]):
            up_ws = ras["wsel"][profile][up_rows].astype(float)
            trib_ws = ras["wsel"][profile][trib_rows].astype(float)
            dn_ws = ras["wsel"][profile][dn_rows].astype(float)
            up_qs = [round(float(q), 2) for q in ras["q"][profile][up_rows]]
            trib_qs = [round(float(q), 2) for q in ras["q"][profile][trib_rows]]
            dn_qs = [round(float(q), 2) for q in ras["q"][profile][dn_rows]]

            p_dn = payload(reaches[dn_key], dn_qs, float(dn_ws[-1]), openings=openings, profile=profile)
            p_up = payload(reaches[up_key], up_qs, float(up_ws[-1]), openings=openings, profile=profile)
            p_tr = payload(reaches[trib_key], trib_qs, float(trib_ws[-1]), openings=openings, profile=profile)
            j_sta = p_dn["cross_sections"][0]["station"]
            shift = j_sta + max(main_len, 0.01)
            for xs in p_up["cross_sections"]:
                xs["station"] += shift
            p_up["reach_lengths_left"][-1] = max(main_len, 0.01)
            p_up["reach_lengths_right"][-1] = max(main_len, 0.01)

            # Main reach carries its own flow (solve_river adds tributary outflow below junction)
            main_own_flows = list(up_qs) + [up_qs[-1]] * len(dn_qs)
            p = dict(p_dn)
            p["cross_sections"] = p_up["cross_sections"] + p_dn["cross_sections"]
            p["flow_rate"] = up_qs[0]
            p["flow_rates"] = main_own_flows
            for k in (
                "reach_lengths_left", "reach_lengths_right",
                "levee_left_stations", "levee_left_elevations",
                "levee_right_stations", "levee_right_elevations",
            ):
                p[k] = p_up[k] + p_dn[k]
            p["friction_slope_method"] = friction
            p["regime"] = regime
            p.update(tolerances)
            p_tr["friction_slope_method"] = friction
            p_tr["regime"] = regime
            p_tr.update(tolerances)
            bc = boundaries.get((dn_key[0], dn_key[1], profile + 1)) or boundaries.get((dn_key[0], dn_key[1], 0))
            if bc:
                apply_flow_boundary(p, bc, regime)
            p["tributaries"] = [{
                "reach": p_tr,
                "junction_station": j_sta,
                "junction_method": j_method,
                "junction_length": max(trib_len, 0.01),
                "angle": trib_ang,
                "main_angle": main_ang,
            }]

            r = json.loads(stream1d._stream1d.solve_steady_json(json.dumps(p)))
            n_up = len(up_rows)
            our_up = np.array(r["wsel"][:n_up])
            our_dn = np.array(r["wsel"][n_up:])
            our_tr = np.array(r["tributaries"][0]["wsel"])
            for (rk, r_rows, hec_l, our_l) in (
                (up_key, up_rows, up_ws, our_up),
                (trib_key, trib_rows, trib_ws, our_tr),
                (dn_key, dn_rows, dn_ws, our_dn),
            ):
                d = our_l - hec_l
                print(f"{rk[0]} / {rk[1]}, profile {profile + 1}: {len(d)} sections, "
                      f"mean {np.abs(d).mean():.3f}, max {np.abs(d).max():.3f}; bridges None")
                for k in np.argsort(-np.abs(d))[:args.list]:
                    print(f"    {reaches[rk]['sections'][k]['rm']:>9}  HEC-RAS {hec_l[k]:9.3f}  difference {d[k]:+.3f}"
                          f"  critical +0.000")
            for w in r["warnings"]:
                print("    !", w[:160])
            cases.append({"name": f"{dn_key[0]} / {dn_key[1]} {profile + 1}", "payload": p, "hecras_wsel": list(up_ws) + list(dn_ws)})
        if args.dump:
            with open(args.dump, "w") as f:
                json.dump(cases, f)
        return 0

    for (river, name), reach in reaches.items():
        rows = []
        for xs in reach["sections"]:
            rows.append(next(k for k, n in enumerate(names)
                             if n[0] == river and n[1] == name and number(n[2].split()[0]) == number(xs["rm"])))
        reach_opt_rms = {rm for (rv, rc, rm) in opt_weirs if rv == river and rc == name}
        for profile in range(ras["wsel"].shape[0]):
            get = lambda key: ras[key][profile][rows].astype(float)
            levels = get("wsel")
            qs = [round(float(q), 2) for q in get("q")]
            if reach_opt_rms and reach.get("lateral"):
                qs = [qs[0]] * len(qs)
            p = payload(
                reach,
                qs,
                float(levels[-1]),
                openings=openings,
                profile=profile,
                optimize_lateral=reach_opt_rms or None,
            )
            p["friction_slope_method"] = friction
            p["regime"] = regime
            p.update(tolerances)
            if regime in (1, 2):
                p["upstream_wsel"] = float(levels[0])
            bc = boundaries.get((river, name, profile + 1)) or boundaries.get((river, name, 0))
            if bc:
                apply_flow_boundary(p, bc, regime)
            r = json.loads(stream1d._stream1d.solve_steady_json(json.dumps(p)))
            d = np.array(r["wsel"]) - levels
            critical = np.array(r["critical_wsel"]) - get("critical") if "critical" in ras else d * 0
            print(f"{river} / {name}, profile {profile + 1}: {len(d)} sections, "
                  f"mean {np.abs(d).mean():.3f}, max {np.abs(d).max():.3f}; bridges {r.get('bridge_flow_types')}")
            for k in np.argsort(-np.abs(d))[:args.list]:
                print(f"    {reach['sections'][k]['rm']:>9}  HEC-RAS {levels[k]:9.3f}  difference {d[k]:+.3f}"
                      f"  critical {critical[k]:+.3f}")
            for w in r["warnings"]:
                print("    !", w[:160])
            cases.append({"name": f"{river} / {name} {profile + 1}", "payload": p, "hecras_wsel": levels.tolist()})
    if args.dump:
        with open(args.dump, "w") as f:
            json.dump(cases, f)


if __name__ == "__main__":
    sys.exit(main())
