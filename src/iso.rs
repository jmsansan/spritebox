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
    /// How near each pixel is: `x + y + z`, which grows toward the viewer.
    pub depth: Vec<f32>,
    /// Whether what is nearer covers what is farther, rather than the later the earlier.
    pub sorted: bool,
}

/// What is this much farther still covers, when it is written later: things that lie
/// on others, and textures over the box they are on.
const TIE: f32 = 0.5;

fn near(p: Vec3) -> f64 {
    p[0] + p[1] + p[2]
}

/// The place of a texel of a top face before `turns` quarter turns, where the face is
/// now `size`.
fn unturned(mut at: (f64, f64), mut size: (f64, f64), turns: usize) -> (f64, f64) {
    for _ in 0..turns {
        at = (at.1, (size.0 - at.0 - 1e-9).max(0.0));
        size = (size.1, size.0);
    }
    at
}

impl Scene<'_> {
    pub fn project(&self, p: Vec3) -> (f64, f64) {
        (
            self.origin.0 + p[0] - p[1],
            self.origin.1 + (p[0] + p[1]) / 2.0 - p[2],
        )
    }

    /// Whether something this near shows at a pixel; it is then the nearest there.
    fn reach(&mut self, x: i64, y: i64, depth: f64) -> bool {
        if x < 0 || y < 0 || x >= self.grid.width as i64 || y >= self.grid.height as i64 {
            return false;
        }
        let depth = depth as f32;
        let old = &mut self.depth[y as usize * self.grid.width as usize + x as usize];
        if self.sorted && depth < *old - TIE {
            return false;
        }
        *old = depth;
        true
    }

    /// Starts a drawing apart, to give it an edge; [`Scene::join`] puts it back.
    pub fn part(&mut self) -> (Grid, Vec<f32>) {
        let mut empty = Grid::new(self.grid.width, self.grid.height);
        if !self.grid.marks.is_empty() {
            empty = empty.traced(true);
        }
        empty.pen = self.grid.pen;
        let depth = vec![f32::MIN; self.depth.len()];
        (
            std::mem::replace(&mut self.grid, empty),
            std::mem::replace(&mut self.depth, depth),
        )
    }

    /// Outlines what was drawn since [`Scene::part`] with `key`, over what was before.
    pub fn join(&mut self, below: (Grid, Vec<f32>), key: char) {
        let before = self.grid.clone();
        self.grid.outline(key);
        let top = std::mem::replace(&mut self.grid, below.0);
        let depth = std::mem::replace(&mut self.depth, below.1);
        let wide = top.width as i64;
        for y in 0..top.height as i64 {
            for x in 0..wide {
                let key = top.get(x, y);
                if key == EMPTY {
                    continue;
                }
                // An edge is as near as what it goes around.
                let near = [(0, 0), (0, -1), (-1, 0), (1, 0), (0, 1)]
                    .into_iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .find(|p| before.get(p.0, p.1) != EMPTY)
                    .map_or(f32::MIN, |p| depth[(p.1 * wide + p.0) as usize]);
                if self.reach(x, y, near as f64) {
                    self.grid.copy(x, y, key, &top, (x, y));
                }
            }
        }
    }

    /// Draws `other` with its corner at `(x, y)`; `depth` gives each pixel's.
    pub fn draw(&mut self, other: &Grid, x: i64, y: i64, depth: impl Fn(i64, i64) -> f64) {
        for sy in 0..other.height as i64 {
            for sx in 0..other.width as i64 {
                let key = other.get(sx, sy);
                if key != EMPTY && self.reach(x + sx, y + sy, depth(sx, sy)) {
                    self.grid.copy(x + sx, y + sy, key, other, (sx, sy));
                }
            }
        }
    }

    /// Draws a sprite standing on `at`, facing the viewer.
    pub fn stand(&mut self, at: Vec3, sprite: &Grid) {
        // It stands on the middle of its bottom edge.
        let (x, y) = self.project(at);
        let x = (x - sprite.width as f64 / 2.0 + 0.5).floor() as i64;
        let y = (y + 0.5).floor() as i64 - sprite.height as i64;
        let tall = sprite.height as i64;
        self.draw(sprite, x, y, |_, sy| near(at) + (tall - sy) as f64);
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
        turns: usize,
    ) {
        let depth = (near(p), near(a), near(b));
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
                let depth = depth.0 + depth.1 * u + depth.2 * v;
                let key = match cover {
                    Cover::Ramp(ramp) => {
                        let light = tone + i32::from(edge(u, v));
                        ramp[step(ramp, shade.level, light)]
                    }
                    Cover::Texture(t) => {
                        let (w, h) = (t.width as i64, t.height as i64);
                        let (u, v) = unturned((u, v), size, turns);
                        let key = t.get(u as i64 % w, v as i64 % h);
                        if key == EMPTY || !self.reach(x, y, depth) {
                            continue;
                        }
                        let key = self.palette.shifted(key, shade.shift + tone);
                        self.grid.copy(x, y, key, t, (u as i64 % w, v as i64 % h));
                        continue;
                    }
                };
                if self.reach(x, y, depth) {
                    self.grid.set(x, y, key);
                }
            }
        }
    }

    /// A box with its far top corner over `at`, by its faces: top, left, right. The
    /// top's texture is turned by `turns` quarters.
    pub fn solid(&mut self, at: Vec3, size: Vec3, covers: [&Cover; 3], tone: i32, turns: usize) {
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
            turns,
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
            0,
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
            0,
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
                0,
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
                0,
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
                0,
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
                0,
            ),
            Roof::Point => {}
        }
        if kind != Roof::AlongY {
            let b = [0.0, d / 2.0 / ly, -h / ly];
            let from = [x, my, top];
            let e = [1.0, 0.0, 0.0];
            let m = along(w, ly);
            self.face(from, e, b, (w, ly), slope, LEFT_SLOPE, tone, m, eave(ly), 0);
        }
        if kind != Roof::AlongX {
            let b = [w / 2.0 / lx, 0.0, -h / lx];
            let from = [mx, y + d, top];
            let e = [0.0, -1.0, 0.0];
            let m = along(d, lx);
            self.face(
                from,
                e,
                b,
                (d, lx),
                slope,
                RIGHT_SLOPE,
                tone,
                m,
                eave(lx),
                0,
            );
        }
    }

    /// An awning: a slope from one top edge of its volume down to the low one on the
    /// side `to`.
    pub fn slope(&mut self, at: Vec3, size: Vec3, to: Side, cover: &Cover, tone: i32) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let along_x = matches!(to, Side::Right | Side::RightBack);
        let (out, wide) = if along_x { (w, d) } else { (d, w) };
        let long = (out * out + h * h).sqrt();
        let (step, drop) = (out / long, -h / long);
        let top = z + h;
        // Those that fall away from the viewer are seen from above, if at all.
        let (from, down, shade) = match to {
            Side::Right => ([x, y + d, top], [step, 0.0, drop], RIGHT_SLOPE),
            Side::Left => ([x, y, top], [0.0, step, drop], LEFT_SLOPE),
            Side::RightBack => ([x + w, y + d, top], [-step, 0.0, drop], TOP),
            Side::LeftBack => ([x, y + d, top], [0.0, -step, drop], TOP),
        };
        let e = if along_x {
            [0.0, -1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let all = |_: f64, _: f64| true;
        let edge = move |_: f64, v: f64| v >= long - 1.0;
        self.face(
            from,
            e,
            down,
            (wide, long),
            cover,
            shade,
            tone,
            all,
            edge,
            0,
        );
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
            let axis = near(at) + z;
            let depth = move |_: f64, v: f64| axis + v * rx;
            self.ellipse((cx, base - z), (rx, rx / 2.0), depth, |u, v| {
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
        let middle = near(at) + r;
        let depth = move |u: f64, v: f64| middle + 1.4 * r * (1.0 - u * u - v * v).max(0.0).sqrt();
        self.ellipse((cx, base - r), (r, r), depth, |u, v| {
            let n = (1.0 - u * u - v * v).max(0.0).sqrt();
            let facing = -0.54 * u - 0.64 * v + 0.54 * n;
            let by = ((facing + 0.25) * 0.72).clamp(0.0, 0.99);
            ramp[step(ramp, by, tone)]
        });
    }

    /// Moves what is drawn by some shades, on the ground at `at`: a shadow, or light.
    /// In a sorted scene, only what lies as high as `at` takes it.
    pub fn shadow(&mut self, at: Vec3, area: Area, steps: i32) {
        let c = self.project(at);
        for y in 0..self.grid.height as i64 {
            for x in 0..self.grid.width as i64 {
                let (dx, dy) = (x as f64 + 0.5 - c.0, y as f64 + 0.5 - c.1);
                let within = match area {
                    Area::Round(r) => {
                        let rx = r * std::f64::consts::SQRT_2;
                        let (u, v) = (dx / rx, dy / (rx / 2.0));
                        u * u + v * v <= 1.0
                    }
                    Area::Square(w, d) => {
                        let (u, v) = (dy + dx / 2.0, dy - dx / 2.0);
                        u >= 0.0 && v >= 0.0 && u < w && v < d
                    }
                };
                let key = self.grid.get(x, y);
                if key == EMPTY || !within {
                    continue;
                }
                if self.sorted {
                    // Where the pixel is, from its place on the screen and its depth.
                    let i = y as usize * self.grid.width as usize + x as usize;
                    let down = y as f64 + 0.5 - self.origin.1;
                    let depth = self.depth[i] as f64;
                    let height = depth - (down + depth) / 1.5;
                    if (height - at[2]).abs() > 1.25 {
                        continue;
                    }
                }
                self.grid.tint(x, y, self.palette.shifted(key, steps));
            }
        }
    }

    fn ellipse(
        &mut self,
        c: (f64, f64),
        r: (f64, f64),
        depth: impl Fn(f64, f64) -> f64,
        key: impl Fn(f64, f64) -> char,
    ) {
        if r.0 <= 0.0 || r.1 <= 0.0 {
            return;
        }
        let low = (c.1 - r.1).floor().max(0.0) as i64;
        let high = (c.1 + r.1).ceil().min(self.grid.height as f64) as i64;
        for y in low..high {
            for x in 0..self.grid.width as i64 {
                let u = (x as f64 + 0.5 - c.0) / r.0;
                let v = (y as f64 + 0.5 - c.1) / r.1;
                if u * u + v * v <= 1.0 && self.reach(x, y, depth(u, v)) {
                    self.grid.set(x, y, key(u, v));
                }
            }
        }
    }
}

/// The ground that a shadow covers: a circle around its place, or from it on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Area {
    Round(f64),
    Square(f64, f64),
}

/// A side of a box, by where it is seen when the box is not turned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Side {
    Right,
    Left,
    RightBack,
    LeftBack,
}

impl Side {
    /// In the order a clockwise quarter turn takes them.
    pub const ALL: [Side; 4] = [Side::Right, Side::Left, Side::RightBack, Side::LeftBack];

    pub fn turned(self, turns: usize) -> Side {
        Side::ALL[(self as usize + turns) % 4]
    }
}

/// Where a volume is after `turns` quarter turns of the ground it stands on, which is
/// `ground` before them.
pub(crate) fn turned(
    mut at: Vec3,
    mut size: (f64, f64),
    mut ground: (f64, f64),
    turns: usize,
) -> (Vec3, (f64, f64)) {
    for _ in 0..turns {
        at = [ground.1 - at[1] - size.1, at[0], at[2]];
        size = (size.1, size.0);
        ground = (ground.1, ground.0);
    }
    (at, size)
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
