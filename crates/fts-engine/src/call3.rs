//! WSJT-X's `CALL3.TXT`: callsigns and their locators, one `CALL,GRID,...` to a line in the order
//! of the callsigns, `//` before a comment (`MainWindow::lookup` and `on_addButton_clicked`,
//! WSJT-X 3.0.2 `widgets/mainwindow.cpp`). Only a source of locators (rule 4): the
//! decoder does not look at it.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::io;
use std::path::Path;

use fts_core::grid::Grid;

pub(crate) const FILE: &str = "CALL3.TXT";
/// What the file was before the last "Add", as WSJT-X keeps it.
pub(crate) const OLD: &str = "CALL3.OLD";

/// The locator of `call`: six characters, or four when a comma ends them (`lookup`).
pub(crate) fn find(text: &str, call: &str) -> Option<Grid> {
    text.lines().find_map(|line| {
        let (first, rest) = line.split_once(',')?;
        if first != call {
            return None;
        }
        let six: String = rest.chars().take(6).collect();
        let grid = match six.split_once(',') {
            Some(_) => six.chars().take(4).collect::<String>(),
            None => six.to_ascii_uppercase(),
        };
        Grid::parse(&grid)
    })
}

/// What "Add" made of the file.
#[derive(Debug, PartialEq)]
pub(crate) enum Added {
    /// The file with `CALL,GRID,,,` in its place among the callsigns.
    Text(String),
    /// The callsign is there already, on this line; with `replace` it would not be.
    There(String),
}

/// `call` with its `grid` among the callsigns of `text`, before the first that sorts after it, as
/// `on_addButton_clicked` puts it; a file with nothing yet starts with WSJT-X's `ZZZZZZ`. A line of
/// the callsign already there is left, unless `replace`; comments stay where they are.
pub(crate) fn add(text: &str, call: &str, grid: &str, replace: bool) -> Added {
    let entry = format!("{call},{grid},,,");
    let text = if text.is_empty() { "ZZZZZZ\n" } else { text };
    let mut out = Vec::new();
    let mut placed = false;
    for line in text.lines() {
        if placed || line.starts_with("//") {
            if !line.is_empty() {
                out.push(line.to_string());
            }
            continue;
        }
        let here = line.split(',').next().unwrap_or("");
        if here == call {
            if !replace {
                return Added::There(line.to_string());
            }
            out.push(entry.clone());
            placed = true;
        } else if here > call {
            out.push(entry.clone());
            out.push(line.to_string());
            placed = true;
        } else if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    if !placed {
        out.push(entry);
    }
    Added::Text(out.into_iter().map(|l| l + "\n").collect())
}

/// The file in `dir`; empty when there is none.
pub(crate) fn read(dir: &Path) -> io::Result<String> {
    match fs::read_to_string(dir.join(FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

/// `text` as the file in `dir`, what was there kept as `CALL3.OLD`.
pub(crate) fn write(dir: &Path, text: &str) -> io::Result<()> {
    let path = dir.join(FILE);
    if path.exists() {
        fs::copy(&path, dir.join(OLD))?;
    }
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const CALL3: &str =
        "// CALL3.TXT\nDL1ABC,JO62QM,,,\nK1ABC,FN42,EME,,\nW9XYZ,en52wa,,,\nZZZZZZ\n";

    #[test]
    fn a_locator_is_found_by_the_whole_callsign() {
        assert_eq!(find(CALL3, "DL1ABC"), Grid::parse("JO62QM"));
        assert_eq!(find(CALL3, "K1ABC"), Grid::parse("FN42"));
        assert_eq!(find(CALL3, "W9XYZ"), Grid::parse("EN52WA"));
        assert_eq!(find(CALL3, "K1AB"), None);
        assert_eq!(find(CALL3, "ZZZZZZ"), None);
    }

    #[test]
    fn a_callsign_is_added_in_its_place() {
        let Added::Text(text) = add(CALL3, "G4ABC", "IO91", false) else {
            panic!("added");
        };
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..3],
            ["// CALL3.TXT", "DL1ABC,JO62QM,,,", "G4ABC,IO91,,,"]
        );
        assert_eq!(
            add(CALL3, "K1ABC", "FN31", false),
            Added::There("K1ABC,FN42,EME,,".into())
        );
        let Added::Text(text) = add(CALL3, "K1ABC", "FN31", true) else {
            panic!("replaced");
        };
        assert!(text.contains("\nK1ABC,FN31,,,\n") && !text.contains("FN42"));
        assert_eq!(
            add("", "K1ABC", "FN42", false),
            Added::Text("K1ABC,FN42,,,\nZZZZZZ\n".into())
        );
    }

    proptest! {
        /// `CALL3.TXT` is a file anyone may have edited: whatever it holds, a callsign added to
        /// it is found there with its locator.
        #[test]
        fn a_callsign_added_to_any_file_is_found(
            lines in prop::collection::vec(
                prop_oneof!["[A-Z0-9/]{0,8}(,[A-Za-z0-9]{0,6}){0,3}", "//\\PC{0,12}", "\\PC{0,12}"],
                0..10,
            ),
            call in "[A-Z0-9]{3,6}",
            grid in "[A-R]{2}[0-9]{2}([a-x]{2})?",
        ) {
            let text = lines.join("\n");
            let _ = find(&text, &call);
            match add(&text, &call, &grid, true) {
                Added::Text(text) => prop_assert_eq!(find(&text, &call), Grid::parse(&grid)),
                Added::There(line) => prop_assert!(false, "replaced, yet left at {line:?}"),
            }
        }
    }
}
