use binary::Reader;

use crate::{Error, GameFiles, PackagedResource, Result, Rig};

pub const INFLUENCES_PER_VERTEX: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub rig_reference_index: Option<u32>,
    pub meshes: Vec<Mesh>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub material_index: u16,
    pub detail_levels: DetailLevels,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub texture_coordinates: Vec<[f32; 2]>,
    pub skin: Option<Vec<[BoneInfluence; INFLUENCES_PER_VERTEX]>>,
    pub triangles: Vec<[u16; 3]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoneInfluence {
    pub bone: u8,
    pub weight: f32,
}

/// One bit per level of detail a mesh is drawn at, the lowest bit is the most detailed level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailLevels(pub u8);

impl DetailLevels {
    pub fn includes_most_detailed(self) -> bool {
        self.0 & 1 != 0
    }
}

const NO_RIG: u32 = u32::MAX;
const WEIGHTED_MODEL: u32 = 1 << 3;
const LINKED_MODEL: u32 = 1 << 2;
const HIGH_RESOLUTION_POSITIONS: u8 = 1 << 3;
const OBJECT_HEADER_SIZE: usize = 44;
const QUANTIZED_POSITION_SIZE: usize = 8;
const SKIN_SIZE: usize = 12;
const NORMAL_TANGENT_BITANGENT_SIZE: usize = 12;
const TEXTURE_COORDINATE_SIZE: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct RiggedModel {
    pub model: Model,
    pub rig: Rig,
}

impl RiggedModel {
    pub fn load(files: &GameFiles, mesh: &PackagedResource) -> Result<Self> {
        let model = Model::from_bytes(&mesh.read()?)?;
        let rig = model
            .rig_reference_index
            .and_then(|index| mesh.references().get(index as usize).copied())
            .and_then(|rig_id| files.latest(rig_id))
            .ok_or_else(|| Error::Malformed(format!("mesh {} has no installed rig", mesh.id())))?;
        Ok(Self {
            model,
            rig: Rig::from_bytes(&rig.read()?)?,
        })
    }
}

impl Model {
    pub fn from_bytes(file: &[u8]) -> Result<Self> {
        let mut header = Reader::new(file).reader_at_u64_offset()?;
        header.skip(4)?;
        let model_properties = header.u32()?;
        if model_properties & LINKED_MODEL != 0 {
            return Err(Error::Unsupported("linked meshes"));
        }
        let is_weighted = model_properties & WEIGHTED_MODEL != 0;
        let rig_reference_index = Some(header.u32()?).filter(|index| *index != NO_RIG);
        let mesh_count = header.u32()?;
        let mut mesh_offsets = header.reader_at_u32_offset()?;

        let meshes = (0..mesh_count)
            .map(|_| Mesh::read(mesh_offsets.reader_at_u32_offset()?, is_weighted))
            .collect::<Result<_>>()?;
        Ok(Self {
            rig_reference_index,
            meshes,
        })
    }

    pub fn most_detailed_meshes(&self) -> impl Iterator<Item = &Mesh> {
        self.meshes
            .iter()
            .filter(|mesh| mesh.detail_levels.includes_most_detailed())
    }
}

struct ObjectHeader {
    has_high_resolution_positions: bool,
    detail_levels: DetailLevels,
    material_index: u16,
}

impl ObjectHeader {
    fn read(cursor: &mut Reader) -> Result<Self> {
        let mut fields = Reader::at(cursor.take(OBJECT_HEADER_SIZE)?, 0);
        fields.skip(5)?;
        let properties = fields.u8()?;
        let detail_levels = DetailLevels(fields.u8()?);
        fields.skip(3)?;
        let material_index = fields.u16()?;
        Ok(Self {
            has_high_resolution_positions: properties & HIGH_RESOLUTION_POSITIONS != 0,
            detail_levels,
            material_index,
        })
    }
}

