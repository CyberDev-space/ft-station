// SPDX-License-Identifier: GPL-3.0-only
//! What the log, `cty.dat`, the country filter and the ignore list say about the station that sent
//! a message.
//!
//! The same marks colour a decode on the screen (a new country, a new square, worked before: the
//! marks JTDX shows; the colours of WSJT-X's "Colors" tab) and weigh in the automaton's choice of
//! whom to answer and whom to call.

use std::collections::{HashMap, HashSet};

use mfsk_core::msg::wsjt77::Wsjt77Fields;

use crate::Mode;
use crate::adif::{On, Worked};
use crate::cty::{Continent, Cty, Place};
use crate::filter::CountryFilter;
use crate::flags;
use crate::grid::{Grid, path};
use crate::highlight::{Colours, Highlighting, Kind, Wanted};
use crate::ignore::IgnoreList;
use crate::message::{
    Exchange, Message, UNRESOLVED, base_call, callsign, is_callsign, same_station,
};
use crate::squares;

/// Why a message is most likely one nobody sent: it passed every check of the decoder, and names
/// a station that cannot be where it says it is, or one of no country, or comes in a form nobody
/// sends. The decoder finds such a message in noise once in some tens of periods, its callsign
/// and its square as good as drawn at random, and a square so drawn seldom lies in the country of
/// the callsign drawn with it.
///
/// After the "phantom decodes" of JTDX_CONTEST (`phantomdecodes.h`, CE3TSK), which are marked and
/// never dropped: a station away from home that sends its home square is real, and so is one
/// `cty.dat` has not heard of. JTDX drops such a decode in its decoder (`lib/chkfalse8.f90`,
/// `lib/chkgrid.f90`, `lib/filtersfree.f90`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    /// The square the message carries is none the sender's entity reaches ([`squares::fits`]).
    Square,
    /// `cty.dat` has no entity for the sender's callsign.
    NoCountry,
    /// A square from a sender whose callsign came as a hash the decoder could not resolve:
    /// `K1ABC <...> R FN42`. WSJT-X sends a callsign that is not a standard one as a hash only in
    /// a message to that station's partner, and with a square in it only in its contest modes
    /// (`HISCALL <MYCALL> FN42`, `genStdMsgs`); JTDX_CONTEST takes it for a false decode
    /// (`ft8b.f90`: `9Y4DWY <...> BF70`).
    HashSquare,
    /// A rover, `/R`, below 30 MHz: a station of the VHF contests. WSJT-X's FT8 decoder drops a
    /// standard message with one outside a contest (`ft8b.f90`), and so does `mfsk-core`'s; FT4's
    /// keeps it, as it keeps a callsign sent in full with `/R` (JTDX_CONTEST's `Rover` of
    /// `phantomdecodes.h`).
    Rover,
    /// Free text that fills all thirteen characters with no space between them: no words. A text
    /// drawn at random has no space three times in four (JTDX's `filtersfree.f90`, which drops it).
    FreeText,
    /// Telemetry, `i3=0, n3=5`: eighteen hex digits, which hardly anyone sends on the air.
    Telemetry,
    /// A contest's exchange, the RTTY Roundup's (`K1ABC W9XYZ 579 0013`, `i3=3`) or Field Day's
    /// (`K1ABC W9XYZ 6A WI`, `i3=0, n3=3|4`): outside its contest nobody sends one. In the
    /// recordings, made on days of no such contest, every one was a false decode. Within the
    /// contest its stations call CQ, and an exchange from a callsign so on the air is let go
    /// ([`Doubts`]).
    Contest,
    /// A DXpedition's message from a Fox whose callsign came as a hash the decoder could not
    /// resolve: `K1ABC RR73; W9XYZ <...> -08`. A Fox sends its callsign in full in its CQ, and the
    /// engine teaches the decoder the callsign of the station it calls; in the recordings every
    /// such message of a Fox that was there had its callsign.
    HashFox,
}

/// The marks of one decode.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Marks {
    /// The DXCC entity of the sender, by primary prefix, when `cty.dat` places it.
    pub entity: Option<String>,
    /// What WSJT-X writes after the message for the sender's entity (`DisplayText::appendWorkedB4`):
    /// its name in `cty.dat` shortened as WSJT-X shortens it, or with "Show principal prefix
    /// instead of country name" its primary prefix; with "Include extra WAE entities" the WAE
    /// entity's own (Sicily, `IT9`).
    pub country: Option<String>,
    /// The flag of the entity `country` names, by the name Unicode gives its emoji: `ua`,
    /// `gb-sct` ([`crate::flags`]). Shown with `note` in place of the country as well.
    pub flag: Option<String>,
    /// No QSO with the entity on this band in this mode.
    pub new_entity: bool,
    /// The message carries a square with no QSO on this band in this mode.
    pub new_square: bool,
    /// The sender was worked on this band in this mode.
    pub worked: bool,
    /// Kilometres to the square the message carries, when both squares are known.
    pub km: Option<f64>,
    /// The country filter hides the sender: the decode is not shown, and the automaton starts
    /// nothing with the station.
    pub hidden: bool,
    /// The sender is of a country the filter excludes, by where it works or by its home
    /// callsign, which is hidden too: the station is not worked, and the automaton does nothing
    /// with what it sends.
    pub excluded: bool,
    /// The sender is on the ignore list (WSJT-Z's "Ignored stations"): Band Activity shows it only
    /// when it calls me, and the automaton starts nothing with it.
    pub ignored: bool,
    /// A CQ meant for others: `CQ DX` from my own continent, a CQ to another continent, a CQ
    /// asking to be answered on another frequency (`CQ 290`).
    pub cq_elsewhere: bool,
    /// The colours of WSJT-X's "Colors" tab.
    pub colours: Colours,
    /// What WSJT-X writes after a CQ in place of the country when a new continent or zone
    /// coloured it: `EU`, `CQ Zone 14`, `ITU Zone 28`.
    pub note: Option<String>,
    /// Why the message is most likely one nobody sent, if it is.
    pub doubt: Option<Doubt>,
    /// The words the fork's "Highlight orange:" and "Highlight blue:" paint: the sender's
    /// callsign, its square, a CQ's target.
    pub wanted: Vec<(String, Wanted)>,
    /// WSJT-Z's filtering leaves the sender out ([`crate::filtering`]): Band Activity shows it only
    /// when it calls me, and Auto Call does not call it.
    pub filtered: bool,
    /// A CQ to a target WSJT-Z's "Prefer" puts first: Auto Call calls it before any other.
    pub preferred: bool,
    /// The sender heard this station on this band in the last half hour: PSK Reporter has its
    /// report, or it answered on the air (the tab "Heard by"). Auto Call calls such a station
    /// first among those "Prefer" leaves, as FT8UA's `QsoEngine.heardBonus` does.
    #[serde(default)]
    pub heard_us: bool,
    /// The doubt holds: the automaton starts nothing with the sender on its own, and the station
    /// is not reported as heard. A doubtful square in a message the automaton reads holds until
    /// the callsign has sent it in two periods; a doubtful square, a callsign of no country and a
    /// contest's exchange until the callsign is surely on the air ([`Doubts`]); every other doubt
    /// holds always.
    pub held: bool,
}

