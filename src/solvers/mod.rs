pub mod steady;
pub mod input_check;
pub(crate) mod crossing;
pub mod culvert;
pub mod bridge;
pub mod bridge_abutment;
pub mod bridge_interior;
pub mod culvert_reach_layout;
pub mod bridge_validation;
pub mod bridge_roadway_compose;
pub mod pier_geometry;
pub mod deck_vent_geometry;
pub mod gates;
pub mod junction;
pub mod lateral;
pub(crate) mod memory;
pub mod unsteady;
pub mod inline_structure_reach_layout;

pub use bridge::{
    compute_bridge_rating_curve, solve_bridge_from_params, BridgeRatingCurveInputs,
    BridgeRatingCurveResult, BridgeSolveParams,
};
pub use culvert::{
    compute_culvert_rating_curve, CulvertRatingCurveInputs, CulvertRatingCurveResult,
    CulvertSolveParams,
};
pub use bridge_validation::{validate_steady_inputs, SteadyValidationResult};
pub use input_check::check_steady_inputs;
pub use steady::{solve_steady, try_solve_steady, SteadyInputs, SteadyResult, Tributary};
pub use gates::GateGroup;
pub use lateral::{LateralFlow, LateralStructure};
pub use unsteady::{try_solve_unsteady, Hydrograph, LateralInflow, StorageArea, UnsteadyInputs, UnsteadyReach, UnsteadyResult};
