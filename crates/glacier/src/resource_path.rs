use rpkg_rs::resource::runtime_resource_id::RuntimeResourceID;

use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Pc,
    MacOs,
    Orbis,
}

impl Platform {
    pub const ALL: [Self; 3] = [Self::Pc, Self::MacOs, Self::Orbis];

    fn resource_type_prefix(self) -> &'static str {
        match self {
            Self::Pc => "pc_",
            Self::MacOs => "macos_",
            Self::Orbis => "orbis_",
        }
    }

    pub fn name(self) -> &'static str {
        self.resource_type_prefix().trim_end_matches('_')
    }
}

impl std::str::FromStr for Platform {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        Self::ALL
            .into_iter()
            .find(|platform| platform.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| Error::Malformed(format!("the game is not built for {name}")))
    }
}

pub fn resource_id_of(resource_path: &str) -> RuntimeResourceID {
    RuntimeResourceID::from_raw_string(&resource_path.to_lowercase())
}

pub fn on_platform(resource_path: &str, platform: Platform) -> Option<String> {
    let (source_and_parameters, _, platform_neutral_type) = split_at_platform(resource_path)?;
    Some(format!(
        "{source_and_parameters}{}{platform_neutral_type}",
        platform.resource_type_prefix()
    ))
}

pub fn platform_of(resource_path: &str) -> Option<Platform> {
    split_at_platform(resource_path).map(|(_, platform, _)| platform)
}

fn split_at_platform(resource_path: &str) -> Option<(&str, Platform, &str)> {
    let source_end = resource_path.rfind(']')?;
    let type_start = source_end + resource_path[source_end..].rfind('.')? + 1;
    let (source_and_parameters, compiled_type) = resource_path.split_at(type_start);
    Platform::ALL.into_iter().find_map(|platform| {
        let platform_neutral_type = compiled_type.strip_prefix(platform.resource_type_prefix())?;
        Some((source_and_parameters, platform, platform_neutral_type))
    })
}

const VOICE_SOURCE_DIRECTORY: &str = "Voices";
const ANIM_SET_DIRECTORY: &str = "assembly:/_pro/facefx/exported_animation";
const VOICE_DIRECTORY: &str = "assembly:/sound/wwise/originals/voices";

/// `...\Voices\English(US)\AI\Guard\Line_001.wav` -> `.../english(us)/ai/guard/line_001.animset`.
pub fn anim_set_path_for_audio(audio_source_path: &str, platform: Platform) -> Option<String> {
    let line = line_within_voice_folders(audio_source_path)?;
    Some(format!(
        "[{ANIM_SET_DIRECTORY}/{line}.animset].{}animset",
        platform.resource_type_prefix()
    ))
}

/// `...\Voices\English(US)\AI\Guard\Line_001.wav` -> `.../english(us)/ai/guard/line_001.wav`.
pub fn voice_path_for_audio(audio_source_path: &str, platform: Platform) -> Option<String> {
    let line = line_within_voice_folders(audio_source_path)?;
    Some(format!(
        "[{VOICE_DIRECTORY}/{line}.wav].{}wes",
        platform.resource_type_prefix()
    ))
}

/// `[assembly:/sound/wwise/originals/voices/mymod/guard/greeting_001.wav].pc_wes` ->
/// `mymod/guard/greeting_001`.
pub fn line_of_voice_path(voice_path: &str) -> Option<&str> {
    let voice_folders = format!("[{VOICE_DIRECTORY}/");
    let (folders, line_and_type) = voice_path.split_at_checked(voice_folders.len())?;
    let (line, _compiled_type) = line_and_type.rsplit_once(".wav]")?;
    (folders.eq_ignore_ascii_case(&voice_folders) && !line.is_empty()).then_some(line)
}

