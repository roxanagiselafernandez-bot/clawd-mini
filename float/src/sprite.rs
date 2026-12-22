//! Clawd in pixel art. Port of hooks/sprite.ts: keep both in step.

pub const W: usize = 30;
pub const H: usize = 26;
const TX: i32 = 7;
const TY: i32 = 11;

/// Palette letter to 0xRRGGBB.
pub fn color(c: u8) -> Option<u32> {
    Some(match c {
        b'o' => 0xD97757,
        b'a' => 0xEA946F,
        b'd' => 0xB35A3C,
        b'l' => 0xC26746,
        b'k' => 0x1F1A17,
        b'r' => 0xE5484D,
        b'g' => 0xB9BAC0,
        b'h' => 0x6E6E74,
        b'w' => 0xFFFFFF,
        b'y' => 0xF5C542,
        b'b' => 0x7CC4FF,
        b'n' => 0x3F86C4,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    Idle,
    Thinking,
    Typing,
    Reading,
    Web,
    Helpers,
    Asking,
    Thanks,
    Done,
    Error,
    Aborted,
}

impl Mood {
    pub fn parse(s: &str) -> Mood {
        match s {
            "thinking" => Mood::Thinking,
            "typing" => Mood::Typing,
            "reading" => Mood::Reading,
            "web" => Mood::Web,
            "helpers" => Mood::Helpers,
            "asking" => Mood::Asking,
            "thanks" => Mood::Thanks,
            "done" => Mood::Done,
            "error" => Mood::Error,
            "aborted" => Mood::Aborted,
            _ => Mood::Idle,
        }
    }
}

pub type Grid = [[u8; W]; H];

struct G(Grid);

impl G {
    fn px(&mut self, x: i32, y: i32, c: u8) {
        if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
            self.0[y as usize][x as usize] = c;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for j in 0..h {
            for i in 0..w {
                self.px(x + i, y + j, c);
            }
        }
    }
    fn art(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (j, row) in rows.iter().enumerate() {
            for (i, c) in row.bytes().enumerate() {
                if c != b'.' {
                    self.px(x + i as i32, y + j as i32, c);
                }
            }
        }
    }
}

const QUESTION: [&str; 7] = [".yyy.", "y...y", "....y", "...y.", "..y..", ".....", "..y.."];
const HEART: [&str; 5] = [".r.r.", "rrrrr", "rrrrr", ".rrr.", "..r.."];
const ANGRY: [&str; 5] = ["r...r", ".r.r.", "..r..", ".r.r.", "r...r"];
const ZED: [&str; 5] = ["bbb", "..b", ".b.", "b..", "bbb"];
const CLOUD: [&str; 4] = [".wwwwww.", "wwwwwwww", "wwwwwwww", ".wwwwww."];
const LENS: [&str; 5] = [".nnn.", "nbwbn", "nbbbn", "nbbbn", ".nnn."];
const MINI: [&str; 4] = ["ooooo", "okoko", "ooooo", "o.o.o"];

fn body(g: &mut G, tx: i32, ty: i32, arm_l: i32, arm_r: i32) {
    g.rect(tx, ty, 16, 8, b'o');
    g.rect(tx, ty, 16, 1, b'a');
    g.rect(tx, ty + 7, 16, 1, b'd');
    for (x, y) in [(tx, ty), (tx + 15, ty), (tx, ty + 7), (tx + 15, ty + 7)] {
        g.px(x, y, b'.');
    }
    for (ax, ay) in [(tx - 2, ty + arm_l), (tx + 16, ty + arm_r)] {
        g.rect(ax, ay, 2, 3, b'o');
        g.rect(ax, ay, 2, 1, b'a');
        g.rect(ax, ay + 2, 2, 1, b'd');
    }
    for i in [1, 5, 9, 13] {
        g.rect(tx + i, ty + 8, 2, 3, b'l');
        g.rect(tx + i, ty + 10, 2, 1, b'd');
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Blink,
    Sleep,
    Happy,
    Confused,
    Wide,
    X,
}

fn eyes(g: &mut G, tx: i32, ty: i32, style: Eyes, dx: i32, dy: i32) {
    let ey = ty + 2 + dy;
    let left = tx + 4 + dx;
    for ex in [left, tx + 10 + dx] {
        match style {
            Eyes::Open => g.rect(ex, ey, 2, 3, b'k'),
            Eyes::Blink => g.rect(ex, ey + 1, 2, 1, b'k'),
            Eyes::Sleep => g.rect(ex, ey + 1, 2, 1, b'd'),
            Eyes::Happy => {
                g.px(ex, ey + 1, b'k');
                g.px(ex + 1, ey, b'k');
                g.px(ex + 2, ey + 1, b'k');
            }
            Eyes::Wide => {
                g.rect(ex, ey - 1, 2, 4, b'k');
                g.px(ex, ey - 1, b'w');
            }
            Eyes::X => {
                for (x, y) in [(0, 0), (2, 0), (1, 1), (0, 2), (2, 2)] {
                    g.px(ex + x, ey + y, b'r');
                }
            }
            Eyes::Confused => {
                // one eye open, the other squinting
                if ex == left {
                    g.rect(ex, ey, 2, 3, b'k')
                } else {
                    g.rect(ex, ey + 1, 2, 1, b'k')
                }
            }
        }
    }
}

/// One frame for a mood at tick `t`.
pub fn frame(mood: Mood, t: u32, sleepy: bool) -> Grid {
    let mut g = G([[b'.'; W]; H]);
    let blink = t % 14 == 0;
    let open = if blink { Eyes::Blink } else { Eyes::Open };
    let sleepy = sleepy && mood == Mood::Idle;
    let ti = t as i32;
    let (mut tx, mut ty, mut arm_l, mut arm_r) = (TX, TY, 3, 3);

    match mood {
        Mood::Done | Mood::Thanks => {
            ty -= (ti % 2) * 2;
            arm_l = 1;
            arm_r = 1;
        }
        Mood::Thinking if t % 4 == 0 => ty -= 1,
        Mood::Asking => tx += if t % 4 < 2 { 0 } else { 1 },
        Mood::Idle if !sleepy => tx += if t % 20 < 10 { 0 } else { 1 },
        Mood::Error => tx += if t % 2 == 1 { 1 } else { -1 },
        Mood::Typing => {
            arm_l = if t % 2 == 1 { 2 } else { 4 };
            arm_r = if t % 2 == 1 { 4 } else { 2 };
        }
        Mood::Helpers => {
            arm_l = 1 + ti % 2;
            arm_r = 2 - ti % 2;
        }
        _ => {}
    }
    let bob = if t % 4 < 2 { 0 } else { 1 };
    if mood == Mood::Reading {
        arm_r = 2 + bob;
    }

    body(&mut g, tx, ty, arm_l, arm_r);

    match mood {
        Mood::Idle => {
            eyes(&mut g, tx, ty, if sleepy { Eyes::Sleep } else { open }, 0, 0);
            if sleepy {
                let rise = ((t % 8) / 2) as i32;
                g.art(21, 8 - rise, &ZED);
                g.art(25, 2 + (rise + 2) % 4, &ZED);
            }
        }
        Mood::Thinking => {
            eyes(&mut g, tx, ty, open, 0, -1);
            let p = (t % 6) as i32;
            if p >= 1 {
                g.rect(21, 9, 2, 2, b'w');
            }
            if p >= 2 {
                g.rect(23, 6, 2, 2, b'w');
            }
            if p >= 3 {
                g.art(21, 0, &CLOUD);
                for i in 0..p - 2 {
                    g.px(23 + i * 2, 2, b'g');
                }
            }
        }
        Mood::Typing => {
            eyes(&mut g, tx, ty, open, 0, 0);
            g.rect(tx + 1, ty + 5, 14, 6, b'g');
            g.rect(tx + 1, ty + 5, 14, 1, b'w');
            g.rect(tx + 7, ty + 7, 2, 2, b'w');
            g.rect(tx - 1, ty + 11, 18, 1, b'h');
            if t % 3 == 0 {
                g.px(tx + 2 + (ti * 5) % 12, ty + 3, b'y');
            }
        }
        Mood::Reading => {
            eyes(&mut g, tx, ty, open, 1, 0);
            g.art(25, 10 + bob, &LENS);
            g.px(25, 15 + bob, b'h');
        }
        Mood::Web => {
            eyes(&mut g, tx, ty, open, 0, -1);
            let m = ti % 3;
            for y in 0..7i32 {
                for x in 0..7i32 {
                    let r2 = ((x - 3) * (x - 3) + (y - 3) * (y - 3)) as f32;
                    if r2 > 10.5 {
                        continue;
                    }
                    let mut c = if r2 > 6.5 { b'n' } else { b'b' };
                    if r2 <= 6.5 && ((x - 3).abs() == m || y == 2 || y == 4) {
                        c = b'w';
                    }
                    g.px(22 + x, 1 + y, c);
                }
            }
        }
        Mood::Helpers => {
            eyes(&mut g, tx, ty, if blink { Eyes::Blink } else { Eyes::Happy }, 0, 0);
            let hop = ti % 2;
            g.art(0, 12 + hop, &MINI);
            g.art(25, 13 - hop, &MINI);
        }
        Mood::Asking => {
            eyes(&mut g, tx, ty, Eyes::Confused, 0, 0);
            // lopsided "hmm" mouth
            g.rect(tx + 8, ty + 6, 3, 1, b'k');
            g.px(tx + 11, ty + 5, b'k');
            g.art(23, 1 + if t % 4 < 2 { 0 } else { 1 }, &QUESTION);
        }
        Mood::Thanks => {
            eyes(&mut g, tx, ty, Eyes::Happy, 0, 0);
            g.art(24, 2 - ti % 2, &HEART);
        }
        Mood::Done => {
            eyes(&mut g, tx, ty, Eyes::Happy, 0, 0);
            for (i, (x, y)) in [(2, 4), (26, 3), (4, 17), (27, 14), (24, 8)].into_iter().enumerate() {
                if (t as usize + i) % 2 == 1 {
                    continue;
                }
                for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                    g.px(x + dx, y + dy, b'y');
                }
            }
        }
        Mood::Error => {
            eyes(&mut g, tx, ty, Eyes::X, 0, 0);
            if t % 2 == 1 {
                g.art(24, 1, &ANGRY);
            }
        }
        Mood::Aborted => {
            eyes(&mut g, tx, ty, Eyes::Wide, 0, 0);
            g.rect(tx + 7, ty + 5, 2, 2, b'k');
            g.rect(25, 1, 2, 5, b'y');
            g.rect(25, 7, 2, 2, b'y');
        }
    }
    g.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(g: &Grid) -> Vec<String> {
        g.iter().map(|r| String::from_utf8(r.to_vec()).unwrap()).collect()
    }

    #[test]
    fn idle_has_two_open_eyes() {
        let r = rows(&frame(Mood::Idle, 1, false));
        assert_eq!(&r[13][11..19], concat!("kk", "oooo", "kk"));
    }

    /// Same frames as hooks/sprite.ts (tests/frames.txt is its output).
    #[test]
    fn matches_typescript() {
        let want = include_str!("../tests/frames.txt");
        let mut got = String::new();
        for m in ["idle", "thinking", "typing", "reading", "web", "helpers", "asking", "thanks", "done", "error", "aborted"] {
            for t in 0..12u32 {
                got += &format!("{m} {t}\n");
                for row in rows(&frame(Mood::parse(m), t, t > 6)) {
                    got += &row;
                    got.push('\n');
                }
            }
        }
        assert_eq!(got.trim_end(), want.replace("\r\n", "\n").trim_end());
    }

    #[test]
    fn asking_shows_question_mark() {
        let r = rows(&frame(Mood::Asking, 1, false));
        assert_eq!(&r[1][23..28], ".yyy.");
    }

    #[test]
    fn every_mood_stays_in_palette() {
        for m in ["idle", "thinking", "typing", "reading", "web", "helpers", "asking", "thanks", "done", "error", "aborted"] {
            for t in 0..12 {
                for row in frame(Mood::parse(m), t, t > 6) {
                    for c in row {
                        assert!(c == b'.' || color(c).is_some(), "{m}: {}", c as char);
                    }
                }
            }
        }
    }
}
