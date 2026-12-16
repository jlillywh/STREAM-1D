"""Open-channel profiles against HEC-RAS output for the bundled projects.

Geometry comes from each project's `.g01`. The references are HEC-RAS water levels after a long
constant-flow unsteady run, which is the steady profile for that flow and boundary.
"""

import json
import sys
from pathlib import Path

import pytest
import stream1d as st

ORACLE = Path(__file__).resolve().parents[1] / "verification" / "oracle"
sys.path.insert(0, str(ORACLE))

from lib.hecras_geom_parser import parse_g01, parsed_xs_to_dict  # noqa: E402


def solve(project, use_overbank_lengths=True, **boundary):
    sections = parse_g01(ORACLE / "projects" / project / f"{project}.g01").cross_sections
    lengths = {}
    if use_overbank_lengths:
        lengths = {
            "reach_lengths_left": [xs.length_left for xs in sections],
            "reach_lengths_right": [xs.length_right for xs in sections],
        }
    result = st.solve_steady(st.SteadyInputs(
        cross_sections=[st.CrossSection(**parsed_xs_to_dict(xs)) for xs in sections],
        **lengths, **boundary,
    ))
    return dict(zip((xs.rm for xs in sections), result["wsel"])), result


def reference(project):
    path = ORACLE / "projects" / project / f"reference_wsel_{project}_unsteady.json"
    data = json.loads(path.read_text())
    assert data["source"].startswith("HEC-RAS")
    return {c["rm"]: c["max_wsel_ft"] for c in data["checkpoints"]}


@pytest.mark.parametrize("project, tolerance_ft, boundary", [
    ("simple_channel", 0.005, dict(flow_rate=150.0, downstream_bc_type=2, downstream_bc_slope=0.001)),
    ("reach_mild", 0.03, dict(flow_rate=1000.0, downstream_wsel=30.51)),
])
def test_profile_matches_hecras(project, tolerance_ft, boundary):
    wsel, result = solve(project, **boundary)
    differences = {rm: wsel[rm] - expected for rm, expected in reference(project).items()}
    print(project, {rm: round(d, 4) for rm, d in differences.items()})
    assert max(abs(d) for d in differences.values()) <= tolerance_ft, differences
    assert result["warnings"] == []
