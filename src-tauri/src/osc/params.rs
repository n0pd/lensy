use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Normalized VirtualLens2 camera parameters (0.0 - 1.0 range).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct NormalizedParameters {
    pub zoom: Option<f32>,
    pub aperture: Option<f32>,
    pub exposure: Option<f32>,
    pub distance: Option<f32>,
}

/// Parameter boundaries reported by VirtualLens2.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RangeParameters {
    pub zoom_min: Option<f32>,
    pub zoom_max: Option<f32>,
    pub aperture_min: Option<f32>,
    pub aperture_max: Option<f32>,
    pub exposure_range: Option<f32>,
    pub distance_min: Option<f32>,
    pub distance_max: Option<f32>,
}

/// Derived physical values calculated from normalized parameters and ranges.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ComputedParameters {
    pub focal_length_mm: Option<f32>,
    pub f_number: Option<f32>,
    pub exposure_compensation_ev: Option<f32>,
    pub focus_distance_m: Option<f32>,
}

/// Autofocus mode reported by VirtualLens2.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AfMode {
    Auto,
    Manual,
}

impl AfMode {
    pub fn from_osc_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Auto),
            1 => Some(Self::Manual),
            _ => None,
        }
    }
}

/// Stabilizer configuration reported by VirtualLens2.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum StabilizerMode {
    Off,
    On,
    Auto,
}

impl StabilizerMode {
    pub fn from_osc_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Off),
            1 => Some(Self::On),
            2 => Some(Self::Auto),
            _ => None,
        }
    }
}

/// Additional camera settings that may be surfaced by OSC in the future.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CameraSettings {
    pub af_mode: Option<AfMode>,
    pub stabilizer: Option<StabilizerMode>,
    pub focus_lock: Option<bool>,
    pub af_speed: Option<String>,
    pub tracking_speed: Option<String>,
    pub position_mode: Option<String>,
}

/// Metadata accompanying a camera parameter snapshot.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SnapshotMetadata {
    pub last_update: Option<DateTime<Utc>>,
    pub message_sequence: u64,
}

/// Immutable view of the current camera parameters held by the OSC listener.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CameraSnapshot {
    pub normalized: NormalizedParameters,
    pub ranges: RangeParameters,
    pub computed: ComputedParameters,
    pub settings: CameraSettings,
    pub metadata: SnapshotMetadata,
}

impl CameraSnapshot {
    pub fn empty() -> Self {
        Self::default()
    }
}

#[derive(Clone, Debug)]
pub enum OscParameterUpdate {
    ZoomNormalized(f32),
    ApertureNormalized(f32),
    ExposureNormalized(f32),
    DistanceNormalized(f32),
    ZoomMin(f32),
    ZoomMax(f32),
    ApertureMin(f32),
    ApertureMax(f32),
    ExposureRange(f32),
    DistanceMin(f32),
    DistanceMax(f32),
    AfMode(AfMode),
    StabilizerMode(StabilizerMode),
}

#[derive(Debug, Default)]
pub struct CameraState {
    normalized: NormalizedParameters,
    ranges: RangeParameters,
    computed: ComputedParameters,
    settings: CameraSettings,
    last_update: Option<DateTime<Utc>>,
    message_sequence: u64,
}

impl CameraState {
    pub fn apply_update(&mut self, update: OscParameterUpdate) -> bool {
        use OscParameterUpdate::*;
        let mut changed = false;
        match update {
            ZoomNormalized(value) => {
                changed |= set_if_changed(&mut self.normalized.zoom, clamp_unit(value));
            }
            ApertureNormalized(value) => {
                changed |= set_if_changed(&mut self.normalized.aperture, clamp_unit(value));
            }
            ExposureNormalized(value) => {
                changed |= set_if_changed(&mut self.normalized.exposure, clamp_unit(value));
            }
            DistanceNormalized(value) => {
                changed |= set_if_changed(&mut self.normalized.distance, clamp_unit(value));
            }
            ZoomMin(value) => changed |= set_if_changed(&mut self.ranges.zoom_min, Some(value)),
            ZoomMax(value) => changed |= set_if_changed(&mut self.ranges.zoom_max, Some(value)),
            ApertureMin(value) => {
                changed |= set_if_changed(&mut self.ranges.aperture_min, Some(value))
            }
            ApertureMax(value) => {
                changed |= set_if_changed(&mut self.ranges.aperture_max, Some(value))
            }
            ExposureRange(value) => {
                let clamped = value.max(0.0);
                changed |= set_if_changed(&mut self.ranges.exposure_range, Some(clamped));
            }
            DistanceMin(value) => {
                changed |= set_if_changed(&mut self.ranges.distance_min, Some(value))
            }
            DistanceMax(value) => {
                changed |= set_if_changed(&mut self.ranges.distance_max, Some(value))
            }
            AfMode(mode) => changed |= set_if_changed(&mut self.settings.af_mode, Some(mode)),
            StabilizerMode(mode) => {
                changed |= set_if_changed(&mut self.settings.stabilizer, Some(mode))
            }
        }

        if changed {
            self.last_update = Some(Utc::now());
            self.message_sequence = self.message_sequence.wrapping_add(1);
            self.recompute();
        }

        changed
    }

