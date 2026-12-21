import pytest
import json
import stream1d as st

def test_cross_section_serialization():
    xs = st.CrossSection(
        station=100.0,
        x=[0.0, 10.0],
        y=[1.0, 1.0],
        n_stations=[0.0],
        n_values=[0.035],
        unit_system="USCustomary",
        is_overbank=[False, False]
    )
    d = xs.to_dict()
    assert d['station'] == 100.0
    assert d['x'] == [0.0, 10.0]
    assert d['y'] == [1.0, 1.0]
    assert d['n_stations'] == [0.0]
    assert d['n_values'] == [0.035]
    assert d['unit_system'] == "USCustomary"
    assert d['is_overbank'] == [False, False]

def test_steady_inputs_serialization():
    xs = st.CrossSection(100.0, [0.0, 10.0], [1.0, 1.0], [0.0], [0.035])
    inputs = st.SteadyInputs(
        cross_sections=[xs],
        flow_rate=50.0,
        downstream_bc_type=1,
        downstream_bc_slope=0.002
    )
    d = inputs.to_dict()
    assert d['flow_rate'] == 50.0
    assert d['downstream_bc_type'] == 1
    assert d['downstream_bc_slope'] == 0.002
    assert 'cross_sections' in d
    assert len(d['cross_sections']) == 1

def test_solve_steady_object():
    xs1000 = st.CrossSection(1000.0, [0.0, 0.0, 10.0, 10.0], [6.0, 1.0, 1.0, 6.0], [0.0], [0.025], "Metric")
    xs500 = st.CrossSection(500.0, [0.0, 0.0, 10.0, 10.0], [5.5, 0.5, 0.5, 5.5], [0.0], [0.025], "Metric")
    xs0 = st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [5.0, 0.0, 0.0, 5.0], [0.0], [0.025], "Metric")

    inputs = st.SteadyInputs(
        cross_sections=[xs1000, xs500, xs0],
        flow_rate=15.0,
        num_slices=50,
        regime=0,
        downstream_wsel=1.5,
        downstream_bc_type=0
    )
    res = st.solve_steady(inputs)
    assert 'wsel' in res
    assert 'velocity' in res
    assert len(res['wsel']) == 3
    assert abs(res['wsel'][2] - 1.5) < 1e-4

def test_steady_inputs_culvert_geometry_serialization():
    xs = st.CrossSection(100.0, [0.0, 10.0], [1.0, 1.0], [0.0], [0.035])
    inputs = st.SteadyInputs(
        cross_sections=[xs],
        flow_rate=50.0,
        culvert_stations=[50.0],
        culvert_skew_angles=[15.0],
        culvert_active_barrels=[2],
        culvert_barrel_spans=[[8.0, 6.0]],
        culvert_barrel_rises=[[6.0, 6.0]],
        culvert_shape_types=[st.CULVERT_SHAPE_PIPE_ARCH],
    )
    d = inputs.to_dict()
    assert d['culvert_skew_angles'] == [15.0]
    assert d['culvert_active_barrels'] == [2]
    assert d['culvert_barrel_spans'] == [[8.0, 6.0]]
    assert d['culvert_shape_types'] == [4]

def test_solve_steady_dict():
    payload = {
        'cross_sections': [
            {'station': 100.0, 'x': [0.0, 10.0], 'y': [0.0, 0.0], 'n_stations': [0.0], 'n_values': [0.03], 'unit_system': 'Metric'},
            {'station': 0.0, 'x': [0.0, 10.0], 'y': [0.0, 0.0], 'n_stations': [0.0], 'n_values': [0.03], 'unit_system': 'Metric'}
        ],
        'flow_rate': 10.0,
        'regime': 0,
        'downstream_wsel': 1.0,
        'downstream_bc_type': 0
    }
    res = st.solve_steady(payload)
    assert 'wsel' in res
    assert len(res['wsel']) == 2

