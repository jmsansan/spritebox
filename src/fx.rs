//! Slashes, bursts, rings, dust, sparks and blasts: what a blow leaves in the air.
//!
//! As in [`crate::figure`], only `+ - * /`, comparisons, `floor` and `sqrt` are used on
//! floating point, so the pixels are the same on every platform.

use crate::figure::{Point, chance, lerp};
use crate::rig::sin_cos;

/// Where an effect is drawn, before its outline.
pub(crate) struct Air {
    pub width: u32,
    pub height: u32,
    pub cells: Vec<Option<char>>,
}

/// What an effect is painted with.
pub(crate) struct Look<'r> {
    /// Dark to light.
    pub ramp: &'r [char],
    /// A line just inside the outer edge of a slash.
    pub rim: Option<char>,
    pub seed: u32,
}

impl Look<'_> {
    /// The key at 0, the darkest, to 1, the lightest.
    fn shade(&self, level: f64) -> char {
        let step = (level.clamp(0.0, 1.0) * self.ramp.len() as f64).floor() as usize;
        self.ramp[step.min(self.ramp.len() - 1)]
    }

    /// 0 to 1, always the same for a place.
    fn dice(&self, a: i64, b: i64) -> f64 {
        chance(a, b, self.seed) as f64 / 100.0
    }
}

/// Fast, then slower and slower.
fn settle(t: f64) -> f64 {
    let left = 1.0 - t.clamp(0.0, 1.0);
    1.0 - left * left * left
}

fn far(a: Point, b: Point) -> f64 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    (x * x + y * y).sqrt()
}

/// What a blade sweeps: where its inner end and its tip were, from first to last.
pub(crate) struct Strip {
    pub line: Vec<(Point, Point)>,
    /// How much of it is gone, 0 to 1.
    pub worn: f64,
    /// Whether it ends in a point, instead of at a blade.
    pub pointed: bool,
}

impl Strip {
    /// About how many points are looked at to draw it.
    pub fn work(&self) -> u64 {
        let steps = |long: f64| (long * 2.0).ceil().clamp(1.0, 4096.0) as u64 + 1;
        let pairs = self.line.windows(2);
        pairs
            .map(|p| steps(far(p[0].1, p[1].1)) * steps(far(p[0].0, p[0].1)))
            .sum()
    }
}

impl Air {
    pub fn new(width: u32, height: u32) -> Air {
        Air {
            width,
            height,
            cells: vec![None; width as usize * height as usize],
        }
    }

    fn put(&mut self, p: Point, key: char) {
        let (x, y) = (p.0.floor(), p.1.floor());
        if x >= 0.0 && y >= 0.0 && x < self.width as f64 && y < self.height as f64 {
            self.cells[y as usize * self.width as usize + x as usize] = Some(key);
        }
    }

    /// Every pixel whose centre is within `reach` of a place, with where it is from there.
    fn around(&mut self, at: Point, reach: f64, f: impl Fn(f64, f64) -> Option<char>) {
        let span = |c: f64, size: u32| {
            let from = (c - reach).floor().clamp(0.0, size as f64) as u32;
            from..(c + reach).ceil().clamp(0.0, size as f64) as u32
        };
        for y in span(at.1, self.height) {
            for x in span(at.0, self.width) {
                if let Some(k) = f(x as f64 + 0.5 - at.0, y as f64 + 0.5 - at.1) {
                    self.cells[y as usize * self.width as usize + x as usize] = Some(k);
                }
            }
        }
    }

    /// The other way round.
    pub fn mirror(&mut self) {
        for row in self.cells.chunks_mut(self.width as usize) {
            row.reverse();
        }
    }

