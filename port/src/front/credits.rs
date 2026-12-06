//! Opening credits (H2430) and the log lines that let a player check them on their own discs.
//!
//! `RollHdCredits` only sets [`crate::world::CreditRoll`] (the core stays on the runner clock). This module
//! turns that flag into cards. The strings are resource ids 1–27 of `XfilesC.dll` (the German release's cards
//! are German; the English release's DLL has the English cards). No card text is built into the program.
//!
//! HYPOTHESIS on the look, not a trace: the cards are white, centred in the 600×240 view, one at a time, fading
//! in and out across the credit music. `FOCredit.mus` (AssetRef `0x13b94`) is 96.97 s on the German discs; the
//! span uses the decoded track when it is there, otherwise that length. A later `RollHdCredits` does not
//! restart the roll. The roll ends when the span ends, and a New Game / Load builds a fresh world so it ends
//! there too. It is not skipped on its own: the music and the cards run out together while the player keeps
//! playing. The constants below are the ones to retune once a frame of the original is to hand.
use super::text::{self, Face};
use super::{ui, Session, SCREEN_H, SCREEN_W, VIEW_X, VIEW_Y};
use crate::media::FRAME_H as MOVIE_H;
use crate::media::FRAME_W as MOVIE_W;

/// AssetRef of `FOCredit.mus` (`XS/80788.mus` on the German discs).
pub const CREDIT_MUSIC_ASSET: u32 = 0x13b94;
/// Length used when the track itself cannot be measured (96.97 s).
pub const CREDIT_MUSIC_MS: u64 = 96_970;
/// Fade in and fade out of one card. Each card's slot is `span / card count`; the fade is at most a quarter of that.
pub const FADE_MS: u64 = 400;
/// White. The original's ink is not in a trace; the caption beside it is white too (H308).
pub const CARD_COLOR: [u8; 3] = [255, 255, 255];
/// Where the block sits in the view, 0 = the view's top, 1 = its bottom.
pub const CARD_ANCHOR: f32 = 0.42;
/// How many string ids the roller asks `XfilesC.dll` for.
pub const CARD_IDS: u32 = 27;

/// One moment of the roller: which card, and its opacity 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardFrame {
    pub index: usize,
    pub alpha: f32,
}

/// Which card is showing `elapsed` ms after the roll started, over `span` ms and `n` cards.
/// None once the span has elapsed. The cards share the span evenly, including a remainder ms
/// that integer division would otherwise leave past the last card.
pub fn card_frame(n: usize, span: u64, elapsed: u64) -> Option<CardFrame> {
    if n == 0 || span == 0 || elapsed >= span {
        return None;
    }
    let index = ((elapsed * n as u64) / span) as usize;
    let index = index.min(n - 1);
    let start = index as u64 * span / n as u64;
    let end = if index + 1 == n { span } else { (index as u64 + 1) * span / n as u64 };
    let slot = end.saturating_sub(start).max(1);
    let local = elapsed.saturating_sub(start);
    let fade = FADE_MS.min(slot / 4).max(1);
    let alpha = if local < fade {
        local as f32 / fade as f32
    } else if local + fade >= slot {
        (slot - local) as f32 / fade as f32
    } else {
        1.0
    };
    Some(CardFrame { index, alpha: alpha.clamp(0.0, 1.0) })
}

/// An RGBA plate in picture pixels (straight alpha). The window scales it after the upscaler; headless
/// drawing blends it into the 640×480 frame.
#[derive(Clone, Debug)]
pub struct Plate {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub x: i32,
    pub y: i32,
}

/// What the front remembers about the roll between frames (not game state).
#[derive(Clone, Debug, Default)]
pub struct Watch {
    cards: Option<Vec<String>>,
    music_ms: Option<u64>,
    logged_card: Option<usize>,
    missing_logged: bool,
    layout_logged: bool,
    seen_calls: u32,
    seen_vt: u32,
    seen_view: Option<u32>,
    music_logged: Vec<u32>,
}

