"""Compare STREAM-1D with the stored unsteady results of a HEC-RAS project (1D rivers that join).

    python compare_unsteady_project.py PROJECT.p01 [--increment FT] [--mixed] [--dt SECONDS] [--list N]

Reads the plan with its geometry and unsteady flow file, and the hourly hydrographs that HEC-RAS wrote
to the project's DSS file (version 6). Loops, storage areas and structures other than bridges are not
converted; the script names what it leaves out.
"""
import argparse
import datetime as dt
import glob
import json
import os
import time

import numpy as np

import compare_steady_project as steady
import read_dss6

MINUTES = {"MIN": 1, "HOUR": 60, "DAY": 1440, "SEC": 1 / 60}


def interval_seconds(text):
    digits = "".join(ch for ch in text if ch.isdigit())
    return 60.0 * int(digits or 1) * next(v for k, v in MINUTES.items() if k in text)


def plan_value(lines, key):
    return next((v.split("=", 1)[1].strip() for v in lines if v.startswith(key + "=")), "")


def sibling(path, extension):
    stem = os.path.splitext(path)[0]
    found = [p for p in glob.glob(glob.escape(stem) + ".*") if p.lower() == f"{stem}.{extension}".lower()]
    if found:
        return found[0]
    folder = os.path.dirname(path) or "."
    name = os.path.basename(stem).lower() + "." + extension.lower()
    return next(os.path.join(folder, p) for p in os.listdir(folder) if p.lower() == name)


def read_junctions(path):
    out = []
    for line in steady.Lines(path).lines:
        key, _, rest = line.partition("=")
        args = [v.strip() for v in rest.split(",")]
        if key == "Junct Name":
            out.append({"up": [], "down": [], "lengths": []})
        elif key == "Up River,Reach":
            out[-1]["up"].append(tuple(args[:2]))
        elif key == "Dn River,Reach":
            out[-1]["down"].append(tuple(args[:2]))
        elif key == "Junc L&A":
            out[-1]["lengths"].append(float(args[0]))
    return out


def read_initial_flows(path):
    out = {}
    for line in steady.Lines(path).lines:
        key, _, rest = line.partition("=")
        if key == "Initial Flow Loc":
            args = [v.strip() for v in rest.split(",")]
            if len(args) >= 4:
                out[(args[0], args[1], args[2])] = float(args[3])
    return out


def read_storage_areas(path):
    """Parse `Storage Area=` blocks from `.g01` into `{name: {elevations, volumes_acft}}`."""
    g, out = steady.Lines(path), {}
    cur = None
    for i, line in enumerate(g.lines):
        key, _, rest = line.partition("=")
        if key == "Storage Area":
            name = rest.split(",", 1)[0].strip()
            cur = out[name] = {"elevations": [], "volumes": [], "area": None, "min_elev": None}
        elif cur is None:
            continue
        elif key.startswith(("River Reach", "Junct Name", "Type RM")):
            cur = None
        elif key == "Storage Area Vol Elev":
            n = int(rest.strip())
            v, _ = g.values(i + 1, 2 * n)
            cur["elevations"] = v[0::2]
            cur["volumes"] = [vol * 43560.0 for vol in v[1::2]]
        elif key == "Storage Area Area" and rest.strip():
            cur["area"] = float(rest.strip()) * 43560.0
        elif key == "Storage Area Min Elev" and rest.strip():
            cur["min_elev"] = float(rest.strip())
    for sa in out.values():
        if not sa["elevations"] and sa["area"] is not None and sa["min_elev"] is not None:
            z0 = sa["min_elev"]
            sa["elevations"] = [z0, z0 + 100.0]
            sa["volumes"] = [0.0, 100.0 * sa["area"]]
    return out


def read_initial_storage(path):
    out = {}
    for line in steady.Lines(path).lines:
        key, _, rest = line.partition("=")
        if key == "Initial Storage Elev":
            args = [v.strip() for v in rest.split(",")]
            if len(args) >= 2 and args[1]:
                out[args[0]] = float(args[1])
    return out


