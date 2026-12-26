use serde::Serialize;

use crate::archive::{ArchiveReader, ArchiveWriter, Licensee, class, read_archive, write_archive};
use crate::avl::AvlTree;
use crate::curve::{AnimCurve, CompressedAnimCurve};
use crate::error::Result;

const ANIM_OBJECT_SIZE: u32 = 336;
const EMPTY_EVENT_LIST_SECTIONS: usize = 2;
const EMPTY_TEMPLATE_AND_PHONEME_SECTIONS: usize = 6;

pub const GAME_FRAME_RATE: f32 = 60.0;
pub const GAME_MIN_PHONEME_LENGTH: f32 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnimSet {
    pub licensee: Licensee,
    pub name: String,
    pub is_published: bool,
    pub owning_actor: String,
    pub group: AnimGroup,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnimGroup {
    pub name: String,
    pub animations: AvlTree<String, Anim>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Anim {
    pub name: String,
    pub curves: Vec<AnimCurve>,
    pub compressed_curves: Vec<CompressedAnimCurve>,
    pub audio_asset_path: String,
    pub audio_asset_name: String,
    pub audio_asset_index: Option<u32>,
    pub events: Vec<Event>,
    pub referenced_event_groups: Vec<String>,
    pub min_phoneme_length: f32,
    pub start_time: f32,
    pub end_time: f32,
    pub curves_start_time: f32,
    pub curves_end_time: f32,
    pub frame_rate: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub animation: String,
    pub animation_group: String,
    pub start_time: f32,
    pub magnitude_scale: f32,
    pub duration_scale: f32,
    pub blend_in_time: f32,
    pub blend_out_time: f32,
    pub persists: bool,
    pub custom_payload: String,
    pub id: u32,
    pub parent_id: Option<u32>,
    pub template_revision_id: Option<u32>,
    /// Meaning unknown. Every shipped event stores `[0, id]` here.
    pub unidentified: [u32; 2],
}

impl AnimSet {
    pub fn with_animation(
        name: impl Into<String>,
        owning_actor: impl Into<String>,
        anim: Anim,
    ) -> Self {
        let name = name.into();
        let mut group = AnimGroup::new(name.clone());
        group.insert(anim);
        Self {
            licensee: Licensee::io_interactive(),
            name,
            is_published: true,
            owning_actor: owning_actor.into(),
            group,
        }
    }

    pub fn from_bytes(archive: &[u8]) -> Result<Self> {
        read_archive(archive, Self::read)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        write_archive(&self.licensee, &|writer| self.write(writer))
    }

    pub fn animations(&self) -> impl Iterator<Item = &Anim> {
        self.group.animations.iter().map(|(_, anim)| anim)
    }

    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::ANIM_SET)?;
        Ok(Self {
            licensee: reader.licensee().clone(),
            name: reader.read_named_object_name()?,
            is_published: reader.read_bool()?,
            owning_actor: reader.read_name()?,
            group: AnimGroup::read(reader)?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::ANIM_SET);
        writer.write_named_object_name(&self.name);
        writer.write_bool(self.is_published);
        writer.write_name(&self.owning_actor);
        self.group.write(writer)
    }
}

impl AnimGroup {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            animations: AvlTree::new(),
        }
    }

    pub fn insert(&mut self, anim: Anim) -> Option<Anim> {
        self.animations.insert(anim.name.clone(), anim)
    }

    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::ANIM_GROUP)?;
        let name = reader.read_named_object_name()?;
        let animations = reader.read_tree(&mut |reader| reader.read_name(), &mut |reader, _| {
            reader.read_owned_object_header(class::ANIM, ANIM_OBJECT_SIZE)?;
            Anim::read(reader)
        })?;
        reader.expect_empty_tree("animation subgroups")?;
        Ok(Self { name, animations })
    }

    pub(crate) fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::ANIM_GROUP);
        writer.write_named_object_name(&self.name);
        writer.write_tree(
            &self.animations,
            &mut |writer, filed_under| {
                writer.write_name(filed_under);
                Ok(())
            },
            &mut |writer, _, anim| {
                writer.write_owned_object_header(class::ANIM, ANIM_OBJECT_SIZE);
                anim.write(writer)
            },
        )?;
        writer.write_empty_tree();
        Ok(())
    }
}

