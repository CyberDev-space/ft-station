//! The queue of a pile-up: the stations that called us lately, and what became of each. Once
//! several answer a CQ at once, the operator need not remember whom they answered: the queue says
//! who waits, who is the partner, who was left and came back, who is logged and who went to
//! another station. WSJT-X keeps no such queue outside a Fox's, nor do WSJT-Z and JTDX. The
//! automaton takes the callers in its order ([`QsoStateMachine::queue_key`]).

use std::cmp::Reverse;

use super::*;

/// How many periods a station stays in the queue after it was last heard: two minutes of FT8.
const KEPT: u64 = 8;

/// How many times in a row one message goes to a partner that does not answer while another
/// station calls us: then the partner waits its turn in the queue, and the other is answered.
pub(super) const REPEATS_WHILE_CALLED: u8 = 2;

/// What became of a station that called us.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    /// It calls us and waits its turn.
    Calling,
    /// The partner of the QSO under way.
    Working,
    /// Its QSO was left before it was logged, and it has not called us since.
    Postponed,
    /// Its QSO was left, and it called us again since: with an R-report only our RR73 is missing.
    Back,
    /// Its QSO is logged.
    Logged,
    /// It calls another station now. Many call several stations by turns and answer whichever
    /// answers them first: until it is [`Caller::tried`], it is called once in its turn.
    Gone,
}

/// A station that called us.
#[derive(Clone, Debug, PartialEq)]
pub struct Caller {
    pub call: String,
    /// Its latest message to us, and the period it came in.
    pub heard: Heard,
    pub last: u64,
    /// The period it first called us in.
    pub first: u64,
    pub standing: Standing,
    /// The partner's: how many times in a row our latest message went to it.
    pub repeats: u8,
    /// Periods from its first call to the latest period heard.
    pub waited: u64,
    /// It was called after it went to another station, and has not called us since.
    pub tried: bool,
}

impl Caller {
    /// Its latest message to us is an R-report: it has our report, and lacks only our RR73.
    pub fn roger(&self) -> bool {
        matches!(
            &self.heard.message,
            Message::To {
                exchange: Exchange::RogerReport(_),
                ..
            }
        )
    }
}

impl Caller {
    /// Gone to another station and not called since: the automaton calls it once in its turn
    /// (`QsoStateMachine::gone_once`).
    pub fn once(&self) -> bool {
        self.standing == Standing::Gone && !self.tried
    }
}

impl QsoStateMachine {
    /// The queue in the order the automaton takes it: the partner, those it answers next
    /// (`Self::queue_key`), the gone it calls once among them, those it does not answer by
    /// itself (`Self::answerable`), then the postponed, the logged and the gone it called, the
    /// latest heard first.
    pub fn callers(&self) -> Vec<Caller> {
        let mut list: Vec<Caller> = self
            .callers
            .iter()
            .cloned()
            .map(|mut c| {
                if let Some(p) = &self.partner
                    && same_station(&p.call, &c.call)
                    && c.standing != Standing::Logged
                {
                    c.standing = Standing::Working;
                    c.repeats = p.repeats;
                }
                c.waited = self.heard_period.unwrap_or(c.last).saturating_sub(c.first);
                c
            })
            .collect();
        list.sort_by_key(|c| {
            let rank = match c.standing {
                Standing::Working => 0,
                Standing::Calling | Standing::Back if self.answerable(&c.heard) => 1,
                Standing::Gone if c.once() && self.answerable(&c.heard) => 1,
                Standing::Calling | Standing::Back => 2,
                Standing::Postponed => 3,
                Standing::Logged => 4,
                Standing::Gone => 5,
            };
            (rank, Reverse(self.queue_key(&c.heard)), Reverse(c.last))
        });
        list
    }

    /// Whether the automaton answers this decode by itself: a call or a report to us from one not
    /// left at the attempt limit, or the R-report of one whose QSO was left after our report went
    /// out. None the filter hides or the ignore list names, none most likely sent by nobody
    /// ([`Marks::held`]): the operator can still work such a station by hand.
    pub(super) fn answerable(&self, h: &Heard) -> bool {
        let Message::To { to, from, exchange } = &h.message else {
            return false;
        };
        let takes = match exchange {
            Exchange::Call(_) | Exchange::Report(_) => !self.left(from),
            Exchange::RogerReport(_) => self.reported(from),
            _ => false,
        };
        takes
            && self.is_me(to)
            && !self.is_me(from)
            && !h.marks.hidden
            && !h.marks.ignored
            && !h.marks.filtered
            && !h.marks.held
    }

