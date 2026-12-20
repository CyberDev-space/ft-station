// SPDX-License-Identifier: GPL-3.0-only
//! The two phases on recordings from the air: what each wave holds, what stopping the background
//! phase leaves behind, and that the number of threads changes nothing.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use fts_decode::{Decode, FastDepth, Ft4Session, Ft8Session, Preset, Wave, unlimited};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/ft8/ft8_lib/");

/// Two consecutive periods of one receiver on a busy band.
const FIRST: &str = "20m_busy/test_01";
const SECOND: &str = "20m_busy/test_02";

fn load(file: &str) -> Vec<i16> {
    let path = format!("{DIR}{file}.wav");
    hound::WavReader::open(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// A session whose fast phase is the shallowest, so that the background phase runs both of its
/// units.
fn quick_session() -> Ft8Session {
    let mut session = Ft8Session::new();
    session.set_fast_depth(FastDepth::Quick);
    session
}

/// A decode with its hashed callsign, if any, reduced to `<>`. Whether a hash is shown as
/// `<...>` or as the callsign depends on what the session has heard before, and a background
/// phase that was stopped has heard less.
fn plain(mut d: Decode) -> Decode {
    if let (Some(a), Some(b)) = (d.text.find('<'), d.text.find('>')) {
        d.text.replace_range(a + 1..b, "");
    }
    d
}

fn plain_all(decodes: Vec<Decode>) -> Vec<Decode> {
    decodes.into_iter().map(plain).collect()
}

#[test]
fn the_background_adds_to_the_fast_wave_and_repeats_nothing() {
    let audio = load(FIRST);
    let mut session = quick_session();
    let fast = session.decode_fast(0, &audio, &unlimited);
    let mut background = Vec::new();
    assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));

    assert!(fast.len() >= 20, "fast wave: {}", fast.len());
    assert!(fast.iter().all(|d| d.wave == Wave::Fast));
    assert!(!background.is_empty(), "the background found nothing more");
    assert!(background.iter().all(|d| d.wave == Wave::Background));

    let mut texts: Vec<String> = fast
        .into_iter()
        .chain(background)
        .map(|d| plain(d).text)
        .collect();
    let all = texts.len();
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), all, "a message came twice");

    // Nothing is left for a second call.
    assert!(session.decode_background(&unlimited, &mut |d| panic!("again: {d:?}")));
}

#[test]
fn the_background_wave_goes_through_a_channel_from_another_thread() {
    let audio = load(FIRST);
    let mut session = quick_session();
    let fast = session.decode_fast(0, &audio, &unlimited);

    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        session.decode_background(&unlimited, &mut |d| sender.send(d).unwrap())
    });
    // The channel closes when the phase returns and drops its sender.
    let background: Vec<Decode> = receiver.iter().collect();
    assert!(worker.join().unwrap());

    assert!(!background.is_empty());
    assert!(background.iter().all(|d| d.wave == Wave::Background));
    assert!(
        background
            .iter()
            .all(|d| fast.iter().all(|f| f.text != d.text))
    );
}

#[test]
fn the_fast_depth_moves_messages_between_the_waves_not_out_of_the_period() {
    let audio = load(FIRST);
    let mut totals = Vec::new();
    let mut fasts = Vec::new();
    for depth in [FastDepth::Quick, FastDepth::Normal, FastDepth::Deep] {
        let mut session = Ft8Session::new();
        session.set_fast_depth(depth);
        let decodes = session.decode(0, &audio);
        fasts.push(decodes.iter().filter(|d| d.wave == Wave::Fast).count());
        totals.push(decodes.len());
    }
    assert!(
        // Quick and Normal find as many on this recording since a decode is subtracted where its
        // waveform fits.
        fasts[0] <= fasts[1] && fasts[1] <= fasts[2] && fasts[0] < fasts[2],
        "fast waves: {fasts:?}"
    );
    let (least, most) = (totals.iter().min().unwrap(), totals.iter().max().unwrap());
    assert!(most - least <= 2, "totals: {totals:?}");
}