def test_solve_steady_integrated_bridge():
    # Simple reach: stations 200, 100, 0
    # Rectangular channel: width = 10m
    # Bed elevations: 0.2m, 0.1m, 0.0m
    # Flow rate: 15.0 cms
    xs200 = st.CrossSection(200.0, [0.0, 0.0, 10.0, 10.0], [10.2, 0.2, 0.2, 10.2], [0.0], [0.03], "Metric")
    xs100 = st.CrossSection(100.0, [0.0, 0.0, 10.0, 10.0], [10.1, 0.1, 0.1, 10.1], [0.0], [0.03], "Metric")
    xs0 = st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 0.0, 10.0], [0.0], [0.03], "Metric")

    inputs = st.SteadyInputs(
        cross_sections=[xs200, xs100, xs0],
        flow_rate=15.0,
        num_slices=50,
        regime=0,
        downstream_wsel=3.0,
        downstream_bc_type=0,
        bridge_stations=[50.0],  # bridge at station 50 (between 0 and 100)
        bridge_low_chords=[5.0],
        bridge_high_chords=[7.0],
        bridge_pier_widths=[0.5],
        bridge_num_piers=[2],
        bridge_pier_shapes=[0],
        bridge_low_flow_methods=[1],
        bridge_weir_coeffs=[1.44],
        bridge_orifice_coeffs=[0.5]
    )

    result = st.solve_steady(inputs)
    assert abs(result['wsel'][2] - 3.0) < 1e-4
    assert abs(result['wsel'][1] - 3.002240) < 0.0005

def test_steady_inputs_culvert_tier1_serialization():
    xs = st.CrossSection(100.0, [0.0, 10.0], [1.0, 1.0], [0.0], [0.035], "USCustomary")
    inputs = st.SteadyInputs(
        cross_sections=[xs],
        flow_rate=50.0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_inlet_types=[1],
        culvert_z_ups=[10.5],
        culvert_z_downs=[9.0],
        culvert_crest_elevs=[14.0],
        culvert_weir_coeffs=[2.6],
        culvert_weir_lengths=[20.0],
    )
    d = inputs.to_dict()
    assert d['culvert_inlet_types'] == [1]
    assert d['culvert_z_ups'] == [10.5]
    assert d['culvert_z_downs'] == [9.0]
    assert d['culvert_crest_elevs'] == [14.0]
    assert d['culvert_weir_coeffs'] == [2.6]
    assert d['culvert_weir_lengths'] == [20.0]

def test_steady_inputs_culvert_chart_scale_serialization():
    xs = st.CrossSection(100.0, [0.0, 10.0], [1.0, 1.0], [0.0], [0.035], "USCustomary")
    inputs = st.SteadyInputs(
        cross_sections=[xs],
        flow_rate=50.0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_chart_numbers=[1],
        culvert_scale_numbers=[2],
    )
    d = inputs.to_dict()
    assert d['culvert_chart_numbers'] == [1]
    assert d['culvert_scale_numbers'] == [2]

def _culvert_channel_us():
    xs200 = st.CrossSection(200.0, [0.0, 0.0, 10.0, 10.0], [12.0, 2.0, 2.0, 12.0], [0.0], [0.02], "USCustomary")
    xs100 = st.CrossSection(100.0, [0.0, 0.0, 10.0, 10.0], [11.0, 1.0, 1.0, 11.0], [0.0], [0.02], "USCustomary")
    xs0 = st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 0.0, 10.0], [0.0], [0.02], "USCustomary")
    return [xs200, xs100, xs0]

def test_solve_steady_culvert_control_types():
    inputs = st.SteadyInputs(
        cross_sections=_culvert_channel_us(),
        flow_rate=100.0,
        num_slices=50,
        regime=0,
        downstream_wsel=3.0,
        downstream_bc_type=0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_roughness_ns=[0.012],
        culvert_lengths=[100.0],
        culvert_entrance_loss_coeffs=[0.5],
        culvert_exit_loss_coeffs=[1.0],
        culvert_inlet_types=[1],
    )
    result = st.solve_steady(inputs)
    assert 'culvert_control_types' in result
    # Under HEC-RAS 7.0.2 steep-barrel C_OUTLET (Q1), unsubmerged Q=100 cfs on S0=0.01
    # gives EG_outlet = z_up + yc + (1+Ke)*hv(yc) > EG_inlet, so outlet control governs.
    assert result['culvert_control_types'] == ['outlet']

    # At higher headwater (submerged inlet), inlet control governs.
    inputs_inlet = st.SteadyInputs(
        cross_sections=_culvert_channel_us(),
        flow_rate=200.0,
        num_slices=50,
        regime=0,
        downstream_wsel=3.0,
        downstream_bc_type=0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_roughness_ns=[0.012],
        culvert_lengths=[100.0],
        culvert_entrance_loss_coeffs=[0.5],
        culvert_exit_loss_coeffs=[1.0],
        culvert_inlet_types=[1],
    )
    result_inlet = st.solve_steady(inputs_inlet)
    assert result_inlet['culvert_control_types'] == ['inlet']

