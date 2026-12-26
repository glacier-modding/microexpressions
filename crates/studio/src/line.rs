use fxarchive::{Anim, AnimCurve, AnimKey};
use lipsync::TimedPhoneme;
use preview::PoseTrack;
use serde::{Deserialize, Serialize};

use crate::packet::{Numbers, Span};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub name: String,
    pub keys: Vec<CurveKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurveKey {
    pub time: f32,
    pub value: f32,
    #[serde(default)]
    pub slope_in: f32,
    #[serde(default)]
    pub slope_out: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LineDescription {
    pub name: String,
    pub start_time: f32,
    pub end_time: f32,
    pub audio_source_path: String,
    pub curves: Vec<Curve>,
    pub phonemes: Vec<PhonemeDescription>,
    pub poses: PoseTrackDescription,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AudioDescription {
    pub encoded: Span,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhonemeDescription {
    pub phoneme: String,
    pub time: f32,
}

impl From<&TimedPhoneme> for PhonemeDescription {
    fn from(timed: &TimedPhoneme) -> Self {
        Self {
            phoneme: timed.phoneme.clone(),
            time: timed.peak_time,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PoseTrackDescription {
    pub start_time: f32,
    pub frame_rate: f32,
    pub frame_count: usize,
    pub rig_bones: Vec<usize>,
    pub floats_per_bone: usize,
    pub values: Span,
}

impl PoseTrackDescription {
    pub fn storing(track: PoseTrack, numbers: &mut Numbers) -> Self {
        Self {
            start_time: track.start_time,
            frame_rate: track.frame_rate,
            frame_count: track.frame_count,
            rig_bones: track.rig_bones,
            floats_per_bone: preview::FLOATS_PER_BONE_POSE,
            values: numbers.floats(track.poses),
        }
    }
}

impl From<&AnimCurve> for Curve {
    fn from(curve: &AnimCurve) -> Self {
        Self {
            name: curve.name.clone(),
            keys: curve
                .keys
                .iter()
                .map(|key| CurveKey {
                    time: key.time,
                    value: key.value,
                    slope_in: key.slope_in,
                    slope_out: key.slope_out,
                })
                .collect(),
        }
    }
}

impl From<&Curve> for AnimCurve {
    fn from(curve: &Curve) -> Self {
        Self {
            name: curve.name.clone(),
            keys: curve
                .keys
                .iter()
                .map(|key| AnimKey {
                    time: key.time,
                    value: key.value,
                    slope_in: key.slope_in,
                    slope_out: key.slope_out,
                })
                .collect(),
        }
    }
}

pub(crate) fn curves_of(anim: &Anim) -> Vec<Curve> {
    anim.decoded_curves().iter().map(Curve::from).collect()
}