#[test]
fn a_fast_phase_cut_short_leaves_the_rest_to_the_background() {
    let audio = load(FIRST);

    // Not cut: the fast wave at full depth, and how many times the phase asks whether to go on.
    let asked = AtomicUsize::new(0);
    let counting = || {
        asked.fetch_add(1, Ordering::Relaxed);
        true
    };
    let whole: Vec<String> = Ft8Session::new()
        .decode_fast(0, &audio, &counting)
        .into_iter()
        .map(|d| plain(d).text)
        .collect();
    let questions = asked.load(Ordering::Relaxed);

    // Cut at a tenth of them, as a deadline would: here that is 17 messages of 29.
    let asked = AtomicUsize::new(0);
    let deadline = || asked.fetch_add(1, Ordering::Relaxed) < questions / 10;
    let mut session = Ft8Session::new();
    let fast: Vec<String> = session
        .decode_fast(0, &audio, &deadline)
        .into_iter()
        .map(|d| plain(d).text)
        .collect();
    assert!(!fast.is_empty(), "nothing before the cut");
    assert!(
        fast.len() < whole.len(),
        "{} of {}",
        fast.len(),
        whole.len()
    );
    for text in &fast {
        assert!(whole.contains(text), "{text} is new");
    }

    // The background makes up for it, and repeats nothing.
    let mut background = Vec::new();
    assert!(session.decode_background(&unlimited, &mut |d| background.push(plain(d).text)));
    for text in &whole {
        assert!(
            fast.contains(text) != background.contains(text),
            "{text}: in neither wave or in both"
        );
    }
}

#[test]
fn stopping_the_background_leaves_the_session_whole() {
    let (first, second) = (load(FIRST), load(SECOND));

    // Never stopped. How many times the background asks whether to go on says where it can be
    // stopped.
    let mut session = quick_session();
    let mut whole_first = session.decode_fast(0, &first, &unlimited);
    let asked = AtomicUsize::new(0);
    let counting = || {
        asked.fetch_add(1, Ordering::Relaxed);
        true
    };
    assert!(session.decode_background(&counting, &mut |d| whole_first.push(d)));
    let questions = asked.load(Ordering::Relaxed);
    assert!(questions > 100, "{questions} questions");
    let whole_first = plain_all(whole_first);
    let whole_second = plain_all(session.decode(1, &second));

    // Stopped before anything, at the first candidate, then across the full-depth decode, the
    // subtraction and the residual pass, down to the last candidate of all.
    let stops = [
        0,
        1,
        questions / 4,
        questions / 2,
        questions * 3 / 4,
        questions - 10,
        questions - 1,
    ];
    for polls in stops {
        let stop_after = |polls: usize| {
            let asked = AtomicUsize::new(0);
            move || asked.fetch_add(1, Ordering::Relaxed) < polls
        };

        let mut session = quick_session();
        let mut found = session.decode_fast(0, &first, &unlimited);
        let done = session.decode_background(&stop_after(polls), &mut |d| found.push(d));
        assert!(!done, "{polls} of {questions} questions did not stop it");
        for d in plain_all(found.clone()) {
            assert!(
                whole_first.contains(&d),
                "stopped after {polls}: {d:?} is new"
            );
        }

        // Going on from where it stopped ends with the same messages in the same order.
        assert!(session.decode_background(&unlimited, &mut |d| found.push(d)));
        assert_eq!(plain_all(found), whole_first, "resumed after {polls}");

        // A session stopped at the same place decodes the next period as if it had not been.
        let mut session = quick_session();
        session.decode_fast(0, &first, &unlimited);
        session.decode_background(&stop_after(polls), &mut |_| {});
        assert_eq!(
            plain_all(session.decode(1, &second)),
            whole_second,
            "the period after a stop at {polls}"
        );
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the test measures how long the decoder takes to stop"
)]
fn a_raised_flag_ends_the_background_long_before_it_is_done() {
    let audio = load(FIRST);

    // How long the whole of it takes here.
    let mut session = quick_session();
    session.decode_fast(0, &audio, &unlimited);
    let started = Instant::now();
    assert!(session.decode_background(&unlimited, &mut |_| {}));
    let whole = started.elapsed();

    let mut session = quick_session();
    session.decode_fast(0, &audio, &unlimited);
    let stop = AtomicBool::new(false);
    let (done, took) = std::thread::scope(|scope| {
        let worker = scope
            .spawn(|| session.decode_background(&|| !stop.load(Ordering::Relaxed), &mut |_| {}));
        std::thread::sleep(whole / 10);
        let raised = Instant::now();
        stop.store(true, Ordering::Relaxed);
        (worker.join().unwrap(), raised.elapsed())
    });
    assert!(!done, "the background was done in a tenth of its time");
    // What is not cut short is one candidate, or the search that comes before the first.
    assert!(
        took < whole / 4,
        "{took:?} to stop, of the {whole:?} the whole phase takes"
    );
}

