use fxarchive::{Actor, AnimCurve, BoneTransform, Quaternion};
use glacier::Rig;
use serde::Serialize;

/// Position, then rotation as `[x, y, z, w]`, then scale.
pub const FLOATS_PER_BONE_POSE: usize = 10;

const ACTOR_UNITS_PER_RIG_UNIT: f32 = 100.0;

/// Connects an actor's face bones to the bones of one head's rig.
pub struct FaceRig<'a> {
    actor: &'a Actor,
    rig: &'a Rig,
    bound_bones: Vec<BoundBone>,
}

struct BoundBone {
    actor_bone: usize,
    rig_bone: usize,
    /// Actors and rigs can describe the same bone in differently oriented parent frames.
    actor_frame_to_rig_frame: Quaternion,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PoseTrack {
    pub start_time: f32,
    pub frame_rate: f32,
    pub frame_count: usize,
    pub rig_bones: Vec<usize>,
    /// `frame_count` runs of one pose per entry of `rig_bones`, relative to each bone's parent.
    pub poses: Vec<f32>,
}

impl<'a> FaceRig<'a> {
    pub fn new(actor: &'a Actor, rig: &'a Rig) -> Self {
        let bound_bones = actor
            .bones
            .iter()
            .enumerate()
            .filter_map(|(actor_bone, bone)| {
                let rig_bone = rig.index_of(&bone.name)?;
                let actor_frame_to_rig_frame = rotation_of(rig.bones[rig_bone].bind_rotation)
                    .then(given_to_children(bone.reference_transform.rotation).conjugate())
                    .normalized();
                Some(BoundBone {
                    actor_bone,
                    rig_bone,
                    actor_frame_to_rig_frame,
                })
            })
            .collect();
        Self {
            actor,
            rig,
            bound_bones,
        }
    }

    pub fn rig_bones(&self) -> Vec<usize> {
        self.bound_bones
            .iter()
            .map(|bound| bound.rig_bone)
            .collect()
    }

    pub fn poses_at(&self, curves: &[AnimCurve], time: f32) -> Vec<[f32; FLOATS_PER_BONE_POSE]> {
        let node_values = self.actor.face_graph.node_values_at(curves, time);
        self.bound_bones
            .iter()
            .map(|bound| {
                let posed = self.actor.bones[bound.actor_bone].posed_by(&node_values);
                self.pose_on_rig(bound, posed)
            })
            .collect()
    }

    pub fn bake(
        &self,
        curves: &[AnimCurve],
        start_time: f32,
        end_time: f32,
        frame_rate: f32,
    ) -> PoseTrack {
        let frame_count = ((end_time - start_time) * frame_rate).ceil().max(0.0) as usize + 1;
        let poses = (0..frame_count)
            .flat_map(|frame| self.poses_at(curves, start_time + frame as f32 / frame_rate))
            .flatten()
            .collect();
        PoseTrack {
            start_time,
            frame_rate,
            frame_count,
            rig_bones: self.rig_bones(),
            poses,
        }
    }

