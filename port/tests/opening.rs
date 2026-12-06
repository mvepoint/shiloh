//! Opening credits (H2430), the location-caption typewriter switch, and the Uber dossier.
//! The card text is never spelled out here: it is read from the player's own XfilesC.dll at run time.
use xf::front::credits::{card_frame, CREDIT_MUSIC_MS, FADE_MS};
use xf::front::dossier::{Change, Dossier};
use xf::front::ui::{caption_shown, video_text_shown};
use xf::world::action::{Action, ProcCall};
use xf::world::run::Runner;
use xf::world::{CreditRoll, Rules};

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn cards_share_the_music_and_fade() {
    let n = 27;
    let span = CREDIT_MUSIC_MS;
    assert!(card_frame(0, span, 0).is_none());
    assert!(card_frame(n, span, span).is_none());
    let first = card_frame(n, span, 0).unwrap();
    assert_eq!(first.index, 0);
    assert_eq!(first.alpha, 0.0);
    let faded = card_frame(n, span, FADE_MS).unwrap();
    assert_eq!(faded.index, 0);
    assert!((faded.alpha - 1.0).abs() < 0.001, "alpha {}", faded.alpha);
    let next = card_frame(n, span, span / n as u64 + 1).unwrap();
    assert_eq!(next.index, 1);
    let last = card_frame(n, span, span - 1).unwrap();
    assert_eq!(last.index, n - 1);
    // 27 cards over the track, none skipped and none past the end
    let mut seen = vec![0u32; n];
    let mut t = 0;
    while t < span {
        seen[card_frame(n, span, t).unwrap().index] += 1;
        t += 50;
    }
    assert!(seen.iter().all(|&c| c > 0));
}

#[test]
fn roll_does_not_restart() {
    let mut roll = CreditRoll::begin(1_000);
    roll.again();
    roll.again();
    assert_eq!(roll.at, 1_000);
    assert_eq!(roll.calls, 3);
}

#[test]
fn typewriter_switch_shows_the_whole_line() {
    let len = 38;
    assert_eq!(video_text_shown(len, 250), Some(3));
    assert_eq!(caption_shown(len, 250, true), Some(3));
    assert_eq!(caption_shown(len, 250, false), Some(len));
    assert_eq!(caption_shown(len, 0, false), None);
}

#[test]
fn dossier_round_trip_and_sampling() {
    let mut d = Dossier::default();
    d.sample(0, [Some(100), Some(100), Some(100)]);
    assert!(d.changes.is_empty(), "the first sample is the baseline");
    d.sample(5_000, [Some(98), Some(100), Some(103)]);
    assert_eq!(
        d.changes,
        vec![Change { at: 5_000, which: 0, from: 100, to: 98 }, Change { at: 5_000, which: 2, from: 100, to: 103 },]
    );
    let text = {
        let mut t = String::from("shiloh-dossier 1\n");
        t.push_str(&format!("cur {} {} {}\n", d.cur[0], d.cur[1], d.cur[2]));
        for c in &d.changes {
            t.push_str(&format!("{} {} {} {}\n", c.at, c.which, c.from, c.to));
        }
        t
    };
    assert_eq!(Dossier::parse(&text).unwrap(), d);
    assert!(Dossier::parse("nope").is_err());
}

/// With the game data: the real RollHdCredits action sets the flag once and a second execute does not move it.
#[test]
fn roll_hd_credits_is_idempotent_on_the_data() {
    let d = root().join("data/InstalledGame");
    if !d.join("XFiles.hdb").exists() {
        return;
    }
    let h = xf::hdb::Hdb::open(d.join("XFiles.hdb")).unwrap();
    let g = xf::hdb::Hdb::open(d.join("XFiles.gam")).unwrap();
    let mut id = None;
    if let Some(c) = h.class(0x41) {
        for &(aid, _) in &c.objects {
            let Some(a) = Action::load(&h, aid) else { continue };
            if a.kind() == 6 && ProcCall::parse(a.body()).is_some_and(|p| p.name == "RollHdCredits") {
                id = Some(aid);
                break;
            }
        }
    }
    let Some(id) = id else {
        eprintln!("skipping: no RollHdCredits action in this HDB");
        return;
    };
    let mut on = Runner::new(&h, &g, Rules::all());
    on.advance(4_000);
    on.w.execute(xf::world::Msg { action: id, trigger: 0 });
    on.w.execute(xf::world::Msg { action: id, trigger: 0 });
    let roll = on.w.credits_roll.clone().expect("the action starts the roll");
    assert_eq!(roll.at, 4_000);
    assert_eq!(roll.calls, 2);
    let mut off = Runner::new(&h, &g, Rules { h2430_opening_credits: false, ..Rules::all() });
    off.advance(4_000);
    off.w.execute(xf::world::Msg { action: id, trigger: 0 });
    assert!(off.w.credits_roll.is_none());
}
