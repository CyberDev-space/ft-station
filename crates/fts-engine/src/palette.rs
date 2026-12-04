// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-X's waterfall palettes, the colours of `wsjtx/Palettes/*.pal` spread over 256 as
//! `WFPalette::interpolate` (`wsjtx/WFPalette.cpp`) spreads them. A palette is data, the same in
//! both interfaces: the engine sends brightness 0–255 (rule 8) and an interface paints
//! it with [`colours`].

/// WSJT-X's palette until the operator picks another.
pub const DEFAULT: &str = "Default";

/// The palettes in the order WSJT-X lists them: its files sorted by name.
pub fn names() -> impl Iterator<Item = &'static str> {
    PALETTES.iter().map(|(name, _)| *name)
}

/// The 256 colours of the palette called `name`; WSJT-X's "Default" for a name it does not have.
pub fn colours(name: &str) -> [[u8; 3]; 256] {
    let stops = PALETTES
        .iter()
        .find(|(n, _)| *n == name)
        .or_else(|| PALETTES.iter().find(|(n, _)| *n == DEFAULT))
        .map(|(_, s)| *s)
        .unwrap_or_default();
    let stops: Vec<[u8; 3]> = stops.split_whitespace().filter_map(hex).collect();
    interpolate(&stops)
}

fn hex(s: &str) -> Option<[u8; 3]> {
    let v = u32::from_str_radix(s, 16).ok()?;
    let [_, r, g, b] = v.to_be_bytes();
    Some([r, g, b])
}