    /// The calls the automaton answers by itself, each with the period it was heard in: those of
    /// the latest period, and the latest call of one heard a round before (in the period before
    /// that, its own) and not since. Such a station waits for an answer that has not come, as we
    /// were finishing with another or decoded it only once our next message was on the air, and
    /// a weak one is not always decoded again: looking at the latest period alone, the automaton
    /// called CQ over one (2026-12-18, live). A call two rounds old is not answered.
    pub(super) fn calling(&self) -> impl Iterator<Item = (&Heard, u64)> {
        let latest = self.heard_period.unwrap_or_default();
        let fresh = self
            .heard
            .iter()
            .filter(move |h| self.answerable(h))
            .map(move |h| (h, latest));
        let waiting = self
            .callers
            .iter()
            .filter(move |c| {
                matches!(c.standing, Standing::Calling | Standing::Back)
                    && c.last + 2 == latest
                    && self.answerable(&c.heard)
            })
            .map(|c| (&c.heard, c.last));
        fresh.chain(waiting)
    }

    /// The stations gone to another that the automaton calls once, each with the period its
    /// latest call to us came in. Many call several stations by turns and answer whichever answers
    /// first: on 2026-12-18 three such stations answered the operator, one of them at the third
    /// call while it went on calling another (the owner: "call at least once the one we took for
    /// gone").
    pub(super) fn gone_once(&self) -> impl Iterator<Item = (&Heard, u64)> {
        self.callers
            .iter()
            .filter(|c| c.once() && self.answerable(&c.heard))
            .map(|c| (&c.heard, c.last))
    }

    /// Whether the partner went to another station before we called it: with another station
    /// calling us, it has one call, and then waits as gone.
    pub(super) fn partner_gone(&self) -> bool {
        self.partner.as_ref().is_some_and(|p| {
            self.callers
                .iter()
                .any(|c| same_station(&c.call, &p.call) && c.standing == Standing::Gone)
        })
    }

    /// The order of the queue, highest first (the owner's decision, 2026-12-18): one back with its
    /// R-report, as our RR73 ends its QSO; then a new country; then the stronger; of equals, the
    /// one that called first.
    pub(super) fn queue_key(&self, h: &Heard) -> (bool, bool, i32, Reverse<u64>) {
        let roger = matches!(
            &h.message,
            Message::To {
                exchange: Exchange::RogerReport(_),
                ..
            }
        );
        let first = self
            .callers
            .iter()
            .find(|c| same_station(&c.call, h.message.from()))
            .map_or(u64::MAX, |c| c.first);
        (roger, h.marks.new_entity, h.snr, Reverse(first))
    }

    /// One whose QSO was left after our report went out to it.
    fn reported(&self, call: &str) -> bool {
        self.left
            .iter()
            .any(|p| same_station(&p.call, call) && p.rst_sent.is_some())
    }

    /// The queue takes in a period's decodes: who calls us, and who of it calls another now. A
    /// station of an excluded country never joins it (rule 13), nor one the filter hides, the
    /// ignore list names or WSJT-Z's filtering leaves out (which it does to one that calls us
    /// only with "Apply filtering to stations calling us").
    pub(super) fn note_callers(&mut self, period: u64, heard: &[Heard]) {
        for h in heard {
            if h.marks.excluded || h.marks.hidden || h.marks.ignored || h.marks.filtered {
                continue;
            }
            let Message::To { to, from, exchange } = &h.message else {
                continue;
            };
            if self.is_me(from) {
                continue;
            }
            let known = self
                .callers
                .iter()
                .position(|c| same_station(&c.call, from));
            if !self.is_me(to) {
                if let Some(i) = known
                    && matches!(
                        self.callers[i].standing,
                        Standing::Calling | Standing::Postponed | Standing::Back
                    )
                {
                    self.callers[i].standing = Standing::Gone;
                }
                continue;
            }
            if !matches!(
                exchange,
                Exchange::Call(_) | Exchange::Report(_) | Exchange::RogerReport(_)
            ) {
                continue;
            }
            match known {
                Some(i) => {
                    let c = &mut self.callers[i];
                    if period >= c.last {
                        c.heard = h.clone();
                        c.last = period;
                        c.tried = false;
                    }
                    c.standing = match c.standing {
                        Standing::Gone => Standing::Calling,
                        Standing::Postponed => Standing::Back,
                        s => s,
                    };
                }
                None => self.callers.push(Caller {
                    call: from.clone(),
                    heard: h.clone(),
                    last: period,
                    first: period,
                    standing: Standing::Calling,
                    repeats: 0,
                    waited: 0,
                    tried: false,
                }),
            }
        }
        self.callers.retain(|c| c.last + KEPT >= period);
    }

