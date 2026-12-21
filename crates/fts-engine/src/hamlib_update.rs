// SPDX-License-Identifier: GPL-3.0-only
//! "Update Hamlib" and "Revert Update", on Windows. One release of Hamlib, the one the program
//! was tried with, is downloaded from Hamlib's own releases and checked by its SHA256 before
//! anything is written. It is kept in the configuration folder, where no administrator's rights
//! are needed, and the library it replaces stays where it was: "Revert Update" goes back to it.
//! Either is used from the program's next start: a library in use is never unloaded.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The update is offered where Hamlib publishes a library the program can load: 64-bit Windows
/// on Intel and AMD processors. Hamlib has none for Windows on ARM.
pub const OFFERED: bool = cfg!(all(windows, target_arch = "x86_64"));

/// What is said where the update is not offered.
pub const NOT_OFFERED: &str = "Hamlib updates are offered on 64-bit Windows only.";

/// The configuration folder's folder of updates.
pub const FOLDER: &str = "hamlib";

/// A release of Hamlib for 64-bit Windows: its archive, and the files the program takes from it,
/// the library and the two it loads.
pub struct Release<'a> {
    /// "4.7.2", which names the folder its files go to.
    pub version: &'a str,
    pub url: &'a str,
    /// The archive's SHA256, as the release's `SHA256SUM-w64-…` has it.
    pub sha256: &'a str,
    pub files: &'a [Packed<'a>],
}

/// A file deflated in the archive: where its bytes start, how many there are, and the SHA256 of
/// the file.
pub struct Packed<'a> {
    pub name: &'a str,
    pub at: usize,
    pub len: usize,
    pub sha256: &'a str,
}

/// Hamlib 4.7.2 of 2026-06-21, signed by Nate Bargmann, N0NB (`hamlib-w64-4.7.2.zip.asc`). Where
/// its files are was read with Python's `zipfile`: each one's `header_offset`, past its local
/// header. The archive's SHA256 is checked first, so they are where these say.
pub const HAMLIB: Release<'static> = Release {
    version: "4.7.2",
    url: "https://github.com/Hamlib/Hamlib/releases/download/4.7.2/hamlib-w64-4.7.2.zip",
    sha256: "8553bc6c5c6032e8debf99c017e98f58fed7e07e7c25d04815dc3e8bbe3304c7",
    files: &[
        Packed {
            name: LIBRARY,
            at: 798_877,
            len: 1_413_188,
            sha256: "72f09e0bc1118c11ae0652612d58bd04ba620c4dcf2d4181d8dc39d4af60d28e",
        },
        Packed {
            name: "libusb-1.0.dll",
            at: 110_984,
            len: 106_526,
            sha256: "86d5d599c427d5c168bea98f24584520be6187df142dd0ff1def4a834848a0a2",
        },
        Packed {
            name: "libwinpthread-1.dll",
            at: 2_700_057,
            len: 127_068,
            sha256: "fc3cd567190f3f24e8201c2e1602f7d1f1e583a572efb7dbd8746d7928538e94",
        },
    ],
};

/// The library itself, among a release's files.
pub const LIBRARY: &str = "libhamlib-4.dll";

/// Which update is in use; without the file, none is.
const IN_USE: &str = "in-use.json";

/// Hamlib's archive is some three megabytes: one past this is not it.
const LIMIT: u64 = 16 << 20;

/// The update in use: its release, and "Backed up:", the library in use before it as it named
/// itself, empty for none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    pub replaced: String,
}

/// The update in use in `dir`, the configuration folder's [`FOLDER`].
pub fn installed(dir: &Path) -> Option<Installed> {
    let text = fs::read_to_string(dir.join(IN_USE)).ok()?;
    let installed: Installed = serde_json::from_str(&text).ok()?;
    // A folder in `dir`, not a way out of it.
    let mut parts = Path::new(&installed.version).components();
    let folder = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    folder.then_some(installed)
}

/// The library of the update `installed` in `dir`.
pub fn library(dir: &Path, installed: &Installed) -> PathBuf {
    dir.join(&installed.version).join(LIBRARY)
}

