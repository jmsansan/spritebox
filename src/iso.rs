//! Isometric solids, 2:1: boxes, roofs, columns and balls, with drawn textures
//! projected onto their faces.
//!
//! `x` runs down to the right on the screen, `y` down to the left and `z` up; one
//! unit is one pixel across. Only basic operations and `sqrt`, as in figures.

use crate::rig::Grid;
use crate::sprite::EMPTY;

pub(crate) type Vec3 = [f64; 3];

/// What a face is covered with.
pub(crate) enum Cover<'c> {
    Ramp(&'c [char]),
    /// Repeated over the face.
    Texture(&'c Grid),
}

/// A face's place among the shades: by its ramp's length, and for textures.
#[derive(Clone, Copy)]
struct Shade {
    level: f64,
    shift: i32,
}

const TOP: Shade = Shade {
    level: 0.75,
    shift: 0,
};
const LEFT: Shade = Shade {
    level: 0.5,
    shift: 0,
};
const RIGHT: Shade = Shade {
    level: 0.25,
    shift: -1,
};
const LEFT_SLOPE: Shade = Shade {
    level: 0.62,
    shift: 0,
};
const RIGHT_SLOPE: Shade = Shade {
    level: 0.38,
    shift: -1,
};

pub(crate) struct Scene<'s> {
    pub grid: Grid,
    /// Where `(0, 0, 0)` is on the canvas.
    pub origin: (f64, f64),
    /// Its ramps are what textures are shaded along.
    pub palette: &'s crate::Palette,
}

