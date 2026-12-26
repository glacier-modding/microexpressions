use crate::actor::Actor;
use crate::anim::AnimSet;
use crate::archive::{class, read_archive};
use crate::error::Result;

#[derive(Clone, Debug, PartialEq)]
pub enum FaceFxResource {
    AnimSet(AnimSet),
    Actor(Actor),
}

impl FaceFxResource {
    pub fn from_bytes(archive: &[u8]) -> Result<Self> {
        read_archive(archive, |reader| {
            if reader.declares(class::ACTOR) {
                Actor::read(reader).map(Self::Actor)
            } else {
                AnimSet::read(reader).map(Self::AnimSet)
            }
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        match self {
            Self::AnimSet(anim_set) => anim_set.to_bytes(),
            Self::Actor(actor) => actor.to_bytes(),
        }
    }
}
