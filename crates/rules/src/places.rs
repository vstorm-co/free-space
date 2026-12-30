//! The user's own places. Linux names them in the user's language.

use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Desktop,
    Documents,
    Downloads,
    Movies,
    Music,
    Pictures,
}

/// Every place with its folder: the usual English one, and on Linux also the one from
/// the user's settings.
pub(crate) fn of(home: &Path) -> Vec<(Place, PathBuf)> {
    let mut places: Vec<_> = [
        (Place::Desktop, "Desktop"),
        (Place::Documents, "Documents"),
        (Place::Downloads, "Downloads"),
        (Place::Movies, "Movies"),
        (Place::Movies, "Videos"),
        (Place::Music, "Music"),
        (Place::Pictures, "Pictures"),
    ]
    .map(|(place, name)| (place, home.join(name)))
    .into();
    // Missing on other systems. Without it the English names are the best guess.
    let settings = fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    for (place, folder) in parse(&settings) {
        let folder = home.join(folder);
        if !places.iter().any(|(_, known)| *known == folder) {
            places.push((place, folder));
        }
    }
    places
}

/// Lines such as `XDG_VIDEOS_DIR="$HOME/Wideo"`. A place set to the home folder itself is
/// switched off, and one elsewhere is not part of the scan.
fn parse(settings: &str) -> impl Iterator<Item = (Place, &Path)> {
    settings.lines().filter_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        let place = match key {
            "XDG_DESKTOP_DIR" => Place::Desktop,
            "XDG_DOCUMENTS_DIR" => Place::Documents,
            "XDG_DOWNLOAD_DIR" => Place::Downloads,
            "XDG_VIDEOS_DIR" => Place::Movies,
            "XDG_MUSIC_DIR" => Place::Music,
            "XDG_PICTURES_DIR" => Place::Pictures,
            _ => return None,
        };
        let folder = value.trim_matches('"').strip_prefix("$HOME/")?;
        let folder = folder.trim_end_matches('/');
        let inside = folder
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."));
        inside.then_some((place, Path::new(folder)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_names_in_the_language_of_the_user() {
        let settings = "# comment\nXDG_VIDEOS_DIR=\"$HOME/Wideo\"\nXDG_DOWNLOAD_DIR=\"$HOME/Pobrane/\"\nXDG_MUSIC_DIR=\"$HOME/\"\nXDG_PICTURES_DIR=\"/mnt/photos\"\nXDG_DOCUMENTS_DIR=\"$HOME/../other\"\nXDG_TEMPLATES_DIR=\"$HOME/Szablony\"\n";
        assert_eq!(
            parse(settings).collect::<Vec<_>>(),
            [
                (Place::Movies, Path::new("Wideo")),
                (Place::Downloads, Path::new("Pobrane")),
            ]
        );
    }
}