/// Everything the marks are made of.
#[derive(Clone, Copy, Debug)]
pub struct Marker<'a> {
    pub cty: &'a Cty,
    pub worked: &'a Worked,
    pub filter: &'a CountryFilter,
    pub ignored: &'a IgnoreList,
    pub my_call: &'a str,
    pub my_grid: Option<Grid>,
    /// The band and mode the station works now: `20m`, FT8.
    pub band: &'a str,
    pub mode: Mode,
    pub highlighting: &'a Highlighting,
    /// WSJT-X's "Show principal prefix instead of country name".
    pub principal_prefix: bool,
}

impl Marker<'_> {
    /// The marks of a decode, whatever its message. One the automaton reads is marked by
    /// [`marks`](Self::marks); any other by the station that sent it, when the message names the
    /// station, so the country filter hides a contest's exchange as it hides a CQ. Over either,
    /// a form nobody sends doubts the message ([`Doubt`]).
    pub fn marks_of(&self, fields: &Wsjt77Fields) -> Marks {
        let mut marks = match Message::from_fields(fields) {
            Some(message) => self.marks(&message),
            None => sender(fields)
                .map(|(call, grid)| self.of_sender(&call, grid, self.cty.lookup(&call)))
                .unwrap_or_default(),
        };
        if let Some(doubt) = self.form(fields) {
            marks.doubt = Some(doubt);
            marks.held = true;
        }
        marks
    }

    /// The marks of a message the automaton reads, its form left out.
    pub fn marks(&self, message: &Message) -> Marks {
        let (call, grid, cq_to) = match message {
            Message::Cq { from, to, grid } => (from, *grid, to.as_deref()),
            Message::To {
                from,
                exchange: Exchange::Call(grid),
                ..
            } => (from, *grid, None),
            Message::To { from, .. } | Message::DxPedition { from, .. } => (from, None, None),
        };
        let place = self.cty.lookup(call);
        let (colours, note) = self.colours(message, call, grid, place);
        Marks {
            cq_elsewhere: cq_to.is_some_and(|to| self.elsewhere(to, place.map(|p| p.continent))),
            colours,
            note,
            wanted: (self.highlighting).wanted(call, grid.as_ref().map(Grid::square), cq_to),
            ..self.of_sender(call, grid, place)
        }
    }

    /// What is new about the sender of `message`, as [`Marker::marks`] colours a CQ by it.
    pub fn news_of(&self, message: &Message) -> Vec<Kind> {
        let (call, grid) = match message {
            Message::Cq { from, grid, .. }
            | Message::To {
                from,
                exchange: Exchange::Call(grid),
                ..
            } => (from, *grid),
            Message::To { from, .. } | Message::DxPedition { from, .. } => (from, None),
        };
        self.news(call, grid, self.cty.lookup(call))
    }

    /// What the log, `cty.dat`, the filter and the ignore list say of a message from `call` that
    /// carries `grid`, whatever the message: all of [`Marks`] but the colours and whom a CQ is
    /// for.
    fn of_sender(&self, call: &str, grid: Option<Grid>, place: Option<Place>) -> Marks {
        let entity = place.as_ref().map(|p| p.entity.primary_prefix.clone());
        // With "Include extra WAE entities" the WAE entity's own: Sicily, the UN's Vienna centre.
        let shown = place.as_ref().map(|p| {
            if self.highlighting.wae {
                p.listed
            } else {
                p.entity
            }
        });
        let country = shown.map(|e| {
            if self.principal_prefix {
                e.primary_prefix.clone()
            } else {
                country_name(&e.name)
            }
        });
        let flag = shown
            .and_then(|e| flags::flag(&e.primary_prefix))
            .map(str::to_string);
        let here = On::band_mode(self.band, self.mode.name());
        let station = place.map(|p| (p.entity.primary_prefix.as_str(), p.continent));
        // By where the station works or by its home callsign: `DL/RA3XYZ` with Russia excluded.
        let excluded = self.filter.excluded_entity(self.cty, call).is_some();
        let doubt = self.doubt(call, grid, place);
        Marks {
            new_entity: entity
                .as_deref()
                .is_some_and(|e| !self.worked.entity(e, here)),
            new_square: grid.is_some_and(|g| !self.worked.square(g, here)),
            worked: self.worked.call(call, here),
            km: grid
                .zip(self.my_grid)
                .map(|(theirs, mine)| path(mine, theirs).km),
            hidden: excluded || self.filter.hides(station),
            excluded,
            ignored: self.ignored.contains(call),
            wanted: (self.highlighting).wanted(call, grid.as_ref().map(Grid::square), None),
            entity,
            country,
            flag,
            doubt,
            held: doubt.is_some(),
            ..Marks::default()
        }
    }

    /// Why a message comes in a form nobody sends, if it does.
    fn form(&self, fields: &Wsjt77Fields) -> Option<Doubt> {
        match fields {
            Wsjt77Fields::Telemetry(_) => return Some(Doubt::Telemetry),
            Wsjt77Fields::FreeText(text) => {
                let text = text.trim();
                return (text.len() == 13 && !text.contains(' ')).then_some(Doubt::FreeText);
            }
            Wsjt77Fields::Standard {
                call2, exchange, ..
            } if call2 == UNRESOLVED && square(exchange).is_some() => {
                return Some(Doubt::HashSquare);
            }
            Wsjt77Fields::RttyRoundup { .. } | Wsjt77Fields::FieldDay { .. } => {
                return Some(Doubt::Contest);
            }
            Wsjt77Fields::DxPedition { call3, .. } if call3 == UNRESOLVED => {
                return Some(Doubt::HashFox);
            }
            _ => {}
        }
        let rover = fields
            .callsigns()
            .any(|call| call.trim_end_matches('>').ends_with("/R"));
        (rover && below_30_mhz(self.band)).then_some(Doubt::Rover)
    }

    /// Why a message from `call` that carries `grid` is most likely one nobody sent.
    fn doubt(&self, call: &str, grid: Option<Grid>, place: Option<Place>) -> Option<Doubt> {
        let Some(place) = place else {
            // A station at sea or in the air is in no country by design ([`Cty::lookup`]): it is
            // judged by its callsign ashore. So is one whose suffix WSJT-X's search takes for
            // the prefix of a country and finds none (`A65DF/55`, `JA2RL/18`, both on the air in
            // the recordings of 20 m): by the callsign the suffix is added to. An unresolved hash
            // names nobody, and with no `cty.dat` read every callsign would be of no country.
            let ashore = call
                .strip_suffix("/MM")
                .or_else(|| call.strip_suffix("/AM"))
                .unwrap_or(call);
            let nowhere = call != UNRESOLVED
                && self.cty.entities().next().is_some()
                && self.cty.lookup(ashore).is_none()
                && self.cty.lookup(base_call(ashore)).is_none();
            return nowhere.then_some(Doubt::NoCountry);
        };
        // `AA00` is what some programs send when no locator is set.
        let grid = grid.filter(|g| g.square() != "AA00")?;
        let fits = squares::fits(&place.listed.primary_prefix, grid)
            .or_else(|| squares::fits(&place.entity.primary_prefix, grid));
        (fits == Some(false)).then_some(Doubt::Square)
    }

    /// WSJT-X's colours for a decode (`DisplayText::displayDecodedText`): a CQ, or with "Highlight
    /// also messages with 73 or RR73" a message that signs off, by what is new about its sender;
    /// over that a message to this station, or one from its callsign.
    fn colours(
        &self,
        message: &Message,
        call: &str,
        grid: Option<Grid>,
        place: Option<Place>,
    ) -> (Colours, Option<String>) {
        let h = self.highlighting;
        let mut colours = Colours::default();
        let mut note = None;
        if matches!(message, Message::Cq { .. }) || (message.signs_off() && h.also_73) {
            let mut kinds = self.news(call, grid, place);
            kinds.push(Kind::Cq);
            let top = h.paint(&kinds, &mut colours);
            note = place.and_then(|p| match top {
                Some(Kind::Continent | Kind::ContinentBand) => Some(p.continent.code().into()),
                Some(Kind::CqZone | Kind::CqZoneBand) => Some(format!("CQ Zone {}", p.cq_zone)),
                Some(Kind::ItuZone | Kind::ItuZoneBand) => Some(format!("ITU Zone {}", p.itu_zone)),
                _ => None,
            });
        }
        if !self.my_call.is_empty() {
            if message.is_to(self.my_call) {
                h.paint(&[Kind::MyCall], &mut colours);
            } else if same_station(message.from(), self.my_call) {
                h.paint(&[Kind::Tx], &mut colours);
            }
        }
        (colours, note)
    }

    /// What is new about the station `call` at `grid` (`DisplayText::appendWorkedB4`), on any band
    /// and on this one: in this mode with "Highlight by Mode", else in any. An entity `cty.dat`
    /// does not know is not new, nor its continent and zones, nor a grid not given.
    pub(crate) fn news(&self, call: &str, grid: Option<Grid>, place: Option<Place>) -> Vec<Kind> {
        let h = self.highlighting;
        let w = self.worked;
        let mode = h.by_mode.then(|| self.mode.name());
        let anywhere = On { band: None, mode };
        // WSJT-X looks on any band when the dial is on none.
        let here = On {
            band: Some(self.band).filter(|b| !b.is_empty()),
            mode,
        };
        let mut new = Vec::new();
        let mut check = |worked: &dyn Fn(On) -> bool, kind: Kind, on_band: Kind| {
            if !worked(anywhere) {
                new.push(kind);
            }
            if !worked(here) {
                new.push(on_band);
            }
        };
        if let Some(p) = place {
            let entity = |on: On| {
                if h.wae {
                    w.listed(&p.listed.primary_prefix, on)
                } else {
                    w.entity(&p.entity.primary_prefix, on)
                }
            };
            check(&entity, Kind::Dxcc, Kind::DxccBand);
            check(
                &|on| w.continent(p.continent, on),
                Kind::Continent,
                Kind::ContinentBand,
            );
            check(
                &|on| w.cq_zone(p.cq_zone, on),
                Kind::CqZone,
                Kind::CqZoneBand,
            );
            check(
                &|on| w.itu_zone(p.itu_zone, on),
                Kind::ItuZone,
                Kind::ItuZoneBand,
            );
        }
        if let Some(g) = grid {
            let grid = |on: On| {
                if h.only_fields {
                    w.field(g, on)
                } else {
                    w.square(g, on)
                }
            };
            check(&grid, Kind::Grid, Kind::GridBand);
        }
        check(&|on| w.call(call, on), Kind::Call, Kind::CallBand);
        new
    }

    /// Whether a CQ to `to` from a station on `theirs` leaves me out.
    fn elsewhere(&self, to: &str, theirs: Option<Continent>) -> bool {
        let mine = self.cty.lookup(self.my_call).map(|p| p.continent);
        if to.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
        if to == "DX" {
            return mine.is_some() && mine == theirs;
        }
        match Continent::from_code(to) {
            Some(wanted) => mine != Some(wanted),
            None => false,
        }
    }
}