impl Anim {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            curves: Vec::new(),
            compressed_curves: Vec::new(),
            audio_asset_path: String::new(),
            audio_asset_name: String::new(),
            audio_asset_index: None,
            events: Vec::new(),
            referenced_event_groups: Vec::new(),
            min_phoneme_length: GAME_MIN_PHONEME_LENGTH,
            start_time: 0.0,
            end_time: 0.0,
            curves_start_time: 0.0,
            curves_end_time: 0.0,
            frame_rate: GAME_FRAME_RATE,
        }
    }

    /// Lasts from the first key of any curve to the last, as the game's own lines do.
    pub fn from_curves(name: impl Into<String>, curves: &[AnimCurve]) -> Result<Self> {
        let mut anim = Self::new(name);
        anim.compressed_curves = curves
            .iter()
            .map(|curve| CompressedAnimCurve::encode(&curve.name, &curve.keys, anim.frame_rate))
            .collect::<Result<_>>()?;
        let stored_curves = anim.decoded_curves();
        let key_times = || {
            stored_curves
                .iter()
                .flat_map(|curve| &curve.keys)
                .map(|key| key.time)
        };
        anim.start_time = key_times().reduce(f32::min).unwrap_or(0.0);
        anim.end_time = key_times().reduce(f32::max).unwrap_or(0.0);
        anim.curves_start_time = anim.start_time;
        anim.curves_end_time = anim.end_time;
        Ok(anim)
    }

    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::ANIM)?;
        let name = reader.read_named_object_name()?;
        let curves = reader.read_array(AnimCurve::read)?;
        let compressed_curves = reader.read_array(CompressedAnimCurve::read)?;
        let audio_asset_path = reader.read_string()?;
        let audio_asset_name = reader.read_string()?;
        let audio_asset_index = reader.read_optional_u32()?;

        reader.expect_class(class::EVENT_LIST)?;
        let events = reader.read_array(Event::read)?;
        for _ in 0..EMPTY_EVENT_LIST_SECTIONS {
            reader.expect_absent("event tick controls")?;
        }
        let referenced_event_groups = reader.read_array(|reader| reader.read_name())?;

        reader.expect_class(class::EVENT_TEMPLATE)?;
        reader.expect_class(class::PHON_WORD_LIST)?;
        for _ in 0..EMPTY_TEMPLATE_AND_PHONEME_SECTIONS {
            reader.expect_absent("event templates, phonemes or words")?;
        }
        let min_phoneme_length = reader.read_f32()?;
        reader.expect_null_object("editor-only animation data")?;

        Ok(Self {
            name,
            curves,
            compressed_curves,
            audio_asset_path,
            audio_asset_name,
            audio_asset_index,
            events,
            referenced_event_groups,
            min_phoneme_length,
            start_time: reader.read_f32()?,
            end_time: reader.read_f32()?,
            curves_start_time: reader.read_f32()?,
            curves_end_time: reader.read_f32()?,
            frame_rate: reader.read_f32()?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::ANIM);
        writer.write_named_object_name(&self.name);
        writer.write_array(&self.curves, |writer, curve| curve.write(writer))?;
        writer.write_array(&self.compressed_curves, |writer, curve| curve.write(writer))?;
        writer.write_string(&self.audio_asset_path)?;
        writer.write_string(&self.audio_asset_name)?;
        writer.write_optional_u32(self.audio_asset_index);

        writer.declare_class(class::EVENT_LIST);
        writer.write_array(&self.events, |writer, event| {
            event.write(writer);
            Ok(())
        })?;
        for _ in 0..EMPTY_EVENT_LIST_SECTIONS {
            writer.write_absent();
        }
        writer.write_array(&self.referenced_event_groups, |writer, group| {
            writer.write_name(group);
            Ok(())
        })?;

        writer.declare_class(class::EVENT_TEMPLATE);
        writer.declare_class(class::PHON_WORD_LIST);
        for _ in 0..EMPTY_TEMPLATE_AND_PHONEME_SECTIONS {
            writer.write_absent();
        }
        writer.write_f32(self.min_phoneme_length);
        writer.write_null_object();

        writer.write_f32(self.start_time);
        writer.write_f32(self.end_time);
        writer.write_f32(self.curves_start_time);
        writer.write_f32(self.curves_end_time);
        writer.write_f32(self.frame_rate);
        Ok(())
    }
}