/// Put `release` in use in `dir`, `replaced` being the library in use now. Its files are
/// downloaded with `fetch` unless an update reverted since left them there, and nothing is
/// written before the archive and each file taken from it are found to be Hamlib's.
pub fn install(
    dir: &Path,
    release: &Release,
    replaced: &str,
    fetch: impl FnOnce(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let folder = dir.join(release.version);
    // One in use cannot be written over, and is whole: the files there already stay.
    let missing = release
        .files
        .iter()
        .filter(|f| !fs::read(folder.join(f.name)).is_ok_and(|b| sha256(&b) == f.sha256));
    let missing: Vec<&Packed> = missing.collect();
    if !missing.is_empty() {
        let archive = fetch(release.url)?;
        if sha256(&archive) != release.sha256 {
            return Err(format!("{}: not the archive Hamlib published", release.url));
        }
        let mut files = Vec::new();
        for f in missing {
            let file = archive
                .get(f.at..f.at + f.len)
                .and_then(|deflated| miniz_oxide::inflate::decompress_to_vec(deflated).ok())
                .filter(|file| sha256(file) == f.sha256)
                .ok_or_else(|| format!("{}: no {} where it should be", release.url, f.name))?;
            files.push((f.name, file));
        }
        fs::create_dir_all(&folder).map_err(|e| failed(&folder, &e))?;
        for (name, file) in files {
            write(&folder.join(name), &file)?;
        }
    }
    let installed = Installed {
        version: release.version.into(),
        replaced: replaced.into(),
    };
    put_in_use(dir, &installed)
}

/// Say the update in use in `dir` is `installed`.
pub(crate) fn put_in_use(dir: &Path, installed: &Installed) -> Result<(), String> {
    let text = serde_json::to_string_pretty(installed).map_err(|e| e.to_string())?;
    write(&dir.join(IN_USE), text.as_bytes())
}

/// Stop using the update in `dir`: `false` when none was in use. Its files stay, for an update
/// to take again: the library in use cannot be removed while the program runs.
pub fn revert(dir: &Path) -> Result<bool, String> {
    let path = dir.join(IN_USE);
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(failed(&path, &e)),
    }
}

/// Download the archive at `url`, through the redirections GitHub answers with.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(|e| format!("{url}: {e}"))?
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Write `bytes` to `path` through a file beside it, so that a crash never leaves half of it.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::write(&part, bytes).map_err(|e| failed(&part, &e))?;
    fs::rename(&part, path).map_err(|e| failed(path, &e))
}

