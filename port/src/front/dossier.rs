//! The Uber-variable dossier (port feature). A read-only page of the settings screen (F10) that shows
//! `iUberXTrack`, `iUberParanoia` and `iUberLoss` and how they moved during this playthrough.
//!
//! It never writes a variable. The history is sampled from the session clock after each tick, and stored
//! beside a save as `<name>.dossier` (the `.x` file stays a save the original game can read).
use super::text;
use super::{fill, rect, Session, SCREEN_W};

/// Variable ids in XFiles.gam: X-Track, Paranoia, Loss. All three start at 100.
pub const VARS: [u32; 3] = [0x35a, 0x35b, 0x35c];
pub const NAMES: [&str; 3] = ["X-Track", "Paranoia", "Loss"];
/// What the Prima guide says each one leans. Shown as a caption, not used as a rule.
pub const NOTES: [&str; 3] = ["believer  /  skeptic", "the case getting stranger", "Barbara's letters softening"];
/// Printed scale marks from the game's own threshold variables, when those variables exist.
const MARKS: [(usize, u32, &str); 4] =
    [(0, 0x1255, "low"), (0, 0x1248, "high"), (1, 0x1247, "high"), (2, 0x1246, "high")];

/// One change of one score.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// session clock, ms
    pub at: u64,
    /// 0 X-Track, 1 Paranoia, 2 Loss
    pub which: u8,
    pub from: i32,
    pub to: i32,
}

/// The file. `cur` is the last value seen; `changes` is the playthrough.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dossier {
    pub cur: [i32; 3],
    pub changes: Vec<Change>,
    have: bool,
}

impl Default for Dossier {
    fn default() -> Dossier {
        Dossier { cur: [100, 100, 100], changes: Vec::new(), have: false }
    }
}

impl Dossier {
    pub fn reset(&mut self) {
        *self = Dossier::default();
    }

    /// Read the three scores. A difference from the last sample is appended. The first sample only
    /// records the baseline (a new game's 100s, or a loaded game's current values).
    pub fn sample(&mut self, at: u64, values: [Option<i32>; 3]) {
        let next = [0, 1, 2].map(|i| values[i].unwrap_or(self.cur[i]));
        if !self.have {
            self.cur = next;
            self.have = true;
            return;
        }
        for i in 0..3 {
            if next[i] != self.cur[i] {
                let c = Change { at, which: i as u8, from: self.cur[i], to: next[i] };
                eprintln!("xf: dossier: {} {} -> {} at {} ms", NAMES[i], c.from, c.to, at);
                self.changes.push(c);
                self.cur[i] = next[i];
            }
        }
    }

    /// `<save>.x` → `<save>.dossier`, next to the save and not inside it.
    pub fn path_for(save: &std::path::Path) -> std::path::PathBuf {
        let mut p = save.to_path_buf();
        let name = save.file_name().and_then(|n| n.to_str()).unwrap_or("save");
        p.set_file_name(format!("{name}.dossier"));
        p
    }

    pub fn write_to(&self, path: &std::path::Path) -> Result<(), String> {
        let mut out = String::from("shiloh-dossier 1\n");
        out.push_str(&format!("cur {} {} {}\n", self.cur[0], self.cur[1], self.cur[2]));
        for c in &self.changes {
            out.push_str(&format!("{} {} {} {}\n", c.at, c.which, c.from, c.to));
        }
        crate::io::write(path, out.as_bytes()).map_err(|e| e.to_string())
    }

    /// None when the file is missing (a save from before this fork, or the original game).
    pub fn read_beside(save: &std::path::Path) -> Option<Dossier> {
        let p = Self::path_for(save);
        let bytes = crate::io::read(&p).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        match Self::parse(&text) {
            Ok(d) => {
                eprintln!("xf: dossier: {} change(s) from {}", d.changes.len(), p.display());
                Some(d)
            }
            Err(e) => {
                eprintln!("xf: dossier: {} ({e})", p.display());
                None
            }
        }
    }

    pub fn parse(text: &str) -> Result<Dossier, String> {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        let head = lines.next().unwrap_or("");
        if head != "shiloh-dossier 1" {
            return Err(format!("not a dossier ({head})"));
        }
        let cur_line = lines.next().ok_or("cur line missing")?;
        let mut cur = [100, 100, 100];
        let mut ns = cur_line.split_whitespace();
        if ns.next() != Some("cur") {
            return Err(format!("expected cur, got {cur_line}"));
        }
        for slot in &mut cur {
            *slot =
                ns.next().ok_or("cur needs three numbers")?.parse().map_err(|_| "cur is not a number".to_string())?;
        }
        let mut changes = Vec::new();
        for l in lines {
            let n: Vec<&str> = l.split_whitespace().collect();
            if n.len() != 4 {
                return Err(format!("change needs 4 fields: {l}"));
            }
            let at: u64 = n[0].parse().map_err(|_| format!("time in {l}"))?;
            let which: u8 = n[1].parse().map_err(|_| format!("which in {l}"))?;
            if which > 2 {
                return Err(format!("which {which} in {l}"));
            }
            let from: i32 = n[2].parse().map_err(|_| format!("from in {l}"))?;
            let to: i32 = n[3].parse().map_err(|_| format!("to in {l}"))?;
            changes.push(Change { at, which, from, to });
        }
        Ok(Dossier { cur, changes, have: true })
    }
}