    /// The operator's lists changed under the stations that wait: those `gone` names are
    /// forgotten, in the queue and among the latest period's decodes, as stations that never
    /// called. Both keep the marks a decode came with, and the automaton would answer a call
    /// heard a moment before its country was excluded (rule 13); the engine, which has the
    /// lists, says whom they take out now. A station of the queue is asked about by both of its
    /// callsigns: the one it first called with, which the queue shows, and the one it was last
    /// heard with, which the automaton would answer (`DL/SP9XYZ` after `SP9XYZ`). The partner
    /// stays: ending a QSO is the engine's.
    pub fn forget(&mut self, gone: impl Fn(&str) -> bool) {
        let partner = self.partner.as_ref().map(|p| p.call.as_str());
        let stays = |call: &str| partner.is_some_and(|p| same_station(p, call)) || !gone(call);
        self.callers
            .retain(|c| stays(&c.call) && stays(c.heard.message.from()));
        self.heard.retain(|h| stays(h.message.from()));
    }

    /// Its QSO was left before it was logged: it waits its turn, unless it went to another.
    pub(super) fn postpone(&mut self, call: &str) {
        if let Some(c) = self
            .callers
            .iter_mut()
            .find(|c| same_station(&c.call, call))
            && matches!(c.standing, Standing::Calling | Standing::Back)
        {
            c.standing = Standing::Postponed;
        }
    }

    /// The station is called after it went to another: it is not called by itself again until it
    /// calls us.
    pub(super) fn try_gone(&mut self, call: &str) {
        if let Some(c) = self
            .callers
            .iter_mut()
            .find(|c| same_station(&c.call, call))
            && c.standing == Standing::Gone
        {
            c.tried = true;
        }
    }

    /// Its QSO is logged.
    pub(super) fn logged_caller(&mut self, call: &str) {
        if let Some(c) = self
            .callers
            .iter_mut()
            .find(|c| same_station(&c.call, call))
        {
            c.standing = Standing::Logged;
        }
    }