/// Who has been heard with a doubtful square, and who is surely on the air. A message found in
/// noise does not come twice: a callsign that sends the same doubtful square in two periods is
/// most likely a station away from home, and its doubt holds no longer (`phantom_decodes::Judge`
/// of JTDX_CONTEST's `phantomdecodes.h`). Nor does noise draw a callsign that is on the air: once
/// a station in no doubt has called the callsign, or the callsign itself has sent a message in no
/// doubt, a doubt of its square, of its country or of its contest's exchange holds no longer
/// either. On 40 m on 2026-12-17 `P00DEX`, a prefix `cty.dat` does not know, was called by seven
/// stations and held back for an hour.
#[derive(Clone, Debug, Default)]
pub struct Doubts {
    /// By callsign: the doubtful square, the period it was first heard in, and whether it has
    /// come in another period since.
    seen: HashMap<String, (Grid, i64, bool)>,
    /// The callsigns surely on the air, without what a slash adds to them: called by a station in
    /// no doubt, or sending a message in no doubt.
    on_air: HashSet<String>,
}

impl Doubts {
    /// Whether the doubt of `message`, heard in `period`, holds ([`Marks::held`]). `heard` is
    /// false for a decode that took its sender as known (a7, a9, the hypotheses of a QSO): the
    /// decoder was given the callsign, so finding it again is no second hearing, it puts nobody on
    /// the air, and its sender being on the air does not let it go.
    pub fn holds(
        &mut self,
        message: &Message,
        doubt: Option<Doubt>,
        period: i64,
        heard: bool,
    ) -> bool {
        let from = message.from();
        if heard && doubt.is_none() && from != UNRESOLVED {
            // A bound that what is on the air never nears.
            if self.on_air.len() >= 4096 {
                self.on_air.clear();
            }
            self.on_air.insert(base_call(from).to_ascii_uppercase());
            if let Message::To { to, .. } = message
                && to != UNRESOLVED
            {
                self.on_air.insert(base_call(to).to_ascii_uppercase());
            }
        }
        // Only for a decode that found the callsign itself: one that was given it, a callsign
        // that is surely on the air, makes up the rest, and a square it carries is the
        // decoder's guess (`E06IWR HB9HXD CQ45` of a9, with `HB9HXD` called all morning).
        let on_air = heard && self.lets_go(from, doubt);
        self.square_holds(message, doubt, period, heard) && !on_air
    }

    /// Whether the doubt of a message the automaton does not read holds: as of one it reads, once
    /// the sender is surely on the air a doubt of its square, of its country or of its contest's
    /// exchange holds no longer, any other doubt always. Such a message tells nobody's being on
    /// the air.
    pub fn holds_unread(&self, fields: &Wsjt77Fields, doubt: Option<Doubt>, heard: bool) -> bool {
        let on_air = heard && sender(fields).is_some_and(|(call, _)| self.lets_go(&call, doubt));
        doubt.is_some() && !on_air
    }

    /// Whether `call` is surely on the air and `doubt` one that this lets go.
    fn lets_go(&self, call: &str, doubt: Option<Doubt>) -> bool {
        matches!(
            doubt,
            Some(Doubt::Square | Doubt::NoCountry | Doubt::Contest)
        ) && self.on_air.contains(&base_call(call).to_ascii_uppercase())
    }

