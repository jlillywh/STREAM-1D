import json
import math
import sys
from pathlib import Path

import pytest

import stream1d as st
from test_hecras_culvert_verification import build_cross_sections, build_culvert_arrays, load_conspan_project

VERIFICATION = Path(__file__).resolve().parents[1] / "verification"
sys.path.insert(0, str(VERIFICATION / "oracle"))


def canal():
    def section(station):
        return st.CrossSection(
            station=station, x=[0.0, 0.0, 10.0, 10.0], y=[0.001 * station + z for z in (5.0, 0.0, 0.0, 5.0)],
            n_stations=[0.0], n_values=[0.025], unit_system="Metric",
        )

    return st.SteadyInputs(cross_sections=[section(1000.0 - 100.0 * i) for i in range(11)], flow_rate=0.0,
                           downstream_wsel=1.5)


def flood(**changes):
    inputs = {
        "reach": canal(), "time_step": 60.0, "duration": 6 * 3600.0, "output_interval": 600.0,
        "upstream": [{"kind": 0, "times": [0.0, 3600.0, 7200.0], "values": [15.0, 40.0, 15.0]}],
    }
    inputs.update(changes)
    return st.solve_unsteady(inputs)


def test_flood_passes_through():
    result = flood()
    reach = result["reaches"][0]
    assert result["completed"] and abs(result["volume_error_percent"]) < 0.01
    assert len(result["times"]) == len(reach["wsel"]) == 37
    assert 35.0 < reach["max_flow"][-1] <= 40.1
    assert reach["max_flow_time"][-1] > 3600.0
    assert math.isclose(reach["flow"][-1][-1], 15.0, abs_tol=0.01)


def test_missing_hydrograph_is_an_error():
    with pytest.raises(ValueError, match="upstream hydrographs"):
        flood(upstream=[])


def test_conspan_culvert_matches_hecras():
    """Plan 08 of the ConSpan example: flow and downstream level rise over two days."""
    from compare_steady_project import read_geometry
    from compare_unsteady_project import Project, read_boundaries

    folder = VERIFICATION / "oracle" / "projects" / "conspan"
    upstream, downstream = read_boundaries(str(folder / "ConSpan.u07"))
    project = load_conspan_project(str(VERIFICATION / "fixtures"))
    reach = st.SteadyInputs(cross_sections=build_cross_sections(project), flow_rate=0.0, downstream_bc_type=0,
                            **build_culvert_arrays(project))
    result = st.solve_unsteady({
        "reach": reach, "time_step": 900.0, "duration": 48 * 3600.0, "output_interval": 3600.0,
        "upstream": [Project.series(upstream, 0)], "downstream": Project.series(downstream, 1),
    })
    assert result["completed"] and abs(result["volume_error_percent"]) < 0.001
    sections = next(iter(read_geometry(str(folder / "ConSpan.g01")).values()))["sections"]
    names = [float(xs["rm"].rstrip("*")) for xs in sections]
    reference = json.loads((folder / "reference_wsel_timeseries_ramp_full.json").read_text())
    for point in reference["checkpoints"]:
        at = names.index(point["rm"])
        limit = 0.01 if point["rm"] < 20.21 else 0.1
        for hour, expected in point["wsel_ft_by_hour"].items():
            found = result["reaches"][0]["wsel"][int(hour)][at]
            assert abs(found - expected) < limit, (point["rm"], hour, found, expected)