def read_unsteady_gate_openings(path):
    """Parse `Gate Name=` + `Gate Openings=` blocks from `.u01` into `{(river, reach, rm, gate_name): opening}`."""
    g, out = steady.Lines(path), {}
    loc = None
    gate_name = None
    for i, line in enumerate(g.lines):
        key, _, rest = line.partition("=")
        if key == "Boundary Location":
            loc = [v.strip() for v in rest.split(",")]
            gate_name = None
        elif key == "Gate Name":
            gate_name = rest.strip()
        elif key == "Gate Openings" and loc is not None and gate_name is not None:
            n = int(rest.split(",")[0].strip())
            vals = g.values(i + 1, n)[0]
            if vals:
                out[(loc[0], loc[1], loc[2], gate_name)] = float(vals[0])
    return out


def read_boundaries(path):
    g, out = steady.Lines(path), []
    for i, line in enumerate(g.lines):
        key, _, rest = line.partition("=")
        if key == "Boundary Location":
            out.append({"at": [v.strip() for v in rest.split(",")], "step": 3600.0})
        elif not out:
            continue
        elif key == "Interval":
            out[-1]["step"] = interval_seconds(rest)
        elif key in ("Flow Hydrograph", "Stage Hydrograph", "Lateral Inflow Hydrograph",
                     "Uniform Lateral Inflow Hydrograph"):
            out[-1]["kind"], out[-1]["values"] = key, g.values(i + 1, int(rest))[0]
        elif key == "Friction Slope":
            out[-1]["kind"], out[-1]["slope"] = key, float(rest.split(",")[0])
        elif key == "Rating Curve":
            v = g.values(i + 1, 2 * int(rest))[0]
            out[-1]["kind"], out[-1]["levels"], out[-1]["flows"] = key, v[0::2], v[1::2]
    return out


def same(a, b):
    return a.rstrip("*") == b.rstrip("*") or abs(float(a.rstrip("*")) - float(b.rstrip("*"))) < 1e-9