def test_solve_steady_culvert_overtopping():
    inputs = st.SteadyInputs(
        cross_sections=_culvert_channel_us(),
        flow_rate=500.0,
        num_slices=50,
        regime=0,
        downstream_wsel=10.0,
        downstream_bc_type=0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_roughness_ns=[0.012],
        culvert_lengths=[100.0],
        culvert_entrance_loss_coeffs=[0.5],
        culvert_exit_loss_coeffs=[1.0],
        culvert_inlet_types=[1],
        culvert_z_ups=[10.0],
        culvert_z_downs=[9.0],
        culvert_crest_elevs=[14.0],
        culvert_weir_coeffs=[2.6],
        culvert_weir_lengths=[20.0],
        culvert_barrels=[2],
    )
    result = st.solve_steady(inputs)
    assert result['culvert_control_types'] == ['overtopping']
    assert result['wsel'][1] > 14.0

def test_solve_steady_tributary_junction():
    main = [
        st.CrossSection(1000.0, [0.0, 0.0, 10.0, 10.0], [5.2, 0.2, 0.2, 5.2], [0.0], [0.025], "Metric"),
        st.CrossSection(500.0, [0.0, 0.0, 10.0, 10.0], [5.1, 0.1, 0.1, 5.1], [0.0], [0.025], "Metric"),
        st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [5.0, 0.0, 0.0, 5.0], [0.0], [0.025], "Metric"),
    ]
    trib = [
        st.CrossSection(800.0, [0.0, 0.0, 10.0, 10.0], [5.15, 0.15, 0.15, 5.15], [0.0], [0.030], "Metric"),
        st.CrossSection(600.0, [0.0, 0.0, 10.0, 10.0], [5.12, 0.12, 0.12, 5.12], [0.0], [0.030], "Metric"),
        st.CrossSection(400.0, [0.0, 0.0, 10.0, 10.0], [5.10, 0.10, 0.10, 5.10], [0.0], [0.030], "Metric"),
    ]
    inputs = st.SteadyInputs(
        cross_sections=main,
        flow_rate=10.0,
        num_slices=50,
        regime=0,
        downstream_wsel=1.5,
        downstream_bc_type=0,
        tributary_cross_sections=trib,
        tributary_flow_rate=5.0,
        junction_main_station=500.0,
    )
    result = st.solve_steady(inputs)
    assert 'tributary_wsel' in result
    assert len(result['tributary_wsel']) == 3
    assert abs(result['wsel'][1] - result['tributary_wsel'][2]) < 1e-3
    assert result['velocity'][2] > result['velocity'][1]

def test_solve_steady_culvert_tier2a_diagnostics():
    inputs = st.SteadyInputs(
        cross_sections=_culvert_channel_us(),
        flow_rate=100.0,
        num_slices=50,
        regime=0,
        downstream_wsel=3.0,
        downstream_bc_type=0,
        culvert_stations=[50.0],
        culvert_shape_types=[0],
        culvert_spans=[5.0],
        culvert_rises=[5.0],
        culvert_roughness_ns=[0.012],
        culvert_lengths=[100.0],
        culvert_entrance_loss_coeffs=[0.5],
        culvert_exit_loss_coeffs=[1.0],
        culvert_inlet_types=[1],
    )
    result = st.solve_steady(inputs)
    assert result['culvert_q_barrels'][0] == pytest.approx(100.0)
    # Governing headwater matches max(inlet, outlet) — outlet governs on this steep barrel under HEC-RAS 7.0.2.
    assert max(result['culvert_wsel_inlet'][0], result['culvert_wsel_outlet'][0]) == pytest.approx(result['wsel'][1], rel=1e-6)
    assert result['culvert_wsel_outlet'][0] == pytest.approx(result['wsel'][1], rel=1e-6)
    assert result['culvert_barrel_velocities'][0] > 0.0
    assert result['culvert_barrel_froude'][0] > 0.0

