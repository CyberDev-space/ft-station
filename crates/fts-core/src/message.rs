// SPDX-License-Identifier: GPL-3.0-only
//! The messages of a QSO in the form the automaton reads them, and the texts it sends.
//!
//! `mfsk-core` unpacks a decode into its fields ([`Wsjt77Fields`]); [`Message::from_fields`] keeps
//! the kinds a standard FT8 or FT4 QSO is made of (a CQ, a call, a report, a report with a roger,
//! RRR, RR73 and 73) and the Fox's DXpedition message a Hound answers, and leaves the rest (free
//! text, contest exchanges, telemetry) to be shown and not answered. The texts the station sends
//! are made as WSJT-X 3.0.2 makes them
//! (`widgets/mainwindow.cpp`: `genStdMsgs`, `genCQMsg`), compound callsigns included, and a
//! callsign is told from its prefix or suffix as `Radio.cpp` (`base_callsign`) tells it.

use mfsk_core::msg::CallsignHashTable;
use mfsk_core::msg::wsjt77::{
    Pack77Options, Wsjt77Fields, is_standard_callsign, pack77_message, unpack77_fields,
};

use crate::grid::Grid;

/// A hash the decoder could not resolve, as `mfsk-core` writes it. It names no station.
pub const UNRESOLVED: &str = "<...>";

/// What a message says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// `CQ K1ABC FN42`, `CQ DX K1ABC FN42`, `QRZ K1ABC`, `CQ PJ4/K1ABC`. `to` is what follows the
    /// CQ: `DX`, `EU`, `POTA`, a frequency to answer on (`290`); `None` for a plain CQ or a QRZ.
    Cq {
        from: String,
        to: Option<String>,
        grid: Option<Grid>,
    },
    /// A message from one station to another: `UR3PKI K1ABC -10`. A callsign sent as a hash is
    /// here without its brackets; one the decoder could not resolve is [`UNRESOLVED`].
    To {
        to: String,
        from: String,
        exchange: Exchange,
    },
    /// The DXpedition message (`i3=0, n3=1`), which a Fox sends: `K1ABC RR73; W9XYZ <KH1/KH7Z> -08`
    /// signs off with one Hound and gives the next its report. The Fox's callsign comes as a hash:
    /// one the decoder could not resolve is [`UNRESOLVED`].
    DxPedition {
        /// The Hound the Fox is done with.
        rr73: String,
        /// The Hound that gets the report.
        to: String,
        from: String,
        report: i8,
    },
}

/// What a message from one station to another carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    /// A call, with the square or without it: `UR3PKI K1ABC FN42`, `<UR3PKI> PJ4/K1ABC`.
    Call(Option<Grid>),
    /// A report: `-10`.
    Report(i8),
    /// A report with a roger: `R-10`.
    RogerReport(i8),
    Rrr,
    Rr73,
    SeventyThree,
}

