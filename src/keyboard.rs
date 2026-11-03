//! On-screen text entry, as pure logic: the key grid, the focus the D-pad
//! moves, the text being typed. No drawing and no I/O, so it is the same for
//! touch and hardware and fully testable. The Slint overlay
//! (examples/slint_common/keyboard.slint) only draws `Keyboard::cells()` and
//! reports which key was tapped. Reusable for any text field: build one with
//! `Keyboard::new(title, initial, max_len)` and act on the `Outcome`.

/// The longest name the keyboard will build.
pub const NAME_MAX: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Shift,
    Back,
    Space,
    Cancel,
    Ok,
}

impl Key {
    fn is_letter(self) -> bool {
        matches!(self, Key::Char(c) if c.is_ascii_alphabetic())
    }
}

/// What a press produced for the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Typing,
    Submit(String),
    Cancel,
}

/// One key as the screen draws it. Geometry is a fraction of the key area.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub focus: bool,
    /// 0 letter or digit, 1 shift (lit when on), 2 back, 3 space, 4 cancel, 5 OK.
    pub kind: i32,
    pub on: bool,
}

const ROWS: usize = 5;

fn rows() -> [Vec<(Key, f32)>; ROWS] {
    let chars = |s: &str| s.chars().map(|c| (Key::Char(c), 1.0)).collect::<Vec<_>>();
    let mut r2 = chars("ASDFGHJKL");
    r2.push((Key::Back, 1.0));
    let mut r3 = vec![(Key::Shift, 1.0)];
    r3.extend(chars("ZXCVBNM-"));
    r3.push((Key::Char('.'), 1.0));
    [chars("1234567890"), chars("QWERTYUIOP"), r2, r3, vec![(Key::Cancel, 3.0), (Key::Space, 4.0), (Key::Ok, 3.0)]]
}

#[derive(Clone, Debug)]
pub struct Keyboard {
    pub title: String,
    text: String,
    max_len: usize,
    shift: bool,
    row: usize,
    col: usize,
}