/// `mymod/guard/Greeting_001` -> `Voices\mymod\guard\Greeting_001.wav`, the audio source path
/// a line of that name leaves in its animation set.
pub fn audio_source_path_for_line(line: &str) -> Option<String> {
    let folders_and_name: Vec<&str> = line
        .split(['\\', '/'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    let names_a_line = !folders_and_name.is_empty() && !line.contains(['[', ']']);
    names_a_line.then(|| {
        format!(
            "{VOICE_SOURCE_DIRECTORY}\\{}.wav",
            folders_and_name.join("\\")
        )
    })
}

pub fn line_within_voice_folders(audio_source_path: &str) -> Option<String> {
    let folders_and_file: Vec<&str> = audio_source_path
        .split(['\\', '/'])
        .filter(|name| !name.is_empty())
        .collect();
    let voice_directory = folders_and_file
        .iter()
        .rposition(|name| name.eq_ignore_ascii_case(VOICE_SOURCE_DIRECTORY))?;
    let (file_name, folders) = folders_and_file[voice_directory + 1..].split_last()?;
    let line_name = file_name
        .rsplit_once('.')
        .map_or(*file_name, |(stem, _extension)| stem);

    let mut line = folders.join("/");
    if !line.is_empty() {
        line.push('/');
    }
    line.push_str(line_name);
    Some(line.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_MALE_ACTOR: &str =
        "[assembly:/_pro/facefx/basemale_facefx/basemale_facefx_actor.facefx].pc_facefx";
    const AGENT_47_ACTOR: &str =
        "[assembly:/_pro/facefx/hitman_facefx/agent47_facefx_actor.facefx].pc_facefx";
    const SPOKEN_LINE: &str = "[assembly:/_pro/facefx/exported_animation/english(us)/ai/abiatti/accdnt_inv_abiatti_abiatti_001.animset].pc_animset";

    fn id_on(resource_path: &str, platform: Platform) -> String {
        resource_id_of(&on_platform(resource_path, platform).unwrap()).to_hex_string()
    }

    #[test]
    fn pc_paths_hash_to_the_ids_in_the_hash_list() {
        assert_eq!(
            resource_id_of(BASE_MALE_ACTOR).to_hex_string(),
            "00BF1F62E942AF17"
        );
        assert_eq!(
            resource_id_of(AGENT_47_ACTOR).to_hex_string(),
            "004950F937AB5EB8"
        );
        assert_eq!(
            resource_id_of(SPOKEN_LINE).to_hex_string(),
            "007B8B12E304FDCD"
        );
    }

    #[test]
    fn mac_paths_hash_to_the_ids_in_the_mac_packages() {
        assert_eq!(id_on(BASE_MALE_ACTOR, Platform::MacOs), "002A20ABFD382A7E");
        assert_eq!(id_on(AGENT_47_ACTOR, Platform::MacOs), "00A8529B774CB583");
    }

    #[test]
    fn retargeting_swaps_only_the_platform_prefix() {
        let mac_path = on_platform(SPOKEN_LINE, Platform::MacOs).unwrap();

        assert!(mac_path.ends_with("_001.animset].macos_animset"));
        assert_eq!(
            on_platform(&mac_path, Platform::Pc).as_deref(),
            Some(SPOKEN_LINE)
        );
        assert_eq!(id_on(&mac_path, Platform::Pc), "007B8B12E304FDCD");
    }

    #[test]
    fn paths_without_a_platform_are_not_retargeted() {
        assert_eq!(
            on_platform("[assembly:/a.wav].wwisesound", Platform::Pc),
            None
        );
        assert_eq!(on_platform("assembly:/a.wav", Platform::Pc), None);
    }

    #[test]
    fn parameters_between_source_and_type_are_kept() {
        assert_eq!(
            on_platform(
                "[assembly:/heads/male.wl2?/head.weightedprim](bodypart).pc_weightedprim",
                Platform::MacOs
            )
            .as_deref(),
            Some("[assembly:/heads/male.wl2?/head.weightedprim](bodypart).macos_weightedprim")
        );
    }

    #[test]
    fn a_line_is_filed_where_its_source_audio_was() {
        let audio = r"E:\p4\main\Assembly\Sound\Wwise\Originals\Voices\English(US)\AI\ABIATTI\Accdnt_Inv_ABIATTI_ABIATTI_001.wav";

        assert_eq!(
            anim_set_path_for_audio(audio, Platform::Pc).as_deref(),
            Some(SPOKEN_LINE)
        );
        let mac_path = anim_set_path_for_audio(audio, Platform::MacOs).unwrap();
        assert_eq!(
            resource_id_of(&mac_path).to_hex_string(),
            "0021DC9D7F40FB11"
        );
    }

    #[test]
    fn a_line_is_voiced_by_the_audio_filed_beside_it() {
        let audio = r"E:\p4\main\Assembly\Sound\Wwise\Originals\Voices\English(US)\AI\ABIATTI\Accdnt_Inv_ABIATTI_ABIATTI_001.wav";

        assert_eq!(
            voice_path_for_audio(audio, Platform::Pc).as_deref(),
            Some(
                "[assembly:/sound/wwise/originals/voices/english(us)/ai/abiatti/accdnt_inv_abiatti_abiatti_001.wav].pc_wes"
            )
        );
        let mac_path = voice_path_for_audio(audio, Platform::MacOs).unwrap();
        assert_eq!(
            resource_id_of(&mac_path).to_hex_string(),
            "005853A8B3F030A7"
        );
    }

    #[test]
    fn audio_outside_the_voice_folders_has_no_animation_set_path() {
        assert_eq!(anim_set_path_for_audio("", Platform::Pc), None);
        assert_eq!(
            anim_set_path_for_audio(r"C:\Recordings\take_3.wav", Platform::Pc),
            None
        );
        assert_eq!(anim_set_path_for_audio(r"Sound\Voices", Platform::Pc), None);
    }

    #[test]
    fn hashing_ignores_letter_case() {
        assert_eq!(
            resource_id_of(&BASE_MALE_ACTOR.to_uppercase()),
            resource_id_of(BASE_MALE_ACTOR)
        );
    }

    #[test]
    fn a_new_line_gets_paths_from_its_folders_and_name() {
        let audio_source_path = audio_source_path_for_line("MyMod/guard/Greeting_001").unwrap();
        assert_eq!(audio_source_path, "Voices\\MyMod\\guard\\Greeting_001.wav");
        assert_eq!(
            anim_set_path_for_audio(&audio_source_path, Platform::Pc).unwrap(),
            "[assembly:/_pro/facefx/exported_animation/mymod/guard/greeting_001.animset].pc_animset"
        );
        assert_eq!(
            voice_path_for_audio(&audio_source_path, Platform::MacOs).unwrap(),
            "[assembly:/sound/wwise/originals/voices/mymod/guard/greeting_001.wav].macos_wes"
        );
    }

    #[test]
    fn nothing_and_resource_paths_do_not_name_a_new_line() {
        assert_eq!(audio_source_path_for_line(" / "), None);
        assert_eq!(audio_source_path_for_line("//"), None);
        assert_eq!(
            audio_source_path_for_line("[assembly:/a/b.animset].pc_animset"),
            None
        );
    }

    #[test]
    fn platforms_are_named_as_in_resource_paths() {
        assert_eq!("pc".parse::<Platform>().unwrap(), Platform::Pc);
        assert_eq!("MacOS".parse::<Platform>().unwrap(), Platform::MacOs);
        assert!("switch".parse::<Platform>().is_err());
    }

    #[test]
    fn a_voice_path_names_its_line_and_platform() {
        let voice =
            "[assembly:/sound/wwise/originals/voices/english(us)/mymod/greeting_001.wav].pc_wes";
        assert_eq!(
            line_of_voice_path(voice),
            Some("english(us)/mymod/greeting_001")
        );
        assert_eq!(platform_of(voice), Some(Platform::Pc));
        assert_eq!(
            voice_path_for_audio(
                &audio_source_path_for_line(line_of_voice_path(voice).unwrap()).unwrap(),
                Platform::Pc
            )
            .as_deref(),
            Some(voice)
        );
    }

    #[test]
    fn audio_kept_elsewhere_names_no_line() {
        assert_eq!(
            line_of_voice_path("[assembly:/mymod/greeting_001.wav].pc_wes"),
            None
        );
        assert_eq!(line_of_voice_path("00ECB0BFE8254183"), None);
        assert_eq!(platform_of("00ECB0BFE8254183"), None);
    }
}