impl Watch {
    /// Log a `RollHdCredits` edge, a new location caption, and (when `trace`) every new view and media cue.
    pub fn after_tick(s: &mut Session, trace: bool) {
        let calls = s.r.w.credits_roll.as_ref().map(|r| r.calls).unwrap_or(0);
        if calls != s.opening.seen_calls {
            if let Some(r) = s.r.w.credits_roll.clone() {
                if s.opening.seen_calls == 0 {
                    eprintln!("xf: opening: RollHdCredits started at {} ms (runner clock)", r.at);
                } else {
                    eprintln!(
                        "xf: opening: RollHdCredits again at {} ms (call {}, the roll keeps its start at {} ms)",
                        s.now, r.calls, r.at
                    );
                }
            }
            s.opening.seen_calls = calls;
        }
        if let Some(vt) = s.r.w.video_text.clone() {
            if vt.serial != s.opening.seen_vt {
                s.opening.seen_vt = vt.serial;
                match crate::world::devices::asset_text(&s.r.w, vt.asset) {
                    Some(t) => eprintln!(
                        "xf: opening: StartVideoText asset {:#x} day {} time {} flag {} at {} ms: {t:?}",
                        vt.asset, vt.day, vt.time, vt.flag, vt.at
                    ),
                    None => eprintln!(
                        "xf: opening: StartVideoText asset {:#x} at {} ms, but its string did not resolve (XfilesT.dll id in the asset)",
                        vt.asset, vt.at
                    ),
                }
            }
        }
        if trace {
            if let Some(v) = s.r.w.view {
                if s.opening.seen_view != Some(v) {
                    s.opening.seen_view = Some(v);
                    eprintln!("xf: opening: view {v:#x} at {} ms", s.now);
                }
            }
        }
    }

    /// A media cue just started. Music cues are always logged (one line); `trace` logs every cue.
    pub fn on_media(s: &mut Session, asset: u32, trace: bool) {
        if s.opening.music_logged.contains(&asset) {
            return;
        }
        let Some(c) = s.clip(asset) else { return };
        let mus = c.ext().eq_ignore_ascii_case("mus") || asset == CREDIT_MUSIC_ASSET;
        if !mus && !trace {
            return;
        }
        s.opening.music_logged.push(asset);
        let name = c.file.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        eprintln!("xf: opening: {} {:#x} {name} at {} ms", if mus { "music" } else { "media" }, asset, s.now);
    }
}

fn cards_of(s: &mut Session) -> Vec<String> {
    if let Some(c) = &s.opening.cards {
        return c.clone();
    }
    let table = crate::pe::credit_dll_strings(&s.lib.dir);
    let missing: Vec<u32> = (1..=CARD_IDS).filter(|id| !table.contains_key(id)).collect();
    let cards: Vec<String> = (1..=CARD_IDS)
        .filter_map(|id| table.get(&id).map(|t| t.replace("\r\n", "\n").replace('\r', "\n")))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if !s.opening.missing_logged {
        s.opening.missing_logged = true;
        if table.is_empty() {
            eprintln!("xf: opening: XfilesC.dll not found next to the game data — no credit cards");
        } else if !missing.is_empty() {
            eprintln!("xf: opening: XfilesC.dll is missing string ids {missing:?} ({} cards loaded)", cards.len());
        } else {
            eprintln!("xf: opening: {} credit cards from XfilesC.dll ids 1–{CARD_IDS}", cards.len());
        }
    }
    s.opening.cards = Some(cards.clone());
    cards
}

fn span_ms(s: &mut Session) -> u64 {
    if let Some(ms) = s.opening.music_ms {
        return ms;
    }
    let ms = s.sound(CREDIT_MUSIC_ASSET).map(|pcm| pcm.frames() as u64 * 1000 / pcm.rate.max(1) as u64);
    let ms = ms.filter(|ms| (30_000..180_000).contains(ms)).unwrap_or(CREDIT_MUSIC_MS);
    eprintln!(
        "xf: opening: credit span {ms} ms ({})",
        if ms == CREDIT_MUSIC_MS {
            "built-in length of FOCredit.mus; the decoded track was not in that range"
        } else {
            "from the decoded FOCredit track"
        }
    );
    s.opening.music_ms = Some(ms);
    ms
}

struct Shown {
    lines: Vec<String>,
    alpha: f32,
    index: usize,
    n: usize,
}

fn shown(s: &mut Session) -> Option<Shown> {
    let roll = s.r.w.credits_roll.clone()?;
    if !s.r.w.rules.h2430_opening_credits {
        return None;
    }
    // a full-screen menu layout covers the movie; the clock is paused there too
    if s.r.w.layouts().iter().any(|l| ui::FULL_SCREEN_LAYOUTS.contains(&l.0)) {
        return None;
    }
    let cards = cards_of(s);
    let n = cards.len();
    let frame = card_frame(n, span_ms(s), s.now.saturating_sub(roll.at))?;
    let text = cards.get(frame.index)?.clone();
    if s.opening.logged_card != Some(frame.index) {
        s.opening.logged_card = Some(frame.index);
        let one = text.replace('\n', " / ");
        eprintln!(
            "xf: opening: card {}/{n} at {} ms ({} chars): {one}",
            frame.index + 1,
            s.now.saturating_sub(roll.at),
            one.chars().count()
        );
    }
    let lines: Vec<String> = text.split('\n').map(|l| l.trim_end().to_string()).collect();
    Some(Shown { lines, alpha: frame.alpha, index: frame.index, n })
}

