"""Build STREAM-1D inputs from linked fixtures and run the solver."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import stream1d as st

from .scenario import LinkedScenario


from .culvert_mapper import culvert_fields_from_fixture_rows, parsed_xs_ineffective_flow_areas
from .hecras_geom_parser import ParsedCrossSection, parse_g01


def _linked_sections(
    scenario: LinkedScenario, project: dict[str, Any]
) -> list[ParsedCrossSection]:
    """Sections of the linked `.g01`, in fixture order."""
    by_rm = {xs.rm: xs for xs in parse_g01(scenario.linked_files()["geometry"]).cross_sections}
    return [by_rm[float(xs["rm"])] for xs in project["geometry_data"]]


def _build_cross_sections(
    project: dict[str, Any], linked: list[ParsedCrossSection]
) -> list[st.CrossSection]:
    rows: list[st.CrossSection] = []
    for xs, source in zip(project["geometry_data"], linked):
        rows.append(
            st.CrossSection(
                station=float(xs["station"]),
                x=[float(v) for v in xs["x"]],
                y=[float(v) for v in xs["y"]],
                n_stations=[float(v) for v in xs["n_stations"]],
                n_values=[float(v) for v in xs["n_values"]],
                unit_system=xs.get("unit_system", "USCustomary"),
                is_overbank=xs.get("is_overbank"),
                coeff_contraction=source.coeff_contraction,
                coeff_expansion=source.coeff_expansion,
                ineffective_flow_areas=parsed_xs_ineffective_flow_areas(source),
            )
        )
    return rows


def _build_culvert_fields(project: dict[str, Any]) -> dict[str, Any]:
    return culvert_fields_from_fixture_rows(project.get("culvert_stations", []))


def load_project_bundle(scenario: LinkedScenario) -> tuple[dict[str, Any], dict[str, Any]]:
    project_path = scenario.resolve(scenario.raw["stream1d"]["project_fixture"])
    profiles_path = scenario.resolve(scenario.raw["stream1d"]["profiles_fixture"])
    with project_path.open("r", encoding="utf-8") as fh:
        project = json.load(fh)
    with profiles_path.open("r", encoding="utf-8") as fh:
        profiles = json.load(fh)
    return project, profiles


def run_steady_profiles(scenario: LinkedScenario) -> list[dict[str, Any]]:
    """Run STREAM-1D steady for each profile in the linked scenario."""
    project, profiles_file = load_project_bundle(scenario)
    linked = _linked_sections(scenario, project)
    cross_sections = _build_cross_sections(project, linked)
    culvert_fields = _build_culvert_fields(project)
    station_list = [float(xs["station"]) for xs in project["geometry_data"]]
    params = project.get("parameters", {})

    runs: list[dict[str, Any]] = []
    for profile in profiles_file["profiles"]:
        inputs = st.SteadyInputs(
            cross_sections=cross_sections,
            flow_rate=float(profile["flow_rate_cfs"]),
            num_slices=int(params.get("vertical_slices", 100)),
            regime=int(params.get("flow_regime", 0)),
            downstream_wsel=float(profile["downstream_wsel_ft"]),
            max_spacing=float(params.get("max_spacing", 100.0)),
            downstream_bc_type=0,
            reach_lengths_left=[xs.length_left for xs in linked],
            reach_lengths_right=[xs.length_right for xs in linked],
            **culvert_fields,
        )
        result = st.solve_steady(inputs)
        wsel_by_station: dict[float, float] = {}
        for idx, station in enumerate(station_list):
            wsel_by_station[station] = float(result["wsel"][idx])
        runs.append(
            {
                "name": profile["name"],
                "flow_rate_cfs": float(profile["flow_rate_cfs"]),
                "downstream_wsel_ft": float(profile["downstream_wsel_ft"]),
                "wsel_by_station": wsel_by_station,
                "expected_wsel_ft": {
                    float(k): float(v) for k, v in profile["expected_wsel_ft"].items()
                },
            }
        )
    return runs