    /// A line of `key` around everything.
    pub fn outline(&mut self, key: char) {
        let (w, h) = (self.width as usize, self.height as usize);
        let before = self.cells.clone();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let near = x > 0 && before[i - 1].is_some()
                    || x + 1 < w && before[i + 1].is_some()
                    || y > 0 && before[i - w].is_some()
                    || y + 1 < h && before[i + w].is_some();
                if near && before[i].is_none() {
                    self.cells[i] = Some(key);
                }
            }
        }
    }

    /// The path of a blade: thin where it began, light along its outer edge, and
    /// combed into streaks as it wears off.
    pub fn strip(&mut self, look: &Look, strip: &Strip) {
        let line = &strip.line;
        let long: f64 = line.windows(2).map(|p| far(p[0].1, p[1].1)).sum();
        if long < 1.0 {
            return;
        }
        let worn = strip.worn.clamp(0.0, 1.0);
        let gone = worn * 0.55;
        // Two samples a pixel at least; each pixel keeps the nearest to its centre.
        let mut nearest: Vec<(f64, Option<char>)> = vec![(9.0, None); self.cells.len()];
        let mut before = 0.0;
        for pair in line.windows(2) {
            let ((a_in, a_out), (b_in, b_out)) = (pair[0], pair[1]);
            let piece = far(a_out, b_out);
            let steps = (piece * 2.0).ceil().clamp(1.0, 4096.0) as usize;
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let along = before + piece * t;
                let s = (along / long - gone) / (1.0 - gone);
                if s <= 0.0 {
                    continue;
                }
                let mut thick = s * (2.0 - s) * (1.0 - 0.7 * worn);
                if strip.pointed && s > 0.7 {
                    let end = (s - 0.7) / 0.3;
                    thick *= 1.0 - end * end;
                }
                let (inner, outer) = (lerp(a_in, b_in, t), lerp(a_out, b_out, t));
                let wide = far(inner, outer) * thick;
                let rows = (wide * 2.0).ceil().clamp(1.0, 4096.0) as usize;
                for k in 0..=rows {
                    // 0 at its inner edge, 1 at the outer.
                    let q = k as f64 / rows as f64;
                    let p = lerp(inner, outer, 1.0 - thick * (1.0 - q));
                    let (x, y) = (p.0.floor(), p.1.floor());
                    if x < 0.0 || y < 0.0 || x >= self.width as f64 || y >= self.height as f64 {
                        continue;
                    }
                    let d = far((x + 0.5, y + 0.5), p);
                    let cell = &mut nearest[y as usize * self.width as usize + x as usize];
                    if d >= cell.0 {
                        continue;
                    }
                    // Pixels from the outer edge, in rows that streaks run along.
                    let deep = (1.0 - q) * wide;
                    let row = deep.floor() as i64;
                    let shift = look.dice(row, 7) * 9.0;
                    let dice = look.dice(row, ((along + shift) / 9.0).floor() as i64 + 31);
                    let frayed = if q < 0.4 {
                        (0.4 - q) * 1.6 * (1.2 - s)
                    } else {
                        0.0
                    };
                    let gap = dice < frayed + worn * (1.25 - 0.5 * q);
                    let key = if deep < 1.0 {
                        look.shade(1.0)
                    } else if deep < 2.0 && wide > 5.0 && look.rim.is_some() {
                        look.rim.unwrap_or(look.ramp[0])
                    } else {
                        look.shade(0.12 + 0.68 * q + 0.3 * s - 0.2 * worn)
                    };
                    *cell = (d, (!gap).then_some(key));
                }
            }
            before += piece;
        }
        for (cell, (_, key)) in self.cells.iter_mut().zip(nearest) {
            *cell = key.or(*cell);
        }
    }

    /// An arc around `at` that opens from one angle to another, and wears off.
    pub fn slash(&mut self, look: &Look, at: Point, r: Point, turn: Point, wide: f64, t: f64) {
        let all = turn.1 - turn.0;
        let now = all * settle(t / 0.45);
        let steps = (now.abs() / 4.0).ceil().clamp(1.0, 512.0) as usize;
        let place = |i: usize| {
            let (sin, cos) = sin_cos(turn.0 + now * i as f64 / steps as f64);
            // As thick near as far: thinner where the ring is seen from its side.
            let r_in = (
                (r.0 - wide).max(0.0),
                (r.1 - wide * (r.1 / r.0).min(1.0)).max(0.0),
            );
            (
                (at.0 + cos * r_in.0, at.1 + sin * r_in.1),
                (at.0 + cos * r.0, at.1 + sin * r.1),
            )
        };
        let strip = Strip {
            line: (0..=steps).map(place).collect(),
            worn: ((t - 0.4) / 0.6).max(0.0),
            pointed: true,
        };
        self.strip(look, &strip);
    }

    /// A blade of light from `at`, that shoots out and closes behind.
    pub fn stab(&mut self, look: &Look, at: Point, turn: f64, long: f64, wide: f64, t: f64) {
        let (sin, cos) = sin_cos(turn);
        let head = long * settle(t / 0.35);
        let tail = long * 0.85 * ((t - 0.3) / 0.7).max(0.0);
        let half = wide / 2.0 * (1.0 - 0.7 * t);
        self.around(at, long + wide, |x, y| {
            let (a, b) = (x * cos + y * sin, (y * cos - x * sin).abs());
            let s = (a - tail) / (head - tail).max(1.0);
            if !(0.0..=1.0).contains(&s) {
                return None;
            }
            // Widest two thirds of the way, and a point at each end.
            let round = if s < 0.65 { s / 0.65 } else { (1.0 - s) / 0.35 };
            let edge = (half * round * (2.0 - round)).max(0.5);
            (b <= edge).then(|| look.shade(1.1 - 0.8 * b / edge.max(1.0) - 0.35 * t))
        });
    }

    /// A star where something was hit: `rays` of light, and a long pair along `turn`.
    pub fn burst(&mut self, look: &Look, at: Point, r: f64, star: (u32, f64, f64), t: f64) {
        let (rays, turn, pair) = star;
        let mut beams = Vec::new();
        for i in 0..rays {
            // They go out one by one.
            if t > 0.45 + 0.5 * look.dice(i as i64, 9) {
                continue;
            }
            let dice = look.dice(i as i64, 3);
            let every = 360.0 / rays as f64;
            let angle = turn + every * (i as f64 + 0.5) + (dice - 0.5) * every * 0.6;
            beams.push((sin_cos(angle), r * (0.55 + 0.45 * look.dice(i as i64, 5))));
        }
        if pair > 0.0 && t < 0.85 {
            beams.push((sin_cos(turn), pair));
            beams.push((sin_cos(turn + 180.0), pair));
        }
        let grown = 0.45 + 0.55 * settle(t * 3.0);
        let core = r * 0.34 * (1.0 - t * 1.3);
        let half = (r * 0.21 * (1.0 - t)).max(0.7);
        self.around(at, r.max(pair) + 1.0, |x, y| {
            let d = (x * x + y * y).sqrt();
            let mut level = if d < core { Some(1.0) } else { None };
            for &((sin, cos), long) in &beams {
                let long = long * grown;
                let (a, b) = (x * cos + y * sin, (y * cos - x * sin).abs());
                let from = long * (t - 0.25).max(0.0);
                if a < from || a > long {
                    continue;
                }
                let edge = (half * (1.0 - a / long)).max(0.5);
                if b <= edge {
                    let light = 1.2 - 0.45 * a / long - 0.25 * b / edge - 0.3 * t;
                    level = Some(level.unwrap_or(0.0f64).max(light));
                }
            }
            level.map(|l| look.shade(l))
        });
    }

    /// A ring that opens and breaks up: on the ground, when it is wider than tall.
    pub fn ring(&mut self, look: &Look, at: Point, r: Point, wide: f64, t: f64) {
        let open = 0.3 + 0.7 * settle(t);
        let thick = (wide * (1.0 - t)).max(0.9);
        let round = 6.3 * r.0.max(r.1);
        let steps = (round * 2.0).ceil().clamp(8.0, 16384.0) as usize;
        let rows = (thick * 2.0).ceil().clamp(1.0, 512.0) as usize;
        for i in 0..steps {
            let turn = i as f64 / steps as f64;
            if look.dice((turn * round / 6.0).floor() as i64, 11) < (t - 0.45) * 1.9 {
                continue;
            }
            let (sin, cos) = sin_cos(turn * 360.0);
            for k in 0..=rows {
                let q = k as f64 / rows as f64;
                let part = (open - thick * (1.0 - q) / r.0.max(1.0)).max(0.0);
                let p = (at.0 + cos * r.0 * part, at.1 + sin * r.1 * part);
                self.put(p, look.shade(0.35 + 0.65 * q - 0.3 * t));
            }
        }
    }

    /// Balls lit from the top left, as big as `(where, radius, light added)`.
    fn puffs(&mut self, look: &Look, mut all: Vec<(Point, f64, f64)>) {
        all.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
        for (at, r, more) in all {
            if r < 0.6 {
                continue;
            }
            self.around(at, r + 1.0, |x, y| {
                let (u, v) = (x / r, y / r);
                let d = u * u + v * v;
                (d <= 1.0).then(|| {
                    let n = (1.0 - d).sqrt();
                    let facing = 0.54 * n - 0.54 * u - 0.64 * v;
                    look.shade(0.3 + 0.6 * facing + more)
                })
            });
        }
    }

    /// Dust that rolls away over the ground, rises by `rise` and settles.
    pub fn dust(&mut self, look: &Look, at: Point, r: Point, puffs: (u32, f64), rise: f64, t: f64) {
        let (count, size) = puffs;
        let all = (0..count).map(|i| {
            let i = i as i64;
            let every = 360.0 / count as f64;
            let (sin, cos) = sin_cos(every * (i as f64 + 1.6 * look.dice(i, 1)));
            let out = (0.35 + 0.65 * look.dice(i, 2)) * (0.25 + 0.75 * settle(t));
            let up = rise * t * (0.4 + 0.6 * look.dice(i, 3));
            let grown = if t < 0.25 {
                0.6 + 1.6 * t
            } else {
                (1.0 - (t - 0.25) / 0.75) * (0.8 + 0.2 * look.dice(i, 6))
            };
            let place = (at.0 + cos * r.0 * out, at.1 + sin * r.1 * out - up);
            (place, size * (0.4 + 0.6 * look.dice(i, 4)) * grown, 0.0)
        });
        self.puffs(look, all.collect());
    }

    /// Fire that swells, and turns to smoke along its ramp.
    pub fn blast(&mut self, look: &Look, at: Point, r: f64, count: u32, t: f64) {
        let all = (0..count).map(|i| {
            let i = i as i64;
            let (sin, cos) = sin_cos(137.5 * i as f64 + 50.0 * look.dice(i, 1));
            let later = 0.25 * look.dice(i, 2);
            let own = ((t - later * 0.5) / (1.0 - later * 0.5)).clamp(0.0, 1.0);
            let out = r * 0.62 * (i as f64 / count as f64).sqrt() * settle(own * 1.4);
            let grown = if own < 0.35 {
                0.35 + 0.65 * settle(own / 0.35)
            } else {
                let left = 1.0 - (own - 0.35) / 0.65;
                left * (2.0 - left)
            };
            let place = (at.0 + cos * out, at.1 + sin * out - r * 0.45 * own * own);
            let size = r * (0.3 + 0.18 * look.dice(i, 4)) * grown;
            (place, size, 0.55 - 1.0 * own)
        });
        self.puffs(look, all.collect());
    }

    /// Bits that fly off towards `turn`, within `spread` degrees, and fall.
    pub fn sparks(
        &mut self,
        look: &Look,
        at: Point,
        r: f64,
        toward: (f64, f64),
        bits: (u32, f64, f64),
        t: f64,
    ) {
        let fall = bits.2;
        for i in 0..bits.0 as i64 {
            let life = 0.55 + 0.45 * look.dice(i, 1);
            if t > life {
                continue;
            }
            let even = (i as f64 + 0.7 * look.dice(i, 2)) / bits.0 as f64;
            let (sin, cos) = sin_cos(toward.0 + (even - 0.5) * toward.1);
            let speed = r * (0.45 + 0.55 * look.dice(i, 3));
            let place = |t: f64| {
                let out = speed * (0.2 + 0.8 * settle(t));
                (at.0 + cos * out, at.1 + sin * out + fall * t * t)
            };
            let (head, back) = (place(t), place(t - 0.12));
            let long = (bits.1 * (1.0 - t / life * 0.8)).max(1.0);
            let gap = far(head, back).max(0.01);
            let steps = (long * 2.0) as usize;
            for k in (0..=steps).rev() {
                let s = k as f64 / steps.max(1) as f64;
                let p = lerp(head, back, s * (long - 1.0) / gap);
                self.put(p, look.shade(1.0 - 0.55 * s - 0.6 * t));
            }
        }
    }
}