/// `WFPalette::interpolate`: a straight line from each colour to the next, `256 / (n - 1)` points
/// apart, so the last colour itself is not quite reached. One colour starts from black, none runs
/// from black to white (`make_valid`).
fn interpolate(stops: &[[u8; 3]]) -> [[u8; 3]; 256] {
    let mut stops = stops.to_vec();
    if stops.len() < 2 {
        stops.insert(0, [0, 0, 0]);
    }
    if stops.len() == 1 {
        stops.push([255, 255, 255]);
    }
    let interval = 256.0 / (stops.len() - 1) as f64;
    let mut out = [[0; 3]; 256];
    for (i, c) in out.iter_mut().enumerate() {
        let mut prior = (i as f64 / interval) as usize;
        if prior >= stops.len() - 1 {
            prior -= 1;
        }
        let next = (prior + 1).min(stops.len() - 1);
        let step = i as f64 - interval * prior as f64;
        for k in 0..3 {
            let (a, b) = (f64::from(stops[prior][k]), f64::from(stops[next][k]));
            c[k] = (a + step * (b - a) / interval).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Each palette's colours as WSJT-X's file lists them, `rrggbb`.
const PALETTES: &[(&str, &str)] = &[
    (
        "Banana",
        "000000 3b3b1b 77773b b3b35b e3e37b ebeb97 efefb7 f7f7db ffffff",
    ),
    (
        "Blue1",
        "000002 000040 070b80 272fc0 5f73d9 97b3e7 bbcbef dbe3f7 ffffff",
    ),
    (
        "Blue2",
        "030340 070b80 272fc0 5f73d9 97b3e7 bbcbef dbe3f7 ffffff fffd6c",
    ),
    (
        "Blue3",
        "000000 1f1f1f 3f3f3f 5b5ba7 7777bf 9b9bdb bfbfbf dfdfdf ffffff",
    ),
    (
        "Brown",
        "000000 6b3f0b af5f1f c7772b d7a33f e7d357 f3f76f f7fbb3 ffffff",
    ),
    (
        "Cyan1",
        "000000 050a0a 162a2a 346363 5eafaf 83d1d1 a2e0e0 caefef ffffff",
    ),
    (
        "Cyan2",
        "000000 233333 4b6767 739f9f 9bd3d3 b7e7e7 cbefef e3f7f7 ffffff",
    ),
    (
        "Cyan3",
        "000000 5e7272 8aa2a2 abc9c9 c7e8e8 d8f3f3 e4f7f7 f1fbfb ffffff",
    ),
    (
        "Default",
        "000000 000688 0013c6 0020ef aca769 c2c631 e1e46b ffff00 ff3300",
    ),
    (
        "Digipan",
        "000000 000040 000080 0000d9 96935c b7ba2e e1e46b ffff00 ff3300",
    ),
    (
        "Fldigi",
        "000000 0000b1 036ee3 00cccc dfdfdf 00ea00 f4f400 fa7e00 f40000",
    ),
    (
        "Gmfsk",
        "0000ff 003ec2 007e82 00be42 00fe02 3ec200 7e8200 be4200 fe0200",
    ),
    (
        "Gray1",
        "000000 454545 636363 797979 8c8c8c 9d9d9d acacac bababa c7c7c7",
    ),
    (
        "Gray2",
        "000000 585858 7e7e7e 9b9b9b b3b3b3 c8c8c8 dcdcdc ededed fefefe",
    ),
    (
        "Green1",
        "000000 002000 004000 006000 008000 00a000 00c000 00e000 ffffff",
    ),
    (
        "Green2",
        "000000 003c00 006600 009700 00f200 ffff59 f07800 ff9428 ff0000",
    ),
    (
        "Jungle",
        "000000 6b4300 df8f00 ff7b1b ff5b47 ffc35f c3ff6f 97ff97 ffffff",
    ),
    (
        "Linrad",
        "000000 000009 000015 000022 00002d 000039 000043 00004d 000056 00005e 000c65 00176a \
         00236e 002e71 003973 004473 004e72 005870 00616c 006a67 007261 007a5a 008151 008848 \
         008d3e 009233 009727 0b9a1b 1d9d0f 2e9e02 3f9f00 4f9f00 609f00 6f9d00 7f9b00 8e9800 \
         9c9400 a98f00 b68a00 c18300 cc7c00 d67500 df6d00 e76400 ee5b00 f45100 f84700 fc3c05 \
         fe3213 ff2621 ff2f2f ff3d3d ff4b4b ff5a5a ff6969 ff7979 ff8a8a ff9c9c ffafaf ffc4c4 \
         ffdada fff3f3 ffffff ffffff ffffff",
    ),
    (
        "Negative",
        "ffffff dfdfdf bfbfbf 9f9f9f 7f7f7f 5f5f5f 3f3f3f 1f1f1f 000000",
    ),
    (
        "Orange",
        "000000 3f1b00 833f00 c75f00 fb7f0b fb9b47 fbbb83 fbdbbf ffffff",
    ),
    (
        "Pink",
        "000000 3f2323 874b4b cb6f6f ff9393 ffafaf ffc7c7 ffe3e3 ffffff",
    ),
    (
        "Rainbow",
        "0000a3 0057bf 00cfdb 00f78b 00ff17 5fff00 dbff00 ffab9b ffffff",
    ),
    (
        "Scope",
        "000000 0000a7 004fff 00efff 00ff4b 5fff00 ffff00 ff7f00 ff0000",
    ),
    (
        "Sunburst",
        "000000 00003b 00007b 8300b3 eb004b ff2b2b ffd76f ffffb7 ffffff",
    ),
    (
        "VK4BDJ",
        "000000 002000 009a00 00a100 00b100 9cd190 c0b9b7 d6dee0 ffffff",
    ),
    (
        "W9MDB",
        "000000 000000 000000 000000 000000 000000 000000 000000 000000 989898 ffffff ffff00 \
         ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 ffff00 \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f \
         ffff7f ffff7f ffff7f ffff7f ffff7f ffff7f 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 \
         00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff00 00ff7f ff0000 \
         ff0000 ff0000",
    ),
    (
        "YL2KF",
        "000000 000077 070bc3 272f9f 5f73cb 97b3ff bbcbff dbe3ff ffff05",
    ),
    (
        "Yellow1",
        "000000 1f1f00 3f3f00 5f5f00 7f7f00 9f9f00 bfbf00 dfdf00 ffff00",
    ),
    (
        "Yellow2",
        "000000 272700 4b4b00 6f6f00 939300 b7b700 dbdb00 ffff00 ffffff",
    ),
    (
        "ZL1FZ",
        "000000 000000 000000 000000 00ff00 ffff00 ffff00 ffff00 ff0000",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_palettes_are_wsjtxs_in_its_order() {
        let names: Vec<&str> = names().collect();
        assert_eq!(names.len(), 30);
        assert_eq!(names[0], "Banana");
        assert_eq!(names[8], "Default");
        // Sorted as WSJT-X's file list is: capitals before small letters.
        assert_eq!(
            &names[25..],
            ["W9MDB", "YL2KF", "Yellow1", "Yellow2", "ZL1FZ"]
        );
        for (name, stops) in PALETTES {
            assert!(stops.split_whitespace().all(|s| hex(s).is_some()), "{name}");
        }
    }

    #[test]
    fn colours_are_spread_as_wsjtx_spreads_them() {
        // Default.pal: nine colours, 32 points apart.
        let c = colours("Default");
        assert_eq!(c[0], [0, 0, 0]);
        assert_eq!(c[32], [0, 6, 136]);
        assert_eq!(c[16], [0, 3, 68]);
        assert_eq!(c[128], [172, 167, 105]);
        // The last point is 31/32 of the way from the eighth colour to the ninth.
        assert_eq!(c[255], [255, 57, 0]);
        // Linrad's 65 colours are 4 points apart; W9MDB's 254, about one.
        assert_eq!(colours("Linrad").len(), 256);
        assert_eq!(colours("W9MDB")[0], hex("000000").unwrap());
    }

    #[test]
    fn an_unknown_palette_is_the_default_and_short_lists_are_made_whole() {
        assert_eq!(colours("No such"), colours(DEFAULT));
        let one = interpolate(&[[255, 0, 0]]);
        assert_eq!(one[0], [0, 0, 0]);
        assert_eq!(one[128], [128, 0, 0]);
        let none = interpolate(&[]);
        assert_eq!(none[0], [0, 0, 0]);
        assert_eq!(none[255], [254, 254, 254]);
    }
}