fn failed(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// The SHA256 of `bytes`, in hexadecimal.
fn sha256(bytes: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    digest.as_ref().iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::tests::temp_dir;
    use proptest::prelude::*;

    /// The two files of a release made up for the tests.
    const FILES: [(&str, &[u8]); 2] = [
        (LIBRARY, b"the library, a library, the library"),
        ("libusb-1.0.dll", b"what the library loads"),
    ];

    /// An archive of [`FILES`], deflated with something around them, and where each is in it.
    fn archive() -> (Vec<u8>, Vec<(usize, usize, String)>) {
        let mut archive = b"PK the header of the first".to_vec();
        let mut places = Vec::new();
        for (_, file) in FILES {
            let deflated = miniz_oxide::deflate::compress_to_vec(file, 6);
            places.push((archive.len(), deflated.len(), sha256(file)));
            archive.extend(deflated);
            archive.extend(b"PK the header of the next");
        }
        (archive, places)
    }

    /// The release of `archive`, with its files at `places`.
    fn release<'a>(archive: &'a str, files: &'a [Packed<'a>], version: &'a str) -> Release<'a> {
        Release {
            version,
            url: "https://example.com/hamlib.zip",
            sha256: archive,
            files,
        }
    }

    fn packed(places: &[(usize, usize, String)]) -> Vec<Packed<'_>> {
        FILES
            .iter()
            .zip(places)
            .map(|((name, _), (at, len, sha256))| Packed {
                name,
                at: *at,
                len: *len,
                sha256,
            })
            .collect()
    }

    /// The files in `dir` and the folders in it, by their paths from it.
    fn listing(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = walk(dir)
            .iter()
            .map(|p| {
                let parts = p.strip_prefix(dir).unwrap().iter();
                parts
                    .map(|c| c.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .collect();
        names.sort();
        names
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(walk(&path));
            } else {
                found.push(path);
            }
        }
        found
    }

    /// "Update Hamlib", "Backed up:" and "Revert Update": the files go to the release's
    /// folder, the library in use before is named, and going back keeps the files for the next
    /// update, which needs no download then. One lost since is downloaded again, alone.
    #[test]
    fn an_update_is_put_in_use_and_reverted() {
        let dir = temp_dir("hamlib-update");
        let (bytes, places) = archive();
        let hash = sha256(&bytes);
        let files = packed(&places);
        let release = release(&hash, &files, "4.7.2");
        let fetched = Cell::new(0);
        let fetch = |url: &str| {
            assert_eq!(url, "https://example.com/hamlib.zip");
            fetched.set(fetched.get() + 1);
            Ok(bytes.clone())
        };
        assert_eq!(installed(&dir), None);
        install(&dir, &release, "Hamlib 4.6.5 2025-09-05", fetch).unwrap();
        assert_eq!(fetched.get(), 1);
        let update = installed(&dir).unwrap();
        assert_eq!(
            update,
            Installed {
                version: "4.7.2".into(),
                replaced: "Hamlib 4.6.5 2025-09-05".into()
            }
        );
        assert_eq!(library(&dir, &update), dir.join("4.7.2").join(LIBRARY));
        for (name, file) in FILES {
            assert_eq!(fs::read(dir.join("4.7.2").join(name)).unwrap(), file);
        }
        assert_eq!(
            listing(&dir),
            [
                "4.7.2/libhamlib-4.dll",
                "4.7.2/libusb-1.0.dll",
                "in-use.json"
            ]
        );

        assert_eq!(revert(&dir), Ok(true));
        assert_eq!(installed(&dir), None);
        assert_eq!(revert(&dir), Ok(false), "nothing to revert");
        assert_eq!(
            listing(&dir),
            ["4.7.2/libhamlib-4.dll", "4.7.2/libusb-1.0.dll"]
        );

        let offline = |_: &str| -> Result<Vec<u8>, String> { panic!("downloaded") };
        install(&dir, &release, "", offline).unwrap();
        assert_eq!(installed(&dir).unwrap().replaced, "", "none was in use");

        fs::remove_file(dir.join("4.7.2").join("libusb-1.0.dll")).unwrap();
        install(&dir, &release, "", fetch).unwrap();
        assert_eq!(fetched.get(), 2);
        assert_eq!(
            fs::read(dir.join("4.7.2").join("libusb-1.0.dll")).unwrap(),
            FILES[1].1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// An archive that is not the one Hamlib published, or one whose files are not where the
    /// release says, leaves nothing behind.
    #[test]
    fn nothing_is_written_from_an_archive_not_hamlibs() {
        let dir = temp_dir("hamlib-not-hamlibs");
        let (bytes, places) = archive();
        let hash = sha256(&bytes);
        let files = packed(&places);
        let release = release(&hash, &files, "4.7.2");
        let mut changed = bytes.clone();
        changed[places[1].0] ^= 1;
        let err = install(&dir, &release, "", |_| Ok(changed)).unwrap_err();
        assert!(err.contains("not the archive Hamlib published"), "{err}");

        let mut moved = packed(&places);
        moved[1].at += 1;
        let release = Release {
            files: &moved,
            ..release
        };
        let err = install(&dir, &release, "", |_| Ok(bytes)).unwrap_err();
        assert!(
            err.contains("no libusb-1.0.dll where it should be"),
            "{err}"
        );

        let err = install(&dir, &release, "", |_| Err("offline".into())).unwrap_err();
        assert_eq!(err, "offline");
        assert_eq!(listing(&dir), Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }

    /// What says which update is in use names a folder in the updates' folder, and nothing
    /// outside it.
    #[test]
    fn the_update_in_use_is_in_the_folder() {
        let dir = temp_dir("hamlib-in-use");
        for version in ["../4.7.2", "a/b", "", "/etc", ".."] {
            let text = format!(r#"{{"version":"{version}","replaced":""}}"#);
            fs::write(dir.join(IN_USE), text).unwrap();
            assert_eq!(installed(&dir), None, "{version}");
        }
        fs::write(dir.join(IN_USE), "not json").unwrap();
        assert_eq!(installed(&dir), None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Hamlib's own release, as GitHub serves it: what the program would download and install.
    #[test]
    #[ignore = "downloads Hamlib's archive"]
    fn hamlibs_release_is_where_the_program_says() {
        let dir = temp_dir("hamlib-release");
        install(&dir, &HAMLIB, "", download).unwrap();
        assert_eq!(listing(&dir).len(), HAMLIB.files.len() + 1);
        let _ = fs::remove_dir_all(&dir);
    }

    proptest! {
        /// Whatever came from the network is Hamlib's archive or is refused, and nothing is
        /// written from it.
        #[test]
        fn any_download_is_refused_unless_hamlibs(
            bytes in prop::collection::vec(any::<u8>(), 0..4096),
        ) {
            let dir = temp_dir("hamlib-any");
            prop_assert!(install(&dir, &HAMLIB, "", |_| Ok(bytes)).is_err());
            prop_assert_eq!(listing(&dir), Vec::<String>::new());
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
