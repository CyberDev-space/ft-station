// SPDX-License-Identifier: GPL-3.0-only
//! The flag shown beside a DXCC entity, and the picture both windows draw the flags from.
//!
//! The table is `data/dxcc_flags.txt`, built into the program; its header says which flag an
//! entity gets when it has none of its own. The picture is `data/flags.png`, which
//! `make_flags.py` beside it draws from the flags of the Noto Color Emoji font.

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../data/dxcc_flags.txt");

/// Every flag of the table in one PNG, [`WIDTH`] by [`HEIGHT`] pixels each, where [`cell`] says.
pub const PICTURE: &[u8] = include_bytes!("../data/flags.png");
/// A flag's width in [`PICTURE`], in pixels: twice what a line shows.
pub const WIDTH: u32 = 32;
/// A flag's height in [`PICTURE`], in pixels: twice what a line shows.
pub const HEIGHT: u32 = 24;
/// The columns and rows of flags in [`PICTURE`].
pub const COLUMNS: u32 = 26;
pub const ROWS: u32 = 27;

/// England, Scotland and Wales, in the last row of [`PICTURE`] in this order.
const SUBDIVISIONS: [&str; 3] = ["gb-eng", "gb-sct", "gb-wls"];

/// The flag of the entity `primary_prefix` (as `cty.dat` keys it: `UR`, `VP8/h`), by the name
/// Unicode gives its emoji: `ua`, `gb-sct`. `None` for an entity with no flag, and for one the
/// table does not have.
pub fn flag(primary_prefix: &str) -> Option<&'static str> {
    table()
        .entities
        .get(&primary_prefix.to_ascii_uppercase())
        .copied()
        .flatten()
}

/// Every flag the table gives an entity, each once, in the order of the table.
pub fn names() -> &'static [&'static str] {
    &table().names
}

/// Where the flag `name` is in [`PICTURE`]: its column and row. The flag `ab` is in the row of
/// `a` and the column of `b`, counted from `a` = 0, and England, Scotland and Wales in the last
/// row. `None` for a name that has no place there.
pub fn cell(name: &str) -> Option<(u32, u32)> {
    let letter = |c: u8| c.is_ascii_lowercase().then(|| u32::from(c - b'a'));
    match *name.as_bytes() {
        [a, b] => Some((letter(b)?, letter(a)?)),
        _ => SUBDIVISIONS
            .iter()
            .position(|s| *s == name)
            .map(|i| (i as u32, ROWS - 1)),
    }
}

struct Table {
    /// By primary prefix in upper case; `None` for an entity with no flag.
    entities: HashMap<String, Option<&'static str>>,
    names: Vec<&'static str>,
}

fn table() -> &'static Table {
    static TABLE_READ: OnceLock<Table> = OnceLock::new();
    TABLE_READ.get_or_init(|| read(TABLE))
}

/// Read the table. It is part of the program, so a fault in it is a fault of the build: the
/// tests read it whole.
#[expect(
    clippy::expect_used,
    reason = "the table is part of the program and the tests read it whole: a fault in it is a fault of the build"
)]
fn read(text: &'static str) -> Table {
    let mut table = Table {
        entities: HashMap::new(),
        names: Vec::new(),
    };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (prefix, flag) = line.split_once(':').expect("an entity");
        let flag = Some(flag.trim()).filter(|f| *f != "-");
        if let Some(name) = flag.filter(|f| !table.names.contains(f)) {
            table.names.push(name);
        }
        table.entities.insert(prefix.trim().to_string(), flag);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_read_whole() {
        let table = read(TABLE);
        assert_eq!(table.entities.len(), 346);
        assert_eq!(table.entities.values().filter(|f| f.is_none()).count(), 3);
        assert_eq!(table.names.len(), 259);
        for name in &table.names {
            assert!(cell(name).is_some(), "{name} has no place in the picture");
        }
    }

    #[test]
    fn an_entity_has_its_own_flag_or_its_countrys() {
        for (prefix, flag) in [
            ("UR", Some("ua")),
            ("G", Some("gb-eng")),
            ("GM", Some("gb-sct")),
            ("GI", Some("gb")),
            ("KH2", Some("gu")),
            ("KH6", Some("us")),
            ("EA8", Some("ic")),
            ("IT9", Some("it")),
            ("UA2", Some("ru")),
            ("4U1V", Some("un")),
            ("CE9", Some("aq")),
            ("3Y/B", Some("bv")),
            ("1A", None),
        ] {
            assert_eq!(super::flag(prefix), flag, "{prefix}");
        }
    }

    #[test]
    fn the_key_is_cty_dats_in_any_case_and_an_unknown_entity_has_no_flag() {
        assert_eq!(flag("vp8/h"), Some("aq"));
        assert_eq!(flag("VP8/H"), Some("aq"));
        assert_eq!(flag("ur"), Some("ua"));
        assert_eq!(flag("QQ"), None);
    }

    #[test]
    fn a_flag_has_its_place_by_its_letters() {
        assert_eq!(cell("ua"), Some((0, 20)));
        assert_eq!(cell("zw"), Some((22, 25)));
        assert_eq!(cell("gb-eng"), Some((0, 26)));
        assert_eq!(cell("gb-wls"), Some((2, 26)));
        for name in ["", "u", "UA", "u1", "gb-nir", "usa"] {
            assert_eq!(cell(name), None, "{name:?}");
        }
    }

    /// Each flag of the table is drawn where [`cell`] says, and nothing else is drawn.
    #[test]
    fn the_picture_has_every_flag_of_the_table_in_its_place() {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(PICTURE));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(
            (frame.width, frame.height),
            (COLUMNS * WIDTH, ROWS * HEIGHT)
        );
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        let stride = frame.line_size;
        // How many pixels of a cell are not clear.
        let drawn = |column: u32, row: u32| {
            let mut n = 0;
            for y in row * HEIGHT..(row + 1) * HEIGHT {
                for x in column * WIDTH..(column + 1) * WIDTH {
                    n += usize::from(pixels[y as usize * stride + x as usize * 4 + 3] > 0);
                }
            }
            n
        };
        let mut cells = Vec::new();
        for name in names() {
            let (column, row) = cell(name).unwrap();
            // A flag fills more than a third of its cell: Nepal, the smallest, a little under half.
            let n = drawn(column, row);
            assert!(n as u32 > WIDTH * HEIGHT / 3, "{name}: {n} pixels");
            cells.push((column, row));
        }
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                if !cells.contains(&(column, row)) {
                    assert_eq!(drawn(column, row), 0, "column {column}, row {row}");
                }
            }
        }
    }
}