impl Message {
    /// The message a decode's fields carry, if it is one of a standard QSO.
    pub fn from_fields(fields: &Wsjt77Fields) -> Option<Message> {
        if let Wsjt77Fields::DxPedition {
            call1,
            call2,
            call3,
            report,
        } = fields
        {
            return Some(Message::DxPedition {
                rr73: callsign(call1)?,
                to: callsign(call2)?,
                from: callsign(call3).unwrap_or_else(|| UNRESOLVED.to_string()),
                report: report.parse().ok()?,
            });
        }
        let (first, second, exchange) = match fields {
            Wsjt77Fields::Standard {
                call1,
                call2,
                exchange,
            } => (call1.as_str(), call2.as_str(), exchange.as_str()),
            Wsjt77Fields::Nonstandard {
                call1,
                call2: Some(call2),
                exchange,
            } => (call1.as_str(), call2.as_str(), *exchange),
            _ => return None,
        };
        // What sends is a station. Where the sender stands the bits can as well say `CQ`, `DE`,
        // `QRZ` or a directed CQ: no transmitter sends that, and a decode that took my callsign
        // as known (a2) finds it in noise. WSJT-X's `processMessage` leaves a message that does
        // not pack back into what was read (`isStandardMessage`).
        let from = callsign(second).filter(|call| is_callsign(call))?;
        if first == "CQ" || first == "QRZ" || first.starts_with("CQ ") {
            let grid = match exchange {
                "" => None,
                g => Some(Grid::parse(g)?),
            };
            let to = first.strip_prefix("CQ ").map(str::to_string);
            return Some(Message::Cq { from, to, grid });
        }
        if first == "DE" {
            return None;
        }
        let to = callsign(first).unwrap_or_else(|| UNRESOLVED.to_string());
        let exchange = match exchange {
            "" => Exchange::Call(None),
            "RRR" => Exchange::Rrr,
            "RR73" => Exchange::Rr73,
            "73" => Exchange::SeventyThree,
            e => match (Grid::parse(e), e.strip_prefix('R')) {
                (Some(grid), _) => Exchange::Call(Some(grid)),
                // `R FN42`, a contest's roger with a square: not a standard QSO.
                (None, Some(r)) if r.starts_with(' ') => return None,
                (None, Some(r)) => Exchange::RogerReport(r.parse().ok()?),
                (None, None) => Exchange::Report(e.parse().ok()?),
            },
        };
        Some(Message::To { to, from, exchange })
    }

    /// What a text says once it is on the air: packed as a transmitter packs it, and read as a
    /// receiver that knows its callsigns reads it. `None` for a text that does not pack or is
    /// no message of a standard QSO, free text among them.
    pub fn parse(text: &str) -> Option<Message> {
        let packed = pack77_message(text, &Pack77Options::new()).ok()?;
        let mut table = CallsignHashTable::new();
        table.learn(text);
        Message::from_fields(&unpack77_fields(&packed.bits, &table)?)
    }

    /// The stations a text is to once it is on the air, as a receiver reads it: the first callsign
    /// of a message from one station to another, of a standard QSO or of a contest, and both
    /// Hounds of a DXpedition message. None for a CQ, free text or telemetry.
    pub fn addressees(text: &str) -> Vec<String> {
        let Ok(packed) = pack77_message(text, &Pack77Options::new()) else {
            return Vec::new();
        };
        let mut table = CallsignHashTable::new();
        table.learn(text);
        let to = match unpack77_fields(&packed.bits, &table) {
            Some(Wsjt77Fields::DxPedition { call1, call2, .. }) => vec![call1, call2],
            Some(
                Wsjt77Fields::Standard { call1, .. }
                | Wsjt77Fields::FieldDay { call1, .. }
                | Wsjt77Fields::RttyRoundup { call1, .. }
                | Wsjt77Fields::EuVhfContest { call1, .. }
                | Wsjt77Fields::Nonstandard {
                    call1,
                    call2: Some(_),
                    ..
                },
            ) => vec![call1],
            _ => Vec::new(),
        };
        to.iter()
            .filter_map(|field| callsign(field))
            .filter(|call| is_callsign(call))
            .collect()
    }

    /// The station that sent the message.
    pub fn from(&self) -> &str {
        match self {
            Message::Cq { from, .. }
            | Message::To { from, .. }
            | Message::DxPedition { from, .. } => from,
        }
    }

    /// What the message carries from one station to another, as (to, from, exchange): one for a
    /// message to a station, two for the DXpedition message (its RR73 and its report), none for a
    /// CQ.
    pub fn exchanges(&self) -> Vec<(&str, &str, Exchange)> {
        match self {
            Message::Cq { .. } => Vec::new(),
            Message::To { to, from, exchange } => vec![(to, from, *exchange)],
            Message::DxPedition {
                rr73,
                to,
                from,
                report,
            } => vec![
                (rr73, from, Exchange::Rr73),
                (to, from, Exchange::Report(*report)),
            ],
        }
    }

    /// Whether the message signs off: an RR73 or a 73, the DXpedition message's RR73 among them.
    pub fn signs_off(&self) -> bool {
        self.exchanges()
            .iter()
            .any(|(.., e)| matches!(e, Exchange::Rr73 | Exchange::SeventyThree))
    }

