use glacier::{INFLUENCES_PER_VERTEX, Mesh, RiggedModel};
use serde::Serialize;

use crate::packet::{Numbers, Packet, Span};

pub(crate) struct HeadPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub actor: &'static str,
    pub mesh_path: &'static str,
}

pub(crate) const BASE_MALE_ACTOR: &str = "BaseMale";
pub(crate) const AGENT_47_ACTOR: &str = "Agent47";

pub(crate) const HEAD_PRESETS: [HeadPreset; 3] = [
    HeadPreset {
        key: "male",
        label: "Male",
        actor: BASE_MALE_ACTOR,
        mesh_path: "[assembly:/_pro/characters/assets/_base/pro_male_regular/geometry/male_reg_v2.wl2?/male_reg_head.weightedprim](bodypart).pc_weightedprim",
    },
    HeadPreset {
        key: "female",
        label: "Female",
        actor: BASE_MALE_ACTOR,
        mesh_path: "[assembly:/_pro/characters/assets/_base/pro_fem_regular/geometry/fem_reg_heels_v2.wl2?/regularfemale_head.weightedprim](bodypart).pc_weightedprim",
    },
    HeadPreset {
        key: "agent47",
        label: "Agent 47",
        actor: AGENT_47_ACTOR,
        mesh_path: "[assembly:/_pro/characters/assets/hero/agent47/geometry/agent47_s3_head.wl2?/agent47_head.weightedprim](bodypart).pc_weightedprim",
    },
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadSummary {
    pub key: String,
    pub label: String,
    pub actor: String,
}

pub(crate) struct LoadedHead {
    pub actor: String,
    pub rigged: RiggedModel,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HeadDescription {
    bones: Vec<BoneDescription>,
    meshes: Vec<MeshDescription>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoneDescription {
    name: String,
    parent: Option<usize>,
    bind_position: [f32; 3],
    bind_rotation: [f32; 4],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeshDescription {
    material: u16,
    influences_per_vertex: usize,
    positions: Span,
    normals: Span,
    texture_coordinates: Span,
    influence_bones: Span,
    influence_weights: Span,
    triangle_corners: Span,
}

impl LoadedHead {
    pub fn packet(&self) -> Packet {
        let mut numbers = Numbers::default();
        let meshes = self
            .rigged
            .model
            .most_detailed_meshes()
            .map(|mesh| describe_mesh(mesh, &mut numbers))
            .collect();
        let bones = self
            .rigged
            .rig
            .bones
            .iter()
            .map(|bone| BoneDescription {
                name: bone.name.clone(),
                parent: bone.parent,
                bind_position: bone.bind_position,
                bind_rotation: bone.bind_rotation,
            })
            .collect();
        Packet::new(&HeadDescription { bones, meshes }, numbers)
    }
}

fn describe_mesh(mesh: &Mesh, numbers: &mut Numbers) -> MeshDescription {
    let influences = || mesh.skin.iter().flatten().flatten();
    MeshDescription {
        material: mesh.material_index,
        influences_per_vertex: INFLUENCES_PER_VERTEX,
        positions: numbers.floats(mesh.positions.iter().flatten().copied()),
        normals: numbers.floats(mesh.normals.iter().flatten().copied()),
        texture_coordinates: numbers.floats(mesh.texture_coordinates.iter().flatten().copied()),
        influence_bones: numbers.bytes(influences().map(|influence| influence.bone)),
        influence_weights: numbers.floats(influences().map(|influence| influence.weight)),
        triangle_corners: numbers.unsigned_shorts(mesh.triangles.iter().flatten().copied()),
    }
}
