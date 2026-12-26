use crate::actor::{Actor, Bone, BoneTransform, Quaternion};
use crate::anim::Anim;
use crate::curve::{AnimCurve, AnimKey};
use crate::face_graph::{
    FaceGraph, FaceGraphLink, FaceGraphNode, InputOperation, LinkFunction, NodeKind,
    reciprocal_or_one,
};

impl Anim {
    /// Every curve as time/value keys, however it is stored.
    pub fn decoded_curves(&self) -> Vec<AnimCurve> {
        let compressed = self.compressed_curves.iter().map(|curve| AnimCurve {
            name: curve.name.clone(),
            keys: curve.decoded_keys(self.frame_rate),
        });
        self.curves.iter().cloned().chain(compressed).collect()
    }
}

impl AnimCurve {
    pub fn value_at(&self, time: f32) -> f32 {
        let keys_at_or_before = self.keys.partition_point(|key| key.time <= time);
        match (
            keys_at_or_before
                .checked_sub(1)
                .map(|index| &self.keys[index]),
            self.keys.get(keys_at_or_before),
        ) {
            (Some(previous), Some(next)) => hermite(previous, next, time),
            (Some(only_side), None) | (None, Some(only_side)) => only_side.value,
            (None, None) => 0.0,
        }
    }
}

fn hermite(from: &AnimKey, to: &AnimKey, time: f32) -> f32 {
    key_on_curve(from, to, time).value
}

/// A key that can be added between two others without changing the curve.
pub(crate) fn key_on_curve(from: &AnimKey, to: &AnimKey, time: f32) -> AnimKey {
    let seconds_apart = to.time - from.time;
    if seconds_apart <= f32::EPSILON {
        return AnimKey { time, ..*from };
    }
    let progress = (time - from.time) / seconds_apart;
    let departure = from.slope_out * seconds_apart;
    let arrival = to.slope_in * seconds_apart;
    let cubic = 2.0 * from.value - 2.0 * to.value + departure + arrival;
    let quadratic = 3.0 * to.value - 3.0 * from.value - 2.0 * departure - arrival;
    let value = ((cubic * progress + quadratic) * progress + departure) * progress + from.value;
    let slope = ((3.0 * cubic * progress + 2.0 * quadratic) * progress + departure) / seconds_apart;
    AnimKey {
        time,
        value,
        slope_in: slope,
        slope_out: slope,
    }
}

impl Actor {
    /// One transform per entry of `bones`, in the same order.
    pub fn bone_transforms_at(&self, curves: &[AnimCurve], time: f32) -> Vec<BoneTransform> {
        let node_values = self.face_graph.node_values_at(curves, time);
        self.bones
            .iter()
            .map(|bone| bone.posed_by(&node_values))
            .collect()
    }
}

impl FaceGraph {
    pub fn node_values_at(&self, curves: &[AnimCurve], time: f32) -> Vec<f32> {
        let mut driven_values = vec![0.0; self.nodes.len()];
        for curve in curves {
            if let Some(node) = self.index_of_curve_target(&curve.name) {
                driven_values[node] += curve.value_at(time);
            }
        }
        self.node_values(&driven_values, time)
    }

    /// `driven_values` holds what animation curves contribute to each node. Nodes are stored
    /// with their inputs first, so one pass in order settles every value.
    pub fn node_values(&self, driven_values: &[f32], time: f32) -> Vec<f32> {
        let mut values: Vec<f32> = self.nodes.iter().map(|node| node.default_value).collect();
        for (index, node) in self.nodes.iter().enumerate() {
            let driven_value = driven_values.get(index).copied().unwrap_or(0.0);
            values[index] = match node.kind {
                NodeKind::CurrentTime => time,
                _ => self.settled_value(node, driven_value, &values),
            };
        }
        values
    }

