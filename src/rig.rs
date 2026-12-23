//! Rigs: pieces drawn by hand, posed around their pivots.
//!
//! A turned piece is enlarged eight times with Scale2x before it is sampled, as in
//! RotSprite, so its lines stay lines and no color is made up. A piece that is not
//! turned is copied pixel by pixel.

use crate::sprite::EMPTY;

/// A grid of palette keys; [`EMPTY`] where nothing is drawn.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Grid {
    pub width: u32,
    pub height: u32,
    pub keys: Vec<char>,
    /// For each pixel, the mark of the item that drew it and the mark it had within
    /// that item. Empty when nothing is traced.
    pub marks: Vec<(u32, u32)>,
    /// The mark of the item being drawn.
    pub pen: u32,
}

impl Grid {
    pub fn new(width: u32, height: u32) -> Grid {
        Grid {
            width,
            height,
            keys: vec![EMPTY; width as usize * height as usize],
            marks: Vec::new(),
            pen: 0,
        }
    }
    /// Keeps where its pixels come from, when `on`.
    pub fn traced(mut self, on: bool) -> Grid {
        if on {
            self.marks = vec![(0, 0); self.keys.len()];
        }
        self
    }
    /// The marks of a pixel.
    fn marks_at(&self, x: i64, y: i64) -> (u32, u32) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return (0, 0);
        }
        let i = y as usize * self.width as usize + x as usize;
        self.marks.get(i).copied().unwrap_or((0, 0))
    }
    /// Changes a key, but not where its pixel comes from.
    pub fn tint(&mut self, x: i64, y: i64, key: char) {
        let marks = self.marks_at(x, y);
        self.set(x, y, key);
        self.mark(x, y, marks);
    }
    /// Draws a pixel of `other`.
    pub fn copy(&mut self, x: i64, y: i64, key: char, other: &Grid, from: (i64, i64)) {
        self.set(x, y, key);
        let marks = other.marks_at(from.0, from.1);
        // One drawn on a grid keeps the item it had there.
        let outer = if marks.0 == 0 { self.pen } else { marks.0 };
        self.mark(x, y, (outer, marks.1));
    }
    fn mark(&mut self, x: i64, y: i64, marks: (u32, u32)) {
        if x >= 0 && y >= 0 && x < self.width as i64 && y < self.height as i64 {
            let i = y as usize * self.width as usize + x as usize;
            if let Some(m) = self.marks.get_mut(i) {
                *m = marks;
            }
        }
    }
    pub fn get(&self, x: i64, y: i64) -> char {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            EMPTY
        } else {
            self.keys[y as usize * self.width as usize + x as usize]
        }
    }
    pub fn set(&mut self, x: i64, y: i64, key: char) {
        if x >= 0 && y >= 0 && x < self.width as i64 && y < self.height as i64 {
            self.keys[y as usize * self.width as usize + x as usize] = key;
            self.mark(x, y, (self.pen, 0));
        }
    }
    /// Draws `other` with its top left corner at `(x, y)`.
    pub fn draw(&mut self, other: &Grid, x: i64, y: i64) {
        for sy in 0..other.height as i64 {
            for sx in 0..other.width as i64 {
                let key = other.get(sx, sy);
                if key != EMPTY {
                    self.copy(x + sx, y + sy, key, other, (sx, sy));
                }
            }
        }
    }
    /// Outlines what is drawn, on the empty pixels that share an edge with it.
    pub fn outline(&mut self, key: char) {
        let before = self.clone();
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                if before.get(x, y) != EMPTY {
                    continue;
                }
                let sides = [(0, -1), (-1, 0), (1, 0), (0, 1)];
                let beside = sides.iter().map(|&(dx, dy)| (x + dx, y + dy));
                if let Some(at) = beside.into_iter().find(|p| before.get(p.0, p.1) != EMPTY) {
                    self.copy(x, y, key, &before, at);
                }
            }
        }
    }
    /// Twice the size, with diagonal edges kept smooth.
    pub fn scale2x(&self) -> Grid {
        let mut out = Grid::new(self.width * 2, self.height * 2);
        for y in 0..self.height as i64 {
            for x in 0..self.width as i64 {
                let e = self.get(x, y);
                let (up, left) = (self.get(x, y - 1), self.get(x - 1, y));
                let (right, down) = (self.get(x + 1, y), self.get(x, y + 1));
                let mut four = [e; 4];
                if up != down && left != right {
                    let pick = |a: char, b: char| if a == b { a } else { e };
                    four = [
                        pick(left, up),
                        pick(up, right),
                        pick(left, down),
                        pick(down, right),
                    ];
                }
                for (i, key) in four.into_iter().enumerate() {
                    out.set(x * 2 + (i as i64 & 1), y * 2 + (i as i64 >> 1), key);
                }
            }
        }
        out
    }
}