    /// Whether the doubt of `message` holds by what its sender sent: a doubtful square until it
    /// came in two periods, any other doubt always.
    fn square_holds(
        &mut self,
        message: &Message,
        doubt: Option<Doubt>,
        period: i64,
        heard: bool,
    ) -> bool {
        let (call, grid) = match message {
            Message::Cq { from, grid, .. }
            | Message::To {
                from,
                exchange: Exchange::Call(grid),
                ..
            } => (from, *grid),
            _ => return doubt.is_some(),
        };
        let Some(grid) = grid.filter(|_| doubt == Some(Doubt::Square)) else {
            // A square that fits: what was remembered of the callsign is moot.
            if heard && doubt.is_none() && grid.is_some() {
                self.seen.remove(call);
            }
            return doubt.is_some();
        };
        if heard {
            match self.seen.get_mut(call) {
                Some((square, first, again)) if *square == grid => *again |= *first != period,
                _ => {
                    // A bound that what is on the air never nears.
                    if self.seen.len() >= 4096 {
                        self.seen.clear();
                    }
                    self.seen.insert(call.clone(), (grid, period, false));
                }
            }
        }
        !matches!(self.seen.get(call), Some((square, _, true)) if *square == grid)
    }
}

/// The station that sent a message the automaton does not read, and the square it sends, when
/// the message names the station by its callsign: the second callsign of a contest's exchange
/// (`K1ABC W9XYZ R EN37`, the RTTY Roundup's, Field Day's, the EU VHF contest's), of a standard
/// message with a report no program sends (`K1ABC W9XYZ +184`), the callsign of WSPR's type
/// (`W9XYZ EN37 37`).
pub(crate) fn sender(fields: &Wsjt77Fields) -> Option<(String, Option<Grid>)> {
    let (call, grid) = match fields {
        Wsjt77Fields::Standard {
            call2, exchange, ..
        } => (call2, square(exchange)),
        Wsjt77Fields::Wspr { call, tail } => (call, tail.split(' ').next().and_then(Grid::parse)),
        Wsjt77Fields::EuVhfContest { call2, grid6, .. } => (call2, Grid::parse(grid6)),
        Wsjt77Fields::FieldDay { call2, .. } | Wsjt77Fields::RttyRoundup { call2, .. } => {
            (call2, None)
        }
        Wsjt77Fields::Nonstandard {
            call2: Some(call2), ..
        } => (call2, None),
        Wsjt77Fields::DxPedition { call3, .. } => (call3, None),
        _ => return None,
    };
    let call = callsign(call).filter(|call| is_callsign(call))?;
    Some((call, grid))
}

/// The square a standard message's exchange carries: `FN42`, or a contest's `R FN42`. `RR73` is
/// the roger.
fn square(exchange: &str) -> Option<Grid> {
    let square = exchange.strip_prefix("R ").unwrap_or(exchange);
    (square != "RR73").then(|| Grid::parse(square)).flatten()
}

/// Whether an ADIF band (`20m`) lies below 30 MHz: whether it is ten metres or longer.
fn below_30_mhz(band: &str) -> bool {
    band.strip_suffix('m')
        .and_then(|metres| metres.parse::<f32>().ok())
        .is_some_and(|metres| metres >= 10.0)
}