def test_compute_culvert_rating_curve():
    curve = st.compute_culvert_rating_curve({
        'q_values': [50.0, 100.0, 150.0],
        'tw_wsel': 12.0,
        'units': 'USCustomary',
        'shape_type': 0,
        'inlet_type': 1,
        'span': 5.0,
        'rise': 5.0,
        'roughness_n': 0.012,
        'length': 100.0,
        'entrance_loss_coeff': 0.5,
        'exit_loss_coeff': 1.0,
        'z_down': 9.0,
        'z_up': 10.0,
        'manning_n_bottom': 0.012,
        'num_barrels': 1,
    })
    assert len(curve['q']) == 3
    assert curve['wsel'][2] > curve['wsel'][0]
    assert curve['q_barrel'][0] == pytest.approx(50.0)

def test_compute_bridge_rating_curve():
    curve = st.compute_bridge_rating_curve({
        'q_values': [10.0, 20.0, 30.0],
        'low_chord': 5.0,
        'high_chord': 7.0,
        'z_down': 0.0,
        'z_up': 0.0,
        'tw_wsel': 2.5,
        'units': 'Metric',
        'low_flow_method': 3,
        'channel_width': 10.0,
        'manning_n': 0.03,
    })
    assert len(curve['q']) == 3
    assert curve['wsel'][2] > curve['wsel'][0]
    assert len(curve['flow_regimes']) == 3
    assert curve['wsel_down'][0] == pytest.approx(2.5)

def test_steady_inputs_bridge_abutment_per_side_serialization():
    xs = st.CrossSection(100.0, [0.0, 0.0, 10.0, 10.0], [5.0, 0.0, 0.0, 5.0], [0.0], [0.03], 'Metric')
    inputs = st.SteadyInputs(
        cross_sections=[xs, st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [5.0, 0.0, 0.0, 5.0], [0.0], [0.03], 'Metric')],
        flow_rate=15.0,
        downstream_wsel=1.5,
        bridge_stations=[50.0],
        bridge_low_chords=[5.0],
        bridge_high_chords=[7.0],
        bridge_low_flow_methods=[4],
        bridge_abutment_left_widths=[1.0],
        bridge_abutment_right_widths=[4.0],
        bridge_abutment_right_top_elevations=[2.5],
        bridge_abutment_left_top_profile_stations=[[0.0, 1.0]],
        bridge_abutment_left_top_profile_elevations=[[0.0, 0.0]],
    )
    d = inputs.to_dict()
    assert d['bridge_abutment_left_widths'] == [1.0]
    assert d['bridge_abutment_right_widths'] == [4.0]
    assert d['bridge_abutment_right_top_elevations'] == [2.5]
    assert d['bridge_abutment_left_top_profile_stations'] == [[0.0, 1.0]]



def test_compute_bridge_rating_curve_per_side_abutments():
    asymmetric = st.compute_bridge_rating_curve({
        'q_values': [15.0, 20.0],
        'low_chord': 5.0,
        'high_chord': 7.0,
        'z_down': 0.0,
        'z_up': 0.0,
        'tw_wsel': 2.5,
        'units': 'Metric',
        'low_flow_method': 4,
        'channel_width': 10.0,
        'manning_n': 0.03,
        'abutment_left_width': 1.0,
        'abutment_right_width': 4.0,
        'abutment_right_top_elevation': 2.5,
    })
    symmetric = st.compute_bridge_rating_curve({
        'q_values': [15.0, 20.0],
        'low_chord': 5.0,
        'high_chord': 7.0,
        'z_down': 0.0,
        'z_up': 0.0,
        'tw_wsel': 2.5,
        'units': 'Metric',
        'low_flow_method': 4,
        'abutment_block_width': 5.0,
        'channel_width': 10.0,
        'manning_n': 0.03,
    })
    assert abs(asymmetric['wsel'][0] - symmetric['wsel'][0]) > 0.01