impl Mesh {
    fn read(mut mesh: Reader, is_weighted: bool) -> Result<Self> {
        let object = ObjectHeader::read(&mut mesh)?;
        let mut sub_mesh = mesh.reader_at_u32_offset()?.reader_at_u32_offset()?;
        let position_scale: [f32; 4] = mesh.floats()?;
        let position_bias: [f32; 4] = mesh.floats()?;
        let [u_scale, v_scale, u_bias, v_bias] = mesh.floats()?;

        ObjectHeader::read(&mut sub_mesh)?;
        let vertex_count = sub_mesh.u32()? as usize;
        let mut vertices = sub_mesh.reader_at_u32_offset()?;
        let index_count = sub_mesh.u32()? as usize;
        sub_mesh.skip(4)?;
        let mut indices = sub_mesh.reader_at_u32_offset()?;
        sub_mesh.skip(8)?;
        let texture_channel_count = sub_mesh.u8()? as usize;

        let positions = (0..vertex_count)
            .map(|_| {
                if object.has_high_resolution_positions {
                    let exact: [f32; 3] = vertices.floats()?;
                    Ok(std::array::from_fn(|axis| {
                        exact[axis] * position_scale[axis] + position_bias[axis]
                    }))
                } else {
                    let mut quantized = Reader::at(vertices.take(QUANTIZED_POSITION_SIZE)?, 0);
                    let mut position = [0.0; 3];
                    for axis in 0..3 {
                        let step = quantized.u16()? as i16;
                        position[axis] =
                            signed_unit(step) * position_scale[axis] + position_bias[axis];
                    }
                    Ok(position)
                }
            })
            .collect::<Result<Vec<_>>>()?;

        let skin = is_weighted
            .then(|| {
                (0..vertex_count)
                    .map(|_| Ok(influences_from(vertices.take(SKIN_SIZE)?)))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;

        let surface_size =
            NORMAL_TANGENT_BITANGENT_SIZE + texture_channel_count * TEXTURE_COORDINATE_SIZE;
        let mut normals = Vec::with_capacity(vertex_count);
        let mut texture_coordinates = Vec::with_capacity(vertex_count);
        for _ in 0..vertex_count {
            let surface = vertices.take(surface_size)?;
            normals.push(std::array::from_fn(|axis| {
                surface[axis] as f32 / 255.0 * 2.0 - 1.0
            }));
            texture_coordinates.push(match surface.get(NORMAL_TANGENT_BITANGENT_SIZE..) {
                Some([u_low, u_high, v_low, v_high, ..]) => [
                    signed_unit(i16::from_le_bytes([*u_low, *u_high])) * u_scale + u_bias,
                    signed_unit(i16::from_le_bytes([*v_low, *v_high])) * v_scale + v_bias,
                ],
                _ => [0.0; 2],
            });
        }

        let triangles = (0..index_count / 3)
            .map(|_| Ok([indices.u16()?, indices.u16()?, indices.u16()?]))
            .collect::<Result<Vec<_>>>()?;
        if let Some(corner) = triangles
            .iter()
            .flatten()
            .find(|corner| **corner as usize >= vertex_count)
        {
            return Err(Error::Malformed(format!(
                "triangle corner {corner} is outside a mesh of {vertex_count} vertices"
            )));
        }

        Ok(Self {
            material_index: object.material_index,
            detail_levels: object.detail_levels,
            positions,
            normals,
            texture_coordinates,
            skin,
            triangles,
        })
    }
}

fn signed_unit(step: i16) -> f32 {
    step as f32 / i16::MAX as f32
}

/// Stored as four weights, their four bones, then two more weights and their two bones.
fn influences_from(stored: &[u8]) -> [BoneInfluence; INFLUENCES_PER_VERTEX] {
    const WEIGHT_AND_BONE_POSITIONS: [(usize, usize); INFLUENCES_PER_VERTEX] =
        [(0, 4), (1, 5), (2, 6), (3, 7), (8, 10), (9, 11)];
    WEIGHT_AND_BONE_POSITIONS.map(|(weight, bone)| BoneInfluence {
        bone: stored[bone],
        weight: stored[weight] as f32 / 255.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_bytes_pair_each_weight_with_its_bone() {
        let stored = [255, 128, 0, 0, 7, 9, 0, 0, 51, 0, 12, 0];
        let influences = influences_from(&stored);

        assert_eq!(
            influences[0],
            BoneInfluence {
                bone: 7,
                weight: 1.0
            }
        );
        assert_eq!(influences[1].bone, 9);
        assert!((influences[1].weight - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(
            influences[4],
            BoneInfluence {
                bone: 12,
                weight: 0.2
            }
        );
        assert_eq!(influences[5], BoneInfluence::default());
    }

    #[test]
    fn quantized_steps_span_minus_one_to_one() {
        assert_eq!(signed_unit(i16::MAX), 1.0);
        assert_eq!(signed_unit(0), 0.0);
        assert_eq!(signed_unit(-i16::MAX), -1.0);
    }

    #[test]
    fn a_truncated_file_is_an_error() {
        assert!(matches!(
            Model::from_bytes(&[16, 0, 0, 0]),
            Err(Error::Truncated(_))
        ));
    }
}