impl Event {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::EVENT)?;
        Ok(Self {
            animation: reader.read_name()?,
            animation_group: reader.read_name()?,
            start_time: reader.read_f32()?,
            magnitude_scale: reader.read_f32()?,
            duration_scale: reader.read_f32()?,
            blend_in_time: reader.read_f32()?,
            blend_out_time: reader.read_f32()?,
            persists: reader.read_bool()?,
            custom_payload: reader.read_name()?,
            id: reader.read_u32()?,
            parent_id: reader.read_optional_u32()?,
            template_revision_id: reader.read_optional_u32()?,
            unidentified: [reader.read_u32()?, reader.read_u32()?],
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) {
        writer.declare_class(class::EVENT);
        writer.write_name(&self.animation);
        writer.write_name(&self.animation_group);
        writer.write_f32(self.start_time);
        writer.write_f32(self.magnitude_scale);
        writer.write_f32(self.duration_scale);
        writer.write_f32(self.blend_in_time);
        writer.write_f32(self.blend_out_time);
        writer.write_bool(self.persists);
        writer.write_name(&self.custom_payload);
        writer.write_u32(self.id);
        writer.write_optional_u32(self.parent_id);
        writer.write_optional_u32(self.template_revision_id);
        self.unidentified
            .into_iter()
            .for_each(|word| writer.write_u32(word));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{AnimKey, CompressedKey, CompressedSlope};

    fn spoken_line() -> AnimSet {
        let mut anim = Anim::new("vo_line_01");
        anim.audio_asset_path =
            r"Assembly\Sound\Wwise\Originals\Voices\English(US)\vo_line_01.wav".to_owned();
        anim.end_time = 1.5;
        anim.curves_end_time = 1.5;
        anim.curves.push(AnimCurve {
            name: "open".to_owned(),
            keys: vec![AnimKey::flat(0.0, 0.0), AnimKey::flat(0.25, 0.8)],
        });
        anim.compressed_curves.push(CompressedAnimCurve {
            name: "Head Pitch".to_owned(),
            min_value: -2.0,
            max_value: 2.0,
            start_frame: -4,
            keys: vec![CompressedKey {
                frames_since_previous_key: 0,
                quantized_value: Some(128),
                slope_in: CompressedSlope::Word(0x8000),
                slope_out: CompressedSlope::Flat,
                slope_out_mirrors_slope_in: true,
            }],
        });
        anim.events.push(Event {
            animation: ".".to_owned(),
            animation_group: "PunctuationEvents".to_owned(),
            start_time: 1.2,
            magnitude_scale: 1.0,
            duration_scale: 1.0,
            blend_in_time: 0.0,
            blend_out_time: 0.0,
            persists: false,
            custom_payload: String::new(),
            id: 0,
            parent_id: None,
            template_revision_id: None,
            unidentified: [0, 0],
        });
        anim.referenced_event_groups
            .push("PunctuationEvents".to_owned());

        AnimSet::with_animation("VO_Line_01", "BaseMale", anim)
    }

    #[test]
    fn a_written_set_reads_back_unchanged() {
        let anim_set = spoken_line();
        let archive = anim_set.to_bytes().unwrap();

        assert_eq!(AnimSet::from_bytes(&archive).unwrap(), anim_set);
        assert_eq!(
            AnimSet::from_bytes(&archive).unwrap().to_bytes().unwrap(),
            archive
        );
    }

    #[test]
    fn an_animation_built_from_curves_lasts_as_long_as_they_do() {
        let curves = [
            AnimCurve {
                name: "Blink".to_owned(),
                keys: vec![AnimKey::flat(-0.25, 0.0), AnimKey::flat(0.0, 1.0)],
            },
            AnimCurve {
                name: "open".to_owned(),
                keys: vec![AnimKey::flat(0.1, 0.0), AnimKey::flat(2.004, 0.5)],
            },
        ];
        let anim = Anim::from_curves("vo_line_01", &curves).unwrap();

        assert_eq!((anim.start_time, anim.end_time), (-0.25, 2.0));
        assert_eq!(
            (anim.curves_start_time, anim.curves_end_time),
            (anim.start_time, anim.end_time)
        );
        assert!(anim.curves.is_empty());
        assert_eq!(anim.compressed_curves.len(), 2);
    }

    #[test]
    fn archives_open_with_the_header_the_game_ships() {
        let archive = spoken_line().to_bytes().unwrap();
        let shipped_header_start = [
            0x46, 0x41, 0x43, 0x45, 0x66, 0x08, 0x00, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x0f, 0x00,
            0x00, 0x00,
        ];
        assert_eq!(archive[..16], shipped_header_start);
    }

    #[test]
    fn sets_with_many_animations_keep_them_all() {
        let mut anim_set = spoken_line();
        for index in 0..40 {
            anim_set
                .group
                .insert(Anim::new(format!("reaction_{index:02}")));
        }
        let reread = AnimSet::from_bytes(&anim_set.to_bytes().unwrap()).unwrap();

        assert_eq!(reread.animations().count(), 41);
        assert_eq!(reread, anim_set);
    }

    #[test]
    fn truncated_archives_are_rejected() {
        let archive = spoken_line().to_bytes().unwrap();
        for length in [0, 3, 16, archive.len() / 2, archive.len() - 1] {
            assert!(
                AnimSet::from_bytes(&archive[..length]).is_err(),
                "{length} bytes"
            );
        }
    }

    #[test]
    fn bytes_after_the_archive_are_rejected() {
        let mut archive = spoken_line().to_bytes().unwrap();
        archive.push(0);
        assert!(AnimSet::from_bytes(&archive).is_err());
    }
}