fn face() -> Option<&'static Face> {
    text::arial16().or_else(text::arial12)
}

/// The card for this frame, or None when the roll is idle.
pub fn plate(s: &mut Session) -> Option<Plate> {
    let shown = shown(s)?;
    if shown.alpha <= 0.0 {
        return None;
    }
    let measure = |t: &str| face().map(|f| f.width(t)).unwrap_or(t.chars().count() as i32 * 8);
    let max_w = MOVIE_W as i32 - 24;
    let lines: Vec<String> = shown
        .lines
        .iter()
        .flat_map(|l| if l.is_empty() { vec![String::new()] } else { ui::wrap_words(l, max_w, measure) })
        .collect();
    let line_h = face().map(|f| f.ascent + 4).unwrap_or(14);
    let width = lines.iter().map(|l| measure(l)).max().unwrap_or(0).clamp(8, max_w);
    let height = line_h * lines.len() as i32;
    let x = VIEW_X as i32 + (MOVIE_W as i32 - width) / 2;
    let anchor = VIEW_Y as i32 + (MOVIE_H as f32 * CARD_ANCHOR) as i32;
    let y = (anchor - height / 2).clamp(VIEW_Y as i32, VIEW_Y as i32 + MOVIE_H as i32 - height);
    if !s.opening.layout_logged {
        s.opening.layout_logged = true;
        let font = if text::arial16().is_some() {
            "Arial 16"
        } else if text::arial12().is_some() {
            "Arial 12"
        } else {
            "bitmap fallback (install Arial for the real shapes, including umlauts)"
        };
        eprintln!(
            "xf: opening: cards at ({x},{y}) {width}x{height} in the view, {font}, white, fade {FADE_MS} ms, anchor {CARD_ANCHOR}"
        );
    }
    let (pw, ph) = (width as usize, height.max(line_h) as usize);
    let mut rgba = vec![0u8; pw * ph * 4];
    let a = (shown.alpha * 255.0).round() as u8;
    let outline_a = (shown.alpha * 220.0).round() as u8;
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let lw = measure(line);
        let lx = (width - lw) / 2;
        let ly = i as i32 * line_h;
        stamp_line(&mut rgba, pw as i32, lx, ly, line, [0, 0, 0], outline_a, true);
        stamp_line(&mut rgba, pw as i32, lx, ly, line, CARD_COLOR, a, false);
    }
    let _ = (shown.index, shown.n);
    Some(Plate { rgba, w: pw as u32, h: ph as u32, x, y })
}

fn stamp_line(img: &mut [u8], img_w: i32, x: i32, y: i32, line: &str, color: [u8; 3], alpha: u8, outline: bool) {
    let Some(f) = face() else {
        if !outline {
            super::font::stamp(img, img_w, x, y, line, color, alpha);
        }
        return;
    };
    if outline {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            f.stamp(img, img_w, x + dx, y + dy, line, color, alpha);
        }
    } else {
        f.stamp(img, img_w, x, y, line, color, alpha);
    }
}

/// Blend the current card into the 640×480 frame. The GL window leaves this to the overlay when
/// [`Session::sharp_overlay`] is set, so the glyphs are not softened by the scene upscaler.
pub fn paint(s: &mut Session, fb: &mut [u8]) {
    if s.sharp_overlay {
        // still advance the "which card" log
        let _ = shown(s);
        return;
    }
    if let Some(p) = plate(s) {
        blit_plate(fb, &p);
    }
}

pub fn blit_plate(fb: &mut [u8], p: &Plate) {
    for y in 0..p.h as i32 {
        for x in 0..p.w as i32 {
            let s = ((y as u32 * p.w + x as u32) * 4) as usize;
            let a = p.rgba[s + 3] as u32;
            if a == 0 {
                continue;
            }
            let (dx, dy) = (p.x + x, p.y + y);
            if dx < 0 || dy < 0 || dx >= SCREEN_W as i32 || dy >= SCREEN_H as i32 {
                continue;
            }
            let d = (dy as usize * SCREEN_W + dx as usize) * 3;
            for i in 0..3 {
                let src = p.rgba[s + i] as u32;
                let dst = fb[d + i] as u32;
                fb[d + i] = ((src * a + dst * (255 - a)) / 255) as u8;
            }
        }
    }
}