    /// "Next" or a double-click in the queue: the station is worked from its latest message to
    /// us, as a double-click on that decode works it ([`Command::Call`]).
    pub(super) fn call_caller(&mut self, call: &str, out: &mut Vec<Action>) {
        let Some(c) = self.callers.iter().find(|c| same_station(&c.call, call)) else {
            return;
        };
        let (heard, period) = (Box::new(c.heard.clone()), c.last);
        self.command(Command::Call { heard, period }, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, snr: i32) -> Heard {
        Heard {
            message: Message::parse(text).unwrap(),
            snr,
            marks: Marks::default(),
        }
    }

    /// Manual mode with transmitting allowed, as the operator has it after a CQ.
    fn allowed() -> QsoStateMachine {
        let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
        m.handle(Event::Operator(Command::EnableTx));
        m
    }

    fn decodes(m: &mut QsoStateMachine, period: u64, heard: Vec<Heard>) {
        m.handle(Event::Decodes {
            period,
            heard,
            under_way: None,
        });
    }

    /// What goes out in `period`, if anything.
    fn slot(m: &mut QsoStateMachine, period: u64) -> Option<String> {
        let actions = m.handle(Event::Slot { period });
        actions.into_iter().find_map(|a| match a {
            Action::Transmit { text, .. } => Some(text),
            _ => None,
        })
    }

    fn standings(m: &QsoStateMachine) -> Vec<(String, Standing)> {
        m.callers()
            .into_iter()
            .map(|c| (c.call, c.standing))
            .collect()
    }

    fn owned(list: &[(&str, Standing)]) -> Vec<(String, Standing)> {
        list.iter().map(|&(c, s)| (c.to_string(), s)).collect()
    }

    #[test]
    fn the_stronger_caller_is_answered_first_and_the_rest_wait_in_order() {
        let mut m = allowed();
        let calls = vec![
            heard("K1ABC DL1ABC JO62", -15),
            heard("K1ABC SP9XYZ KO09", -5),
            heard("K1ABC G4ABC IO91", -10),
        ];
        decodes(&mut m, 1, calls);
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        let want = [
            ("SP9XYZ", Standing::Working),
            ("G4ABC", Standing::Calling),
            ("DL1ABC", Standing::Calling),
        ];
        assert_eq!(standings(&m), owned(&want));
    }

    #[test]
    fn a_new_country_goes_before_a_stronger_signal() {
        let mut m = allowed();
        let mut new = heard("K1ABC VK2XY QF56", -18);
        new.marks.new_entity = true;
        decodes(&mut m, 1, vec![heard("K1ABC SP9XYZ KO09", -5), new]);
        assert_eq!(slot(&mut m, 2).as_deref(), Some("VK2XY K1ABC -18"));
    }

    /// Two repeats to a partner that does not answer while another calls, and the other gets its
    /// answer, with transmitting still allowed; the partner comes back with its R-report and gets
    /// our RR73 in the first period the other sent nothing new in, its QSO logged with the report
    /// that went out to it before; the QSO under way goes on where it was.
    #[test]
    fn a_silent_partner_waits_its_turn_and_comes_back_for_its_rr73() {
        let mut m = allowed();
        let dl = |snr| heard("K1ABC DL1ABC JO62", snr);
        decodes(&mut m, 1, vec![heard("K1ABC SP9XYZ KO09", -5), dl(-15)]);
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(&mut m, 3, vec![dl(-15)]);
        assert_eq!(slot(&mut m, 3), None);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(&mut m, 5, vec![dl(-14)]);
        assert_eq!(slot(&mut m, 5), None);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("DL1ABC K1ABC -14"));
        assert!(m.tx_enabled());
        let want = [
            ("DL1ABC", Standing::Working),
            ("SP9XYZ", Standing::Postponed),
        ];
        assert_eq!(standings(&m), owned(&want));

        let back = || heard("K1ABC SP9XYZ R-07", -6);
        decodes(&mut m, 7, vec![back()]);
        assert_eq!(standings(&m)[1], ("SP9XYZ".to_string(), Standing::Back));
        assert_eq!(slot(&mut m, 7), None);
        let actions = m.handle(Event::Slot { period: 8 });
        let rr73 = Action::Transmit {
            period: 8,
            text: "SP9XYZ K1ABC RR73".into(),
        };
        assert!(actions.contains(&rr73), "{actions:?}");
        let log = actions.iter().find_map(|a| match a {
            Action::Log(c) => Some((c.call.clone(), c.rst_sent.clone(), c.rst_rcvd.clone())),
            _ => None,
        });
        assert_eq!(log, Some(("SP9XYZ".into(), "-05".into(), "-07".into())));
        let want = [("DL1ABC", Standing::Working), ("SP9XYZ", Standing::Logged)];
        assert_eq!(standings(&m), owned(&want));
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("DL1ABC"));
        decodes(&mut m, 9, vec![]);
        assert_eq!(slot(&mut m, 10).as_deref(), Some("DL1ABC K1ABC -14"));
        decodes(&mut m, 11, vec![heard("K1ABC DL1ABC R-12", -14)]);
        assert_eq!(slot(&mut m, 12).as_deref(), Some("DL1ABC K1ABC RR73"));
    }

    /// The partner answers in the period the returned station sends its R-report again: the QSO
    /// under way is answered, and the returned station is made ready after it, in manual mode for
    /// the operator to allow.
    #[test]
    fn a_returned_station_waits_while_the_partner_answers() {
        let mut m = allowed();
        let dl = |text, snr| heard(text, snr);
        decodes(
            &mut m,
            1,
            vec![heard("K1ABC SP9XYZ KO09", -5), dl("K1ABC DL1ABC JO62", -15)],
        );
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(&mut m, 3, vec![dl("K1ABC DL1ABC JO62", -15)]);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(&mut m, 5, vec![dl("K1ABC DL1ABC JO62", -14)]);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("DL1ABC K1ABC -14"));
        decodes(
            &mut m,
            7,
            vec![heard("K1ABC SP9XYZ R-07", -6), dl("K1ABC DL1ABC R-11", -14)],
        );
        assert_eq!(slot(&mut m, 8).as_deref(), Some("DL1ABC K1ABC RR73"));
        decodes(&mut m, 9, vec![heard("K1ABC SP9XYZ R-07", -6)]);
        assert_eq!(slot(&mut m, 10), None);
        assert!(!m.tx_enabled());
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("SP9XYZ"));
        assert_eq!(m.next(), Tx::Tx4);
        m.handle(Event::Operator(Command::EnableTx));
        decodes(&mut m, 11, vec![]);
        let actions = m.handle(Event::Slot { period: 12 });
        let rr73 = Action::Transmit {
            period: 12,
            text: "SP9XYZ K1ABC RR73".into(),
        };
        assert!(actions.contains(&rr73), "{actions:?}");
        assert!(actions.iter().any(|a| matches!(a, Action::Log(_))));
    }

    /// Gone to another station, the stronger of two is called once in its turn, before the
    /// weaker that calls us now; with no answer it waits as gone and called, and the other is
    /// answered; it is called again only once it calls us again.
    #[test]
    fn one_gone_to_another_is_called_once_in_its_turn() {
        let mut m = allowed();
        decodes(&mut m, 1, vec![heard("K1ABC TA2ED KM57", -13)]);
        let pd = || heard("K1ABC PD2HVT JO21", -23);
        decodes(&mut m, 3, vec![heard("9A2AJ TA2ED KM57", -16), pd()]);
        let want = [("TA2ED", Standing::Gone), ("PD2HVT", Standing::Calling)];
        assert_eq!(standings(&m), owned(&want));
        assert!(m.callers()[0].once());
        assert_eq!(slot(&mut m, 4).as_deref(), Some("TA2ED K1ABC -13"));
        decodes(&mut m, 5, vec![heard("9A2AJ TA2ED KM57", -16), pd()]);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("PD2HVT K1ABC -23"));
        let queue = m.callers();
        assert_eq!(
            (queue[1].call.as_str(), queue[1].standing, queue[1].tried),
            ("TA2ED", Standing::Gone, true)
        );
        decodes(&mut m, 7, vec![]);
        decodes(&mut m, 9, vec![heard("K1ABC TA2ED KM57", -12)]);
        assert_eq!(m.callers()[1].standing, Standing::Calling);
        assert!(!m.callers()[1].tried);
    }

    /// Gone to another station and the only one there: it is called as any other, and it answers,
    /// as one did on 2026-12-18 at the third call while it went on calling another.
    #[test]
    fn one_gone_to_another_answers_and_is_logged() {
        let mut m = allowed();
        decodes(&mut m, 1, vec![heard("K1ABC DO7TTR JN58", -19)]);
        decodes(&mut m, 3, vec![heard("IK7XNF DO7TTR JN58", -21)]);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("DO7TTR K1ABC -19"));
        decodes(&mut m, 5, vec![heard("IK7XNF DO7TTR JN58", -15)]);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("DO7TTR K1ABC -19"));
        decodes(&mut m, 7, vec![heard("K1ABC DO7TTR R+01", -25)]);
        assert_eq!(slot(&mut m, 8).as_deref(), Some("DO7TTR K1ABC RR73"));
        assert_eq!(standings(&m), owned(&[("DO7TTR", Standing::Logged)]));
    }

    /// Manual mode: once a QSO is over, the next station calling is made ready as "Next" would,
    /// and nothing goes out until the operator allows it (rule 5).
    #[test]
    fn manual_mode_makes_the_next_caller_ready() {
        let mut m = allowed();
        let dl = || heard("K1ABC DL1ABC JO62", -14);
        decodes(&mut m, 1, vec![heard("K1ABC SP9XYZ KO09", -5), dl()]);
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(&mut m, 3, vec![heard("K1ABC SP9XYZ R-07", -5), dl()]);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("SP9XYZ K1ABC RR73"));
        decodes(&mut m, 5, vec![heard("K1ABC SP9XYZ 73", -5), dl()]);
        assert_eq!(slot(&mut m, 6), None);
        assert!(!m.tx_enabled());
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("DL1ABC"));
        assert_eq!(m.next(), Tx::Tx2);
        m.handle(Event::Operator(Command::EnableTx));
        decodes(&mut m, 7, vec![dl()]);
        assert_eq!(slot(&mut m, 8).as_deref(), Some("DL1ABC K1ABC -14"));
    }

    #[test]
    fn a_caller_that_calls_another_is_gone_until_it_calls_again() {
        let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
        decodes(&mut m, 1, vec![heard("K1ABC SP9XYZ KO09", -5)]);
        decodes(&mut m, 3, vec![heard("W1AW SP9XYZ KO09", -6)]);
        assert_eq!(standings(&m), owned(&[("SP9XYZ", Standing::Gone)]));
        decodes(&mut m, 5, vec![heard("K1ABC SP9XYZ KO09", -6)]);
        assert_eq!(standings(&m), owned(&[("SP9XYZ", Standing::Calling)]));
        decodes(&mut m, 5 + KEPT + 1, vec![]);
        assert!(m.callers().is_empty());
    }

    #[test]
    fn next_works_the_first_in_the_queue_as_a_double_click_on_its_decode() {
        let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
        let calls = vec![
            heard("K1ABC DL1ABC JO62", -15),
            heard("K1ABC SP9XYZ KO09", -5),
        ];
        decodes(&mut m, 1, calls);
        let first = m.callers()[0].call.clone();
        m.handle(Event::Operator(Command::Caller(first)));
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("SP9XYZ"));
        assert!(!m.tx_enabled());
        m.handle(Event::Operator(Command::Caller("W1AW".into())));
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("SP9XYZ"));
    }

    #[test]
    fn an_excluded_station_never_joins_the_queue() {
        let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
        let mut x = heard("K1ABC SP9XYZ KO09", -5);
        x.marks.excluded = true;
        decodes(&mut m, 1, vec![x]);
        assert!(m.callers().is_empty());
    }

    /// Nor does one the filter hides, the ignore list names or WSJT-Z's filtering leaves out,
    /// each of them by that alone.
    #[test]
    fn a_hidden_an_ignored_and_a_filtered_station_never_join_the_queue() {
        let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
        let mut hidden = heard("K1ABC SP9XYZ KO09", -5);
        hidden.marks.hidden = true;
        let mut ignored = heard("K1ABC DL1ABC JO62", -5);
        ignored.marks.ignored = true;
        let mut filtered = heard("K1ABC W9XYZ EN52", -5);
        filtered.marks.filtered = true;
        decodes(&mut m, 1, vec![hidden, ignored, filtered]);
        assert!(m.callers().is_empty());
    }

    /// The lists changed under the stations that wait (`QsoStateMachine::forget`): one they take
    /// out is gone from the queue, and the call it sent in the latest period is not answered.
    /// The partner stays, whatever is said of it.
    #[test]
    fn a_station_the_lists_take_out_is_forgotten_and_the_partner_stays() {
        let mut m = allowed();
        let calls = vec![
            heard("K1ABC SP9XYZ KO09", -5),
            heard("K1ABC DL1ABC JO62", -15),
        ];
        decodes(&mut m, 1, calls);
        // The stronger would be answered first.
        m.forget(|call| call == "SP9XYZ");
        assert_eq!(standings(&m), owned(&[("DL1ABC", Standing::Calling)]));
        assert_eq!(slot(&mut m, 2).as_deref(), Some("DL1ABC K1ABC -15"));
        m.forget(|_| true);
        assert_eq!(standings(&m), owned(&[("DL1ABC", Standing::Working)]));
        assert_eq!(m.partner().map(|p| p.call.as_str()), Some("DL1ABC"));
    }

    /// A station in the queue goes by the callsign it first called with, and the automaton
    /// answers what it sent last: the lists are asked about both. One that called as `SP9XYZ`
    /// and then from Germany is forgotten when they take `DL/SP9XYZ` out, and so is one that
    /// called from Germany first.
    #[test]
    fn a_station_is_forgotten_by_the_callsign_it_was_last_heard_with() {
        for calls in [
            ["K1ABC SP9XYZ KO09", "<K1ABC> DL/SP9XYZ"],
            ["<K1ABC> DL/SP9XYZ", "K1ABC SP9XYZ KO09"],
        ] {
            let mut m = QsoStateMachine::new(Settings::new("K1ABC", None));
            decodes(&mut m, 1, vec![heard(calls[0], -5)]);
            decodes(&mut m, 3, vec![heard(calls[1], -5)]);
            assert_eq!(m.callers().len(), 1, "one station: {calls:?}");
            m.forget(|call| call == "DL/SP9XYZ");
            assert!(m.callers().is_empty(), "{calls:?}");
        }
    }

    /// "Auto Queue": the queue is worked through with the permission kept, and with nobody
    /// calling the permission goes; no CQ goes out of its own.
    #[test]
    fn auto_queue_works_the_queue_through_and_stops_with_nobody_calling() {
        let mut settings = Settings::new("K1ABC", None);
        settings.automation = Automation::AutoQueue;
        let mut m = QsoStateMachine::new(settings);
        m.handle(Event::Operator(Command::EnableTx));
        let dl = |text| heard(text, -14);
        decodes(
            &mut m,
            1,
            vec![heard("K1ABC SP9XYZ KO09", -5), dl("K1ABC DL1ABC JO62")],
        );
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        decodes(
            &mut m,
            3,
            vec![heard("K1ABC SP9XYZ R-07", -5), dl("K1ABC DL1ABC JO62")],
        );
        assert_eq!(slot(&mut m, 3), None);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("SP9XYZ K1ABC RR73"));
        decodes(&mut m, 5, vec![dl("K1ABC DL1ABC JO62")]);
        assert_eq!(slot(&mut m, 5), None);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("DL1ABC K1ABC -14"));
        assert!(m.tx_enabled());
        decodes(&mut m, 7, vec![dl("K1ABC DL1ABC R-12")]);
        assert_eq!(slot(&mut m, 7), None);
        assert_eq!(slot(&mut m, 8).as_deref(), Some("DL1ABC K1ABC RR73"));
        decodes(&mut m, 9, vec![]);
        assert_eq!(slot(&mut m, 9), None);
        assert_eq!(slot(&mut m, 10), None);
        assert!(!m.tx_enabled());
    }

    /// The queue is who calls us, whatever the mode: a mode ticked in the middle of a pile-up
    /// keeps it as it stands, with its waits and marks.
    #[test]
    fn a_mode_ticked_in_a_pile_up_keeps_the_queue() {
        let mut m = allowed();
        decodes(
            &mut m,
            1,
            vec![
                heard("K1ABC SP9XYZ KO09", -5),
                heard("K1ABC DL1ABC JO62", -14),
            ],
        );
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC -05"));
        let queue = m.callers();
        assert_eq!(queue.len(), 2);
        m.handle(Event::Operator(Command::Automation(Automation::AutoQueue)));
        assert_eq!(m.callers(), queue);
    }

    /// A station that called while we finished with another, or that was decoded only once our
    /// next message was on the air, waits for its answer a round later, decoded again or not:
    /// live, a weak report found in the background wave of the period our partner sent RR73 in
    /// was lost to CQ. A call two rounds old is not answered.
    #[test]
    fn a_caller_of_the_round_before_is_answered_though_not_heard_again() {
        let mut settings = Settings::new("K1ABC", None);
        settings.automation = Automation::AutoCq;
        let mut m = QsoStateMachine::new(settings.clone());
        m.handle(Event::Operator(Command::EnableTx));
        decodes(&mut m, 1, vec![heard("K1ABC SP9XYZ -05", -5)]);
        assert_eq!(slot(&mut m, 2).as_deref(), Some("SP9XYZ K1ABC R-05"));
        decodes(&mut m, 3, vec![heard("K1ABC SP9XYZ RR73", -5)]);
        assert_eq!(slot(&mut m, 4).as_deref(), Some("SP9XYZ K1ABC 73"));
        // The weak report of period 3, found after the 73 went out, and not heard in period 5.
        decodes(&mut m, 3, vec![heard("K1ABC JA1XYZ -15", -25)]);
        decodes(&mut m, 5, vec![]);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("JA1XYZ K1ABC R-25"));

        let mut m = QsoStateMachine::new(settings);
        m.handle(Event::Operator(Command::TxFirst(true)));
        decodes(&mut m, 1, vec![heard("K1ABC JA1XYZ -15", -25)]);
        decodes(&mut m, 3, vec![]);
        m.handle(Event::Operator(Command::EnableTx));
        decodes(&mut m, 5, vec![]);
        assert_eq!(slot(&mut m, 6).as_deref(), Some("CQ K1ABC"));
    }
}