/// How a piece stands: where its pivot is on the canvas, and its turn clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    pub at: (f64, f64),
    pub turn: f64,
}

impl Stand {
    /// Where this stands once its parent, which stood at `rest`, stands at `now`.
    pub fn carried(self, rest: (f64, f64), now: Stand) -> Stand {
        let (sin, cos) = sin_cos(now.turn);
        let (dx, dy) = (self.at.0 - rest.0, self.at.1 - rest.1);
        Stand {
            at: (
                now.at.0 + dx * cos - dy * sin,
                now.at.1 + dx * sin + dy * cos,
            ),
            turn: self.turn + now.turn,
        }
    }
}

/// Whether more than a pixel of a piece falls outside a canvas.
pub(crate) fn leaves(size: (u32, u32), piece: &Grid, pivot: (f64, f64), stand: Stand) -> bool {
    let (sin, cos) = sin_cos(stand.turn.rem_euclid(360.0));
    let (width, height) = (size.0 as f64, size.1 as f64);
    let outside = |i: usize| {
        let u = (i % piece.width as usize) as f64 + 0.5 - pivot.0;
        let v = (i / piece.width as usize) as f64 + 0.5 - pivot.1;
        let x = u * cos - v * sin + stand.at.0;
        let y = u * sin + v * cos + stand.at.1;
        // Half a pixel to spare, as places are rounded.
        x < -0.5 || y < -0.5 || x > width + 0.5 || y > height + 0.5
    };
    let keys = piece.keys.iter().enumerate();
    keys.filter(|&(i, &k)| k != EMPTY && outside(i))
        .nth(1)
        .is_some()
}

/// Draws `piece` on `canvas` with its pivot where `stand` says.
pub(crate) fn place(canvas: &mut Grid, piece: &Grid, pivot: (f64, f64), stand: Stand) {
    let turn = stand.turn.rem_euclid(360.0);
    if turn == 0.0 {
        let x = (stand.at.0 - pivot.0 + 0.5).floor() as i64;
        let y = (stand.at.1 - pivot.1 + 0.5).floor() as i64;
        canvas.draw(piece, x, y);
        return;
    }
    let large = piece.scale2x().scale2x().scale2x();
    let (sin, cos) = sin_cos(turn);
    for y in 0..canvas.height as i64 {
        for x in 0..canvas.width as i64 {
            let (dx, dy) = (x as f64 + 0.5 - stand.at.0, y as f64 + 0.5 - stand.at.1);
            let u = (dx * cos + dy * sin + pivot.0) * 8.0;
            let v = (dy * cos - dx * sin + pivot.1) * 8.0;
            let key = large.get(u.floor() as i64, v.floor() as i64);
            if key != EMPTY {
                canvas.set(x, y, key);
            }
        }
    }
}

/// Sine and cosine of an angle in degrees, from basic operations alone, so that they
/// are the same on every platform; exact at quarter turns.
pub(crate) fn sin_cos(degrees: f64) -> (f64, f64) {
    let d = degrees.rem_euclid(360.0);
    let quarter = (d / 90.0 + 0.5).floor();
    let r = (d - quarter * 90.0) * (std::f64::consts::PI / 180.0);
    let r2 = r * r;
    // Taylor series; within an eighth of a turn the next term is below 1e-13.
    let (mut sin, mut cos) = (0.0, 0.0);
    let (mut s, mut c) = (r, 1.0);
    for i in 0..8 {
        sin += s;
        cos += c;
        let n = 2.0 * i as f64;
        s *= -r2 / ((n + 2.0) * (n + 3.0));
        c *= -r2 / ((n + 1.0) * (n + 2.0));
    }
    match quarter as i64 % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles() {
        for d in -720..720 {
            let (s, c) = sin_cos(d as f64);
            let r = (d as f64).to_radians();
            assert!(
                (s - r.sin()).abs() < 1e-9 && (c - r.cos()).abs() < 1e-9,
                "{d}"
            );
        }
        assert_eq!(sin_cos(90.0), (1.0, 0.0));
        assert_eq!(sin_cos(-90.0), (-1.0, 0.0));
    }

    #[test]
    fn quarter_turns_are_exact() {
        let mut piece = Grid::new(3, 2);
        piece.keys = "abcdef".chars().collect();
        let mut canvas = Grid::new(2, 3);
        let stand = Stand {
            at: (1.0, 1.5),
            turn: 90.0,
        };
        place(&mut canvas, &piece, (1.5, 1.0), stand);
        assert_eq!(canvas.keys.iter().collect::<String>(), "daebfc");
    }
}
