use binary::Reader;

use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub bones: Vec<RigBone>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RigBone {
    pub name: String,
    pub parent: Option<usize>,
    /// Relative to the parent bone, as `[x, y, z, w]`.
    pub bind_rotation: [f32; 4],
    pub bind_position: [f32; 3],
}

const NAME_SIZE: usize = 34;

impl Rig {
    pub fn from_bytes(file: &[u8]) -> Result<Self> {
        let mut header = Reader::new(file).reader_at_u64_offset()?;
        let bone_count = header.u32()? as usize;
        header.skip(4)?;
        let mut definitions = header.reader_at_u32_offset()?;
        let mut bind_pose = header.reader_at_u32_offset()?;

        let bones = (0..bone_count)
            .map(|index| {
                definitions.skip(12)?;
                let parent = usize::try_from(definitions.i32()?).ok();
                definitions.skip(12)?;
                let stored_name = definitions.take(NAME_SIZE)?;
                definitions.skip(2)?;
                if parent.is_some_and(|parent| parent >= index) {
                    return Err(Error::Malformed(format!(
                        "bone {index} is stored before its parent"
                    )));
                }

                let bind_rotation = inverse_of(bind_pose.floats()?);
                let [x, y, z, _]: [f32; 4] = bind_pose.floats()?;
                Ok(RigBone {
                    name: text_before_terminator(stored_name),
                    parent,
                    bind_rotation,
                    bind_position: [x, y, z],
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { bones })
    }

    /// Rigs store names in lowercase, while other resources refer to them in mixed case.
    pub fn index_of(&self, bone_name: &str) -> Option<usize> {
        self.bones
            .iter()
            .position(|bone| bone.name.eq_ignore_ascii_case(bone_name))
    }
}

/// Rigs store the inverse of the rotation each bone gives its children.
fn inverse_of([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [-x, -y, -z, w]
}

fn text_before_terminator(stored: &[u8]) -> String {
    let text = stored.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8_lossy(text).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_end_at_the_first_terminator() {
        assert_eq!(text_before_terminator(b"Fa_Jaw\0\0junk\0"), "Fa_Jaw");
        assert_eq!(text_before_terminator(b"unterminated"), "unterminated");
    }
}