impl Keyboard {
    pub fn new(title: &str, initial: &str, max_len: usize) -> Self {
        let text: String = initial.chars().take(max_len).collect();
        // The first letter of a fresh name is a capital.
        Self { title: title.into(), shift: text.is_empty(), text, max_len, row: 1, col: 0 }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn shift(&self) -> bool {
        self.shift
    }
    pub fn max_len(&self) -> usize {
        self.max_len
    }

    pub fn key_at(&self, row: usize, col: usize) -> Option<Key> {
        rows().get(row).and_then(|r| r.get(col)).map(|k| k.0)
    }

    /// Flat index of every key, row by row (what a tap reports).
    pub fn index_of(&self, row: usize, col: usize) -> usize {
        rows().iter().take(row).map(|r| r.len()).sum::<usize>() + col
    }
    pub fn focused_index(&self) -> usize {
        self.index_of(self.row, self.col)
    }
    pub fn focused_key(&self) -> Key {
        self.key_at(self.row, self.col).unwrap_or(Key::Ok)
    }

    fn locate(index: usize) -> Option<(usize, usize)> {
        let mut left = index;
        for (r, row) in rows().iter().enumerate() {
            if left < row.len() {
                return Some((r, left));
            }
            left -= row.len();
        }
        None
    }

    /// D-pad: move the highlighted key. Wraps at the edges.
    pub fn nav(&mut self, dx: i32, dy: i32) {
        let all = rows();
        if dy != 0 {
            let to = (self.row as i32 + dy.signum()).rem_euclid(ROWS as i32) as usize;
            // Keep the same horizontal spot, whatever the row's key count.
            let centre = |r: usize, c: usize| -> f32 {
                let w: f32 = all[r].iter().map(|k| k.1).sum();
                (all[r].iter().take(c).map(|k| k.1).sum::<f32>() + all[r][c].1 / 2.0) / w
            };
            let at = centre(self.row, self.col);
            let mut best = (0, f32::MAX);
            for c in 0..all[to].len() {
                let d = (centre(to, c) - at).abs();
                if d < best.1 {
                    best = (c, d);
                }
            }
            self.row = to;
            self.col = best.0;
        }
        if dx != 0 {
            let n = all[self.row].len() as i32;
            self.col = (self.col as i32 + dx.signum()).rem_euclid(n) as usize;
        }
    }

    /// The highlighted key, as the centre click presses it.
    pub fn press_focused(&mut self) -> Outcome {
        let k = self.focused_key();
        self.press(k)
    }

    /// A tap on key number `index` (touch): focus follows the finger.
    pub fn tap(&mut self, index: usize) -> Outcome {
        match Self::locate(index) {
            Some((r, c)) => {
                self.row = r;
                self.col = c;
                self.press_focused()
            }
            None => Outcome::Typing,
        }
    }

    pub fn press(&mut self, key: Key) -> Outcome {
        match key {
            Key::Char(c) => {
                if self.text.chars().count() < self.max_len {
                    let c = if c.is_ascii_alphabetic() { if self.shift { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() } } else { c };
                    self.text.push(c);
                }
                // Shift is for one letter, like a phone.
                if key.is_letter() {
                    self.shift = false;
                }
            }
            Key::Space => {
                if !self.text.is_empty() && !self.text.ends_with(' ') && self.text.chars().count() < self.max_len {
                    self.text.push(' ');
                    self.shift = true;
                }
            }
            Key::Back => {
                self.text.pop();
                if self.text.is_empty() || self.text.ends_with(' ') {
                    self.shift = true;
                }
            }
            Key::Shift => self.shift = !self.shift,
            Key::Cancel => return Outcome::Cancel,
            Key::Ok => {
                let t = self.text.trim().to_string();
                // An empty name is not a name: stay and keep typing.
                if !t.is_empty() {
                    return Outcome::Submit(t);
                }
            }
        }
        Outcome::Typing
    }

    /// Every key to draw. Letters show in the case they would type.
    pub fn cells(&self) -> Vec<Cell> {
        let mut out = Vec::new();
        for (r, row) in rows().iter().enumerate() {
            let total: f32 = row.iter().map(|k| k.1).sum();
            let mut x = 0.0;
            for (c, (key, w)) in row.iter().enumerate() {
                let (label, kind) = match key {
                    Key::Char(ch) => ((if self.shift { ch.to_ascii_uppercase() } else { ch.to_ascii_lowercase() }).to_string(), 0),
                    Key::Shift => ("SHIFT".into(), 1),
                    Key::Back => ("DEL".into(), 2),
                    Key::Space => ("SPACE".into(), 3),
                    Key::Cancel => ("CANCEL".into(), 4),
                    Key::Ok => ("OK".into(), 5),
                };
                out.push(Cell { label, x: x / total, y: r as f32 / ROWS as f32, w: w / total, h: 1.0 / ROWS as f32, focus: r == self.row && c == self.col, kind, on: *key == Key::Shift && self.shift });
                x += w;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(k: &mut Keyboard, s: &str) {
        for c in s.chars() {
            let key = if c == ' ' { Key::Space } else { Key::Char(c.to_ascii_lowercase()) };
            k.press(key);
        }
    }

    #[test]
    fn a_name_starts_capitalised_and_shift_lasts_one_letter() {
        let mut k = Keyboard::new("NAME", "", NAME_MAX);
        type_str(&mut k, "my pad");
        assert_eq!(k.text(), "My Pad", "capital at the start and after a space");
        k.press(Key::Shift);
        k.press(Key::Char('x'));
        k.press(Key::Char('y'));
        assert_eq!(k.text(), "My PadXy");
    }

    #[test]
    fn length_is_capped_and_back_removes() {
        let mut k = Keyboard::new("NAME", "", 4);
        type_str(&mut k, "abcdef");
        assert_eq!(k.text().chars().count(), 4);
        k.press(Key::Back);
        k.press(Key::Back);
        assert_eq!(k.text(), "Ab");
        for _ in 0..5 {
            k.press(Key::Back);
        }
        assert_eq!(k.text(), "", "back on empty is harmless");
        assert!(k.shift(), "an empty field is capitalised again");
    }

    #[test]
    fn ok_needs_a_name_and_cancel_always_leaves() {
        let mut k = Keyboard::new("NAME", "", NAME_MAX);
        assert_eq!(k.press(Key::Ok), Outcome::Typing, "empty is not a name");
        k.press(Key::Space);
        assert_eq!(k.text(), "", "no leading space");
        type_str(&mut k, "ok");
        assert_eq!(k.press(Key::Ok), Outcome::Submit("Ok".into()));
        assert_eq!(k.press(Key::Cancel), Outcome::Cancel);
    }

    #[test]
    fn the_dpad_walks_every_key_and_wraps() {
        let mut k = Keyboard::new("NAME", "", NAME_MAX);
        let total = k.cells().len();
        assert_eq!(total, 10 + 10 + 10 + 10 + 3);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..ROWS {
            for _ in 0..12 {
                seen.insert(k.focused_index());
                k.nav(1, 0);
            }
            k.nav(0, 1);
        }
        assert_eq!(seen.len(), total, "right and down reach all {total} keys");
        let row_of = |k: &Keyboard| k.cells().iter().find(|c| c.focus).unwrap().y;
        let start = row_of(&k);
        for _ in 0..ROWS {
            k.nav(0, 1);
        }
        assert_eq!(row_of(&k), start, "down wraps round the rows");
        let cells = k.cells();
        assert_eq!(cells.iter().filter(|c| c.focus).count(), 1, "exactly one key is highlighted");
    }

    #[test]
    fn centre_click_types_the_highlighted_key_and_a_tap_moves_focus() {
        let mut k = Keyboard::new("NAME", "", NAME_MAX);
        k.nav(0, 0);
        assert_eq!(k.focused_key(), Key::Char('Q'));
        k.press_focused();
        assert_eq!(k.text(), "Q");
        // Tap the OK key (last index).
        let last = k.cells().len() - 1;
        k.tap(0);
        assert_eq!(k.text(), "Q1");
        assert_eq!(k.tap(last), Outcome::Submit("Q1".into()));
        assert_eq!(k.focused_key(), Key::Ok, "focus followed the tap");
    }

    #[test]
    fn vertical_moves_keep_the_horizontal_spot() {
        let mut k = Keyboard::new("NAME", "", NAME_MAX);
        k.nav(0, 1); // Q row -> A row
        k.nav(0, 1); // -> Z row
        k.nav(0, 1); // -> bottom row
        assert!(matches!(k.focused_key(), Key::Cancel | Key::Space | Key::Ok));
        k.nav(0, 1); // wraps to digits
        assert!(matches!(k.focused_key(), Key::Char(c) if c.is_ascii_digit()));
    }
}
