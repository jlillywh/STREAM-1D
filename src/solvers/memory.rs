//! What the many steady solutions of the same structures in an unsteady simulation share.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::geometry::GeometryTable;
use crate::solvers::bridge::four_section::{Props, Section};

/// Geometry that stays the same while flow and levels change. With it, four-section bridges cache
/// their section properties on a 1 cm grid and evaluate exact properties whenever a 1 cm cell
/// straddles a geometric or hydraulic discontinuity (low/high chord, pier step, ineffective-area
/// trigger, blocked obstruction, or levee crest; Audit M-4).
#[derive(Debug, Default)]
pub struct StructureMemory {
    tables: Mutex<Vec<GeometryTable>>,
    /// Critical depth of every section, by their flows (bounded by `MAX_CRITICAL_ENTRIES`).
    critical: Mutex<HashMap<Vec<u64>, Vec<f64>>>,
    /// By bridge and direction, section, whether it is for the first moment of area, and level
    /// (bounded by `MAX_PROPS_ENTRIES`).
    props: Mutex<HashMap<(Place, i64), Props>>,
}

type Place = (usize, Section, bool);

impl StructureMemory {
    /// Keep the same search resolution as steady mode so closely spaced bridge roots (e.g., near a
    /// low chord or ineffective-area trigger) are never skipped in unsteady memory mode (Audit H-3).
    pub(crate) const SEARCH_STEPS: usize = 400;
    const SPACING: f64 = 0.01;
    /// Maximum cached section-property grid points before evicting to bound memory growth (Audit M-4).
    pub(crate) const MAX_PROPS_ENTRIES: usize = 65_536;
    /// Maximum cached reach critical-depth flow keys before evicting (Audit M-4).
    pub(crate) const MAX_CRITICAL_ENTRIES: usize = 4_096;

    pub(crate) fn tables(&self, make: impl Fn() -> Vec<GeometryTable>) -> Vec<GeometryTable> {
        let mut known = self.tables.lock().unwrap();
        if known.is_empty() {
            *known = make();
        }
        known.clone()
    }

    pub(crate) fn critical_depths(&self, flows: &[f64], make: impl Fn() -> Vec<f64>) -> Vec<f64> {
        let key: Vec<u64> = flows.iter().map(|q| q.to_bits()).collect();
        let mut cache = self.critical.lock().unwrap();
        if let Some(val) = cache.get(&key) {
            return val.clone();
        }
        if cache.len() >= Self::MAX_CRITICAL_ENTRIES {
            cache.clear();
        }
        let val = make();
        cache.insert(key, val.clone());
        val
    }

    /// Interpolates cached section properties on the 1 cm grid `[k*SPACING, (k+1)*SPACING]`,
    /// bypassing interpolation and evaluating `exact(wsel)` directly whenever `crosses_discontinuity`
    /// indicates a low chord, high chord, pier step, ineffective trigger, or levee crest inside the cell.
    pub(crate) fn props(
        &self,
        place: Place,
        wsel: f64,
        crosses_discontinuity: impl Fn(f64, f64) -> bool,
        exact: impl Fn(f64) -> Props,
    ) -> Props {
        if !wsel.is_finite() {
            return exact(wsel);
        }
        let k = (wsel / Self::SPACING).floor();
        let lo = k * Self::SPACING;
        let hi = (k + 1.0) * Self::SPACING;
        if crosses_discontinuity(lo, hi) {
            return exact(wsel);
        }
        let ki = k as i64;
        let mut known = self.props.lock().unwrap();
        let mut at = |idx: i64, z: f64| {
            if let Some(&p) = known.get(&(place, idx)) {
                return p;
            }
            if known.len() >= Self::MAX_PROPS_ENTRIES {
                known.clear();
            }
            let p = exact(z);
            known.insert((place, idx), p);
            p
        };
        let below = at(ki, lo);
        let above = at(ki + 1, hi);
        below.mix(&above, wsel / Self::SPACING - k)
    }

    #[cfg(test)]
    pub(crate) fn cache_sizes(&self) -> (usize, usize) {
        (self.props.lock().unwrap().len(), self.critical.lock().unwrap().len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit M-4: `StructureMemory::props` must never interpolate across a discontinuity inside a
    /// 1 cm cell, and both `props` and `critical` caches must enforce their upper size caps.
    #[test]
    fn audit_m4_memory_never_interpolates_across_discontinuity_and_caps_cache() {
        let mem = StructureMemory::default();
        let place = (0, Section::Bu, false);
        // Step discontinuity at z_jump = 5.005 m (midpoint of [5.00, 5.01] m cell).
        let z_jump = 5.005;
        let step_fn = |w: f64| {
            let mut p = Props::default();
            p.set_test_area(if w < z_jump { 10.0 } else { 25.0 });
            p
        };
        let crosses = |lo: f64, hi: f64| z_jump >= lo - 1e-6 && z_jump <= hi + 1e-6;
        let p_below = mem.props(place, z_jump - 0.001, crosses, step_fn);
        let p_above = mem.props(place, z_jump + 0.001, crosses, step_fn);
        assert!(
            (p_below.test_area() - 10.0).abs() < 1e-12 && (p_above.test_area() - 25.0).abs() < 1e-12,
            "M-4 must not smooth across discontinuity: below={}, above={}",
            p_below.test_area(),
            p_above.test_area()
        );

        // Smooth cell away from discontinuity still interpolates and caches normally.
        let p_smooth = mem.props(place, 6.004, crosses, |w| {
            let mut p = Props::default();
            p.set_test_area(w);
            p
        });
        assert!((p_smooth.test_area() - 6.004).abs() < 1e-9);

        // Cache cap check on `props`: insert more than MAX_PROPS_ENTRIES distinct cells.
        for i in 0..(StructureMemory::MAX_PROPS_ENTRIES + 500) {
            let z = 100.0 + (i as f64) * 0.02 + 0.003;
            let _ = mem.props(place, z, |_, _| false, |_| Props::default());
        }
        let (props_len, _) = mem.cache_sizes();
        assert!(
            props_len <= StructureMemory::MAX_PROPS_ENTRIES,
            "M-4 props cache exceeded cap: {props_len} > {}",
            StructureMemory::MAX_PROPS_ENTRIES
        );

        // Cache cap check on `critical`: insert more than MAX_CRITICAL_ENTRIES distinct flow keys.
        for i in 0..(StructureMemory::MAX_CRITICAL_ENTRIES + 100) {
            let _ = mem.critical_depths(&[i as f64 + 1.0], || vec![1.0]);
        }
        let (_, crit_len) = mem.cache_sizes();
        assert!(
            crit_len <= StructureMemory::MAX_CRITICAL_ENTRIES,
            "M-4 critical cache exceeded cap: {crit_len} > {}",
            StructureMemory::MAX_CRITICAL_ENTRIES
        );
    }
}