/// Sample the live variables. Called from the session tick; does nothing to the game.
pub fn sample(s: &mut Session) {
    let v = [0, 1, 2].map(|i| s.r.w.vars.get(VARS[i]));
    s.dossier.sample(s.now, v);
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The case-file page, drawn into the 640×480 settings frame. Read-only.
pub fn draw(fb: &mut [u8], s: &Session, hover_back: bool) {
    const PAPER: [u8; 3] = [18, 24, 18];
    const INK: [u8; 3] = [186, 196, 170];
    const DIM: [u8; 3] = [110, 124, 100];
    const RULE: [u8; 3] = [70, 90, 64];
    const STAMP: [u8; 3] = [120, 64, 58];
    let (x0, y0, x1, y1) = (48, 28, SCREEN_W as i32 - 48, 452);
    fill(fb, x0, y0, x1, y1, PAPER);
    rect(fb, x0, y0, x1 - 1, y1 - 1, RULE);
    rect(fb, x0 + 3, y0 + 3, x1 - 4, y1 - 4, RULE);
    let ink = |fb: &mut [u8], x, y, t: &str, c| {
        text::draw_courier(fb, x, y, t, c);
    };
    ink(fb, x0 + 16, y0 + 12, "FEDERAL BUREAU OF INVESTIGATION", INK);
    ink(fb, x0 + 16, y0 + 28, "X-FILES   FIELD AGENT DOSSIER", DIM);
    ink(fb, x0 + 16, y0 + 46, "READ ONLY  -  THIS FILE DOES NOT CHANGE THE CASE", STAMP);
    let marks = mark_text(s);
    for (i, name) in NAMES.iter().enumerate() {
        let y = y0 + 78 + i as i32 * 52;
        rect(fb, x0 + 14, y - 4, x1 - 14, y + 44, RULE);
        ink(fb, x0 + 24, y, name, INK);
        ink(fb, x0 + 24, y + 16, NOTES[i], DIM);
        let value = format!("{}", s.dossier.cur[i]);
        ink(fb, x1 - 24 - value.len() as i32 * 8, y, &value, INK);
        bar(fb, x0 + 24, y + 32, x1 - x0 - 48, s.dossier.cur[i]);
        if let Some(m) = marks[i].as_deref() {
            ink(fb, x0 + 150, y + 16, m, DIM);
        }
    }
    ink(fb, x0 + 16, y0 + 240, "HOW THE FILE CHANGED", INK);
    let start = s.dossier.changes.len().saturating_sub(8);
    if s.dossier.changes.is_empty() {
        ink(fb, x0 + 16, y0 + 258, "No change yet. The three scores start at 100.", DIM);
    }
    for (row, c) in s.dossier.changes.iter().skip(start).enumerate() {
        let name = NAMES.get(c.which as usize).copied().unwrap_or("?");
        let dir = if c.to > c.from { "+" } else { "" };
        let line = format!("{}   {name}   {} -> {}   ({dir}{})", clock(c.at), c.from, c.to, c.to - c.from);
        ink(fb, x0 + 16, y0 + 258 + row as i32 * 16, &line, INK);
    }
    let back = back_rect();
    rect(fb, back[0], back[1], back[2] - 1, back[3] - 1, if hover_back { INK } else { RULE });
    ink(fb, back[0] + 18, back[1] + 4, "Back", if hover_back { INK } else { DIM });
}

fn mark_text(s: &Session) -> [Option<String>; 3] {
    let mut out = [None, None, None];
    for (which, id, label) in MARKS {
        if let Some(v) = s.r.w.vars.get(id) {
            let slot = out[which].get_or_insert_with(String::new);
            if !slot.is_empty() {
                slot.push_str("  ");
            }
            slot.push_str(&format!("{label} {v}"));
        }
    }
    out
}

fn bar(fb: &mut [u8], x: i32, y: i32, w: i32, value: i32) {
    // the scores live near 100; the bar shows 80..=120 so a small move is visible
    let t = ((value - 80) as f32 / 40.0).clamp(0.0, 1.0);
    let mid = x + w / 2;
    let tip = x + (t * w as f32) as i32;
    fill(fb, x, y, x + w, y + 4, [40, 52, 36]);
    let (a, b) = if tip >= mid { (mid, tip) } else { (tip, mid) };
    fill(fb, a, y, b.max(a + 1), y + 4, [150, 170, 120]);
    fill(fb, mid, y - 1, mid + 1, y + 5, [186, 196, 170]);
}

pub fn back_rect() -> [i32; 4] {
    [SCREEN_W as i32 - 140, 418, SCREEN_W as i32 - 64, 440]
}

pub fn back_at(x: i32, y: i32) -> bool {
    let r = back_rect();
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}