    fn settled_value(&self, node: &FaceGraphNode, driven_value: f32, values: &[f32]) -> f32 {
        let mut combined_inputs = None;
        let mut correction: f32 = 0.0;
        for link in &node.inputs {
            let source = link.source_node as usize;
            let (Some(source_node), Some(&input)) = (self.nodes.get(source), values.get(source))
            else {
                continue;
            };
            if link.function == LinkFunction::Corrective {
                correction = (correction + link.correction_from(source_node, input)).min(1.0);
            } else {
                let contribution = link.applied_to(input);
                combined_inputs = Some(match combined_inputs {
                    Some(combined) => node.input_operation.combine(combined, contribution),
                    None => node
                        .input_operation
                        .combine(node.input_operation.identity(), contribution),
                });
            }
        }

        let value = (combined_inputs.unwrap_or(0.0) + driven_value) * (1.0 - correction);
        if value.is_finite() {
            value.max(node.min).min(node.max)
        } else {
            0.0
        }
    }

    fn index_of_curve_target(&self, curve_name: &str) -> Option<usize> {
        self.index_of(curve_name).or_else(|| {
            self.nodes
                .iter()
                .position(|node| node.name.eq_ignore_ascii_case(curve_name))
        })
    }
}

impl InputOperation {
    fn identity(self) -> f32 {
        match self {
            Self::Sum => 0.0,
            Self::Multiply => 1.0,
            Self::Max => f32::MIN,
            Self::Min => f32::MAX,
        }
    }

    fn combine(self, combined: f32, contribution: f32) -> f32 {
        match self {
            Self::Sum => combined + contribution,
            Self::Multiply => combined * contribution,
            Self::Max => combined.max(contribution),
            Self::Min => combined.min(contribution),
        }
    }
}

impl FaceGraphLink {
    fn parameter(&self, index: usize) -> f32 {
        self.parameters.get(index).copied().unwrap_or(0.0)
    }

    fn applied_to(&self, input: f32) -> f32 {
        let scale = self.parameter(0);
        match self.function {
            LinkFunction::Null | LinkFunction::Corrective => 0.0,
            LinkFunction::Linear => input * scale + self.parameter(1),
            LinkFunction::Quadratic => input.signum() * input * input * scale,
            LinkFunction::Cubic => input * input * input * scale,
            LinkFunction::SquareRoot if input == 0.0 => 0.0,
            LinkFunction::SquareRoot => input.signum() * input.abs().sqrt() * scale,
            LinkFunction::Negate => -input,
            LinkFunction::Inverse if input.abs() > 1e-7 => 1.0 / input,
            LinkFunction::Inverse => 0.0,
            LinkFunction::OneClamp if input > 1.0 => 1.0 / input,
            LinkFunction::OneClamp => 1.0,
            LinkFunction::Constant => scale,
            LinkFunction::ClampedLinear => {
                let (clamp_at, clamped_output, direction) =
                    (self.parameter(1), self.parameter(2), self.parameter(3));
                let is_clamped = if direction > 0.0 {
                    input <= clamp_at
                } else {
                    input >= clamp_at
                };
                if is_clamped {
                    clamped_output
                } else {
                    clamped_output + scale * (input - clamp_at)
                }
            }
            LinkFunction::TrueQuadratic => input * input * scale,
        }
    }

    /// How strongly an active source node suppresses the node this link feeds, from 0 to the
    /// link's correction factor as the source moves from rest to either end of its range.
    fn correction_from(&self, source: &FaceGraphNode, input: f32) -> f32 {
        let toward_max = input * reciprocal_or_one(source.max);
        let toward_min = -input * reciprocal_or_one(source.min);
        toward_max.max(toward_min).max(0.0) * self.parameter(0)
    }
}

impl Bone {
    pub fn posed_by(&self, node_values: &[f32]) -> BoneTransform {
        let active_links = self.pose_links.iter().filter_map(|link| {
            let weight = node_values.get(link.node as usize).copied().unwrap_or(0.0);
            (weight != 0.0).then_some((link, weight))
        });

        let mut posed = self.reference_transform;
        let mut is_rotated = false;
        for (link, weight) in active_links {
            for axis in 0..3 {
                posed.position[axis] += link.delta.position[axis] * weight;
                posed.scale[axis] += link.delta.scale[axis] * weight;
            }
            posed.rotation = posed
                .rotation
                .then(link.delta.rotation.offset_from_identity_scaled_by(weight));
            is_rotated = true;
        }
        if is_rotated {
            posed.rotation = posed.rotation.normalized();
        }
        posed
    }
}