    /// Whether the message is to `call`, or to its station under another prefix or suffix.
    pub fn is_to(&self, call: &str) -> bool {
        self.exchanges()
            .iter()
            .any(|(to, ..)| same_station(to, call))
    }
}

/// The characters of free text (`packtext77`).
const FREE_TEXT: &str = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ+-./?";

/// What a text the operator wrote goes out as, as WSJT-X's `pack77` sends it: upper case with
/// single blanks, as it is if it packs as a message; else free text, its first 13 characters,
/// a character outside the free-text alphabet a blank.
pub fn on_air(text: &str) -> String {
    let text = single_blanks(&text.to_ascii_uppercase());
    if text.is_empty() || pack77_message(&text, &Pack77Options::new()).is_ok() {
        return text;
    }
    let free: String = text
        .chars()
        .take(13)
        .map(|c| if FREE_TEXT.contains(c) { c } else { ' ' })
        .collect();
    single_blanks(&free)
}

fn single_blanks(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A callsign as WSJT-X's DX Call box takes one: letters, digits and slashes, a digit among them,
/// at most 11 (the longest a message carries).
pub fn is_callsign(text: &str) -> bool {
    (3..=11).contains(&text.len())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '/')
        && text.chars().any(|c| c.is_ascii_digit())
}

/// A callsign field: the brackets of a resolved hash taken off, `None` for an unresolved one.
pub(crate) fn callsign(field: &str) -> Option<String> {
    if field == UNRESOLVED || field.is_empty() {
        return None;
    }
    let call = field
        .strip_prefix('<')
        .and_then(|f| f.strip_suffix('>'))
        .unwrap_or(field);
    Some(call.to_string())
}

/// The callsign without the prefix or suffix a slash adds: `K1ABC` of `PJ4/K1ABC` and of `K1ABC/P`.
/// As `Radio::base_callsign`: at the first slash the longer side wins, the right one on a tie.
pub fn base_call(call: &str) -> &str {
    match call.split_once('/') {
        Some((left, right)) if right.len() >= left.len() => right,
        Some((left, _)) => left,
        None => call,
    }
}

/// A standard callsign with nothing after a slash, as WSJT-X's `strict_standard_callsign_re`
/// (`Radio.cpp`): `K1ABC`, not `K1ABC/P` nor `PJ4/K1ABC`.
pub fn is_plain_callsign(call: &str) -> bool {
    is_standard_callsign(call) && !call.contains('/')
}

/// Whether two callsigns name one station: `PJ4/K1ABC` and `K1ABC` do.
pub fn same_station(a: &str, b: &str) -> bool {
    base_call(a).eq_ignore_ascii_case(base_call(b))
}

/// A report as a message carries it: `-10`, `+05`, `+00`.
pub fn report_text(report: i8) -> String {
    format!("{report:+03}")
}

/// The CQ, Tx6: `CQ UR3PKI KN29`. A compound callsign leaves no room for the square.
pub fn cq_message(my_call: &str, my_grid: Option<Grid>) -> String {
    match my_grid {
        Some(grid) if is_standard_callsign(my_call) => format!("CQ {my_call} {}", grid.square()),
        _ => format!("CQ {my_call}"),
    }
}

