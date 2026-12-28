use std::path::{Path, PathBuf};

const APP_ID: u32 = 1_659_040;
const STEAMAPPS: &str = "steamapps";
const LIBRARY_LIST: &str = "libraryfolders.vdf";
const STEAM_BELOW_HOME: [&str; 2] = ["Library/Application Support/Steam", ".local/share/Steam"];
const PROGRAM_FILES_VARIABLE: &str = "ProgramFiles(x86)";

/// The folder Steam installed the game in, when Steam itself is where it installs by default.
pub fn game_folder() -> Option<PathBuf> {
    default_steam_folders()
        .iter()
        .find_map(|steam| install_among_libraries_of(steam))
}

fn default_steam_folders() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    let below_home = STEAM_BELOW_HOME
        .iter()
        .filter_map(|steam| Some(home.as_deref()?.join(steam)));
    let in_program_files = std::env::var_os(PROGRAM_FILES_VARIABLE)
        .map(|program_files| Path::new(&program_files).join("Steam"));
    below_home.chain(in_program_files).collect()
}

/// Steam lists every library, on whatever drive, in the one it is installed in.
fn install_among_libraries_of(steam: &Path) -> Option<PathBuf> {
    let library_list =
        std::fs::read_to_string(steam.join(STEAMAPPS).join(LIBRARY_LIST)).ok()?;
    values_of("path", &library_list).find_map(|library| install_in_library(Path::new(&library)))
}

fn install_in_library(library: &Path) -> Option<PathBuf> {
    let apps = library.join(STEAMAPPS);
    let manifest = std::fs::read_to_string(apps.join(format!("appmanifest_{APP_ID}.acf"))).ok()?;
    let install = apps
        .join("common")
        .join(values_of("installdir", &manifest).next()?);
    install.is_dir().then_some(install)
}

/// The value on each `"key" "value"` line of one of Steam's text files, in whatever section.
fn values_of<'text>(
    key: &'text str,
    steam_text: &'text str,
) -> impl Iterator<Item = String> + 'text {
    steam_text.lines().filter_map(move |line| {
        let mut quoted = quoted_strings(line).into_iter();
        (quoted.next()? == key).then(|| quoted.next())?
    })
}

fn quoted_strings(line: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut characters = line.chars();
    while characters.any(|character| character == '"') {
        let mut string = String::new();
        loop {
            match characters.next() {
                None | Some('"') => break,
                Some('\\') => string.extend(characters.next()),
                Some(character) => string.push(character),
            }
        }
        strings.push(string);
    }
    strings
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SteamFolder(PathBuf);

    impl SteamFolder {
        fn listing(name: &str, libraries: &[&str]) -> Self {
            let steam = std::env::temp_dir().join(format!("mx-{name}-{}", std::process::id()));
            let listed: String = libraries
                .iter()
                .map(|library| steam.join(library).to_string_lossy().replace('\\', "\\\\"))
                .enumerate()
                .map(|(number, path)| {
                    format!("\t\"{number}\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n")
                })
                .collect();
            std::fs::create_dir_all(steam.join(STEAMAPPS)).unwrap();
            std::fs::write(
                steam.join(STEAMAPPS).join(LIBRARY_LIST),
                format!("\"libraryfolders\"\n{{\n{listed}}}\n"),
            )
            .unwrap();
            Self(steam)
        }

        fn list_the_game_in(&self, library: &str) {
            let apps = self.0.join(library).join(STEAMAPPS);
            std::fs::create_dir_all(&apps).unwrap();
            std::fs::write(
                apps.join(format!("appmanifest_{APP_ID}.acf")),
                "\"AppState\"\n{\n\t\"appid\"\t\t\"1659040\"\n\t\"installdir\"\t\t\"HITMAN 3\"\n}\n",
            )
            .unwrap();
        }

        fn install_in(&self, library: &str) -> PathBuf {
            self.0
                .join(library)
                .join(STEAMAPPS)
                .join("common/HITMAN 3")
        }
    }

    impl Drop for SteamFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_game_is_found_in_whichever_library_holds_it() {
        let steam = SteamFolder::listing("steam-two-libraries", &["", "second drive"]);
        steam.list_the_game_in("second drive");
        let install = steam.install_in("second drive");
        std::fs::create_dir_all(&install).unwrap();

        assert_eq!(install_among_libraries_of(&steam.0), Some(install));
    }

    #[test]
    fn a_game_steam_lists_but_no_longer_holds_is_not_found() {
        let steam = SteamFolder::listing("steam-game-removed", &[""]);
        steam.list_the_game_in("");

        assert_eq!(install_among_libraries_of(&steam.0), None);
    }

    #[test]
    fn a_folder_steam_is_not_in_holds_no_game() {
        let nowhere = std::env::temp_dir().join("no-such-steam-folder");
        assert_eq!(install_among_libraries_of(&nowhere), None);
    }

    #[test]
    fn a_windows_path_is_read_without_its_escapes() {
        let library_list =
            "\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Steam Library\"\n\t\t\"label\"\t\t\"\"\n\t}";
        assert_eq!(
            values_of("path", library_list).collect::<Vec<_>>(),
            ["D:\\Steam Library"]
        );
    }
}