impl Quaternion {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// Pose links store each rotation as its difference from the identity quaternion.
    fn offset_from_identity_scaled_by(self, weight: f32) -> Self {
        Self {
            w: 1.0 + self.w * weight,
            x: self.x * weight,
            y: self.y * weight,
            z: self.z * weight,
        }
    }

    /// The rotation that applies `next` in the frame this rotation leaves behind.
    pub fn then(self, next: Self) -> Self {
        Self {
            w: self.w * next.w - self.x * next.x - self.y * next.y - self.z * next.z,
            x: self.w * next.x + self.x * next.w + self.y * next.z - self.z * next.y,
            y: self.w * next.y - self.x * next.z + self.y * next.w + self.z * next.x,
            z: self.w * next.z + self.x * next.y - self.y * next.x + self.z * next.w,
        }
    }

    pub fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    pub fn rotate(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let rotated = self.then(Self { w: 0.0, x, y, z }).then(self.conjugate());
        [rotated.x, rotated.y, rotated.z]
    }

    pub fn normalized(self) -> Self {
        let length = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if length <= f32::EPSILON || !length.is_finite() {
            return Self::IDENTITY;
        }
        Self {
            w: self.w / length,
            x: self.x / length,
            y: self.y / length,
            z: self.z / length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::BonePoseLink;

    fn curve(name: &str, keys: Vec<AnimKey>) -> AnimCurve {
        AnimCurve {
            name: name.to_owned(),
            keys,
        }
    }

    fn link(source_node: u32, function: LinkFunction, parameters: [f32; 4]) -> FaceGraphLink {
        FaceGraphLink {
            source_node,
            default_value: 0.0,
            function,
            parameters: parameters.to_vec(),
        }
    }

    fn node(name: &str, inputs: Vec<FaceGraphLink>) -> FaceGraphNode {
        FaceGraphNode {
            name: name.to_owned(),
            kind: NodeKind::Combiner,
            min: 0.0,
            max: 1.0,
            input_operation: InputOperation::Sum,
            inputs,
            user_properties: Vec::new(),
            default_value: 0.0,
        }
    }

    fn mood_graph() -> FaceGraph {
        FaceGraph {
            nodes: vec![
                node("Happy", vec![]),
                node("Dialogue", vec![]),
                node(
                    "Happy_No_Dialogue",
                    vec![
                        link(0, LinkFunction::Linear, [1.0, 0.0, 0.0, 1.0]),
                        link(1, LinkFunction::Corrective, [1.0, 0.0, 0.0, 1.0]),
                    ],
                ),
                node(
                    "Corner_L_Up",
                    vec![link(2, LinkFunction::Linear, [0.5, 0.0, 0.0, 1.0])],
                ),
            ],
        }
    }

    #[test]
    fn curves_hold_their_end_values_outside_the_keyed_range() {
        let open = curve(
            "open",
            vec![AnimKey::flat(0.0, 0.2), AnimKey::flat(1.0, 0.8)],
        );

        assert_eq!(open.value_at(-5.0), 0.2);
        assert_eq!(open.value_at(0.0), 0.2);
        assert_eq!(open.value_at(1.0), 0.8);
        assert_eq!(open.value_at(9.0), 0.8);
        assert_eq!(curve("open", vec![]).value_at(0.5), 0.0);
    }

    #[test]
    fn flat_tangents_ease_between_keys() {
        let open = curve(
            "open",
            vec![AnimKey::flat(0.0, 0.0), AnimKey::flat(1.0, 1.0)],
        );

        assert!((open.value_at(0.5) - 0.5).abs() < 1e-6);
        assert!(open.value_at(0.25) < 0.25);
        assert!(open.value_at(0.75) > 0.75);
    }

    #[test]
    fn slopes_are_in_value_per_second() {
        let straight_line = curve(
            "Head Pitch",
            vec![
                AnimKey {
                    slope_out: 4.0,
                    ..AnimKey::flat(0.0, 0.0)
                },
                AnimKey {
                    slope_in: 4.0,
                    ..AnimKey::flat(0.5, 2.0)
                },
            ],
        );
        assert!((straight_line.value_at(0.125) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn values_flow_through_links_in_node_order() {
        let values = mood_graph().node_values(&[1.0, 0.0, 0.0, 0.0], 0.0);
        assert_eq!(values, [1.0, 0.0, 1.0, 0.5]);
    }

    #[test]
    fn corrective_links_suppress_their_target() {
        let half_suppressed = mood_graph().node_values(&[1.0, 0.5, 0.0, 0.0], 0.0);
        let fully_suppressed = mood_graph().node_values(&[1.0, 1.0, 0.0, 0.0], 0.0);

        assert_eq!(half_suppressed[2..], [0.5, 0.25]);
        assert_eq!(fully_suppressed[2..], [0.0, 0.0]);
    }

    #[test]
    fn node_values_stay_inside_the_node_range() {
        let values = mood_graph().node_values(&[7.0, -3.0, 0.0, 0.0], 0.0);
        assert_eq!(values[..2], [1.0, 0.0]);
    }

    #[test]
    fn curves_drive_nodes_by_name() {
        let curves = [
            curve("happy", vec![AnimKey::flat(0.0, 1.0)]),
            curve("NotANode", vec![AnimKey::flat(0.0, 1.0)]),
        ];
        assert_eq!(
            mood_graph().node_values_at(&curves, 0.0),
            [1.0, 0.0, 1.0, 0.5]
        );
    }

    #[test]
    fn input_operations_combine_every_ordinary_link() {
        let mut graph = FaceGraph {
            nodes: vec![
                node("a", vec![]),
                node("b", vec![]),
                node(
                    "combined",
                    vec![
                        link(0, LinkFunction::Linear, [1.0, 0.0, 0.0, 1.0]),
                        link(1, LinkFunction::Linear, [1.0, 0.0, 0.0, 1.0]),
                    ],
                ),
            ],
        };
        let mut combined_with = |operation| {
            graph.nodes[2].input_operation = operation;
            graph.node_values(&[0.75, 0.5, 0.0], 0.0)[2]
        };

        assert_eq!(combined_with(InputOperation::Sum), 1.0);
        assert_eq!(combined_with(InputOperation::Multiply), 0.375);
        assert_eq!(combined_with(InputOperation::Max), 0.75);
        assert_eq!(combined_with(InputOperation::Min), 0.5);
    }

    fn jaw() -> Bone {
        Bone {
            name: "Fa_Jaw".to_owned(),
            weight_node: None,
            reference_transform: BoneTransform {
                position: [0.0, -3.0, 1.5],
                rotation: Quaternion::IDENTITY,
                scale: [1.0; 3],
            },
            default_transform: BoneTransform {
                position: [0.0, -3.0, 1.5],
                rotation: Quaternion::IDENTITY,
                scale: [1.0; 3],
            },
            reference_weight: 1.0,
            pose_links: vec![BonePoseLink {
                node: 0,
                delta: BoneTransform {
                    position: [0.0, -1.0, 0.0],
                    rotation: Quaternion {
                        w: 0.0,
                        x: 1.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    scale: [0.0; 3],
                },
            }],
        }
    }

    #[test]
    fn a_half_turn_about_the_diagonal_swaps_x_and_z() {
        let half_turn = Quaternion {
            w: 0.0,
            x: std::f32::consts::FRAC_1_SQRT_2,
            y: 0.0,
            z: std::f32::consts::FRAC_1_SQRT_2,
        };
        let [x, y, z] = half_turn.rotate([1.0, 2.0, 3.0]);

        assert!((x - 3.0).abs() < 1e-5 && (y + 2.0).abs() < 1e-5 && (z - 1.0).abs() < 1e-5);
        assert_eq!(
            half_turn.then(half_turn.conjugate()).normalized(),
            Quaternion::IDENTITY
        );
    }

    #[test]
    fn a_bone_rests_at_its_reference_transform() {
        assert_eq!(jaw().posed_by(&[0.0]), jaw().reference_transform);
    }

    #[test]
    fn an_active_pose_node_moves_its_bones_proportionally() {
        let half_open = jaw().posed_by(&[0.5]);

        assert_eq!(half_open.position, [0.0, -3.5, 1.5]);
        assert_eq!(half_open.scale, [1.0; 3]);
        let Quaternion { w, x, y, z } = half_open.rotation;
        assert!((w * w + x * x + y * y + z * z - 1.0).abs() < 1e-6);
        assert!((x / w - 0.5).abs() < 1e-6);
        assert_eq!((y, z), (0.0, 0.0));
    }
}
