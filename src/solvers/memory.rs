//! What the many steady solutions of the same structures in an unsteady simulation share.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::geometry::GeometryTable;
use crate::solvers::bridge::four_section::{Props, Section};

/// Geometry that stays the same while flow and levels change. With it, four-section bridges also
/// search more coarsely and interpolate their section properties between levels 1 cm apart.
#[derive(Debug, Default)]
pub struct StructureMemory {
    tables: Mutex<Vec<GeometryTable>>,
    /// Critical depth of every section, by their flows.
    critical: Mutex<HashMap<Vec<u64>, Vec<f64>>>,
    /// By bridge and direction, section, whether it is for the first moment of area, and level.
    props: Mutex<HashMap<(Place, i64), Props>>,
}

type Place = (usize, Section, bool);

impl StructureMemory {
    /// Keep the same search resolution as steady mode so closely spaced bridge roots (e.g., near a
    /// low chord or ineffective-area trigger) are never skipped in unsteady memory mode (Audit H-3).
    pub(crate) const SEARCH_STEPS: usize = 400;
    const SPACING: f64 = 0.01;

    pub(crate) fn tables(&self, make: impl Fn() -> Vec<GeometryTable>) -> Vec<GeometryTable> {
        let mut known = self.tables.lock().unwrap();
        if known.is_empty() {
            *known = make();
        }
        known.clone()
    }

    pub(crate) fn critical_depths(&self, flows: &[f64], make: impl Fn() -> Vec<f64>) -> Vec<f64> {
        let key = flows.iter().map(|q| q.to_bits()).collect();
        self.critical.lock().unwrap().entry(key).or_insert_with(make).clone()
    }

    pub(crate) fn props(&self, place: Place, wsel: f64, exact: impl Fn(f64) -> Props) -> Props {
        let k = (wsel / Self::SPACING).floor();
        let mut known = self.props.lock().unwrap();
        let mut at = |k: f64| *known.entry((place, k as i64)).or_insert_with(|| exact(k * Self::SPACING));
        let (below, above) = (at(k), at(k + 1.0));
        below.mix(&above, wsel / Self::SPACING - k)
    }
}
