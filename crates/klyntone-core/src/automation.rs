//! Parameter automation lanes.
//!
//! A lane holds a sorted list of points in musical beats.  Rendering code
//! interpolates linearly between points; the UI and processor share the same
//! evaluation logic so playback and automation editing stay consistent.

use serde::{Deserialize, Serialize};

use crate::ids::{AutomationLaneId, PluginSlotId, TrackId};

/// What a lane controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AutomationTarget {
    TrackGain {
        track: TrackId,
    },
    TrackPan {
        track: TrackId,
    },
    /// A built-in or external effect parameter. `track` is `None` for a master
    /// insert and `Some(track)` for a track/bus insert or instrument slot.
    Effect {
        track: Option<TrackId>,
        slot: PluginSlotId,
        param: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutomationPoint {
    /// Timeline position in beats.
    pub beat: f64,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationLane {
    pub id: AutomationLaneId,
    #[serde(default)]
    pub name: String,
    pub target: AutomationTarget,
    pub points: Vec<AutomationPoint>,
    /// Display/range metadata captured when the lane is created.
    #[serde(default)]
    pub min: f32,
    #[serde(default = "default_max")]
    pub max: f32,
    #[serde(default)]
    pub default: f32,
    #[serde(default)]
    pub unit: String,
}

fn default_max() -> f32 {
    1.0
}

impl AutomationLane {
    pub fn new(target: AutomationTarget, name: impl Into<String>) -> Self {
        Self {
            id: AutomationLaneId::new(),
            name: name.into(),
            target,
            points: Vec::new(),
            min: 0.0,
            max: 1.0,
            default: 0.5,
            unit: String::new(),
        }
    }

    pub fn with_range(mut self, min: f32, max: f32, default: f32, unit: impl Into<String>) -> Self {
        self.min = min.min(max);
        self.max = max.max(min);
        self.default = default.clamp(self.min, self.max);
        self.unit = unit.into();
        self
    }

    /// Adds or replaces a point at the same beat (within 1e-6 beats).
    pub fn set_point(&mut self, beat: f64, value: f32) -> bool {
        if !beat.is_finite() || !value.is_finite() {
            return false;
        }
        let beat = beat.max(0.0);
        if let Some(point) = self
            .points
            .iter_mut()
            .find(|point| (point.beat - beat).abs() <= 1e-6)
        {
            point.value = value;
        } else {
            self.points.push(AutomationPoint { beat, value });
            self.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
        true
    }

    /// Removes the point closest to `beat` when it is within `tolerance`.
    pub fn remove_point_near(&mut self, beat: f64, tolerance: f64) -> bool {
        let Some((index, _)) = self
            .points
            .iter()
            .enumerate()
            .map(|(index, point)| (index, (point.beat - beat).abs()))
            .filter(|(_, distance)| *distance <= tolerance.max(0.0))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            return false;
        };
        self.points.remove(index);
        true
    }

    /// Linearly interpolates the lane at `beat`.
    ///
    /// Empty lanes return `None`. Before the first point and after the last
    /// point the boundary value is held.
    pub fn value_at(&self, beat: f64) -> Option<f32> {
        if self.points.is_empty() {
            return None;
        }
        if !beat.is_finite() {
            return self.points.first().map(|point| point.value);
        }
        match self
            .points
            .binary_search_by(|point| point.beat.total_cmp(&beat))
        {
            Ok(index) => Some(self.points[index].value),
            Err(0) => Some(self.points[0].value),
            Err(index) if index >= self.points.len() => self.points.last().map(|point| point.value),
            Err(index) => {
                let left = self.points[index - 1];
                let right = self.points[index];
                let span = (right.beat - left.beat).max(f64::EPSILON);
                let t = ((beat - left.beat) / span).clamp(0.0, 1.0) as f32;
                Some(left.value + (right.value - left.value) * t)
            }
        }
    }

    /// Validates finite, sorted points.
    pub fn valid(&self) -> bool {
        self.points
            .iter()
            .all(|point| point.beat.is_finite() && point.beat >= 0.0 && point.value.is_finite())
            && self
                .points
                .windows(2)
                .all(|window| window[0].beat <= window[1].beat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> AutomationTarget {
        AutomationTarget::TrackGain {
            track: TrackId::new(),
        }
    }

    fn lane() -> AutomationLane {
        let mut lane = AutomationLane::new(target(), "Track");
        lane.set_point(0.0, 0.0);
        lane.set_point(4.0, 1.0);
        lane
    }

    #[test]
    fn interpolates_and_holds_boundaries() {
        let lane = lane();
        assert_eq!(lane.value_at(-2.0), Some(0.0));
        assert_eq!(lane.value_at(0.0), Some(0.0));
        assert_eq!(lane.value_at(2.0), Some(0.5));
        assert_eq!(lane.value_at(4.0), Some(1.0));
        assert_eq!(lane.value_at(20.0), Some(1.0));
    }

    #[test]
    fn replaces_points_at_the_same_beat() {
        let mut lane = lane();
        assert!(lane.set_point(4.0, 0.25));
        assert_eq!(lane.points.len(), 2);
        assert_eq!(lane.value_at(4.0), Some(0.25));
        assert!(lane.valid());
    }

    #[test]
    fn rejects_non_finite_values() {
        let mut lane = lane();
        assert!(!lane.set_point(f64::NAN, 0.5));
        assert!(!lane.set_point(1.0, f32::NAN));
        assert_eq!(lane.points.len(), 2);
    }

    #[test]
    fn empty_lane_has_no_value() {
        let lane = AutomationLane::new(target(), "Empty");
        assert_eq!(lane.value_at(1.0), None);
    }

    #[test]
    fn removes_nearest_point() {
        let mut lane = lane();
        assert!(lane.remove_point_near(4.05, 0.1));
        assert_eq!(lane.points.len(), 1);
        assert!(!lane.remove_point_near(4.0, 0.1));
    }
}
