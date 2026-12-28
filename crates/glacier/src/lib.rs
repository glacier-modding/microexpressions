mod error;
mod game_files;
mod mesh;
mod resource_path;
mod rig;
mod voice;

pub use error::{Error, Result};
pub use game_files::{GameFiles, PackagedResource};
pub use mesh::{BoneInfluence, DetailLevels, INFLUENCES_PER_VERTEX, Mesh, Model, RiggedModel};
pub use resource_path::{
    Platform, anim_set_path_for_audio, audio_source_path_for_line, line_of_voice_path,
    line_within_voice_folders, on_platform, platform_of, resource_id_of, voice_path_for_audio,
};
pub use rig::{Rig, RigBone};
pub use rpkg_rs::resource::runtime_resource_id::RuntimeResourceID;
pub use voice::{is_voice, ogg_vorbis_from_voice};

pub const ANIM_SET_RESOURCE_TYPE: &str = "FXAS";
pub const ACTOR_RESOURCE_TYPE: &str = "FXAC";
pub const MESH_RESOURCE_TYPE: &str = "PRIM";
pub const RIG_RESOURCE_TYPE: &str = "BORG";
pub const VOICE_RESOURCE_TYPE: &str = "WWES";