    pub fn snapshot(&self) -> CameraSnapshot {
        CameraSnapshot {
            normalized: self.normalized.clone(),
            ranges: self.ranges.clone(),
            computed: self.computed.clone(),
            settings: self.settings.clone(),
            metadata: SnapshotMetadata {
                last_update: self.last_update,
                message_sequence: self.message_sequence,
            },
        }
    }

    fn recompute(&mut self) {
        self.computed.focal_length_mm = interpolate(
            self.ranges.zoom_min,
            self.ranges.zoom_max,
            self.normalized.zoom,
        );
        self.computed.f_number = interpolate(
            self.ranges.aperture_min,
            self.ranges.aperture_max,
            self.normalized.aperture,
        );
        self.computed.focus_distance_m = interpolate(
            self.ranges.distance_min,
            self.ranges.distance_max,
            self.normalized.distance,
        );
        self.computed.exposure_compensation_ev =
            compute_exposure(self.ranges.exposure_range, self.normalized.exposure);
    }
}

fn set_if_changed<T: PartialEq + Clone>(target: &mut Option<T>, value: Option<T>) -> bool {
    if *target != value {
        *target = value;
        true
    } else {
        false
    }
}

fn clamp_unit(value: f32) -> Option<f32> {
    if value.is_finite() {
        Some(value.clamp(0.0, 1.0))
    } else {
        None
    }
}

fn interpolate(min: Option<f32>, max: Option<f32>, normalized: Option<f32>) -> Option<f32> {
    match (min, max, normalized) {
        (Some(min), Some(max), Some(norm)) if max >= min => {
            let clamped = norm.clamp(0.0, 1.0);
            Some(min + (max - min) * clamped)
        }
        _ => None,
    }
}

fn compute_exposure(range: Option<f32>, normalized: Option<f32>) -> Option<f32> {
    match (range, normalized) {
        (Some(range), Some(norm)) if range.is_finite() => {
            let clamped = norm.clamp(0.0, 1.0);
            // Map [0,1] to centered exposure range [-range/2, range/2]
            Some((clamped - 0.5) * range)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recompute_interpolates_values() {
        let mut state = CameraState::default();
        assert!(state.apply_update(OscParameterUpdate::ZoomMin(10.0)));
        assert!(!state.apply_update(OscParameterUpdate::ZoomMin(10.0)));
        state.apply_update(OscParameterUpdate::ZoomMax(100.0));
        state.apply_update(OscParameterUpdate::ZoomNormalized(0.5));
        let snapshot = state.snapshot();
        assert_eq!(snapshot.computed.focal_length_mm, Some(55.0));
    }

    #[test]
    fn exposure_center_mapping() {
        let mut state = CameraState::default();
        state.apply_update(OscParameterUpdate::ExposureRange(4.0));
        state.apply_update(OscParameterUpdate::ExposureNormalized(0.0));
        assert_eq!(
            state.snapshot().computed.exposure_compensation_ev,
            Some(-2.0)
        );
        state.apply_update(OscParameterUpdate::ExposureNormalized(1.0));
        assert_eq!(
            state.snapshot().computed.exposure_compensation_ev,
            Some(2.0)
        );
        state.apply_update(OscParameterUpdate::ExposureNormalized(0.5));
        assert_eq!(
            state.snapshot().computed.exposure_compensation_ev,
            Some(0.0)
        );
    }

    #[test]
    fn normalized_values_clamp_and_sequence_updates() {
        let mut state = CameraState::default();
        assert_eq!(state.snapshot().metadata.message_sequence, 0);

        state.apply_update(OscParameterUpdate::ZoomNormalized(2.0));
        let snapshot = state.snapshot();
        assert_eq!(snapshot.normalized.zoom, Some(1.0));
        assert_eq!(snapshot.metadata.message_sequence, 1);

        // Reapplying the same clamped value should not change sequence.
        state.apply_update(OscParameterUpdate::ZoomNormalized(1.0));
        assert_eq!(state.snapshot().metadata.message_sequence, 1);
    }

    #[test]
    fn enum_conversions_match_expected_variants() {
        assert_eq!(AfMode::from_osc_value(0), Some(AfMode::Auto));
        assert_eq!(AfMode::from_osc_value(1), Some(AfMode::Manual));
        assert_eq!(AfMode::from_osc_value(99), None);

        assert_eq!(StabilizerMode::from_osc_value(0), Some(StabilizerMode::Off));
        assert_eq!(StabilizerMode::from_osc_value(1), Some(StabilizerMode::On));
        assert_eq!(
            StabilizerMode::from_osc_value(2),
            Some(StabilizerMode::Auto)
        );
        assert_eq!(StabilizerMode::from_osc_value(-1), None);
    }
}
