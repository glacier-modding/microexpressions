use fxarchive::AnimSet;
use glacier::{
    ANIM_SET_RESOURCE_TYPE, GameFiles, PackagedResource, Platform, anim_set_path_for_audio,
    line_within_voice_folders, on_platform, resource_id_of,
};
use rayon::prelude::*;
use serde::Serialize;

const SUGGESTIONS_AT_MOST: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LineSuggestion {
    id: String,
    line: String,
    /// We have to try and figure this out ourselves
    path: Option<String>,
}

pub(crate) struct GameLines {
    in_order: Vec<LineSuggestion>,
    platform: Platform,
}

impl GameLines {
    pub fn listing(files: &GameFiles, platform: Platform) -> Self {
        let lines = files
            .latest_of_type(ANIM_SET_RESOURCE_TYPE)
            .par_iter()
            .filter_map(|resource| line_stored_as(resource, platform))
            .collect();
        Self::of(lines, platform)
    }

    fn of(mut lines: Vec<LineSuggestion>, platform: Platform) -> Self {
        lines.sort_by(|one, other| one.line.cmp(&other.line));
        Self {
            in_order: lines,
            platform,
        }
    }

    pub fn like(&self, typed: &str) -> Vec<LineSuggestion> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Vec::new();
        }
        let start_of_id = typed.to_uppercase();
        let typed_for_this_game = on_platform(typed, self.platform)
            .unwrap_or_else(|| typed.to_owned())
            .to_lowercase();

        let found_by_id = |line: &LineSuggestion| line.id.starts_with(&start_of_id);
        let found_by_name = |line: &LineSuggestion| {
            if typed_for_this_game.starts_with('[') {
                line.path
                    .as_ref()
                    .is_some_and(|path| path.starts_with(&typed_for_this_game))
            } else {
                line.line.contains(&typed_for_this_game)
            }
        };
        let by_id = self.in_order.iter().filter(|line| found_by_id(line));
        let by_name = self
            .in_order
            .iter()
            .filter(|line| !found_by_id(line) && found_by_name(line));
        by_id
            .chain(by_name)
            .take(SUGGESTIONS_AT_MOST)
            .cloned()
            .collect()
    }
}

fn line_stored_as(resource: &PackagedResource, platform: Platform) -> Option<LineSuggestion> {
    let anim_set = AnimSet::from_bytes(&resource.read().ok()?).ok()?;
    let audio_source_path = anim_set
        .animations()
        .next()
        .map(|anim| anim.audio_asset_path.as_str())
        .unwrap_or_default();
    let path = anim_set_path_for_audio(audio_source_path, platform)
        .filter(|path| resource_id_of(path) == resource.id());
    let line = path
        .as_ref()
        .and_then(|_| line_within_voice_folders(audio_source_path))
        .unwrap_or_else(|| anim_set.name.to_lowercase());
    Some(LineSuggestion {
        id: resource.id().to_hex_string(),
        line,
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUARD_GREETING: &str = "english(us)/ai/guard/guard_greeting_001";
    const GUARD_FAREWELL: &str = "english(us)/ai/guard/guard_farewell_001";
    const CHEF_ABUSE: &str = "english(us)/ai/chef/chef_abuse_001";
    const MOODS: &str = "hm_moods";

    fn path_of(line: &str, platform: Platform) -> String {
        anim_set_path_for_audio(&format!("Voices/{line}.wav"), platform).unwrap()
    }

    fn game_lines() -> GameLines {
        let with_path = |id: &str, line: &str| LineSuggestion {
            id: id.to_owned(),
            line: line.to_owned(),
            path: Some(path_of(line, Platform::Pc)),
        };
        GameLines::of(
            vec![
                with_path("00AB000000000002", GUARD_GREETING),
                LineSuggestion {
                    id: "AB00000000000003".to_owned(),
                    line: MOODS.to_owned(),
                    path: None,
                },
                with_path("00AB000000000001", GUARD_FAREWELL),
                with_path("00EF000000000004", CHEF_ABUSE),
            ],
            Platform::Pc,
        )
    }

    fn lines_like(typed: &str) -> Vec<String> {
        game_lines()
            .like(typed)
            .into_iter()
            .map(|suggestion| suggestion.line)
            .collect()
    }

    #[test]
    fn the_start_of_an_id_finds_its_lines() {
        assert_eq!(lines_like("00ab"), [GUARD_FAREWELL, GUARD_GREETING]);
    }

    #[test]
    fn part_of_a_folder_or_name_finds_its_lines_however_it_is_cased() {
        assert_eq!(lines_like("AI/Chef"), [CHEF_ABUSE]);
        assert_eq!(lines_like("Greeting"), [GUARD_GREETING]);
        assert_eq!(lines_like("moods"), [MOODS]);
    }

    #[test]
    fn what_every_path_holds_does_not_find_every_line() {
        assert!(lines_like("facefx").is_empty());
    }

    #[test]
    fn the_start_of_a_path_finds_the_lines_below_it() {
        let path = path_of(GUARD_GREETING, Platform::Pc);
        let up_to_the_guard_lines = path.split("greeting").next().unwrap();
        assert_eq!(
            lines_like(up_to_the_guard_lines),
            [GUARD_FAREWELL, GUARD_GREETING]
        );
    }

    #[test]
    fn a_path_written_for_another_platform_finds_the_line() {
        assert_eq!(
            lines_like(&path_of(CHEF_ABUSE, Platform::MacOs)),
            [CHEF_ABUSE]
        );
    }

    #[test]
    fn lines_found_by_id_come_first() {
        assert_eq!(lines_like("ab"), [MOODS, CHEF_ABUSE]);
    }

    #[test]
    fn nothing_typed_suggests_nothing() {
        assert!(lines_like("  ").is_empty());
    }
}