/// A country as WSJT-X writes it after a message (`DisplayText::appendWorkedB4`): `cty.dat`'s
/// name with WSJT-X's "obvious abbreviations", in its order.
pub fn country_name(name: &str) -> String {
    const SHORTER: [(&str, &str); 19] = [
        ("Islands", "Is."),
        ("Island", "Is."),
        ("North ", "N. "),
        ("Northern ", "N. "),
        ("South ", "S. "),
        ("East ", "E. "),
        ("Eastern ", "E. "),
        ("West ", "W. "),
        ("Western ", "W. "),
        ("Central ", "C. "),
        (" and ", " & "),
        ("Republic", "Rep."),
        ("United States of America", "U.S.A."),
        ("United States", "U.S.A."),
        ("Fed. Rep. of ", ""),
        ("French ", "Fr."),
        ("Asiatic", "AS"),
        ("European", "EU"),
        ("African", "AF"),
    ];
    SHORTER
        .iter()
        .fold(name.to_string(), |n, (long, short)| n.replace(long, short))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cty::tests::EXCERPT;
    use crate::highlight::Rgb;
    use crate::message::tests::over_the_air;
    use proptest::prelude::*;

    #[test]
    fn a_station_is_marked_by_the_log_the_country_list_and_the_filter() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let log = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>";
        let worked = Worked::from_log(log, &cty);
        let filter = CountryFilter::default().excluding(["JA"]);
        let ignored = IgnoreList::new(["W1AW"]);
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: Grid::parse("KN29"),
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
            principal_prefix: false,
        };
        let m = marker.marks(&over_the_air("CQ K1ABC FN42").unwrap());
        assert_eq!(m.entity.as_deref(), Some("K"));
        assert!(m.worked && !m.new_entity && !m.new_square && !m.hidden && !m.cq_elsewhere);
        assert!(!m.ignored);
        assert_eq!(m.km.map(f64::round), Some(6953.0));
        // Another US station in another square: the country is not new, the square is.
        let m = marker.marks(&over_the_air("CQ W1AW FN31").unwrap());
        assert!(!m.worked && !m.new_entity && m.new_square);
        // W1AW is ignored, from whatever place it calls.
        assert!(m.ignored);
        assert!(marker.marks(&over_the_air("CQ VE3/W1AW").unwrap()).ignored);
        // Japan: new, and hidden.
        let m = marker.marks(&over_the_air("UR3PKI JA1XYZ PM95").unwrap());
        assert!(m.new_entity && m.new_square && m.hidden && m.excluded);
        // A station of Japan away from it is excluded by its home callsign: one in Hawaii, whose
        // country it is marked with, and one at sea, in no country.
        let m = marker.marks(&over_the_air("CQ KH6/JA1XYZ").unwrap());
        assert_eq!(m.entity.as_deref(), Some("KH6"));
        assert!(m.hidden && m.excluded);
        let m = marker.marks(&over_the_air("CQ JA1XYZ/MM").unwrap());
        assert!(m.entity.is_none() && m.hidden && m.excluded);
        // An American in Japan works from it; one at home is neither.
        let m = marker.marks(&over_the_air("CQ JA1/K1ABC").unwrap());
        assert!(m.hidden && m.excluded);
        let m = marker.marks(&over_the_air("CQ K1ABC/MM").unwrap());
        assert!(!m.hidden && !m.excluded);
        // No square, no distance.
        let m = marker.marks(&over_the_air("UR3PKI JA1XYZ -10").unwrap());
        assert!(m.km.is_none() && !m.new_square);
        // Worked on 20 m, not on 40 m.
        let m = Marker {
            band: "40m",
            ..marker
        }
        .marks(&over_the_air("CQ K1ABC FN42").unwrap());
        assert!(!m.worked && m.new_entity);
    }

    /// The fork's "Highlight orange:" marks the words it paints: the sender, its square, a CQ's
    /// target.
    #[test]
    fn the_forks_lists_mark_the_words_they_paint() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let highlighting = Highlighting {
            orange: true,
            orange_list: "K1ABC,EU,FN31".into(),
            ..Highlighting::default()
        };
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
            principal_prefix: false,
        };
        let wanted = |text: &str| marker.marks(&over_the_air(text).unwrap()).wanted;
        let orange = |word: &str| (word.to_string(), Wanted::Orange);
        assert_eq!(wanted("CQ EU K1ABC FN42"), [orange("K1ABC"), orange("EU")]);
        assert_eq!(wanted("UR3PKI K1ABC -10"), [orange("K1ABC")]);
        assert_eq!(wanted("UR3PKI W1AW FN31"), [orange("FN31")]);
        assert_eq!(wanted("CQ W9XYZ EN52"), []);
        // A message the automaton does not read is painted by its sender, as the rest of its
        // marks are: the roger with the square of WW Digi.
        let unread = marker.marks_of(&on_air("W9XYZ K1ABC R FN31", true)).wanted;
        assert_eq!(unread, [orange("K1ABC"), orange("FN31")]);
    }

    #[test]
    fn a_cq_for_others_is_marked() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
            principal_prefix: false,
        };
        let elsewhere = |text: &str| marker.marks(&over_the_air(text).unwrap()).cq_elsewhere;
        // DX from Europe is not for a European; from North America it is.
        assert!(elsewhere("CQ DX DL1ABC JO62"));
        assert!(!elsewhere("CQ DX K1ABC FN42"));
        assert!(!elsewhere("CQ EU K1ABC FN42"));
        assert!(elsewhere("CQ NA DL1ABC JO62"));
        assert!(elsewhere("CQ 290 K1ABC FN42"));
        assert!(!elsewhere("CQ POTA K1ABC FN42"));
        assert!(!elsewhere("CQ K1ABC FN42"));
    }

    /// What a message is doubted for, the automaton holding its sender back with it.
    fn doubt_with(cty: &Cty, text: &str) -> Option<Doubt> {
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: Grid::parse("KN29"),
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
            principal_prefix: false,
        };
        let m = marker.marks(&over_the_air(text).unwrap());
        assert_eq!(m.held, m.doubt.is_some(), "{text}");
        m.doubt
    }

    #[test]
    fn a_message_nobody_sent_is_doubted() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let doubt = |text: &str| doubt_with(&cty, text);
        // Germany is not in Ohio, for one who calls CQ and for one who calls me.
        assert_eq!(doubt("CQ DL1ABC JO62"), None);
        assert_eq!(doubt("CQ DL1ABC EN80"), Some(Doubt::Square));
        assert_eq!(doubt("CQ DX DL1ABC EN80"), Some(Doubt::Square));
        assert_eq!(doubt("UR3PKI DL1ABC EN80"), Some(Doubt::Square));
        assert_eq!(doubt("UR3PKI DL1ABC JO62"), None);
        // Nothing to judge without a square, and `RR73` is not one.
        assert_eq!(doubt("UR3PKI DL1ABC -10"), None);
        assert_eq!(doubt("UR3PKI DL1ABC RR73"), None);
        assert_eq!(doubt("CQ DL1ABC"), None);
        // The square next to the country is near enough: 150 km out in the North Sea.
        assert_eq!(doubt("CQ DL1ABC JO24"), None);
        assert_eq!(doubt("CQ DL1ABC JO14"), Some(Doubt::Square));
        // One administration: a Hawaiian callsign in Massachusetts, a Sicilian one in Milan.
        assert_eq!(doubt("CQ KH6ABC FN42"), None);
        assert_eq!(doubt("CQ IT9ABC JN45"), None);
        // Crimea is Ukraine.
        assert_eq!(doubt("CQ UU4JWM KN74"), None);
        // What some programs send with no locator set.
        assert_eq!(doubt("CQ DL1ABC AA00"), None);
        // No country has the callsign, whatever the message; the excerpt has no South Africa.
        assert_eq!(doubt("CQ ZS6ABC KG33"), Some(Doubt::NoCountry));
        assert_eq!(doubt("UR3PKI ZS6ABC -10"), Some(Doubt::NoCountry));
        // At sea a station is in no country, and is judged by its callsign ashore.
        assert_eq!(doubt("CQ K1ABC/MM"), None);
        assert_eq!(doubt("CQ ZS6ABC/MM"), Some(Doubt::NoCountry));
        // A suffix that WSJT-X's search takes for a prefix and finds no country for: the
        // callsign it is added to has one.
        assert_eq!(cty.lookup("JA2RL/18").map(|p| p.entity.name.as_str()), None);
        assert_eq!(doubt("CQ JA2RL/18"), None);
        assert_eq!(doubt("UR3PKI <JA2RL/18> -08"), None);
        assert_eq!(doubt("CQ ZS6ABC/18"), Some(Doubt::NoCountry));
        // With no `cty.dat` read nothing is doubted.
        assert_eq!(doubt_with(&Cty::default(), "CQ ZS6ABC KG33"), None);
        assert_eq!(doubt_with(&Cty::default(), "CQ DL1ABC EN80"), None);
    }

    #[test]
    fn a_doubtful_square_heard_in_two_periods_holds_no_longer() {
        let square = Some(Doubt::Square);
        let away = over_the_air("CQ DL1ABC EN80").unwrap();
        let mut doubts = Doubts::default();
        // The fast wave and the background wave of one period are one hearing.
        assert!(doubts.holds(&away, square, 10, true));
        assert!(doubts.holds(&away, square, 10, true));
        // The same square two periods later: a station away from home.
        assert!(!doubts.holds(&away, square, 12, true));
        assert!(!doubts.holds(&away, square, 14, true));
        // A decode that was given the callsign is not asked, and is told what the others earned.
        assert!(!doubts.holds(&away, square, 16, false));
        // Another doubtful square from the same callsign starts afresh.
        let elsewhere = over_the_air("UR3PKI DL1ABC EM10").unwrap();
        assert!(doubts.holds(&elsewhere, square, 18, true));
        assert!(doubts.holds(&away, square, 20, true));
        assert!(!doubts.holds(&away, square, 22, true));

        // Found twice by decodes that were given the callsign: heard not once.
        let mut doubts = Doubts::default();
        assert!(doubts.holds(&away, square, 10, false));
        assert!(doubts.holds(&away, square, 12, false));
        assert!(doubts.holds(&away, square, 14, true));
        assert!(!doubts.holds(&away, square, 16, true));
        // Heard at home, the callsign is surely on the air, and so is what it sends from away.
        let mut doubts = Doubts::default();
        let home = over_the_air("CQ DL1ABC JO62").unwrap();
        assert!(!doubts.holds(&home, None, 18, false));
        assert!(doubts.holds(&away, square, 20, true));
        assert!(!doubts.holds(&home, None, 22, true));
        assert!(!doubts.holds(&away, square, 22, true));

        // A callsign of no country holds however often it comes, and so does a form nobody sends;
        // no doubt holds nothing.
        let nowhere = over_the_air("CQ ZS6ABC KG33").unwrap();
        let rover = over_the_air("CQ DL1ABC/R JO62").unwrap();
        let mut doubts = Doubts::default();
        for period in [10, 12, 14] {
            assert!(doubts.holds(&nowhere, Some(Doubt::NoCountry), period, true));
            assert!(doubts.holds(&rover, Some(Doubt::Rover), period, true));
        }
        let report = over_the_air("UR3PKI DL1ABC -10").unwrap();
        assert!(!doubts.holds(&report, None, 16, true));
    }

    #[test]
    fn a_doubt_holds_no_longer_once_another_station_calls_the_callsign() {
        let (nowhere, square) = (Some(Doubt::NoCountry), Some(Doubt::Square));
        let cq = over_the_air("CQ P00DEX JO32").unwrap();
        let roger = over_the_air("ER3CT P00DEX R-24").unwrap();
        let mut doubts = Doubts::default();
        assert!(doubts.holds(&cq, nowhere, 10, true));
        assert!(doubts.holds(&roger, nowhere, 10, true));
        // No call another station made: one found with the callsign given, one from a station in
        // doubt itself, one from a hash nobody resolved.
        let answer = over_the_air("P00DEX LZ2BE -13").unwrap();
        assert!(!doubts.holds(&answer, None, 11, false));
        assert!(doubts.holds(&cq, nowhere, 12, true));
        let doubtful = over_the_air("P00DEX ZS6ABC -13").unwrap();
        assert!(doubts.holds(&doubtful, nowhere, 13, true));
        assert!(doubts.holds(&cq, nowhere, 14, true));
        let hashed = Message::To {
            to: "P00DEX".into(),
            from: UNRESOLVED.into(),
            exchange: Exchange::Report(-13),
        };
        assert!(!doubts.holds(&hashed, None, 15, true));
        assert!(doubts.holds(&cq, nowhere, 16, true));
        // A station in no doubt calls it: someone is on the air with that callsign, whatever
        // it sends and under any prefix or suffix.
        assert!(!doubts.holds(&answer, None, 17, true));
        assert!(!doubts.holds(&cq, nowhere, 18, true));
        assert!(!doubts.holds(&over_the_air("CQ PA/P00DEX").unwrap(), nowhere, 18, true));
        // A decode that was given the callsign made up the rest of its message: it holds.
        assert!(doubts.holds(&roger, nowhere, 18, false));
        // A doubtful square goes the same way, in its first period.
        let away = over_the_air("CQ DL1ABC EN80").unwrap();
        assert!(doubts.holds(&away, square, 20, true));
        assert!(!doubts.holds(&over_the_air("DL1ABC K1XYZ FN42").unwrap(), None, 20, true));
        assert!(!doubts.holds(&away, square, 20, true));
        // A form nobody sends holds whoever calls, and a station in doubt is no call of its own.
        let rover = over_the_air("CQ DL1ABC/R JO62").unwrap();
        assert!(doubts.holds(&rover, Some(Doubt::Rover), 22, true));
        let mut doubts = Doubts::default();
        let own = over_the_air("P00DEX P00DEX/P -13").unwrap();
        assert!(doubts.holds(&own, nowhere, 24, true));
        assert!(doubts.holds(&cq, nowhere, 24, true));
    }

    /// A contest's exchange holds until its sender is surely on the air, as the stations of a
    /// contest are: they call CQ.
    #[test]
    fn a_contest_exchange_holds_until_its_sender_is_on_the_air() {
        let contest = Some(Doubt::Contest);
        let exchange = on_air("K1ABC W9XYZ 579 0013", true);
        let mut doubts = Doubts::default();
        assert!(doubts.holds_unread(&exchange, contest, true));
        // Its CQ found with the callsign given puts nobody on the air.
        let cq = over_the_air("CQ RU W9XYZ EN37").unwrap();
        assert!(!doubts.holds(&cq, None, 10, false));
        assert!(doubts.holds_unread(&exchange, contest, true));
        // Heard in no doubt, the station is on the air: its exchange is let go, though not one
        // that was given the callsign.
        assert!(!doubts.holds(&cq, None, 12, true));
        assert!(!doubts.holds_unread(&exchange, contest, true));
        assert!(doubts.holds_unread(&exchange, contest, false));
        // So is one a station in no doubt has called.
        let field_day = on_air("W9XYZ K2DEF 6A WI", true);
        assert!(doubts.holds_unread(&field_day, contest, true));
        let call = over_the_air("K2DEF K1ABC RR73").unwrap();
        assert!(!doubts.holds(&call, None, 14, true));
        assert!(!doubts.holds_unread(&field_day, contest, true));
        // Any other doubt of a form holds.
        let telemetry = on_air("123456789ABCDEF012", true);
        assert!(doubts.holds_unread(&telemetry, Some(Doubt::Telemetry), true));
    }

    /// `text` on the air, read by a receiver that has heard its callsigns in full, or with
    /// `heard` false by one that has heard in full none of those it sends as a hash.
    pub(crate) fn on_air(text: &str, heard: bool) -> Wsjt77Fields {
        use mfsk_core::msg::CallsignHashTable;
        use mfsk_core::msg::wsjt77::{Pack77Options, pack77_message, unpack77_fields};
        let packed =
            pack77_message(text, &Pack77Options::new()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let mut table = CallsignHashTable::new();
        if heard {
            table.learn(text);
        }
        unpack77_fields(&packed.bits, &table).unwrap()
    }

    #[test]
    fn a_message_the_automaton_does_not_read_is_marked_by_its_sender() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, ignored) = (Worked::default(), IgnoreList::default());
        let filter = CountryFilter::default().excluding(["JA"]);
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: Grid::parse("KN29"),
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
            principal_prefix: false,
        };
        let marks = |text: &str| {
            let fields = on_air(text, true);
            assert_eq!(Message::from_fields(&fields), None, "{text}");
            marker.marks_of(&fields)
        };
        // The roger with the square of WW Digi and ARRL Digi: the sender's country and distance.
        let m = marks("K1ABC DL1ABC R JO62");
        assert_eq!(m.country.as_deref(), Some("Germany"));
        assert_eq!(m.flag.as_deref(), Some("de"));
        assert!(m.km.is_some() && m.new_entity && m.doubt.is_none() && !m.held);
        // Its square is judged as a CQ's is.
        let m = marks("K1ABC DL1ABC R EN80");
        assert_eq!((m.doubt, m.held), (Some(Doubt::Square), true));
        // The RTTY Roundup's exchange from a country the filter excludes is hidden, as its CQ
        // would be (rule 13). Nobody sends one outside the contest; and from a callsign of no
        // country, none of South Africa in the excerpt, the roger with the square is doubted.
        let m = marks("K1ABC JA1XYZ 579 0013");
        assert!(m.hidden && m.excluded);
        assert_eq!(m.doubt, Some(Doubt::Contest));
        assert_eq!(marks("K1ABC ZS6ABC R KG33").doubt, Some(Doubt::NoCountry));
        // Free text names nobody.
        assert_eq!(marks("TNX 73 ERNST"), Marks::default());
    }

    #[test]
    fn a_form_nobody_sends_is_doubted() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let (ignored, highlighting) = (IgnoreList::default(), Highlighting::default());
        let doubt = |band: &str, text: &str, heard: bool| {
            let marks = Marker {
                cty: &cty,
                worked: &worked,
                filter: &filter,
                ignored: &ignored,
                my_call: "UR3PKI",
                my_grid: None,
                band,
                mode: Mode::Ft4,
                highlighting: &highlighting,
                principal_prefix: false,
            }
            .marks_of(&on_air(text, heard));
            assert_eq!(marks.held, marks.doubt.is_some(), "{text}");
            marks.doubt
        };
        assert_eq!(
            doubt("20m", "123456789ABCDEF012", true),
            Some(Doubt::Telemetry)
        );
        // Thirteen characters with no space; not words, nor a callsign with what it does.
        assert_eq!(doubt("20m", "JXSWLK1Y7V-Y9", true), Some(Doubt::FreeText));
        assert_eq!(doubt("20m", "TNX 73 ERNST", true), None);
        assert_eq!(doubt("20m", "PD0CIF/PHOTO", true), None);
        // A square from a callsign heard only as a hash. A report from it is what WSJT-X sends.
        assert_eq!(
            doubt("20m", "K1ABC <PJ4/K1XYZ> R FN42", false),
            Some(Doubt::HashSquare)
        );
        assert_eq!(
            doubt("20m", "K1ABC <PJ4/K1XYZ> FN42", false),
            Some(Doubt::HashSquare)
        );
        assert_eq!(doubt("20m", "K1ABC <PJ4/K1XYZ> -11", false), None);
        // Heard in full, the callsign is judged as any other: Bonaire is not in New England.
        assert_eq!(
            doubt("20m", "K1ABC <PJ4/K1XYZ> R FN42", true),
            Some(Doubt::Square)
        );
        assert_eq!(doubt("20m", "K1ABC <PJ4/K1XYZ> R FK52", true), None);
        // A contest's exchange: the RTTY Roundup's, with a serial number or a state, and Field
        // Day's. [`Doubts`] lets it go once the sender is on the air.
        for text in [
            "K1ABC W9XYZ 579 0013",
            "TU; K1ABC W9XYZ R 579 MA",
            "K1ABC W9XYZ 6A WI",
        ] {
            assert_eq!(doubt("20m", text, true), Some(Doubt::Contest), "{text}");
        }
        // A DXpedition's message from a Fox heard only as a hash; with its callsign, the Fox is
        // judged as any sender.
        assert_eq!(
            doubt("20m", "K1ABC RR73; W9XYZ <DL1ABC> -08", false),
            Some(Doubt::HashFox)
        );
        assert_eq!(doubt("20m", "K1ABC RR73; W9XYZ <DL1ABC> -08", true), None);
        // A rover below 30 MHz, whoever sends to it, and over a doubtful square; on 6 m only the
        // square is judged.
        assert_eq!(doubt("20m", "CQ K1ABC/R FN42", true), Some(Doubt::Rover));
        assert_eq!(
            doubt("160m", "UR3PKI K1ABC/R -10", true),
            Some(Doubt::Rover)
        );
        assert_eq!(
            doubt("10m", "K1ABC/R UR3PKI RR73", true),
            Some(Doubt::Rover)
        );
        assert_eq!(doubt("20m", "CQ DL1ABC/R EN80", true), Some(Doubt::Rover));
        assert_eq!(doubt("6m", "CQ K1ABC/R FN42", true), None);
        assert_eq!(doubt("6m", "CQ DL1ABC/R EN80", true), Some(Doubt::Square));
        assert_eq!(doubt("", "CQ K1ABC/R FN42", true), None);
    }

    /// The country after the message, as WSJT-X writes it: the name shortened, the primary prefix
    /// with "Show principal prefix instead of country name", the WAE entity with "Include extra
    /// WAE entities".
    #[test]
    fn the_country_is_written_as_wsjtx_writes_it() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let country = |h: &Highlighting, principal_prefix: bool, text: &str| {
            Marker {
                cty: &cty,
                worked: &worked,
                filter: &filter,
                ignored: &ignored,
                my_call: "UR3PKI",
                my_grid: None,
                band: "40m",
                mode: Mode::Ft8,
                highlighting: h,
                principal_prefix,
            }
            .marks(&over_the_air(text).unwrap())
            .country
        };
        let mut h = Highlighting::default();
        let name = |h: &Highlighting, text: &str| country(h, false, text).unwrap_or_default();
        assert_eq!(name(&h, "CQ DL1ABC JO62"), "Germany");
        assert_eq!(name(&h, "CQ K1ABC FN42"), "U.S.A.");
        // Not only after a CQ.
        assert_eq!(name(&h, "UR3PKI EA1ABC -10"), "Spain");
        assert_eq!(name(&h, "CQ IT9ABC JM78"), "Italy");
        assert_eq!(country(&h, true, "CQ IT9ABC JM78").as_deref(), Some("I"));
        h.wae = true;
        assert_eq!(name(&h, "CQ IT9ABC JM78"), "Sicily");
        assert_eq!(country(&h, true, "CQ IT9ABC JM78").as_deref(), Some("IT9"));
        // A callsign `cty.dat` does not place.
        assert_eq!(country(&h, false, "CQ ZS6ABC KG33"), None);
    }

    /// The flag of the country the line names: with "Include extra WAE entities" the WAE
    /// entity's, without it the DXCC entity's, whichever way the country is written.
    #[test]
    fn a_decode_has_the_flag_of_the_country_it_names() {
        const VIENNA: &str = "\
Austria:                  15:  28:  EU:   47.33:   -13.33:    -1.0:  OE:
    OE;
Vienna Intl Ctr:          15:  28:  EU:   48.20:   -16.30:    -1.0:  *4U1V:
    =4U1VIC;
";
        let cty = Cty::parse(&format!("{EXCERPT}{VIENNA}")).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let flag = |h: &Highlighting, principal_prefix: bool, text: &str| {
            Marker {
                cty: &cty,
                worked: &worked,
                filter: &filter,
                ignored: &ignored,
                my_call: "UR3PKI",
                my_grid: None,
                band: "40m",
                mode: Mode::Ft8,
                highlighting: h,
                principal_prefix,
            }
            .marks(&over_the_air(text).unwrap())
            .flag
        };
        let mut h = Highlighting::default();
        let of = |h: &Highlighting, text: &str| flag(h, false, text);
        assert_eq!(of(&h, "CQ UR5ABC KN29").as_deref(), Some("ua"));
        assert_eq!(of(&h, "UR3PKI EA1ABC -10").as_deref(), Some("es"));
        // Hawaii, which has no flag of its own, has its country's; so has Sicily.
        assert_eq!(of(&h, "CQ KH6ABC BL11").as_deref(), Some("us"));
        assert_eq!(of(&h, "CQ IT9ABC JM78").as_deref(), Some("it"));
        // No country, no flag.
        assert_eq!(of(&h, "CQ ZS6ABC KG33"), None);
        // The UN's centre in Vienna is Austria for DXCC, and the UN's own for WAE.
        assert_eq!(of(&h, "CQ 4U1VIC JN88").as_deref(), Some("at"));
        assert_eq!(flag(&h, true, "CQ 4U1VIC JN88").as_deref(), Some("at"));
        h.wae = true;
        assert_eq!(of(&h, "CQ 4U1VIC JN88").as_deref(), Some("un"));
        assert_eq!(flag(&h, true, "CQ 4U1VIC JN88").as_deref(), Some("un"));
    }

    /// WSJT-X's list as it is, "Fr." with no space included.
    #[test]
    fn country_names_are_shortened_as_wsjtx_shortens_them() {
        for (name, short) in [
            ("Cocos (Keeling) Islands", "Cocos (Keeling) Is."),
            ("Northern Ireland", "N. Ireland"),
            ("Central African Republic", "C. AF Rep."),
            ("Fed. Rep. of Germany", "Germany"),
            ("United States", "U.S.A."),
            ("Asiatic Russia", "AS Russia"),
            ("St. Kitts and Nevis", "St. Kitts & Nevis"),
            ("French Polynesia", "Fr.Polynesia"),
            ("Ukraine", "Ukraine"),
        ] {
            assert_eq!(country_name(name), short);
        }
    }

    const CQ: Option<Rgb> = Some([0x66, 0xff, 0x66]);
    const MY_CALL: Option<Rgb> = Some([0xff, 0x66, 0x66]);
    const TX: Option<Rgb> = Some([0xff, 0xff, 0x00]);
    const CONTINENT: Option<Rgb> = Some([0xff, 0x00, 0x63]);
    const CONTINENT_BAND: Option<Rgb> = Some([0xff, 0x99, 0xc2]);
    const CQ_ZONE: Option<Rgb> = Some([0xff, 0xbf, 0x00]);
    const DXCC: Option<Rgb> = Some([0xff, 0x00, 0xff]);
    const GRID: Option<Rgb> = Some([0xff, 0x80, 0x00]);

    /// The background and the note WSJT-X gives `text` heard on `band` in FT8, the log `log`.
    fn lit(log: &str, h: &Highlighting, band: &str, text: &str) -> (Option<Rgb>, Option<String>) {
        let cty = Cty::parse(EXCERPT).unwrap();
        let worked = Worked::from_log(log, &cty);
        let (filter, ignored) = (CountryFilter::default(), IgnoreList::default());
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band,
            mode: Mode::Ft8,
            highlighting: h,
            principal_prefix: false,
        };
        let m = marker.marks(&over_the_air(text).unwrap());
        (m.colours.background, m.note)
    }

    /// The US and Japan on 20 m, the US in FT8 and Japan in FT4; Germany on 40 m in FT8.
    const LOG: &str = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>\
                       <call:6>JA1XYZ <gridsquare:4>PM95 <mode:3>FT4 <band:3>20m <eor>\
                       <call:6>DL1ABC <gridsquare:4>JO62 <mode:3>FT8 <band:3>40m <eor>";

    #[test]
    fn a_cq_is_coloured_by_what_is_new_about_its_sender() {
        let h = Highlighting::default();
        let lit = |band, text| lit(LOG, &h, band, text);
        // Worked before: green, as any CQ. A new call and a new grid are off in Default 1.
        assert_eq!(lit("20m", "CQ K1ABC FN42"), (CQ, None));
        assert_eq!(lit("20m", "CQ W1AW FN31"), (CQ, None));
        // Europe was worked on 40 m, not on 20 m: the continent on the band, and its name.
        assert_eq!(
            lit("20m", "CQ DL2XYZ JO50"),
            (CONTINENT_BAND, Some("EU".into()))
        );
        assert_eq!(lit("40m", "CQ DL2XYZ JO50"), (CQ, None));
        // Spain on 40 m: Europe and CQ zone 14 were worked there, Spain was not.
        assert_eq!(lit("40m", "CQ EA1ABC IN53"), (DXCC, None));
        // Italy on 40 m: CQ zone 15 is new, above the new country.
        assert_eq!(
            lit("40m", "CQ I1ABC JN61"),
            (CQ_ZONE, Some("CQ Zone 15".into()))
        );
        // QRZ and CQ DX are CQs too.
        assert_eq!(lit("40m", "QRZ EA1ABC").0, DXCC);
        assert_eq!(lit("40m", "CQ DX EA1ABC IN53").0, DXCC);
        // Not a CQ: no colour.
        assert_eq!(lit("40m", "DL2XYZ EA1ABC -10"), (None, None));
        // On no band WSJT-X looks on any band.
        assert_eq!(lit("", "CQ DL2XYZ JO50"), (CQ, None));
    }

    #[test]
    fn the_boxes_under_the_list_change_what_is_new() {
        // "Highlight by Mode": Japan was worked in FT4 only.
        let mut h = Highlighting::default();
        assert_eq!(lit(LOG, &h, "20m", "CQ JA2ABC PM85"), (CQ, None));
        h.by_mode = true;
        assert_eq!(
            lit(LOG, &h, "20m", "CQ JA2ABC PM85"),
            (CONTINENT, Some("AS".into()))
        );
        // "Only grid Fields sought": FN31 is a new square in field FN, worked before.
        let mut h = Highlighting::default();
        h.items
            .iter_mut()
            .find(|i| i.kind == Kind::Grid)
            .unwrap()
            .enabled = true;
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW FN31").0, GRID);
        h.only_fields = true;
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW FN31").0, CQ);
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW EN31").0, GRID);
        // "Include extra WAE entities": Sicily is new when only Italy was worked.
        let italy = "<call:5>I1ABC <mode:3>FT8 <band:3>40m <eor>";
        let mut h = Highlighting::default();
        assert_eq!(lit(italy, &h, "40m", "CQ IT9ABC JM78"), (CQ, None));
        h.wae = true;
        assert_eq!(lit(italy, &h, "40m", "CQ IT9ABC JM78"), (DXCC, None));
        assert_eq!(lit(italy, &h, "40m", "CQ I2ABC JN45"), (CQ, None));
        // "Highlight also messages with 73 or RR73".
        let mut h = Highlighting::default();
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC RR73").0, DXCC);
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC 73").0, DXCC);
        h.also_73 = false;
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC RR73").0, None);
    }

    #[test]
    fn my_own_call_is_coloured_over_the_rest() {
        let mut h = Highlighting::default();
        // To me: My Call, over the colours of a sign-off.
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC -10").0, MY_CALL);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC RR73").0, MY_CALL);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI/P K1ABC -10").0, MY_CALL);
        // From my callsign: my own message, heard; the Tx colour.
        assert_eq!(lit(LOG, &h, "20m", "K1ABC UR3PKI R-10").0, TX);
        assert_eq!(lit(LOG, &h, "20m", "CQ UR3PKI KN29").0, TX);
        // A colour turned off leaves the line to what comes under it.
        h.items[0].enabled = false;
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC RR73").0, CQ);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC -10").0, None);
    }

    proptest! {
        /// A false decode is any 77 bits. Whatever they unpack to is marked, filtered and read
        /// as a message or as none; and what the country filter excludes it hides (rule 13).
        #[test]
        fn any_77_bits_are_marked(bits in prop::collection::vec(0u8..2, 77), snr in -30i32..30) {
            use crate::filtering::Filtering;
            use mfsk_core::msg::CallsignHashTable;
            use mfsk_core::msg::wsjt77::unpack77_fields;
            let Some(fields) = unpack77_fields(&bits, &CallsignHashTable::new()) else {
                return Ok(());
            };
            let cty = Cty::parse(EXCERPT).unwrap();
            let (worked, ignored) = (Worked::default(), IgnoreList::default());
            let filter = CountryFilter::default().excluding(["JA", "DL"]);
            let highlighting = Highlighting {
                orange: true,
                orange_list: "K1ABC,EU,FN31,SP;".into(),
                ..Highlighting::default()
            };
            let marker = Marker {
                cty: &cty,
                worked: &worked,
                filter: &filter,
                ignored: &ignored,
                my_call: "UR3PKI",
                my_grid: Grid::parse("KN29"),
                band: "20m",
                mode: Mode::Ft8,
                highlighting: &highlighting,
                principal_prefix: false,
            };
            let marks = marker.marks_of(&fields);
            prop_assert!(marks.hidden || !marks.excluded);
            let filtering = Filtering {
                enabled: true,
                min_db: -10,
                ..Filtering::default()
            };
            let _ = marker.filtered(&filtering, &fields, snr);
            if let Some(message) = Message::from_fields(&fields) {
                let _ = marker.news_of(&message);
                let _ = message.exchanges();
            }
        }
    }
}