/// The six messages of WSJT-X's "1" tab for a QSO of `my_call` with `his_call`: Tx1 the call, Tx2
/// the report, Tx3 the report with a roger, Tx4 RR73 (RRR when `rr73` is off), Tx5 73, Tx6 the CQ.
/// A compound callsign goes in full where the message has room for it and as a hash where it has
/// not, as `genStdMsgs` writes them.
pub fn standard_messages(
    my_call: &str,
    my_grid: Option<Grid>,
    his_call: &str,
    report: i8,
    rr73: bool,
) -> [String; 6] {
    let (me, him) = (
        is_standard_callsign(my_call),
        is_standard_callsign(his_call),
    );
    let full = format!("{his_call} {my_call}");
    let his_hashed = format!("<{his_call}> {my_call}");
    let my_hashed = format!("{his_call} <{my_call}>");
    let with_grid = |head: &str| match my_grid {
        Some(grid) => format!("{head} {}", grid.square()),
        None => head.to_string(),
    };
    let tx1 = if !him {
        with_grid(&his_hashed)
    } else if !me {
        his_hashed.clone()
    } else {
        with_grid(&full)
    };
    let to_him = if !him {
        &his_hashed
    } else if !me {
        &my_hashed
    } else {
        &full
    };
    let signoff = match (him, me) {
        (true, true) => full.clone(),
        (false, true) => my_hashed.clone(),
        (true, false) => his_hashed.clone(),
        (false, false) => format!("{} {}", base_call(his_call), base_call(my_call)),
    };
    let rpt = report_text(report);
    [
        tx1,
        format!("{to_him} {rpt}"),
        format!("{to_him} R{rpt}"),
        format!("{signoff} {}", if rr73 { "RR73" } else { "RRR" }),
        format!("{signoff} 73"),
        cq_message(my_call, my_grid),
    ]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A text packed as a transmitter packs it and unpacked as a receiver that knows its
    /// callsigns unpacks it.
    pub(crate) fn over_the_air(text: &str) -> Option<Message> {
        if let Err(e) = pack77_message(text, &Pack77Options::new()) {
            panic!("{text}: {e:?}");
        }
        Message::parse(text)
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "what a message read is compared with, and that is an `Option`"
    )]
    fn to(to: &str, from: &str, exchange: Exchange) -> Option<Message> {
        Some(Message::To {
            to: to.into(),
            from: from.into(),
            exchange,
        })
    }

    #[test]
    fn the_messages_of_a_qso_read_as_what_they_say() {
        let fn42 = Grid::parse("FN42");
        assert_eq!(
            over_the_air("CQ K1ABC FN42"),
            Some(Message::Cq {
                from: "K1ABC".into(),
                to: None,
                grid: fn42
            })
        );
        assert_eq!(
            over_the_air("CQ DX K1ABC FN42"),
            Some(Message::Cq {
                from: "K1ABC".into(),
                to: Some("DX".into()),
                grid: fn42
            })
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC FN42"),
            to("UR3PKI", "K1ABC", Exchange::Call(fn42))
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC -10"),
            to("UR3PKI", "K1ABC", Exchange::Report(-10))
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC +05"),
            to("UR3PKI", "K1ABC", Exchange::Report(5))
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC R-10"),
            to("UR3PKI", "K1ABC", Exchange::RogerReport(-10))
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC R+00"),
            to("UR3PKI", "K1ABC", Exchange::RogerReport(0))
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC RRR"),
            to("UR3PKI", "K1ABC", Exchange::Rrr)
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC RR73"),
            to("UR3PKI", "K1ABC", Exchange::Rr73)
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC 73"),
            to("UR3PKI", "K1ABC", Exchange::SeventyThree)
        );
        assert_eq!(
            over_the_air("UR3PKI K1ABC"),
            to("UR3PKI", "K1ABC", Exchange::Call(None))
        );
        assert_eq!(
            over_the_air("UR3PKI/P K1ABC FN42"),
            to("UR3PKI/P", "K1ABC", Exchange::Call(fn42))
        );
        // A square in the far east of field R is a square, not a roger.
        assert_eq!(
            over_the_air("UR3PKI ZL1ABC RF73"),
            to("UR3PKI", "ZL1ABC", Exchange::Call(Grid::parse("RF73")))
        );
        // What is not a standard QSO is not answered.
        assert_eq!(over_the_air("TNX BOB 73 GL"), None);
        assert_eq!(over_the_air("UR3PKI K1ABC R FN42"), None);
    }

    #[test]
    fn compound_callsigns_come_through_as_sent() {
        assert_eq!(
            over_the_air("CQ PJ4/K1ABC"),
            Some(Message::Cq {
                from: "PJ4/K1ABC".into(),
                to: None,
                grid: None
            })
        );
        assert_eq!(
            over_the_air("<PJ4/K1ABC> UR3PKI"),
            to("PJ4/K1ABC", "UR3PKI", Exchange::Call(None))
        );
        assert_eq!(
            over_the_air("<PJ4/K1ABC> UR3PKI KN29"),
            to("PJ4/K1ABC", "UR3PKI", Exchange::Call(Grid::parse("KN29")))
        );
        assert_eq!(
            over_the_air("UR3PKI <PJ4/K1ABC> -10"),
            to("UR3PKI", "PJ4/K1ABC", Exchange::Report(-10))
        );
        assert_eq!(
            over_the_air("PJ4/K1ABC <UR3PKI> RR73"),
            to("PJ4/K1ABC", "UR3PKI", Exchange::Rr73)
        );
        assert_eq!(
            over_the_air("<UR3PKI> PJ4/K1ABC 73"),
            to("UR3PKI", "PJ4/K1ABC", Exchange::SeventyThree)
        );
    }

    #[test]
    fn an_unresolved_hash_names_no_station() {
        // The receiver never heard the call behind the hash.
        let packed = pack77_message("UR3PKI <PJ4/K1ABC> -10", &Pack77Options::new()).unwrap();
        let fields = unpack77_fields(&packed.bits, &CallsignHashTable::new()).unwrap();
        assert_eq!(Message::from_fields(&fields), None);
        let packed = pack77_message("<PJ4/K1ABC> UR3PKI -10", &Pack77Options::new()).unwrap();
        let fields = unpack77_fields(&packed.bits, &CallsignHashTable::new()).unwrap();
        assert_eq!(
            Message::from_fields(&fields),
            to(UNRESOLVED, "UR3PKI", Exchange::Report(-10))
        );
    }

    #[test]
    fn what_sends_a_message_is_a_station() {
        // What a decode that took my callsign as known (a2) finds in noise: my callsign, and
        // where the sender stands a directed CQ. No transmitter sends these bits.
        let mut bits = pack77_message("UR3PKI K1ABC CM97", &Pack77Options::new())
            .unwrap()
            .bits;
        // The second callsign's 28 bits as `pack28` packs `CQ HQMG`: 1003 and the four letters
        // in base 27.
        let cq_hqmg = 1003 + ((8 * 27 + 17) * 27 + 13) * 27 + 7_u32;
        for (i, bit) in bits[29..57].iter_mut().enumerate() {
            *bit = ((cq_hqmg >> (27 - i)) & 1) as u8;
        }
        let fields = unpack77_fields(&bits, &CallsignHashTable::new()).unwrap();
        assert_eq!(fields.to_string(), "UR3PKI CQ HQMG CM97");
        // WSJT-X shows it, and its `processMessage` leaves it (`isStandardMessage`): nobody is
        // answered.
        assert_eq!(Message::from_fields(&fields), None);
        for sender in ["CQ", "DE", "QRZ", "CQ 123"] {
            let fields = Wsjt77Fields::Standard {
                call1: "UR3PKI".into(),
                call2: sender.into(),
                exchange: "-10".into(),
            };
            assert_eq!(Message::from_fields(&fields), None, "{sender}");
        }
    }

    #[test]
    fn the_foxs_dxpedition_message_carries_an_rr73_and_a_report() {
        let fox = over_the_air("K1ABC RR73; UR3PKI <KH7Z> -08").unwrap();
        assert_eq!(
            fox,
            Message::DxPedition {
                rr73: "K1ABC".into(),
                to: "UR3PKI".into(),
                from: "KH7Z".into(),
                report: -8,
            }
        );
        assert_eq!(fox.from(), "KH7Z");
        assert_eq!(
            fox.exchanges(),
            [
                ("K1ABC", "KH7Z", Exchange::Rr73),
                ("UR3PKI", "KH7Z", Exchange::Report(-8))
            ]
        );
        assert!(fox.is_to("UR3PKI") && fox.is_to("k1abc/p") && !fox.is_to("W9XYZ"));
        // A Fox's hash the receiver has no callsign for.
        let text = "K1ABC RR73; UR3PKI <KH1/KH7Z> +04";
        let packed = pack77_message(text, &Pack77Options::new()).unwrap();
        let fields = unpack77_fields(&packed.bits, &CallsignHashTable::new()).unwrap();
        let fox = Message::from_fields(&fields).unwrap();
        assert_eq!((fox.from(), fox.is_to("UR3PKI")), (UNRESOLVED, true));
    }

    #[test]
    fn a_callsign_is_told_from_its_prefix_and_suffix() {
        assert_eq!(base_call("K1ABC"), "K1ABC");
        assert_eq!(base_call("PJ4/K1ABC"), "K1ABC");
        assert_eq!(base_call("K1ABC/P"), "K1ABC");
        assert_eq!(base_call("W1AW/KG4"), "W1AW");
        assert_eq!(base_call("EA3/F1UGD/P"), "F1UGD/P");
        assert!(same_station("PJ4/K1ABC", "k1abc"));
        assert!(!same_station("K1ABC", "K1ABD"));
        assert!(!same_station(UNRESOLVED, "K1ABC"));
    }

    #[test]
    fn the_six_messages_are_wsjtx_s() {
        let kn29 = Grid::parse("KN29");
        assert_eq!(
            standard_messages("UR3PKI", kn29, "K1ABC", -10, true),
            [
                "K1ABC UR3PKI KN29",
                "K1ABC UR3PKI -10",
                "K1ABC UR3PKI R-10",
                "K1ABC UR3PKI RR73",
                "K1ABC UR3PKI 73",
                "CQ UR3PKI KN29"
            ]
        );
        assert_eq!(
            standard_messages("UR3PKI", kn29, "K1ABC", 5, false)[3],
            "K1ABC UR3PKI RRR"
        );
        assert_eq!(
            standard_messages("UR3PKI", kn29, "K1ABC", 5, false)[2],
            "K1ABC UR3PKI R+05"
        );
        // Theirs compound.
        assert_eq!(
            standard_messages("UR3PKI", kn29, "PJ4/K1ABC", -10, true),
            [
                "<PJ4/K1ABC> UR3PKI KN29",
                "<PJ4/K1ABC> UR3PKI -10",
                "<PJ4/K1ABC> UR3PKI R-10",
                "PJ4/K1ABC <UR3PKI> RR73",
                "PJ4/K1ABC <UR3PKI> 73",
                "CQ UR3PKI KN29"
            ]
        );
        // Mine compound.
        assert_eq!(
            standard_messages("EA8/UR3PKI", kn29, "K1ABC", -10, true),
            [
                "<K1ABC> EA8/UR3PKI",
                "K1ABC <EA8/UR3PKI> -10",
                "K1ABC <EA8/UR3PKI> R-10",
                "<K1ABC> EA8/UR3PKI RR73",
                "<K1ABC> EA8/UR3PKI 73",
                "CQ EA8/UR3PKI"
            ]
        );
        // With no square of my own the call goes without one.
        assert_eq!(
            standard_messages("UR3PKI", None, "K1ABC", -10, true)[0],
            "K1ABC UR3PKI"
        );
    }

    #[test]
    fn every_message_sent_reaches_the_other_side_as_meant() {
        let kn29 = Grid::parse("KN29");
        for (me, him) in [
            ("UR3PKI", "K1ABC"),
            ("UR3PKI", "PJ4/K1ABC"),
            ("EA8/UR3PKI", "K1ABC"),
        ] {
            let m = standard_messages(me, kn29, him, -10, true);
            let kinds = [
                Exchange::Call(if me.contains('/') { None } else { kn29 }),
                Exchange::Report(-10),
                Exchange::RogerReport(-10),
                Exchange::Rr73,
                Exchange::SeventyThree,
            ];
            for (text, kind) in m.iter().zip(kinds) {
                let got = over_the_air(text).unwrap_or_else(|| panic!("{text}"));
                let Message::To { to, from, exchange } = got else {
                    panic!("{text}")
                };
                assert!(same_station(&to, him) && same_station(&from, me), "{text}");
                assert_eq!(exchange, kind, "{text}");
            }
            assert_eq!(
                over_the_air(&m[5]).map(|m| m.from().to_string()),
                Some(me.to_string())
            );
        }
    }

    #[test]
    fn a_text_goes_out_as_wsjtx_sends_it() {
        // A message goes as written, in upper case and with single blanks.
        assert_eq!(on_air(" k1abc  ur3pki r-10 "), "K1ABC UR3PKI R-10");
        assert_eq!(on_air("CQ DX UR3PKI KN29"), "CQ DX UR3PKI KN29");
        assert_eq!(on_air("TNX 73 GL"), "TNX 73 GL");
        assert_eq!(on_air(""), "");
        // Anything else is free text: its first 13 characters (`pack77`: `msg(14:)=' '`), and a
        // blank for what the alphabet lacks (`packtext77`).
        assert_eq!(on_air("tnx fb qso 73 gl"), "TNX FB QSO 73");
        assert_eq!(on_air("QRT@HOME"), "QRT HOME");
        for text in ["TNX FB QSO 73", "QRT HOME"] {
            assert!(
                pack77_message(text, &Pack77Options::new()).is_ok(),
                "{text}"
            );
        }
    }

    /// Whom a text is to, whatever kind of message it packs as: the country filter keeps the
    /// station from sending to a station of an excluded country, and a contest's exchange is to
    /// one as much as a report is.
    #[test]
    fn a_text_is_to_the_stations_it_names_first() {
        for (text, to) in [
            ("RA3XYZ UR3PKI KN29", vec!["RA3XYZ"]),
            ("RA3XYZ UR3PKI R-10", vec!["RA3XYZ"]),
            ("RA3XYZ UR3PKI 73", vec!["RA3XYZ"]),
            // A compound callsign, in full or as a hash.
            ("<UA3/K1ABC> UR3PKI KN29", vec!["UA3/K1ABC"]),
            ("UA3/K1ABC <UR3PKI> RR73", vec!["UA3/K1ABC"]),
            ("<UA3/K1ABC> UR3PKI -07", vec!["UA3/K1ABC"]),
            // The DXpedition message is to two.
            ("K1ABC RR73; RA3XYZ <UR3PKI> -08", vec!["K1ABC", "RA3XYZ"]),
            // A contest's: ARRL Field Day, RTTY Roundup.
            ("RA3XYZ UR3PKI 1D EMA", vec!["RA3XYZ"]),
            ("RA3XYZ UR3PKI R 579 0013", vec!["RA3XYZ"]),
            ("TU; RA3XYZ UR3PKI 579 0013", vec!["RA3XYZ"]),
            // To nobody.
            ("CQ UR3PKI KN29", vec![]),
            ("CQ DX UR3PKI KN29", vec![]),
            ("CQ PJ4/K1ABC", vec![]),
            ("QRZ UR3PKI", vec![]),
            ("TNX RA3XYZ 73", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(Message::addressees(text), to, "{text}");
        }
    }

    #[test]
    fn the_dx_call_box_takes_callsigns() {
        for call in ["K1ABC", "PJ4/K1ABC", "UR3PKI/P", "3DA0RU"] {
            assert!(is_callsign(call), "{call}");
        }
        for text in ["", "K1", "K1 ABC", "KILO", "K1ABC/PJ4/QRP", "κ1abc"] {
            assert!(!is_callsign(text), "{text}");
        }
    }

    proptest! {
        /// A text comes from the operator, the page or another program (UDP's "Reply", "Free
        /// text"): whatever it is, it is a message of a QSO or none, and names whom it is to or
        /// nobody.
        #[test]
        fn any_text_is_a_message_or_none(
            text in prop_oneof!["[A-Z0-9/<>+. -]{0,24}", "(CQ|[A-Z0-9/]{3,8}) [A-Z0-9/]{3,8} [A-Z0-9+-]{0,4}", "\\PC{0,24}"],
        ) {
            if let Some(message) = Message::parse(&text) {
                prop_assert!(!message.from().is_empty());
            }
            let _ = Message::addressees(&text);
        }
    }
}