    /// The head keeps its own proportions: only how far the actor's bone has moved from its
    /// reference transform is carried over onto the rig's bind pose.
    fn pose_on_rig(&self, bound: &BoundBone, posed: BoneTransform) -> [f32; FLOATS_PER_BONE_POSE] {
        let reference = self.actor.bones[bound.actor_bone].reference_transform;
        let bind = &self.rig.bones[bound.rig_bone];

        let movement = std::array::from_fn(|axis| {
            (posed.position[axis] - reference.position[axis]) / ACTOR_UNITS_PER_RIG_UNIT
        });
        let movement = bound.actor_frame_to_rig_frame.rotate(movement);
        let rotation = bound
            .actor_frame_to_rig_frame
            .then(given_to_children(posed.rotation))
            .normalized();
        let scale: [f32; 3] = std::array::from_fn(|axis| match reference.scale[axis] {
            0.0 => 1.0,
            reference_scale => posed.scale[axis] / reference_scale,
        });

        [
            bind.bind_position[0] + movement[0],
            bind.bind_position[1] + movement[1],
            bind.bind_position[2] + movement[2],
            rotation.x,
            rotation.y,
            rotation.z,
            rotation.w,
            scale[0],
            scale[1],
            scale[2],
        ]
    }
}

fn rotation_of([x, y, z, w]: [f32; 4]) -> Quaternion {
    Quaternion { w, x, y, z }
}

/// Actors store the inverse of the rotation each bone gives its children.
fn given_to_children(stored: Quaternion) -> Quaternion {
    stored.conjugate()
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_1_SQRT_2;

    use fxarchive::{
        AnimGroup, AnimKey, Bone, BonePoseLink, FaceGraph, FaceGraphNode, InputOperation, Licensee,
        NodeKind,
    };
    use glacier::RigBone;

    use super::*;

    const AT_REST: BoneTransform = BoneTransform {
        position: [0.0, -3.0, 1.5],
        rotation: Quaternion::IDENTITY,
        scale: [1.0; 3],
    };

    fn actor_with_a_jaw() -> Actor {
        let jaw_open = FaceGraphNode {
            name: "Jaw_Open".to_owned(),
            kind: NodeKind::BonePose,
            min: 0.0,
            max: 1.0,
            input_operation: InputOperation::Sum,
            inputs: Vec::new(),
            user_properties: Vec::new(),
            default_value: 0.0,
        };
        let jaw = Bone {
            name: "Fa_Jaw".to_owned(),
            weight_node: None,
            reference_transform: AT_REST,
            default_transform: AT_REST,
            reference_weight: 1.0,
            pose_links: vec![BonePoseLink {
                node: 0,
                delta: BoneTransform {
                    position: [0.0, -1.0, 0.0],
                    rotation: Quaternion {
                        w: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    scale: [0.0; 3],
                },
            }],
        };
        let unrigged = Bone {
            name: "Fa_Not_On_This_Head".to_owned(),
            ..jaw.clone()
        };
        Actor {
            licensee: Licensee::io_interactive(),
            name: "BaseMale".to_owned(),
            is_published: true,
            bones: vec![unrigged, jaw],
            face_graph: FaceGraph {
                nodes: vec![jaw_open],
            },
            default_anim_group: AnimGroup::new("Default"),
            anim_groups: Vec::new(),
        }
    }

    fn rig_with_a_differently_oriented_jaw() -> Rig {
        Rig {
            bones: vec![
                RigBone {
                    name: "head".to_owned(),
                    parent: None,
                    bind_rotation: [0.0, 0.0, 0.0, 1.0],
                    bind_position: [0.0, 0.0, 1.7],
                },
                RigBone {
                    name: "fa_jaw".to_owned(),
                    parent: Some(0),
                    bind_rotation: [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2, 0.0],
                    bind_position: [0.016, 0.031, 0.0],
                },
            ],
        }
    }

    fn jaw_open_held_at(value: f32) -> Vec<AnimCurve> {
        vec![AnimCurve {
            name: "Jaw_Open".to_owned(),
            keys: vec![AnimKey::flat(0.0, value)],
        }]
    }

    fn assert_close(actual: &[f32], expected: &[f32]) {
        for (actual, expected) in actual.iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
        }
    }

    #[test]
    fn only_bones_the_head_has_are_bound() {
        let (actor, rig) = (actor_with_a_jaw(), rig_with_a_differently_oriented_jaw());
        assert_eq!(FaceRig::new(&actor, &rig).rig_bones(), [1]);
    }

    #[test]
    fn a_resting_face_leaves_the_head_in_its_bind_pose() {
        let (actor, rig) = (actor_with_a_jaw(), rig_with_a_differently_oriented_jaw());
        let poses = FaceRig::new(&actor, &rig).poses_at(&[], 0.0);

        assert_close(
            &poses[0],
            &[
                0.016,
                0.031,
                0.0,
                FRAC_1_SQRT_2,
                0.0,
                FRAC_1_SQRT_2,
                0.0,
                1.0,
                1.0,
                1.0,
            ],
        );
    }

    #[test]
    fn movement_is_scaled_to_rig_units_and_turned_into_the_rig_frame() {
        let (actor, rig) = (actor_with_a_jaw(), rig_with_a_differently_oriented_jaw());
        let poses = FaceRig::new(&actor, &rig).poses_at(&jaw_open_held_at(1.0), 0.0);

        assert_close(&poses[0][..3], &[0.016, 0.041, 0.0]);
    }

    #[test]
    fn a_turn_the_actor_stores_inverted_reaches_the_rig_the_right_way_round() {
        let (mut actor, mut rig) = (actor_with_a_jaw(), rig_with_a_differently_oriented_jaw());
        rig.bones[1].bind_rotation = [0.0, 0.0, 0.0, 1.0];
        actor.bones[1].pose_links[0].delta = BoneTransform {
            position: [0.0; 3],
            rotation: Quaternion {
                w: FRAC_1_SQRT_2 - 1.0,
                x: -FRAC_1_SQRT_2,
                y: 0.0,
                z: 0.0,
            },
            scale: [0.0; 3],
        };
        let poses = FaceRig::new(&actor, &rig).poses_at(&jaw_open_held_at(1.0), 0.0);

        let quarter_turn_about_x = [FRAC_1_SQRT_2, 0.0, 0.0, FRAC_1_SQRT_2];
        assert_close(&poses[0][3..7], &quarter_turn_about_x);
    }

    #[test]
    fn baking_samples_every_frame_from_start_to_end() {
        let (actor, rig) = (actor_with_a_jaw(), rig_with_a_differently_oriented_jaw());
        let track = FaceRig::new(&actor, &rig).bake(&jaw_open_held_at(0.5), -0.5, 1.0, 60.0);

        assert_eq!(track.frame_count, 91);
        assert_eq!(track.poses.len(), 91 * FLOATS_PER_BONE_POSE);
        assert_close(&track.poses[..3], &[0.016, 0.036, 0.0]);
    }
}