def test_bridge_pressure_flow_use_energy():
    xs_up = st.CrossSection(20.0, [0.0, 0.0, 10.0, 10.0], [12.0, 0.0, 0.0, 12.0], [0.0], [0.025], 'Metric')
    xs_dn = st.CrossSection(0.0, [0.0, 0.0, 10.0, 10.0], [12.0, 0.0, 0.0, 12.0], [0.0], [0.025], 'Metric')
    common = dict(
        cross_sections=[xs_up, xs_dn],
        flow_rate=110.0,
        downstream_wsel=3.5,
        bridge_stations=[10.0],
        bridge_low_chords=[4.0],
        bridge_high_chords=[6.0],
        bridge_low_flow_methods=[3],
        bridge_high_flow_methods=[0],
        bridge_pressure_flow_coeffs_inlet=[0.34],
        bridge_orifice_coeffs=[0.8],
        bridge_deck_stations=[[0.0, 10.0]],
        bridge_deck_low_elevations=[[4.0, 4.0]],
        bridge_deck_high_elevations=[[6.0, 6.0]],
    )
    eg_inputs = st.SteadyInputs(
        **common,
        bridge_computation_methods=[1],
        bridge_upstream_distances=[2.0],
        bridge_lengths=[16.0],
        bridge_pressure_flow_use_energy=[True],
    )
    ws_inputs = st.SteadyInputs(
        **common,
        bridge_computation_methods=[1],
        bridge_upstream_distances=[2.0],
        bridge_lengths=[16.0],
        bridge_pressure_flow_use_energy=[False],
    )
    assert eg_inputs.to_dict()['bridge_pressure_flow_use_energy'] == [True]
    assert ws_inputs.to_dict()['bridge_pressure_flow_use_energy'] == [False]
    r_eg = st.solve_steady(eg_inputs)
    r_ws = st.solve_steady(ws_inputs)
    assert r_eg['bridge_flow_types'] == ['pressure']
    assert r_ws['bridge_flow_types'] == ['low_a']
    assert r_eg['wsel'][0] > r_ws['wsel'][0] + 0.3

    # Also works on single-interval bridges (method 0).
    r0_eg = st.solve_steady(st.SteadyInputs(**common, bridge_pressure_flow_use_energy=[True]))
    r0_ws = st.solve_steady(st.SteadyInputs(**common, bridge_pressure_flow_use_energy=[False]))
    assert r0_eg['wsel'][0] > r0_ws['wsel'][0] + 0.3

    curve_base = {
        'q_values': [110.0],
        'low_chord': 4.0,
        'high_chord': 6.0,
        'z_down': 0.0,
        'z_up': 0.0,
        'tw_wsel': 3.5,
        'units': 'Metric',
        'low_flow_method': 3,
        'high_flow_method': 0,
        'pressure_coeff_inlet': 0.34,
        'orifice_coeff': 0.8,
        'channel_width': 10.0,
        'manning_n': 0.025,
    }
    c_eg = st.compute_bridge_rating_curve(curve_base)
    c_ws = st.compute_bridge_rating_curve({**curve_base, 'pressure_flow_use_energy': False})
    assert c_eg['flow_regimes'] == ['pressure']
    assert c_ws['flow_regimes'] == ['low_a']
    assert c_eg['wsel'][0] > c_ws['wsel'][0] + 0.3