#[test]
fn one_thread_and_many_give_the_same_decodes() {
    let files = [FIRST, "websdr_test6", "191111_110130"];
    let run = |threads: usize| -> Vec<Vec<Decode>> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                files
                    .iter()
                    .map(|f| {
                        let mut session = quick_session();
                        session.set_preset(Preset::MAXIMUM);
                        session.decode(0, &load(f))
                    })
                    .collect()
            })
    };
    let one = run(1);
    assert!(one.iter().all(|d| !d.is_empty()));
    for threads in [2, 7] {
        assert_eq!(run(threads), one, "{threads} threads");
    }
}

#[test]
fn what_is_left_is_decoded_again_when_there_is_more_to_subtract() {
    // The background finds nothing in this period: what the fast phase left is decoded once.
    let mut session = Ft8Session::new();
    let found = session.decode(0, &load(FIRST));
    assert!(found.iter().all(|d| d.wave == Wave::Fast), "{found:?}");
    assert_eq!(session.residual_decodes(), 1);

    // Three stations share 1560 Hz in these periods. In the third the fast phase decodes the
    // strongest, RA3TPE. The list of the cycle before, read once more in what is left, gives
    // DF2FE's call of 7Z1AL, the one it sent two periods earlier at that place (F4VTS's call of
    // YO8CQM, sent then at 1369 Hz, it gave too until a decode was subtracted where its
    // waveform fits); the search for the stations heard before finds
    // OK2BV, 2 s late. With those subtracted, what is left is decoded once more. Before the list
    // was read again, it was that decode that found DF2FE. ft8_lib's list of the recordings has
    // DF2FE and OK2BV there two periods later (`test_21.txt`).
    let mut session = Ft8Session::new();
    for period in [17, 18] {
        session.decode(period, &load(&format!("20m_busy/test_{period}")));
    }
    let before = session.residual_decodes();
    let background: Vec<String> = session
        .decode(19, &load("20m_busy/test_19"))
        .into_iter()
        .filter(|d| d.wave == Wave::Background)
        .map(|d| d.text)
        .collect();
    assert_eq!(background, ["7Z1AL DF2FE JO51", "JA1FWS OK2BV R-13"]);
    assert_eq!(session.residual_decodes() - before, 2);
}

/// Gaussian noise at about the level of a quiet receiver, the same for a given seed.
fn noise(samples: usize, mut seed: u64) -> Vec<i16> {
    let mut uniform = move || {
        // xorshift64*
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    };
    (0..samples)
        // The sum of twelve uniform numbers is close enough to normal.
        .map(|_| (((0..12).map(|_| uniform()).sum::<f32>() - 6.0) * 1000.0) as i16)
        .collect()
}

#[test]
fn noise_alone_decodes_to_nothing_in_any_preset() {
    for preset in [Preset::ECONOMY, Preset::RECOMMENDED, Preset::MAXIMUM] {
        for seed in 1..=3 {
            let mut ft8 = quick_session();
            ft8.set_preset(preset);
            let found = ft8.decode(0, &noise(180_000, seed));
            assert!(found.is_empty(), "FT8, {preset:?}, seed {seed}: {found:?}");

            let mut ft4 = Ft4Session::new();
            ft4.set_fast_depth(FastDepth::Quick);
            ft4.set_preset(preset);
            let found = ft4.decode(0, &noise(90_000, seed));
            assert!(found.is_empty(), "FT4, {preset:?}, seed {seed}: {found:?}");
        }
    }
}

#[test]
fn each_preset_adds_to_the_one_before() {
    let audio = load(FIRST);
    let texts = |preset: Preset| -> Vec<String> {
        let mut session = Ft8Session::new();
        session.set_preset(preset);
        session
            .decode(0, &audio)
            .into_iter()
            .map(|d| plain(d).text)
            .collect()
    };
    let (economy, recommended, maximum) = (
        texts(Preset::ECONOMY),
        texts(Preset::RECOMMENDED),
        texts(Preset::MAXIMUM),
    );
    // On this recording the residual adds nothing and the ensemble two messages.
    assert!(
        economy.len() <= recommended.len() && recommended.len() < maximum.len(),
        "{} {} {}",
        economy.len(),
        recommended.len(),
        maximum.len()
    );
    // What a lighter preset finds, a heavier one finds first, in the same order.
    assert_eq!(recommended[..economy.len()], economy[..]);
    assert_eq!(maximum[..recommended.len()], recommended[..]);
}
