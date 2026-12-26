use serde::Serialize;

use crate::anim::AnimGroup;
use crate::archive::{ArchiveReader, ArchiveWriter, Licensee, class, read_archive, write_archive};
use crate::error::Result;
use crate::face_graph::FaceGraph;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Actor {
    pub licensee: Licensee,
    pub name: String,
    pub is_published: bool,
    pub bones: Vec<Bone>,
    pub face_graph: FaceGraph,
    pub default_anim_group: AnimGroup,
    pub anim_groups: Vec<AnimGroup>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bone {
    pub name: String,
    pub weight_node: Option<u32>,
    pub reference_transform: BoneTransform,
    pub default_transform: BoneTransform,
    pub reference_weight: f32,
    pub pose_links: Vec<BonePoseLink>,
}

/// A bone pose node moves the bone by `delta` scaled by the node's value.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BonePoseLink {
    pub node: u32,
    pub delta: BoneTransform,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BoneTransform {
    pub position: [f32; 3],
    pub rotation: Quaternion,
    pub scale: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Quaternion {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Actor {
    pub fn from_bytes(archive: &[u8]) -> Result<Self> {
        read_archive(archive, Self::read)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        write_archive(&self.licensee, &|writer| self.write(writer))
    }

    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::ACTOR)?;
        let name = reader.read_named_object_name()?;
        let is_published = reader.read_bool()?;

        reader.expect_class(class::MASTER_BONE_LIST)?;
        let bones = reader.read_array(Bone::read)?;
        let face_graph = FaceGraph::read(reader)?;
        let default_anim_group = AnimGroup::read(reader)?;
        let anim_groups = reader.read_array(AnimGroup::read)?;

        reader.expect_class(class::PHONEME_MAP)?;
        reader.expect_absent("phoneme mappings")?;
        reader.expect_absent("phoneme mapping targets")?;
        reader.expect_absent("actor extension data")?;

        Ok(Self {
            licensee: reader.licensee().clone(),
            name,
            is_published,
            bones,
            face_graph,
            default_anim_group,
            anim_groups,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::ACTOR);
        writer.write_named_object_name(&self.name);
        writer.write_bool(self.is_published);

        writer.declare_class(class::MASTER_BONE_LIST);
        writer.write_array(&self.bones, |writer, bone| bone.write(writer))?;
        self.face_graph.write(writer)?;
        self.default_anim_group.write(writer)?;
        writer.write_array(&self.anim_groups, |writer, group| group.write(writer))?;

        writer.declare_class(class::PHONEME_MAP);
        writer.write_absent();
        writer.write_absent();
        writer.write_absent();
        Ok(())
    }
}

impl Bone {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        let weight_node = reader.read_optional_u32()?;
        reader.expect_class(class::BONE)?;
        Ok(Self {
            weight_node,
            name: reader.read_named_object_name()?,
            reference_transform: BoneTransform::read(reader)?,
            default_transform: BoneTransform::read(reader)?,
            reference_weight: reader.read_f32()?,
            pose_links: reader.read_array(BonePoseLink::read)?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.write_optional_u32(self.weight_node);
        writer.declare_class(class::BONE);
        writer.write_named_object_name(&self.name);
        self.reference_transform.write(writer);
        self.default_transform.write(writer);
        writer.write_f32(self.reference_weight);
        writer.write_array(&self.pose_links, |writer, link| {
            link.write(writer);
            Ok(())
        })
    }
}

impl BonePoseLink {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        Ok(Self {
            node: reader.read_u32()?,
            delta: BoneTransform::read(reader)?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) {
        writer.write_u32(self.node);
        self.delta.write(writer);
    }
}

impl BoneTransform {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        Ok(Self {
            position: read_vector(reader)?,
            rotation: Quaternion {
                w: reader.read_f32()?,
                x: reader.read_f32()?,
                y: reader.read_f32()?,
                z: reader.read_f32()?,
            },
            scale: read_vector(reader)?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) {
        let Quaternion { w, x, y, z } = self.rotation;
        self.position
            .into_iter()
            .chain([w, x, y, z])
            .chain(self.scale)
            .for_each(|component| writer.write_f32(component));
    }
}

fn read_vector(reader: &mut ArchiveReader) -> Result<[f32; 3]> {
    Ok([reader.read_f32()?, reader.read_f32()?, reader.read_f32()?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face_graph::{
        FaceGraphLink, FaceGraphNode, InputOperation, LinkFunction, NodeKind, UserProperty,
        UserPropertyKind,
    };

    const AT_REST: BoneTransform = BoneTransform {
        position: [0.0, -3.1, 1.56],
        rotation: Quaternion {
            w: -1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        scale: [1.0; 3],
    };

    fn node(name: &str, kind: NodeKind, source_nodes: &[u32]) -> FaceGraphNode {
        FaceGraphNode {
            name: name.to_owned(),
            kind,
            min: 0.0,
            max: 1.0,
            input_operation: InputOperation::Sum,
            inputs: source_nodes
                .iter()
                .map(|&source_node| FaceGraphLink {
                    source_node,
                    default_value: 0.0,
                    function: LinkFunction::Linear,
                    parameters: vec![1.0, 0.0, 0.0, 0.0],
                })
                .collect(),
            user_properties: Vec::new(),
            default_value: 0.0,
        }
    }

    fn talking_head() -> Actor {
        let mut morph = node("Head_Morph", NodeKind::MorphTarget, &[]);
        morph.user_properties.push(UserProperty {
            name: "Morph Target Name".to_owned(),
            kind: UserPropertyKind::String,
            integer: 0,
            real: 0.0,
            choices: vec!["Head_Morph".to_owned()],
        });
        let mut head_pitch = node("Head Pitch", NodeKind::Combiner, &[]);
        head_pitch.min = -10.0;
        head_pitch.max = 10.0;

        Actor {
            licensee: Licensee::io_interactive(),
            name: "BaseMale".to_owned(),
            is_published: true,
            bones: vec![Bone {
                name: "Fa_Jaw".to_owned(),
                weight_node: None,
                reference_transform: AT_REST,
                default_transform: AT_REST,
                reference_weight: 1.0,
                pose_links: vec![BonePoseLink {
                    node: 1,
                    delta: BoneTransform {
                        position: [0.0, -0.75, 0.0],
                        rotation: Quaternion {
                            w: 0.0,
                            x: 0.002,
                            y: 0.0,
                            z: 0.0,
                        },
                        scale: [0.0; 3],
                    },
                }],
            }],
            face_graph: FaceGraph {
                nodes: vec![
                    node("open", NodeKind::Combiner, &[]),
                    node("Jaw_Open", NodeKind::BonePose, &[0]),
                    head_pitch,
                    morph,
                ],
            },
            default_anim_group: AnimGroup::new("Default"),
            anim_groups: Vec::new(),
        }
    }

    #[test]
    fn a_written_actor_reads_back_unchanged() {
        let actor = talking_head();
        let archive = actor.to_bytes().unwrap();

        assert_eq!(Actor::from_bytes(&archive).unwrap(), actor);
        assert_eq!(
            Actor::from_bytes(&archive).unwrap().to_bytes().unwrap(),
            archive
        );
    }

    #[test]
    fn an_actor_whose_links_point_nowhere_cannot_be_written() {
        let mut actor = talking_head();
        actor.face_graph.nodes[1].inputs[0].source_node = 99;
        assert!(actor.to_bytes().is_err());
    }

    #[test]
    fn truncated_actors_are_rejected() {
        let archive = talking_head().to_bytes().unwrap();
        for length in [archive.len() / 3, archive.len() / 2, archive.len() - 4] {
            assert!(
                Actor::from_bytes(&archive[..length]).is_err(),
                "{length} bytes"
            );
        }
    }
}