def test_steady_inputs_tapered_inlet_serialization():
    xs = st.CrossSection(100.0, [0.0, 10.0], [1.0, 1.0], [0.0], [0.035], "USCustomary")
    inputs = st.SteadyInputs(
        cross_sections=[xs],
        flow_rate=50.0,
        culvert_stations=[50.0],
        culvert_tapered_types=[1],
        culvert_tapered_face_spans=[8.0],
        culvert_tapered_face_rises=[5.0],
        culvert_tapered_falls=[1.5],
        culvert_tapered_crest_weir_lengths=[10.0],
        culvert_tapered_crest_weir_coeffs=[3.0],
        culvert_tapered_face_chart_numbers=[58],
        culvert_tapered_face_scale_numbers=[2],
        culvert_tapered_throat_chart_numbers=[57],
        culvert_tapered_throat_scale_numbers=[1],
    )
    d = inputs.to_dict()
    assert d['culvert_tapered_types'] == [1]
    assert d['culvert_tapered_face_spans'] == [8.0]
    assert d['culvert_tapered_face_rises'] == [5.0]
    assert d['culvert_tapered_falls'] == [1.5]
    assert d['culvert_tapered_crest_weir_lengths'] == [10.0]
    assert d['culvert_tapered_crest_weir_coeffs'] == [3.0]
    assert d['culvert_tapered_face_chart_numbers'] == [58]
    assert d['culvert_tapered_face_scale_numbers'] == [2]
    assert d['culvert_tapered_throat_chart_numbers'] == [57]
    assert d['culvert_tapered_throat_scale_numbers'] == [1]


def _rect(station):
    return st.CrossSection(
        station=station, x=[0.0, 0.0, 30.0, 30.0], y=[8.0, 0.0, 0.0, 8.0],
        n_stations=[0.0], n_values=[0.03], unit_system="Metric",
    )


def test_flow_rates_per_section():
    flows = [15.0, 15.0, 60.0]
    result = st.solve_steady(st.SteadyInputs(
        cross_sections=[_rect(200.0), _rect(100.0), _rect(0.0)],
        flow_rate=15.0, flow_rates=flows, downstream_wsel=1.5,
    ))
    for v, a, q in zip(result["velocity"], result["area"], flows):
        assert v * a == pytest.approx(q)


def test_flow_rates_length_mismatch():
    with pytest.raises(ValueError, match="flow_rates has 1 values for 2"):
        st.SteadyInputs(
            cross_sections=[_rect(100.0), _rect(0.0)], flow_rate=15.0, flow_rates=[15.0],
        )


def test_engine_fields_reach_the_solver():
    def solve(**fields):
        return st.solve_steady(st.SteadyInputs(
            cross_sections=[_rect(200.0), _rect(100.0), _rect(0.0)],
            flow_rate=60.0, downstream_wsel=1.5, **fields,
        ))

    base = solve()
    assert base["warnings"] == []
    assert solve(friction_slope_method=1)["wsel"][0] != base["wsel"][0]
    weir = solve(
        inline_structure_stations=[50.0], inline_structure_crest_elevs=[2.0],
        inline_structure_weir_coeffs=[1.7], inline_structure_weir_lengths=[30.0],
    )
    assert weir["wsel"][1] > 2.0 > base["wsel"][1]


def test_engine_fields_are_checked():
    sections = [_rect(100.0), _rect(0.0)]
    with pytest.raises(TypeError, match="unexpected arguments: flow_rat"):
        st.SteadyInputs(cross_sections=sections, flow_rate=15.0, flow_rat=[1.0])
    with pytest.raises(ValueError, match="reach_lengths_left has 1 values for 2"):
        st.SteadyInputs(cross_sections=sections, flow_rate=15.0, reach_lengths_left=[1.0])


def test_low_tailwater_warns():
    result = st.solve_steady(st.SteadyInputs(
        cross_sections=[_rect(100.0), _rect(0.0)], flow_rate=60.0, downstream_wsel=0.1,
    ))
    assert any("below critical depth" in w for w in result["warnings"])


def _box(station, bed):
    return st.CrossSection(station, [0.0, 0.0, 30.0, 30.0], [bed + 20.0, bed, bed, bed + 20.0], [0.0], [0.03], "USCustomary")


def test_tributaries_and_gates():
    tributary = st.SteadyInputs([_box(600.0, 1.0), _box(300.0, 0.5), _box(0.0, 0.1)], 100.0)
    res = st.solve_steady(st.SteadyInputs(
        cross_sections=[_box(1000.0, 1.0), _box(500.0, 0.5), _box(0.0, 0.0)],
        flow_rate=300.0,
        downstream_wsel=4.0,
        tributaries=[{"reach": tributary, "junction_station": 500.0}],
        inline_structure_stations=[750.0],
        inline_structure_lengths=[20.0],
        inline_structure_crest_elevs=[12.0],
        inline_structure_weir_lengths=[30.0],
        inline_structure_gates=[[{"width": 10.0, "invert": 1.0, "opening": 2.0, "count": 2}]],
    ))
    assert len(res["tributaries"][0]["wsel"]) == 3
    assert res["wsel"][0] > res["wsel"][1]
    assert res["inline_structure_q_gates"][0] + res["inline_structure_q_weirs"][0] == pytest.approx(300.0)