impl Scene<'_> {
    pub fn project(&self, p: Vec3) -> (f64, f64) {
        (
            self.origin.0 + p[0] - p[1],
            self.origin.1 + (p[0] + p[1]) / 2.0 - p[2],
        )
    }

    /// Covers the face from `p` along `a` and `b`, one texel each, `size` texels.
    /// `mask` leaves texels out; `edge` lightens the ones it names.
    #[allow(clippy::too_many_arguments)]
    fn face(
        &mut self,
        p: Vec3,
        a: Vec3,
        b: Vec3,
        size: (f64, f64),
        cover: &Cover,
        shade: Shade,
        tone: i32,
        mask: impl Fn(f64, f64) -> bool,
        edge: impl Fn(f64, f64) -> bool,
    ) {
        let flat = |v: Vec3| (v[0] - v[1], (v[0] + v[1]) / 2.0 - v[2]);
        let (o, a, b) = (self.project(p), flat(a), flat(b));
        let det = a.0 * b.1 - a.1 * b.0;
        if det == 0.0 {
            return;
        }
        let corners = [(0.0, 0.0), (size.0, 0.0), (0.0, size.1), size];
        let ys = corners.map(|(u, v)| o.1 + a.1 * u + b.1 * v);
        let low = ys.iter().fold(f64::MAX, |m, &y| m.min(y)).floor().max(0.0) as i64;
        let high = ys.iter().fold(f64::MIN, |m, &y| m.max(y)).ceil();
        let high = high.min(self.grid.height as f64) as i64;
        let xs = corners.map(|(u, v)| o.0 + a.0 * u + b.0 * v);
        let left = xs.iter().fold(f64::MAX, |m, &x| m.min(x)).floor().max(0.0) as i64;
        let right = xs.iter().fold(f64::MIN, |m, &x| m.max(x)).ceil();
        let right = right.min(self.grid.width as f64) as i64;
        for y in low..high {
            for x in left..right {
                let (dx, dy) = (x as f64 + 0.5 - o.0, y as f64 + 0.5 - o.1);
                let u = (dx * b.1 - dy * b.0) / det;
                let v = (dy * a.0 - dx * a.1) / det;
                if u < 0.0 || v < 0.0 || u >= size.0 || v >= size.1 || !mask(u, v) {
                    continue;
                }
                let key = match cover {
                    Cover::Ramp(ramp) => {
                        let light = tone + i32::from(edge(u, v));
                        ramp[step(ramp, shade.level, light)]
                    }
                    Cover::Texture(t) => {
                        let (w, h) = (t.width as i64, t.height as i64);
                        let key = t.get(u as i64 % w, v as i64 % h);
                        if key == EMPTY {
                            continue;
                        }
                        let key = self.palette.shifted(key, shade.shift + tone);
                        self.grid.copy(x, y, key, t, (u as i64 % w, v as i64 % h));
                        continue;
                    }
                };
                self.grid.set(x, y, key);
            }
        }
    }

    /// A box with its far top corner over `at`, by its faces: top, left, right.
    pub fn solid(&mut self, at: Vec3, size: Vec3, covers: [&Cover; 3], tone: i32) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let all = |_: f64, _: f64| true;
        self.face(
            [x, y, z + h],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            (w, d),
            covers[0],
            TOP,
            tone,
            all,
            // The edges where the top meets the faces below catch the light.
            |u, v| u >= w - 1.0 || v >= d - 1.0,
        );
        self.face(
            [x, y + d, z + h],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            (w, h),
            covers[1],
            LEFT,
            tone,
            all,
            |u, _| u >= w - 1.0,
        );
        self.face(
            [x + w, y + d, z + h],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
            (d, h),
            covers[2],
            RIGHT,
            tone,
            all,
            |_, _| false,
        );
    }

    /// A roof with its ridge along `x` (`along_x`) or `y`, or with four slopes that
    /// meet in a point. `end` covers the gable.
    pub fn roof(
        &mut self,
        at: Vec3,
        size: Vec3,
        kind: Roof,
        slope: &Cover,
        end: &Cover,
        tone: i32,
    ) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let (mx, my) = (x + w / 2.0, y + d / 2.0);
        // One texel down a slope is one pixel down the screen.
        let (lx, ly) = (h + w / 4.0, h + d / 4.0);
        let point = kind == Roof::Point;
        let top = z + h;
        let along = |across: f64, long: f64| {
            move |u: f64, v: f64| !point || (u - across / 2.0).abs() <= v / long * across / 2.0
        };
        let eave = |long: f64| move |_: f64, v: f64| v >= long - 1.0;
        // Far slopes first: they show only when the roof is low.
        if kind != Roof::AlongY {
            let b = [0.0, -d / 2.0 / ly, -h / ly];
            let from = [x, my, top];
            let e = [1.0, 0.0, 0.0];
            self.face(
                from,
                e,
                b,
                (w, ly),
                slope,
                TOP,
                tone,
                along(w, ly),
                eave(f64::MAX),
            );
        }
        if kind != Roof::AlongX {
            let b = [-w / 2.0 / lx, 0.0, -h / lx];
            let from = [mx, y + d, top];
            let e = [0.0, -1.0, 0.0];
            self.face(
                from,
                e,
                b,
                (d, lx),
                slope,
                TOP,
                tone,
                along(d, lx),
                eave(f64::MAX),
            );
        }
        match kind {
            Roof::AlongX => self.face(
                [x + w, y + d, top],
                [0.0, -1.0, 0.0],
                [0.0, 0.0, -1.0],
                (d, h),
                end,
                RIGHT,
                tone,
                |u, v| (u - d / 2.0).abs() * h <= v * d / 2.0,
                |_, _| false,
            ),
            Roof::AlongY => self.face(
                [x, y + d, top],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                (w, h),
                end,
                LEFT,
                tone,
                |u, v| (u - w / 2.0).abs() * h <= v * w / 2.0,
                |_, _| false,
            ),
            Roof::Point => {}
        }
        if kind != Roof::AlongY {
            let b = [0.0, d / 2.0 / ly, -h / ly];
            let from = [x, my, top];
            let e = [1.0, 0.0, 0.0];
            let m = along(w, ly);
            self.face(from, e, b, (w, ly), slope, LEFT_SLOPE, tone, m, eave(ly));
        }
        if kind != Roof::AlongX {
            let b = [w / 2.0 / lx, 0.0, -h / lx];
            let from = [mx, y + d, top];
            let e = [0.0, -1.0, 0.0];
            let m = along(d, lx);
            self.face(from, e, b, (d, lx), slope, RIGHT_SLOPE, tone, m, eave(lx));
        }
    }

    /// An awning: a slope from the far top edge of its volume down to the near low
    /// one, over a wall on the left or the right.
    pub fn slope(&mut self, at: Vec3, size: Vec3, right: bool, cover: &Cover, tone: i32) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let out = if right { w } else { d };
        let long = (out * out + h * h).sqrt();
        let all = |_: f64, _: f64| true;
        let edge = move |_: f64, v: f64| v >= long - 1.0;
        let (step, drop) = (out / long, -h / long);
        if right {
            let (from, e) = ([x, y + d, z + h], [0.0, -1.0, 0.0]);
            let b = [step, 0.0, drop];
            self.face(from, e, b, (d, long), cover, RIGHT_SLOPE, tone, all, edge);
        } else {
            let (from, e) = ([x, y, z + h], [1.0, 0.0, 0.0]);
            let b = [0.0, step, drop];
            self.face(from, e, b, (w, long), cover, LEFT_SLOPE, tone, all, edge);
        }
    }

    /// Darkens everything drawn by `steps`, less the nearer it is to a light: its
    /// place and how far it reaches. Keys outside ramps shine as they are.
    pub fn night(&mut self, steps: i32, lights: &[(Vec3, f64)]) {
        // An ordered pattern, so that light fades in dots rather than rings.
        const DOTS: [[f64; 4]; 4] = [
            [0.0, 0.5, 0.125, 0.625],
            [0.75, 0.25, 0.875, 0.375],
            [0.1875, 0.6875, 0.0625, 0.5625],
            [0.9375, 0.4375, 0.8125, 0.3125],
        ];
        let lights: Vec<_> = lights
            .iter()
            .map(|&(at, r)| (self.project(at), r * std::f64::consts::SQRT_2))
            .collect();
        for y in 0..self.grid.height as i64 {
            for x in 0..self.grid.width as i64 {
                let key = self.grid.get(x, y);
                if key == EMPTY {
                    continue;
                }
                let gain = lights.iter().fold(0.0, |sum, ((cx, cy), r)| {
                    let u = (x as f64 + 0.5 - cx) / r;
                    let v = (y as f64 + 0.5 - cy) / (r * 0.62);
                    sum + (1.0 - (u * u + v * v).sqrt()).max(0.0)
                });
                let dot = DOTS[(y % 4) as usize][(x % 4) as usize];
                let lit = (gain * (steps as f64 + 2.0) + dot * 0.6).floor() as i32;
                let shift = lit.min(steps) - steps;
                self.grid.tint(x, y, self.palette.shifted(key, shift));
            }
        }
    }

    /// A column standing with the centre of its base at `at`, of radius `r.0` at the
    /// base and `r.1` at the top.
    pub fn column(&mut self, at: Vec3, r: (f64, f64), height: f64, ramp: &[char], tone: i32) {
        let (cx, base) = self.project(at);
        let levels = height.ceil() as i64;
        for level in 0..=levels {
            let z = (level as f64).min(height);
            let radius = r.0 + (r.1 - r.0) * if height > 0.0 { z / height } else { 1.0 };
            // A circle on the ground is an ellipse √2 as wide, half as tall as wide.
            let rx = radius * std::f64::consts::SQRT_2;
            let last = level == levels;
            self.ellipse((cx, base - z), (rx, rx / 2.0), |u, v| {
                let by = if last {
                    let rim = i32::from(v > 0.0 && u * u + v * v > 0.72 && rx > 3.0);
                    return ramp[step(ramp, TOP.level, tone + rim)];
                } else {
                    let facing = -0.6 * u + 0.8 * (1.0 - u * u).max(0.0).sqrt();
                    ((facing + 0.25) * 0.62).clamp(0.0, 0.99)
                };
                ramp[step(ramp, by, tone)]
            });
        }
    }

    /// A ball standing on `at`, of radius `r` pixels.
    pub fn ball(&mut self, at: Vec3, r: f64, ramp: &[char], tone: i32) {
        let (cx, base) = self.project(at);
        self.ellipse((cx, base - r), (r, r), |u, v| {
            let n = (1.0 - u * u - v * v).max(0.0).sqrt();
            let facing = -0.54 * u - 0.64 * v + 0.54 * n;
            let by = ((facing + 0.25) * 0.72).clamp(0.0, 0.99);
            ramp[step(ramp, by, tone)]
        });
    }

    /// Moves what is drawn by some shades, in a circle on the ground: a shadow, or
    /// light.
    pub fn shadow(&mut self, at: Vec3, r: f64, steps: i32) {
        let c = self.project(at);
        let rx = r * std::f64::consts::SQRT_2;
        for y in 0..self.grid.height as i64 {
            for x in 0..self.grid.width as i64 {
                let u = (x as f64 + 0.5 - c.0) / rx;
                let v = (y as f64 + 0.5 - c.1) / (rx / 2.0);
                let key = self.grid.get(x, y);
                if key != EMPTY && u * u + v * v <= 1.0 {
                    self.grid.tint(x, y, self.palette.shifted(key, steps));
                }
            }
        }
    }

    fn ellipse(&mut self, c: (f64, f64), r: (f64, f64), key: impl Fn(f64, f64) -> char) {
        if r.0 <= 0.0 || r.1 <= 0.0 {
            return;
        }
        let low = (c.1 - r.1).floor().max(0.0) as i64;
        let high = (c.1 + r.1).ceil().min(self.grid.height as f64) as i64;
        for y in low..high {
            for x in 0..self.grid.width as i64 {
                let u = (x as f64 + 0.5 - c.0) / r.0;
                let v = (y as f64 + 0.5 - c.1) / r.1;
                if u * u + v * v <= 1.0 {
                    self.grid.set(x, y, key(u, v));
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Roof {
    AlongX,
    AlongY,
    Point,
}

fn step(ramp: &[char], level: f64, tone: i32) -> usize {
    let step = (level * ramp.len() as f64).floor() as i32;
    (step + tone).clamp(0, ramp.len() as i32 - 1) as usize
}
