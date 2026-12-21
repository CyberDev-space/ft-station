//! A folder looked into, for WSJT-X's "Select" by "Save Directory" and its "Open" file dialog:
//! the engine lists it, so the window and the page show the folders of the machine the program
//! runs on, and neither needs the system's file dialog (rules 9 and 10).

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::api::Folder;

/// `dir`: its folders and, with `wav`, its `.wav` files, by name, without the hidden ones.
pub(crate) fn list(dir: &Path, wav: bool) -> io::Result<Folder> {
    let path = std::path::absolute(dir)?;
    let mut folders = Vec::new();
    let mut wavs = Vec::new();
    for entry in fs::read_dir(&path)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        // A link to a folder is a folder, as a file dialog shows it.
        let Ok(meta) = fs::metadata(entry.path()) else {
            continue;
        };
        if meta.is_dir() {
            folders.push(name);
        } else if wav
            && Path::new(&name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        {
            wavs.push(name);
        }
    }
    let by_name = |a: &String, b: &String| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b));
    folders.sort_by(by_name);
    wavs.sort_by(by_name);
    Ok(Folder {
        parent: path.parent().map(Path::to_path_buf),
        path,
        folders,
        wavs,
        places: places(),
    })
}

/// Where else to go: the drives on Windows; the root and the home folder elsewhere.
fn places() -> Vec<PathBuf> {
    if cfg!(windows) {
        (b'A'..=b'Z')
            .map(|d| PathBuf::from(format!("{}:\\", d as char)))
            .filter(|p| p.exists())
            .collect()
    } else {
        let mut places = vec![PathBuf::from("/")];
        places.extend(dirs::home_dir());
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lists_its_folders_and_wav_files_by_name() {
        let dir = std::env::temp_dir().join(format!("fts-browse-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in ["b", "A", ".hidden"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for file in ["x.wav", "Z.WAV", "notes.txt", ".y.wav"] {
            fs::write(dir.join(file), b"").unwrap();
        }
        let folder = list(&dir, true).unwrap();
        assert_eq!(folder.path, dir);
        assert_eq!(folder.parent.as_deref(), dir.parent());
        assert_eq!(folder.folders, ["A", "b"]);
        assert_eq!(folder.wavs, ["x.wav", "Z.WAV"]);
        assert!(!folder.places.is_empty());
        assert!(list(&dir, false).unwrap().wavs.is_empty());
        assert!(list(&dir.join("none"), true).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