def test_lateral_weir_takes_flow_out_of_the_river():
    res = st.solve_steady(st.SteadyInputs(
        cross_sections=[_box(1000.0, 1.0), _box(500.0, 0.5), _box(0.0, 0.0)],
        flow_rate=300.0,
        downstream_wsel=4.0,
        lateral_structures=[{"upstream_station": 1000.0, "distance": 10.0,
                             "weir_stations": [0.0, 100.0], "weir_elevations": [3.5, 3.5]}],
    ))
    out = res["lateral_structures"][0]["q_weir"]
    assert out > 1.0
    assert res["section_flow_rates"] == pytest.approx([300.0, 300.0 - out, 300.0 - out], rel=1e-4)


def test_four_section_wspro_and_warnings():
    def rect100(station, ineff=False):
        ineff_arg = (
            {
                "left_blocks": [
                    {"station": 40.0, "elevation": 8.0, "start": 0.0, "permanent": False},
                    {"station": 100.0, "elevation": 8.0, "start": 60.0, "permanent": False},
                ],
                "right_blocks": [],
            }
            if ineff
            else None
        )
        return st.CrossSection(
            station, [0.0, 0.0, 100.0, 100.0], [10.0, 0.0, 0.0, 10.0], [0.0], [0.03], "Metric",
            ineffective_flow_areas=ineff_arg,
        )

    base = dict(
        cross_sections=[rect100(70.0), rect100(45.0, True), rect100(25.0, True), rect100(0.0)],
        flow_rate=150.0,
        downstream_wsel=3.0,
        bridge_stations=[35.0],
        bridge_computation_methods=[1],
        bridge_low_flow_methods=[4],
        bridge_high_flow_methods=[0],
        bridge_upstream_distances=[5.0],
        bridge_lengths=[10.0],
        bridge_deck_stations=[[0.0, 40.0, 40.0, 60.0, 60.0, 100.0]],
        bridge_deck_low_elevations=[[0.0, 0.0, 6.0, 6.0, 0.0, 0.0]],
        bridge_deck_high_elevations=[[8.0, 8.0, 8.0, 8.0, 8.0, 8.0]],
        bridge_pier_stations=[[50.0]],
        bridge_pier_width_elevations=[[[0.0, 6.0]]],
        bridge_pier_width_values=[[[1.0, 1.0]]],
        bridge_wspro_abutment_types=[1],
        bridge_wspro_piers_continuous=[True],
        bridge_wspro_use_geom_mean_sf=[True],
    )
    r_wspro = st.solve_steady(st.SteadyInputs(**base))
    assert r_wspro["bridge_flow_types"] == ["low_a"]
    assert r_wspro["wsel"][0] == pytest.approx(3.69005, abs=5e-4)
    assert r_wspro["wsel"][1] == pytest.approx(3.45146, abs=5e-4)
    assert r_wspro["wsel"][2] == pytest.approx(2.97279, abs=5e-4)

    # Highest energy with WSPRO ticked (11) matches WSPRO here.
    r_hi = st.solve_steady(st.SteadyInputs(**{**base, "bridge_low_flow_methods": [11]}))
    assert r_hi["wsel"] == pytest.approx(r_wspro["wsel"], abs=1e-6)

    # Deck skew is active in four-section bridges (constricts opening and raises upstream WSEL
    # without emitting an inactive warning); ogee weir shape still emits an inactive warning.
    r_warn = st.solve_steady(st.SteadyInputs(**{**base, "bridge_skew_angles": [15.0], "bridge_weir_shapes": [1]}))
    assert not any("skew" in w for w in r_warn["warnings"])
    assert any("35.00" in w and "ogee" in w for w in r_warn["warnings"])
    assert r_warn["wsel"][1] > r_wspro["wsel"][1] + 0.01