class Project:
    def __init__(self, plan, quiet=False):
        self.lines = steady.Lines(plan).lines
        geometry = sibling(plan, plan_value(self.lines, "Geom File"))
        self.reaches = steady.read_geometry(geometry)
        self.junctions = read_junctions(geometry)
        self.geom_storage = read_storage_areas(geometry)
        flow_file = sibling(plan, plan_value(self.lines, "Flow File"))
        self.boundaries = read_boundaries(flow_file)
        self.initial_flows = read_initial_flows(flow_file)
        self.initial_storage = read_initial_storage(flow_file)
        self.gate_openings = read_unsteady_gate_openings(flow_file)
        self.name = plan_value(self.lines, "Short Identifier").upper()
        a, b, c, d = [v.strip() for v in plan_value(self.lines, "Simulation Date").split(",")]

        def read(day, hour):
            hour = hour.replace(":", "").zfill(4)
            return self.date(day) + dt.timedelta(hours=int(hour[:2]), minutes=int(hour[2:4]))

        self.start, self.end = read(a, b), read(c, d)
        self.upstream, self.inflows, self.order, self.left_out = [], [], [], []
        self.storage_order = list(self.geom_storage.keys())
        self.storage_links = {name: [] for name in self.storage_order}
        outlet = [r for r in self.reaches if not any(r in j["up"] for j in self.junctions)]
        assert len(outlet) == 1, f"{len(outlet)} reaches lead out of the model"
        tree = self.river(outlet[0])
        tree.update(self.outflow(outlet[0]))
        storage_areas = []
        for name in self.storage_order:
            sa = self.geom_storage[name]
            init_z = self.initial_storage.get(name, sa["elevations"][0])
            storage_areas.append({
                "initial_wsel": init_z,
                "elevations": sa["elevations"],
                "volumes": sa["volumes"],
                "lateral_structures": self.storage_links[name],
                "inflow": None,
            })
        self.payload = {
            "reach": tree, "time_step": interval_seconds(plan_value(self.lines, "Computation Interval")),
            "duration": (self.end - self.start).total_seconds(), "output_interval": 3600.0,
            "upstream": self.upstream, "lateral_inflows": self.inflows,
            "storage_areas": storage_areas,
            "friction_slope_method": max(int(plan_value(self.lines, "Unsteady Friction Slope Method") or 2) - 1, 0),
            "theta": float(plan_value(self.lines, "UNET Theta") or 1),
        }
        tree["friction_slope_method"] = 0
        if self.left_out and not quiet:
            print("left out:", sorted(set(self.left_out)))

    @staticmethod
    def date(text):
        for form in ("%d%b%Y", "%m/%d/%Y"):
            try:
                return dt.datetime.strptime(text, form)
            except ValueError:
                pass
        raise ValueError(text)

    def river(self, last):
        """Engine reach that ends with the HEC-RAS reach `last`, with everything upstream of it."""
        parts, tributaries = [last], []
        while True:
            above = next((j for j in self.junctions if parts[0] in j["down"]), None)
            if above is None:
                break
            assert len(above["down"]) == 1, "the river splits"
            # The first one goes on as the main river.
            tributaries += [(k, parts[0]) for k in above["up"][1:]]
            parts.insert(0, above["up"][0])
            self.gaps = getattr(self, "gaps", {})
            self.gaps[parts[0]] = above["lengths"][0]
        sections, bridges, culverts, inlines, laterals = [], [], [], [], []
        openings = {}
        starts, number = {}, len(self.order)
        self.order.append([])
        for r in parts:
            own = self.reaches[r]
            starts[r] = len(sections)
            bridges += [(k + len(sections), b) for k, b in own["bridges"]]
            culverts += [(k + len(sections), c) for k, c in own["culverts"]]
            for k, w in own["inline"]:
                inlines.append((k + len(sections), w))
                for g in w["gates"]:
                    h = next(
                        (v for (rv, rc, rm, gn), v in self.gate_openings.items()
                         if (rv, rc) == r and same(rm, w["rm"]) and gn == g["name"]),
                        0.0,
                    )
                    openings[(w["rm"], g["name"])] = [(h, g.get("num_openings", 1))]
            for s in own["lateral"]:
                lat_idx = len(laterals)
                laterals.append(dict(s, above=s["above"] + len(sections)))
                sa_name = s.get("storage_area")
                if sa_name and sa_name in self.storage_links:
                    self.storage_links[sa_name].append([number, lat_idx])
                for g in s["gates"]:
                    h = next(
                        (v for (rv, rc, rm, gn), v in self.gate_openings.items()
                         if (rv, rc) == r and same(rm, s["rm"]) and gn == g["name"]),
                        0.0,
                    )
                    openings[(s["rm"], g["name"])] = [(h, g.get("num_openings", 1))]
            self.left_out += [f"kind {k}" for k, _ in own["skipped"]]
            sections += [dict(xs, key=(r, xs["rm"])) for xs in own["sections"]]
            if r != parts[-1]:
                sections[-1] = dict(sections[-1], lengths=[max(self.gaps[r], 1.0)] * 3)
        self.order[number] = [xs["key"] for xs in sections]
        reach = {"sections": sections, "bridges": bridges, "culverts": culverts, "inline": inlines, "lateral": laterals}
        p = steady.payload(reach, [0.0] * len(sections), None, openings=openings if inlines else None, profile=0)
        if laterals:
            at_tmp = [xs["station"] for xs in p["cross_sections"]]
            p.update(steady.lateral_fields(laterals, at_tmp, openings, 0, tailwater={}))
        del p["flow_rates"]
        at = [xs["station"] for xs in p["cross_sections"]]
        flow = self.find("Flow Hydrograph", parts[0], sections[0]["rm"])
        stage = self.find("Stage Hydrograph", parts[0], sections[0]["rm"])
        while len(self.upstream) <= number:
            self.upstream.append(None)
        self.upstream[number] = self.series(flow or stage, 0 if flow else 1)
        if not flow and stage:
            init_q = next(
                (q for (rv, rc, rm), q in self.initial_flows.items()
                 if (rv, rc) == parts[0] and same(rm, sections[0]["rm"])),
                None,
            )
            if init_q is not None:
                p["flow_rate"] = init_q
        for b in self.boundaries:
            key = tuple(b["at"][:2])
            if key in parts and b.get("kind", "").endswith("Lateral Inflow Hydrograph"):
                where = [k for k, xs in enumerate(sections) if xs["key"][0] == key and same(xs["rm"], b["at"][2])]
                s = self.series(b, 0)
                entry = {"reach": number, "station": at[where[0]], "times": s["times"], "flows": s["values"]}
                if b["kind"].startswith("Uniform"):
                    end = [k for k, xs in enumerate(sections) if xs["key"][0] == key and same(xs["rm"], b["at"][3])]
                    entry["downstream_station"] = at[end[0]]
                self.inflows.append(entry)
        joined = []
        for r, below in tributaries:
            joined.append({"reach": self.river(r), "junction_station": at[starts[below]]})
        if joined:
            p["tributaries"] = joined
        return p

    def find(self, kind, reach, rm):
        return next((b for b in self.boundaries if b.get("kind") == kind and tuple(b["at"][:2]) == reach
                     and same(b["at"][2], rm)), None)

    @staticmethod
    def series(b, kind):
        v = b["values"]
        return {"kind": kind, "times": [k * b["step"] for k in range(len(v))], "values": v}

    def outflow(self, reach):
        for b in self.boundaries:
            if tuple(b["at"][:2]) == reach and same(b["at"][2], self.reaches[reach]["sections"][-1]["rm"]):
                if b["kind"] == "Friction Slope":
                    return {"downstream_bc_type": 2, "downstream_bc_slope": b["slope"]}
                if b["kind"] == "Rating Curve":
                    return {"downstream_bc_type": 3, "downstream_bc_rating_q": b["flows"],
                            "downstream_bc_rating_wsel": b["levels"]}
                if b["kind"] == "Stage Hydrograph":
                    self.stage = self.series(b, 1)
                    return {}
        raise ValueError("no downstream boundary")

    def hecras(self, path, quantity):
        """Hourly values: one array per engine reach, rows are hours from the start."""
        hours = int((self.end - self.start).total_seconds() // 3600) + 1
        stored = {}
        for (river, rm, what, step, name), record in read_dss6.read(path).items():
            if what == quantity and step == "1HOUR" and name == self.name:
                stored[river, rm] = read_dss6.series(record, step)
        out = []
        for keys in self.order:
            table = np.full((hours, len(keys)), np.nan)
            for k, ((river, reach), rm) in enumerate(keys):
                found = next((v for (r, s), v in stored.items()
                              if r == f"{river} {reach}".upper() and same(s, rm)), {})
                for h in range(hours):
                    table[h, k] = found.get(self.start + dt.timedelta(hours=h), np.nan)
            if np.isnan(table[0]).all():
                # Older versions start the hydrographs one interval later.
                table[:-1] = table[1:]
                table[-1] = np.nan
            out.append(table)
        return out


    def hecras_hdf(self, path):
        """Read unsteady Water Surface and Flow arrays from a HEC-RAS 7.x `.pXX.hdf` file."""
        import h5py
        base = "Results/Unsteady/Output/Output Blocks/Base Output/Unsteady Time Series/Cross Sections"
        with h5py.File(path, "r") as f:
            attrs = f[f"{base}/Cross Section Attributes"][:]
            ws_all = np.array(f[f"{base}/Water Surface"][:], dtype=float)
            q_all = np.array(f[f"{base}/Flow"][:], dtype=float)
        index = {}
        for col, row in enumerate(attrs):
            rv = row["River"].decode("latin1").strip().upper()
            rc = row["Reach"].decode("latin1").strip().upper()
            rm = row["Station"].decode("latin1").strip()
            index[(rv, rc, rm)] = col
        levels, flows = [], []
        for keys in self.order:
            w_tab = np.full((ws_all.shape[0], len(keys)), np.nan)
            q_tab = np.full((q_all.shape[0], len(keys)), np.nan)
            for k, ((river, reach), rm) in enumerate(keys):
                rv_u, rc_u = river.strip().upper(), reach.strip().upper()
                col = next((c for (r, c_rc, s), c in index.items()
                            if r == rv_u and c_rc == rc_u and same(s, rm)), None)
                if col is not None:
                    w_tab[:, k] = ws_all[:, col]
                    q_tab[:, k] = q_all[:, col]
            levels.append(w_tab)
            flows.append(q_tab)
        return levels, flows

    def hecras_hdf_storage(self, path):
        """Read unsteady Storage Area Water Surface array matching `self.storage_order`."""
        if not self.storage_order:
            return None
        import h5py
        base = "Results/Unsteady/Output/Output Blocks/Base Output/Unsteady Time Series/Storage Areas"
        with h5py.File(path, "r") as f:
            if f"{base}/Water Surface" not in f:
                return None
            ws_all = np.array(f[f"{base}/Water Surface"][:], dtype=float)
            attrs = f["Geometry/Storage Areas/Attributes"][:]
        index = {row["Name"].decode("latin1").strip().upper(): col for col, row in enumerate(attrs)}
        table = np.full((ws_all.shape[0], len(self.storage_order)), np.nan)
        for k, name in enumerate(self.storage_order):
            col = index.get(name.strip().upper())
            if col is not None:
                table[:, k] = ws_all[:, col]
        return table


def solve(payload):
    import stream1d

    started = time.time()
    result = json.loads(stream1d._stream1d.solve_unsteady_json(json.dumps(payload)))
    result["seconds"] = time.time() - started
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("plan")
    parser.add_argument("--dss")
    parser.add_argument("--hdf")
    parser.add_argument("--increment", type=float)
    parser.add_argument("--mixed", action="store_true")
    parser.add_argument("--dt", type=float)
    parser.add_argument("--list", type=int, default=0)
    parser.add_argument("--skip", type=int, default=4, help="first hours to leave out")
    a = parser.parse_args()
    project = Project(a.plan)
    p = project.payload
    if hasattr(project, "stage"):
        p["downstream"] = project.stage
    if a.increment:
        p["table_increment"] = a.increment
    if a.dt:
        p["time_step"] = a.dt
    p["mixed_flow"] = a.mixed
    result = solve(p)
    hdf_default = a.plan + ".hdf"
    use_hdf = a.hdf or (hdf_default if (not a.dss and os.path.isfile(hdf_default)) else None)
    print(f"{os.path.basename(a.plan)}: {sum(map(len, project.order))} sections, {result['seconds']:.1f} s, "
          f"completed {result['completed']}, volume error {result['volume_error_percent']:.4f} %")
    for w in result["warnings"][:6]:
        print("  !", w[:150])
    if use_hdf:
        levels, flows = project.hecras_hdf(use_hdf)
    else:
        dss = a.dss or sibling(a.plan, "dss")
        levels, flows = project.hecras(dss, "STAGE"), project.hecras(dss, "FLOW")
    for reach, keys, z, q in zip(result["reaches"], project.order, levels, flows):
        n = min(len(reach["wsel"]), len(z))
        dz = (np.array(reach["wsel"])[:n] - z[:n])[a.skip:]
        dq = (np.array(reach["flow"])[:n] - q[:n])[a.skip:]
        seen = ~np.isnan(dz).all(axis=0)
        if not seen.any():
            print(" ", keys[0][0], "no stored results")
            continue
        peak = np.array(reach["wsel"])[a.skip:n].max(0)[seen] - np.nanmax(z[a.skip:n], 0)[seen]
        flow = np.array(reach["flow"])[a.skip:n].max(0)[seen] / np.nanmax(q[a.skip:n], 0)[seen] - 1
        print(f"  {' / '.join(keys[-1][0])}: {seen.sum()} sections; level mean |d| {np.nanmean(abs(dz)):.3f} ft, "
              f"max {np.nanmax(abs(dz)):.3f}; peak level mean |d| {abs(peak).mean():.3f}, max {abs(peak).max():.3f}; "
              f"peak flow max {100 * np.nanmax(abs(flow)):.2f} %; flow mean |d| {np.nanmean(abs(dq)):.1f}")
        for k in np.argsort(-np.nan_to_num(abs(dz)).max(0))[:a.list]:
            h = int(np.nanargmax(abs(dz[:, k]))) if seen[k] else 0
            print(f"     {keys[k][0][1]} {keys[k][1]}: {dz[h, k]:+.3f} ft at hour {h + a.skip} "
                  f"(HEC-RAS {z[h + a.skip, k]:.2f} ft, {q[h + a.skip, k]:.0f} cfs, flow {dq[h, k]:+.0f})")


if __name__ == "__main__":
    main()
