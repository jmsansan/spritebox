//! Figures: sprites built from named parts with a material, shaded by one light.
//!
//! Only `+ - * /`, comparisons, `floor` and `sqrt` are used on floating point, which
//! IEEE 754 rounds the same way everywhere, so the pixels are the same on every
//! platform.

use std::rc::Rc;

use crate::rig::Grid;
use crate::sprite::EMPTY;

/// Where the light of a figure comes from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Light {
    /// -1 when the light comes from the left, 1 from the right, 0 from neither.
    pub x: i32,
    /// -1 when the light comes from the top, 1 from the bottom, 0 from neither.
    pub y: i32,
}

impl Light {
    pub const NAMES: [(&'static str, Light); 6] = [
        ("top-left", Light { x: -1, y: -1 }),
        ("top", Light { x: 0, y: -1 }),
        ("top-right", Light { x: 1, y: -1 }),
        ("left", Light { x: -1, y: 0 }),
        ("right", Light { x: 1, y: 0 }),
        ("front", Light { x: 0, y: 0 }),
    ];

    fn vector(self) -> [f64; 3] {
        let v = [self.x as f64 * 0.55, self.y as f64 * 0.65, 0.55];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / n, v[1] / n, v[2] / n]
    }
}

pub(crate) type Point = (f64, f64);

/// The shape of a part, in pixels from the figure's top left corner: pixel `(x, y)`
/// covers `x..x+1` and `y..y+1`, and is drawn when its centre is inside.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    Ellipse {
        at: Point,
        r: Point,
    },
    /// Two circles and what lies between them.
    Capsule {
        from: Point,
        to: Point,
        r: Point,
    },
    /// A flat face with a beveled edge `bevel` pixels wide.
    Polygon {
        points: Vec<Point>,
        bevel: f64,
    },
    /// A body along a smooth curve through points with their radii.
    Tube(Vec<(Point, f64)>),
    /// What a smooth closed curve through the points surrounds, puffed up.
    Blob(Vec<Point>),
    /// A web between two smooth curves, from its base to its tips, with rays across
    /// it, and `notch` pixels cut from the tips between rays.
    Fin {
        base: Vec<Point>,
        tips: Vec<Point>,
        rays: u32,
        notch: f64,
    },
    /// A line one pixel thick between two pixels, both included.
    Line {
        from: (i64, i64),
        to: (i64, i64),
    },
    /// Pixels drawn by hand.
    Art(Art),
}

/// Pixels drawn by hand, that go as whole pixels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Art {
    grid: Rc<Grid>,
    at: (i64, i64),
    /// The point that all of it goes with, without leaning.
    stiff: Option<Point>,
    /// The height below which its rows hang, and go as the one there does.
    hem: Option<f64>,
    went: Went,
    /// Whether it is seen the other way round, and what is added to its columns then.
    flip: bool,
    shift: i64,
}

/// How drawn pixels have gone from where they were drawn.
#[derive(Clone, Debug, PartialEq)]
enum Went {
    /// Each row by whole pixels.
    Rows(Vec<(i64, i64)>),
    /// Turned or stretched: where its middle is, and a pixel across and down.
    Turned(Point, Point, Point),
}

/// Leaning less than this, in the sine of the angle, moves rows; more turns the pixels.
/// What hangs from a hem leans more before it does.
const LEANS: f64 = 0.5;
const HANGS: f64 = 0.68;

impl Art {
    pub fn new(grid: Grid, at: (i64, i64), stiff: Option<Point>, hem: Option<f64>) -> Art {
        Art {
            went: Went::Rows(vec![(0, 0); grid.height as usize]),
            grid: Rc::new(grid),
            at,
            stiff,
            hem,
            flip: false,
            shift: 0,
        }
    }

    fn size(&self) -> Point {
        (self.grid.width as f64, self.grid.height as f64)
    }

    fn middle(&self) -> Point {
        let (w, h) = self.size();
        (self.at.0 as f64 + w / 2.0, self.at.1 as f64 + h / 2.0)
    }

    /// What `f` does to each of its points, in whole pixels unless it turns a lot. Its
    /// rows keep their pixels, so that a face or a fold is the same in every frame.
    fn moved(&self, f: impl Fn(Point) -> Point) -> Art {
        let nearest = |n: f64| (n + 0.5).floor() as i64;
        let (w, h) = self.size();
        let middle = self.middle();
        let held = self.stiff.unwrap_or(middle);
        let span = |by: Point, n: f64| {
            let (a, b) = (
                f((held.0 - by.0 / 2.0, held.1 - by.1 / 2.0)),
                f((held.0 + by.0 / 2.0, held.1 + by.1 / 2.0)),
            );
            ((b.0 - a.0) / n, (b.1 - a.1) / n)
        };
        let (across, down) = (span((w, 0.0), w), span((0.0, h), h));
        let long = away(down, (0.0, 0.0)).max(1e-9);
        let lean = (down.0 / long).abs();
        let upright = down.1 > 0.0 && lean < if self.hem.is_some() { HANGS } else { LEANS };
        let wide = (across.0 - 1.0).abs() < 0.14;
        let by = |p: Point| {
            let q = f(p);
            (nearest(q.0 - p.0), nearest(q.1 - p.1))
        };
        let went = if self.stiff.is_some() && upright {
            Went::Rows(vec![by(held); self.grid.height as usize])
        } else if upright && (wide || self.stiff.is_some()) && (w <= h * 1.5 || lean < 0.04) {
            let rows = 0..self.grid.height as i64;
            Went::Rows(
                rows.map(|y| (self.at.1 + y) as f64 + 0.5)
                    .map(|y| by((middle.0, self.hem.map_or(y, |hem| y.min(hem)))))
                    .collect(),
            )
        } else {
            Went::Turned(f(middle), across, down)
        };
        Art {
            went,
            ..self.clone()
        }
    }

    fn mirrored(&self, axis: f64) -> Art {
        Art {
            flip: !self.flip,
            shift: (2.0 * axis) as i64 - 1 - self.shift,
            ..self.clone()
        }
    }

    /// How low it reaches, without its last row, which is its own outline: other shapes
    /// are outlined below what they say.
    fn lowest(&self) -> f64 {
        let w = self.grid.width as usize;
        let rows = self.grid.keys.chunks(w.max(1)).enumerate();
        let drawn = rows.filter(|(_, row)| row.iter().any(|&k| k != EMPTY));
        match &self.went {
            Went::Rows(by) => drawn
                .map(|(y, _)| (self.at.1 + y as i64 + by[y].1) as f64)
                .fold(f64::MIN, f64::max),
            Went::Turned(at, across, down) => {
                let (w, h) = self.size();
                drawn
                    .flat_map(|(y, row)| {
                        let left = row.iter().position(|&k| k != EMPTY).unwrap_or(0);
                        let right = row.iter().rposition(|&k| k != EMPTY).unwrap_or(0) + 1;
                        [(left, y), (right, y), (left, y + 1), (right, y + 1)]
                    })
                    .map(|(x, y)| {
                        let (u, v) = (x as f64 - w / 2.0, y as f64 - h / 2.0);
                        at.1 + u * across.1 + v * down.1 - 1.0
                    })
                    .fold(f64::MIN, f64::max)
            }
        }
    }

    fn cost(&self, canvas: u64) -> u64 {
        let area = self.grid.keys.len() as u64;
        match self.went {
            Went::Rows(_) => area * 8,
            Went::Turned(..) => area * 80 + canvas,
        }
    }

    /// Each pixel that it covers, and its key.
    fn pixels(&self, width: u32, height: u32, mut put: impl FnMut(u32, u32, char)) {
        let mut set = |x: i64, y: i64, key: char| {
            let x = if self.flip { -x } else { x } + self.shift;
            if key != EMPTY && (0..width as i64).contains(&x) && (0..height as i64).contains(&y) {
                put(x as u32, y as u32, key);
            }
        };
        match &self.went {
            Went::Rows(by) => {
                let mut before: Option<i64> = None;
                for (y, by) in by.iter().enumerate() {
                    let to = self.at.1 + y as i64 + by.1;
                    // Rows that spread leave no gap between them.
                    let from =
                        before.map_or(to, |b| if to > b { (b + 1).max(to - 16) } else { to });
                    before = Some(to);
                    for row in from..=to {
                        for x in 0..self.grid.width as i64 {
                            set(self.at.0 + x + by.0, row, self.grid.get(x, y as i64));
                        }
                    }
                }
            }
            Went::Turned(at, across, down) => {
                let (w, h) = self.size();
                let det = across.0 * down.1 - across.1 * down.0;
                if det.abs() < 1e-6 {
                    return;
                }
                // Enlarged with Scale2x, so that its lines stay lines when it is turned.
                let (large, by) = match self.grid.keys.len() <= 4096 {
                    true => (self.grid.scale2x().scale2x().scale2x(), 8.0),
                    false => (self.grid.scale2x(), 2.0),
                };
                let reach = |a: f64, b: f64| (a.abs() * w + b.abs() * h) / 2.0 + 1.0;
                let range = |at: f64, reach: f64, least: f64, most: f64| {
                    let from = (at - reach).floor().clamp(least, most) as i64;
                    from..(at + reach).ceil().clamp(least, most) as i64
                };
                // Before it is mirrored, it may be out of the canvas.
                let (left, right) = match self.flip {
                    true => (self.shift - width as i64, self.shift + 1),
                    false => (-self.shift, width as i64 - self.shift),
                };
                for y in range(at.1, reach(across.1, down.1), 0.0, height as f64) {
                    for x in range(at.0, reach(across.0, down.0), left as f64, right as f64) {
                        let (dx, dy) = (x as f64 + 0.5 - at.0, y as f64 + 0.5 - at.1);
                        let u = (dx * down.1 - dy * down.0) / det + w / 2.0;
                        let v = (dy * across.0 - dx * across.1) / det + h / 2.0;
                        set(
                            x,
                            y,
                            large.get((u * by).floor() as i64, (v * by).floor() as i64),
                        );
                    }
                }
            }
        }
    }
}

impl Shape {
    /// The shape mirrored around the vertical line at `axis`.
    pub fn mirrored(&self, axis: f64) -> Shape {
        let flip = |p: Point| (2.0 * axis - p.0, p.1);
        match self {
            Shape::Ellipse { at, r } => Shape::Ellipse {
                at: flip(*at),
                r: *r,
            },
            Shape::Capsule { from, to, r } => Shape::Capsule {
                from: flip(*from),
                to: flip(*to),
                r: *r,
            },
            Shape::Polygon { points, bevel } => Shape::Polygon {
                points: points.iter().map(|&p| flip(p)).collect(),
                bevel: *bevel,
            },
            // The other way round, so that their undersides stay below.
            Shape::Tube(points) => {
                Shape::Tube(points.iter().rev().map(|&(p, r)| (flip(p), r)).collect())
            }
            Shape::Blob(points) => Shape::Blob(points.iter().map(|&p| flip(p)).collect()),
            Shape::Fin {
                base,
                tips,
                rays,
                notch,
            } => Shape::Fin {
                base: base.iter().map(|&p| flip(p)).collect(),
                tips: tips.iter().map(|&p| flip(p)).collect(),
                rays: *rays,
                notch: *notch,
            },
            Shape::Line { from, to } => {
                // Pixel x covers x..x+1, so its mirror image starts at 2·axis - x - 1.
                let flip = |p: (i64, i64)| ((2.0 * axis) as i64 - p.0 - 1, p.1);
                Shape::Line {
                    from: flip(*from),
                    to: flip(*to),
                }
            }
            Shape::Art(art) => Shape::Art(art.mirrored(axis)),
        }
    }

    /// The shape with each of its points moved.
    pub fn map(&self, f: impl Fn(Point) -> Point) -> Shape {
        let all = |points: &[Point]| points.iter().map(|&p| f(p)).collect::<Vec<_>>();
        let mut shape = self.clone();
        match &mut shape {
            Shape::Ellipse { at, .. } => *at = f(*at),
            Shape::Capsule { from, to, .. } => (*from, *to) = (f(*from), f(*to)),
            Shape::Polygon { points, .. } | Shape::Blob(points) => *points = all(points),
            Shape::Tube(points) => {
                for (p, _) in points {
                    *p = f(*p);
                }
            }
            Shape::Fin { base, tips, .. } => (*base, *tips) = (all(base), all(tips)),
            Shape::Line { from, to } => {
                for p in [from, to] {
                    let q = f((p.0 as f64 + 0.5, p.1 as f64 + 0.5));
                    *p = (q.0.floor() as i64, q.1.floor() as i64);
                }
            }
            Shape::Art(art) => *art = art.moved(&f),
        }
        shape
    }

    /// Its lowest point.
    pub fn lowest(&self) -> f64 {
        let most = |points: &[Point]| points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        match self {
            Shape::Ellipse { at, r } => at.1 + r.1,
            Shape::Capsule { from, to, r } => (from.1 + r.0).max(to.1 + r.1),
            Shape::Tube(points) => points.iter().map(|(p, r)| p.1 + r).fold(f64::MIN, f64::max),
            Shape::Polygon { points, .. } | Shape::Blob(points) => most(points),
            Shape::Fin { base, tips, .. } => most(base).max(most(tips)),
            Shape::Line { from, to } => from.1.max(to.1) as f64 + 1.0,
            Shape::Art(art) => art.lowest(),
        }
    }

    /// Where a part is held when it swings: the thicker end of a tube, the start of a line or a capsule,
    /// the middle of a fin's base, or the middle.
    pub fn pivot(&self) -> Point {
        let middle = |points: &[Point]| {
            let n = points.len().max(1) as f64;
            let sum = points
                .iter()
                .fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
            (sum.0 / n, sum.1 / n)
        };
        match self {
            Shape::Ellipse { at, .. } => *at,
            Shape::Capsule { from, .. } => *from,
            Shape::Tube(points) => {
                let (first, last) = (points[0], points[points.len() - 1]);
                if last.1 > first.1 { last.0 } else { first.0 }
            }
            Shape::Polygon { points, .. } | Shape::Blob(points) => middle(points),
            Shape::Fin { base, .. } => middle(base),
            Shape::Line { from, .. } => (from.0 as f64 + 0.5, from.1 as f64 + 0.5),
            Shape::Art(art) => art.stiff.unwrap_or(art.middle()),
        }
    }

    /// Each of its points, in the order written.
    pub fn points(&self) -> Vec<Point> {
        match self {
            Shape::Ellipse { at, .. } => vec![*at],
            Shape::Capsule { from, to, .. } => vec![*from, *to],
            Shape::Tube(points) => points.iter().map(|p| p.0).collect(),
            Shape::Polygon { points, .. } | Shape::Blob(points) => points.clone(),
            Shape::Fin { base, tips, .. } => base.iter().chain(tips).copied().collect(),
            Shape::Line { from, to } => [from, to]
                .map(|p| (p.0 as f64 + 0.5, p.1 as f64 + 0.5))
                .to_vec(),
            Shape::Art(art) => {
                let ((x, y), (w, h)) = ((art.at.0 as f64, art.at.1 as f64), art.size());
                vec![(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
            }
        }
    }

    /// Where it hangs from, for a part that trails behind what carries it.
    pub fn hung(&self) -> Hung {
        match self {
            Shape::Polygon { points, .. } | Shape::Blob(points) => {
                let ys = || points.iter().map(|p| p.1);
                let top = ys().fold(f64::MAX, f64::min);
                Hung::Along(top, ys().fold(f64::MIN, f64::max))
            }
            Shape::Art(art) => {
                let top = art.at.1 as f64;
                Hung::Along(top, top + art.size().1)
            }
            _ => {
                let at = self.pivot();
                let far = self.points().into_iter().map(|p| away(p, at));
                Hung::From(at, far.fold(0.0, f64::max))
            }
        }
    }

    /// How much work drawing the shape is, on a canvas of this size. A test against an
    /// edge is an eighth of what drawing a pixel is.
    pub fn cost(&self, width: u32, height: u32) -> u64 {
        let canvas = width as u64 * height as u64;
        match self {
            Shape::Polygon { points, .. } => canvas + canvas * points.len() as u64 / 8,
            Shape::Tube(points) => {
                // Each step of about a pixel is a square around it.
                let steps = 6 * points.len() as u64 + travel(points.iter().map(|p| p.0));
                let r = points.iter().map(|p| p.1).fold(0.0, f64::max).min(4096.0);
                let square = (2.0 * r + 4.0) as u64;
                let line: Vec<Point> = points.iter().map(|p| p.0).collect();
                let (left, top, right, bottom) = bounds(&line, r + 8.0, width, height);
                (right - left) as u64 * (bottom - top) as u64
                    + steps * (square * square).min(canvas) / 8
            }
            Shape::Blob(points) => {
                let steps = 6 * points.len() as u64 + travel(points.iter().copied());
                let (l, t, r, b) = bounds(points, 8.0, width, height);
                (r - l) as u64 * (b - t) as u64 * (8 + steps + sweeps(r - l, b - t) as u64) / 8
            }
            Shape::Fin { base, tips, .. } => {
                let long = 16 + travel(base.iter().copied()) + travel(tips.iter().copied());
                let reach = travel([base[0], tips[0]].into_iter())
                    + travel([base[base.len() - 1], tips[tips.len() - 1]].into_iter());
                canvas + 9 * long.min(1400) * (reach + long).min(1400)
            }
            Shape::Art(art) => art.cost(canvas),
            _ => canvas,
        }
    }

    /// The surface at each covered pixel.
    fn spots(&self, width: u32, height: u32, mut put: impl FnMut(u32, u32, Spot)) {
        match self {
            Shape::Ellipse { at, r } => each(width, height, |x, y, px, py| {
                let (a, b) = ((px - at.0) / r.0, (py - at.1) / r.1);
                if let Some(n) = round(a, b) {
                    let half = r.1 * (1.0 - a * a).max(0.0).sqrt();
                    put(x, y, Spot::new(n, (a + 1.0) * r.0, b * r.1, half));
                }
            }),
            Shape::Capsule { from, to, r } => {
                tube(&[(*from, r.0), (*to, r.1)], width, height, put);
            }
            Shape::Tube(points) => {
                let line = smooth(points, false, |a, b, t| {
                    (lerp(a.0, b.0, t), a.1 + (b.1 - a.1) * t)
                });
                tube(&line, width, height, put);
            }
            Shape::Polygon { points, bevel } => {
                let top = points.iter().map(|p| p.1).fold(f64::MAX, f64::min);
                let bottom = points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
                let left = points.iter().map(|p| p.0).fold(f64::MAX, f64::min);
                let (middle, half) = ((top + bottom) / 2.0, (bottom - top) / 2.0);
                each(width, height, |x, y, px, py| {
                    if let Some(n) = face(points, *bevel, px, py) {
                        put(x, y, Spot::new(n, px - left, py - middle, half));
                    }
                });
            }
            Shape::Blob(points) => {
                let line: Vec<Point> = smooth(
                    &points.iter().map(|&p| (p, 0.0)).collect::<Vec<_>>(),
                    true,
                    |a, _, _| a,
                )
                .into_iter()
                .map(|p| p.0)
                .collect();
                puff(&line, width, height, put);
            }
            Shape::Fin {
                base,
                tips,
                rays,
                notch,
            } => web(base, tips, *rays, *notch, width, height, put),
            Shape::Line { from, to } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let steps = dx.abs().max(dy.abs());
                // Rounded to nearest, ties up, from whichever end is written first.
                let place = |i: i64, d: i64| (2 * i * d + steps).div_euclid(2 * steps.max(1));
                for i in 0..=steps.min(width as i64 * 4 + height as i64 * 4 + 200_000) {
                    let (x, y) = if dy.abs() == steps && steps > 0 {
                        (from.0 + place(i, dx), from.1 + i * dy.signum())
                    } else {
                        (from.0 + i * dx.signum(), from.1 + place(i, dy))
                    };
                    if (0..width as i64).contains(&x) && (0..height as i64).contains(&y) {
                        let n = [0.0, 0.0, 1.0];
                        put(x as u32, y as u32, Spot::new(n, i as f64, 0.0, 1.0));
                    }
                }
            }
            Shape::Art(art) => art.pixels(width, height, |x, y, key| {
                let mut spot = Spot::new([0.0, 0.0, 1.0], 0.0, 0.0, 1.0);
                spot.bias = key as i32;
                put(x, y, spot);
            }),
        }
    }
}

/// What holds a part that trails: cloth hangs from the line of its top, and the rest
/// from a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hung {
    /// The heights of its top and its bottom.
    Along(f64, f64),
    /// The point, and how far the farthest is from it.
    From(Point, f64),
}

impl Hung {
    /// What a point of the part hangs from, and how loose it is there, 0 to 1.
    pub fn point(&self, p: Point) -> (Point, f64) {
        match *self {
            Hung::Along(top, bottom) => {
                let t = ((p.1 - top) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
                ((p.0, top), t * t)
            }
            Hung::From(at, far) => (at, (away(p, at) / far.max(1.0)).min(1.0)),
        }
    }
}

/// How far a point is from another.
pub(crate) fn away(p: Point, from: Point) -> f64 {
    let (x, y) = (p.0 - from.0, p.1 - from.1);
    (x * x + y * y).sqrt()
}

/// How a figure is bent: each point goes up and down as a wave along the figure, and
/// sideways as a wave down it, more the farther it is from where it is held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Bend {
    /// How far, the length of the wave, and where it is held.
    pub rise: Option<(f64, f64, f64)>,
    pub sway: Option<(f64, f64, f64)>,
    /// Up and down as a whole.
    pub bob: f64,
    /// How many times it does so in a cycle.
    pub times: f64,
    /// How much of its cycle has gone, in degrees.
    pub phase: f64,
    /// The figure's size.
    pub size: (f64, f64),
}

impl Bend {
    pub fn point(&self, p: Point) -> Point {
        let wave = |spec: Option<(f64, f64, f64)>, place: f64, size: f64| {
            spec.map_or(0.0, |(far, length, held)| {
                let away = (place - held).abs() / held.max(size - held).max(1.0);
                let angle = place / length * 360.0 + self.phase;
                far * away.min(1.0) * crate::rig::sin_cos(angle).0
            })
        };
        (
            p.0 + wave(self.sway, p.1, self.size.1),
            p.1 + wave(self.rise, p.0, self.size.0)
                + self.bob * crate::rig::sin_cos(self.phase * self.times).0,
        )
    }
}

/// A point turned around another; angles are clockwise on the screen.
pub(crate) fn turn(p: Point, around: Point, degrees: f64) -> Point {
    let (sin, cos) = crate::rig::sin_cos(degrees);
    let (x, y) = (p.0 - around.0, p.1 - around.1);
    (around.0 + x * cos - y * sin, around.1 + x * sin + y * cos)
}

/// A place on a part's surface.
#[derive(Clone, Copy, Debug)]
struct Spot {
    normal: [f64; 3],
    /// Pixels along the part, from its start or its left.
    along: f64,
    /// Pixels across it, from its middle; below it when more than 0.
    across: f64,
    /// Half its width there.
    half: f64,
    /// Steps of the ramp that the shape itself adds, such as a fin's rays.
    bias: i32,
}

impl Spot {
    fn new(normal: [f64; 3], along: f64, across: f64, half: f64) -> Spot {
        Spot {
            normal,
            along,
            across,
            half,
            bias: 0,
        }
    }
}

/// The pixels around points, and `more` pixels further, within the canvas: left, top,
/// right and bottom.
fn bounds(points: &[Point], more: f64, width: u32, height: u32) -> (u32, u32, u32, u32) {
    let span = |pick: fn(&Point) -> f64, size: u32| {
        let least = points.iter().map(pick).fold(f64::MAX, f64::min) - more;
        let most = points.iter().map(pick).fold(f64::MIN, f64::max) + more;
        let least = least.floor().clamp(0.0, size as f64) as u32;
        (
            least,
            (most.ceil().clamp(0.0, size as f64) as u32).max(least),
        )
    };
    let ((l, r), (t, b)) = (span(|p| p.0, width), span(|p| p.1, height));
    (l, t, r, b)
}

/// Every pixel, and its centre.
fn each(width: u32, height: u32, mut f: impl FnMut(u32, u32, f64, f64)) {
    for y in 0..height {
        for x in 0..width {
            f(x, y, x as f64 + 0.5, y as f64 + 0.5);
        }
    }
}

pub(crate) fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// Whole pixels between points, one after another.
fn travel(points: impl Iterator<Item = Point>) -> u64 {
    let mut last: Option<Point> = None;
    let mut sum = 0.0;
    for p in points {
        if let Some(l) = last {
            sum += (p.0 - l.0).abs() + (p.1 - l.1).abs();
        }
        last = Some(p);
    }
    sum as u64
}

/// A Catmull-Rom curve through points and their radii, as steps of about a pixel.
/// Radii go from one to the next as `mix` says, which keeps them from overshooting.
fn smooth(
    points: &[(Point, f64)],
    closed: bool,
    mix: impl Fn((Point, f64), (Point, f64), f64) -> (Point, f64),
) -> Vec<(Point, f64)> {
    let n = points.len();
    let at = |i: isize| -> (Point, f64) {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let mut line = Vec::new();
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let i = i as isize;
        let (p0, p1, p2, p3) = (at(i - 1).0, at(i).0, at(i + 1).0, at(i + 2).0);
        let steps = travel([p1, p2].into_iter()).clamp(4, 4096);
        for k in 0..steps {
            let t = k as f64 / steps as f64;
            let curve = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            let place = (curve(p0.0, p1.0, p2.0, p3.0), curve(p0.1, p1.1, p2.1, p3.1));
            line.push((place, mix(at(i), at(i + 1), t).1));
        }
    }
    if !closed {
        line.extend(points.last());
    }
    line
}

/// The surface of circles along a line.
fn tube(line: &[(Point, f64)], width: u32, height: u32, mut put: impl FnMut(u32, u32, Spot)) {
    // Only as much of the canvas as it takes up is kept.
    let points: Vec<Point> = line.iter().map(|p| p.0).collect();
    let thick = line.iter().map(|p| p.1).fold(0.0, f64::max);
    let (x0, y0, x1, y1) = bounds(&points, thick + 1.0, width, height);
    let wide = (x1 - x0) as usize;
    let mut nearest: Vec<Option<(f64, Spot)>> = vec![None; wide * (y1 - y0) as usize];
    let mut before = 0.0;
    for pair in line.windows(2) {
        let ((a, ra), (b, rb)) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let square = dx * dx + dy * dy;
        let length = square.sqrt();
        let (left, top, right, bottom) = bounds(&[a, b], ra.max(rb) + 1.0, width, height);
        for y in top..bottom {
            for x in left..right {
                let (ox, oy) = (x as f64 + 0.5 - a.0, y as f64 + 0.5 - a.1);
                let t = if square > 0.0 {
                    ((ox * dx + oy * dy) / square).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let radius = ra + (rb - ra) * t;
                if radius <= 0.0 {
                    continue;
                }
                let (u, v) = ((ox - dx * t) / radius, (oy - dy * t) / radius);
                let d = u * u + v * v;
                let cell = &mut nearest[(y - y0) as usize * wide + (x - x0) as usize];
                if cell.is_none_or(|(least, _)| d < least) {
                    if let Some(n) = round(u, v) {
                        let side = if dx * oy - dy * ox < 0.0 { -1.0 } else { 1.0 };
                        let across = side * d.sqrt() * radius;
                        *cell = Some((d, Spot::new(n, before + length * t, across, radius)));
                    }
                }
            }
        }
        before += length;
    }
    for (i, cell) in nearest.into_iter().enumerate() {
        if let Some((_, spot)) = cell {
            put(x0 + (i % wide) as u32, y0 + (i / wide) as u32, spot);
        }
    }
}

/// How many times the height of a blob is worked out over again, by its size: enough
/// for what happens at an edge to reach the middle.
fn sweeps(width: u32, height: u32) -> usize {
    (2 * width.min(height) as usize + 16).min(160)
}

/// The inside of a closed line, as high as a skin over it blown up from below: a
/// circle makes half a sphere.
fn puff(line: &[Point], width: u32, height: u32, mut put: impl FnMut(u32, u32, Spot)) {
    let (x0, y0, x1, y1) = bounds(line, 1.0, width, height);
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut inside = vec![false; w * h];
    each(x1 - x0, y1 - y0, |x, y, px, py| {
        let (px, py) = (px + x0 as f64, py + y0 as f64);
        inside[y as usize * w + x as usize] = face(line, 0.0, px, py).is_some();
    });
    // With a border of nothing all around.
    let stride = w + 2;
    let mut z = vec![0.0f64; stride * (h + 2)];
    for _ in 0..sweeps(x1 - x0, y1 - y0) {
        for y in 0..h {
            for x in 0..w {
                if inside[y * w + x] {
                    let i = (y + 1) * stride + x + 1;
                    let level = (z[i - 1] + z[i + 1] + z[i - stride] + z[i + stride] + 1.0) / 4.0;
                    z[i] += 1.85 * (level - z[i]);
                }
            }
        }
    }
    let left = line.iter().map(|p| p.0).fold(f64::MAX, f64::min);
    for x in 0..w {
        let column = || (0..h).filter(|y| inside[y * w + x]);
        let (Some(top), Some(bottom)) = (column().next(), column().next_back()) else {
            continue;
        };
        let half = (bottom + 1 - top) as f64 / 2.0;
        for y in column() {
            let i = (y + 1) * stride + x + 1;
            let (nx, ny) = (z[i - 1] - z[i + 1], z[i - stride] - z[i + stride]);
            let nz = (4.0 * z[i].max(0.0)).sqrt();
            let length = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-9);
            let n = [nx / length, ny / length, nz / length];
            let across = y as f64 + 0.5 - top as f64 - half;
            put(
                x0 + x as u32,
                y0 + y as u32,
                Spot::new(n, (x0 as usize + x) as f64 + 0.5 - left, across, half),
            );
        }
    }
}

/// A web from its base to its tips.
fn web(
    base: &[Point],
    tips: &[Point],
    rays: u32,
    notch: f64,
    width: u32,
    height: u32,
    mut put: impl FnMut(u32, u32, Spot),
) {
    let curve = |points: &[Point]| -> Vec<Point> {
        let line: Vec<_> = points.iter().map(|&p| (p, 0.0)).collect();
        let line = smooth(&line, false, |a, _, _| a);
        line.into_iter().map(|p| p.0).collect()
    };
    let (base, tips) = (curve(base), curve(tips));
    let on = |line: &[Point], t: f64| {
        let place = t * (line.len() - 1) as f64;
        let i = (place.floor() as usize).min(line.len().saturating_sub(2));
        match line.get(i + 1) {
            Some(&b) => lerp(line[i], b, place - i as f64),
            None => line[i],
        }
    };
    let far = |a: Point, b: Point| {
        let (x, y) = (b.0 - a.0, b.1 - a.1);
        (x * x + y * y).sqrt()
    };
    let size = |line: &[Point]| line.windows(2).map(|p| far(p[0], p[1])).sum::<f64>();
    // Measured once: there may be millions of samples.
    let (inner, outer) = (size(&base), size(&tips));
    let (long, reach) = (
        inner.max(outer),
        (0..=16)
            .map(|i| far(on(&base, i as f64 / 16.0), on(&tips, i as f64 / 16.0)))
            .fold(0.0, f64::max),
    );
    // Three samples a pixel; each pixel keeps the one nearest its centre.
    let (across, down) = ((long * 3.0) as usize + 2, (reach * 3.0) as usize + 2);
    let (across, down) = (across.min(4096), down.min(4096));
    let mut nearest: Vec<Option<(f64, Spot)>> = vec![None; width as usize * height as usize];
    for i in 0..=across {
        let t = i as f64 / across as f64;
        let (a, b) = (on(&base, t), on(&tips, t));
        // From -0.5 on a ray, through 0 in the middle of a web, to 0.5 on the next.
        let place = t * rays.max(1) as f64;
        let off = place - (place + 0.5).floor();
        let length = far(a, b);
        let cut = if length > 0.0 {
            (notch * 2.0 * off.abs() / length).min(0.9)
        } else {
            0.0
        };
        for k in 0..=down {
            let v = k as f64 / down as f64;
            let p = lerp(a, b, v * (1.0 - cut));
            let (x, y) = (p.0.floor(), p.1.floor());
            if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
                continue;
            }
            let (ox, oy) = (p.0 - x - 0.5, p.1 - y - 0.5);
            let d = ox * ox + oy * oy;
            let cell = &mut nearest[y as usize * width as usize + x as usize];
            if cell.is_none_or(|(least, _)| d < least) {
                // How far the ray is from here, in pixels.
                let gap = off.abs() / rays.max(1) as f64 * (inner * (1.0 - v) + outer * v);
                let mut spot =
                    Spot::new([0.0, 0.0, 1.0], t * long, (v - 0.5) * length, length / 2.0);
                spot.bias = i32::from(v > 0.72) - i32::from(v < 0.25);
                if rays > 0 && gap < 0.6 {
                    spot.bias -= 1;
                }
                *cell = Some((d, spot));
            }
        }
    }
    for (i, cell) in nearest.into_iter().enumerate() {
        if let Some((_, spot)) = cell {
            put(i as u32 % width, i as u32 / width, spot);
        }
    }
}

/// The normal of a unit sphere seen from the front at `(u, v)`, if it is there.
fn round(u: f64, v: f64) -> Option<[f64; 3]> {
    let d = u * u + v * v;
    (d <= 1.0).then(|| [u, v, (1.0 - d).sqrt()])
}

/// The normal of a beveled polygon at a point, if the point is inside (even-odd).
fn face(points: &[Point], bevel: f64, x: f64, y: f64) -> Option<[f64; 3]> {
    let mut inside = false;
    let mut nearest: Option<(f64, Point)> = None;
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx * dx + dy * dy;
        if length > 0.0 {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / length).clamp(0.0, 1.0);
            let (ox, oy) = (a.0 + dx * t - x, a.1 + dy * t - y);
            let d = ox * ox + oy * oy;
            if nearest.is_none_or(|(best, _)| d < best) {
                nearest = Some((d, (ox, oy)));
            }
        }
    }
    if !inside {
        return None;
    }
    if let Some((d, (ox, oy))) = nearest {
        let d = d.sqrt();
        if d < bevel && d > 0.0 {
            // Leans outward, more the nearer the edge.
            let lean = 0.85 * (1.0 - d / bevel);
            return Some([ox / d * lean, oy / d * lean, (1.0 - lean * lean).sqrt()]);
        }
    }
    Some([0.0, 0.0, 1.0])
}

/// What a part is painted with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Paint {
    /// One key all over; a transparent one cuts away what is below.
    Key(char),
    /// A ramp, dark to light, by how the surface faces the light.
    Ramp(Vec<char>),
    /// The keys of pixels drawn by hand and what each stands for; nothing for those
    /// that are transparent.
    Drawn(Vec<(char, Option<char>)>),
}

/// Something drawn on the surface of a part, that follows its shape. Ramps are by
/// place in [`Part::ramps`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Skin {
    /// Rows of scales of this many pixels.
    Scales(f64),
    /// Another ramp below `from`, -1 to 1 across, with a line every `ribs` pixels.
    Belly { ramp: usize, from: f64, ribs: f64 },
    /// Bands of another ramp around the part, leaning `lean` pixels across it.
    Stripes {
        ramp: usize,
        every: f64,
        wide: f64,
        lean: f64,
    },
    /// Round spots of another ramp, in `percent` of the places for them.
    Spots {
        ramp: usize,
        size: f64,
        percent: u32,
        seed: u32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Outline {
    None,
    /// The darkest key of the material beside it.
    Auto,
    Key(char),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub shape: Shape,
    pub paint: Paint,
    pub skins: Vec<Skin>,
    /// The other ramps that its skins use.
    pub ramps: Vec<Vec<char>>,
    /// Steps added on the edge away from the light: light sent back from around.
    pub rim: i32,
    /// What is drawn on the parts below, along its edge.
    pub edge: Outline,
    /// Steps along the ramp added to the shading.
    pub tone: i32,
    /// Its middle shade all over, but for a band on each side.
    pub flat: bool,
    pub outline: Outline,
    /// Whether it casts a contact shadow on the parts below.
    pub shadow: bool,
    /// Paint only where the part of this index, or its mirror image, shows.
    pub within: Option<usize>,
    /// Parts written as one share an index: a part and its mirror image.
    pub id: usize,
}

/// A pixel of a figure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Mark {
    /// The part it shows, by place.
    part: usize,
    /// 0 for the part's own ramp, then its other ramps.
    ramp: usize,
    /// Its step on the ramp.
    step: usize,
    /// Whether it is the detail of a skin, to keep however small.
    fine: bool,
}

type Cell = Option<Mark>;

/// Draws `parts`, the farthest first. `None` where nothing is drawn. `cuts` says
/// whether a key is transparent. With each key goes the part it belongs to, by place.
pub(crate) fn draw(
    parts: &[Part],
    width: u32,
    height: u32,
    light: Light,
    cuts: impl Fn(char) -> bool,
) -> Vec<Option<(char, usize)>> {
    let toward = light.vector();
    let mut cells: Vec<Cell> = vec![None; width as usize * height as usize];
    for (i, part) in parts.iter().enumerate() {
        let cut = matches!(part.paint, Paint::Key(k) if cuts(k));
        part.shape.spots(width, height, |x, y, spot| {
            let mut key = 0;
            if let Paint::Drawn(keys) = &part.paint {
                match keys.iter().position(|k| k.0 as i32 == spot.bias) {
                    Some(i) if keys[i].1.is_some() => key = i,
                    _ => return,
                }
            }
            let cell = &mut cells[(y * width + x) as usize];
            if let Some(id) = part.within {
                if cell.is_none_or(|m| parts[m.part].id != id) {
                    return;
                }
            }
            *cell = (!cut).then(|| match part.paint {
                Paint::Drawn(_) => Mark {
                    part: i,
                    ramp: 0,
                    step: key,
                    fine: true,
                },
                _ => mark(part, i, &spot, toward),
            });
        });
    }
    let (w, h) = (width as i64, height as i64);
    clean(parts, &mut cells, w, h);
    let at = |x: i64, y: i64| -> Cell {
        if x < 0 || y < 0 || x >= w || y >= h {
            None
        } else {
            cells[(y * w + x) as usize]
        }
    };
    // The line that a nearer part draws along its edge on part `i`.
    let edge = |x: i64, y: i64, i: usize| {
        SIDES
            .iter()
            .filter_map(|&(dx, dy)| at(x + dx, y + dy))
            .filter(|o| o.part > i && parts[o.part].id != parts[i].id)
            .filter(|o| !joined(&parts[o.part], &parts[i]))
            .filter_map(|o| Some((line(&parts[o.part], parts[o.part].edge)?, o.part)))
            .max_by_key(|&(_, part)| part)
    };
    let mut keys = Vec::with_capacity(cells.len());
    for y in 0..h {
        for x in 0..w {
            keys.push(match at(x, y) {
                Some(m) => match &parts[m.part].paint {
                    Paint::Key(k) => Some((*k, m.part)),
                    Paint::Drawn(keys) => {
                        let own = keys[m.step].1.map(|k| (k, m.part));
                        edge(x, y, m.part).or(own)
                    }
                    Paint::Ramp(own) => {
                        let i = m.part;
                        let ramp = if m.ramp == 0 {
                            own
                        } else {
                            &parts[i].ramps[m.ramp - 1]
                        };
                        // Under the edge of a nearer part, on the side away from the
                        // light, its contact shadow.
                        let covers = |c: Cell| {
                            c.is_some_and(|o| {
                                o.part > i
                                    && parts[o.part].id != parts[i].id
                                    && parts[o.part].shadow
                            })
                        };
                        let drop = if light.y != 0 && covers(at(x, y + light.y as i64)) {
                            2
                        } else if light.x != 0 && covers(at(x + light.x as i64, y)) {
                            1
                        } else {
                            0
                        };
                        let own = (ramp[m.step.saturating_sub(drop)], i);
                        Some(edge(x, y, i).unwrap_or(own))
                    }
                },
                None => SIDES
                    .iter()
                    .filter_map(|&(dx, dy)| at(x + dx, y + dy))
                    .filter_map(|m| Some((m.part, line(&parts[m.part], parts[m.part].outline)?)))
                    // The nearest part's outline wins where two meet.
                    .max_by_key(|&(i, _)| i)
                    .map(|(i, k)| (k, i)),
            });
        }
    }
    keys
}

const SIDES: [(i64, i64); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];

/// Whether two flat parts are one limb: nothing is drawn where they meet.
fn joined(a: &Part, b: &Part) -> bool {
    a.flat && b.flat && a.tone == b.tone && a.paint == b.paint
}

/// The key that outlines a part.
fn line(part: &Part, outline: Outline) -> Option<char> {
    match (outline, &part.paint) {
        // What is drawn by hand has its own lines.
        (Outline::None, _) | (Outline::Auto, Paint::Drawn(_)) => None,
        (Outline::Key(k), _) | (Outline::Auto, &Paint::Key(k)) => Some(k),
        (Outline::Auto, Paint::Ramp(ramp)) => Some(ramp[0]),
    }
}

/// The remainder of a division, never negative.
fn wrap(a: f64, b: f64) -> f64 {
    a - b * (a / b).floor()
}

/// A number from 0 to 99 for a place, always the same.
pub(crate) fn chance(x: i64, y: i64, seed: u32) -> u32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ seed.wrapping_mul(0xc2b2_ae35);
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    (n ^ (n >> 15)) % 100
}

/// What a part shows at a place on its surface.
fn mark(part: &Part, index: usize, spot: &Spot, toward: [f64; 3]) -> Mark {
    let mut mark = Mark {
        part: index,
        ramp: 0,
        step: 0,
        fine: spot.bias != 0,
    };
    let Paint::Ramp(own) = &part.paint else {
        return mark;
    };
    let n = spot.normal;
    let facing = n[0] * toward[0] + n[1] * toward[1] + n[2] * toward[2];
    let mut bias = part.tone + spot.bias;
    if n[2] < 0.5 && facing < 0.05 {
        bias += part.rim;
    }
    for skin in &part.skins {
        match *skin {
            Skin::Scales(size) => {
                // Each row of scales is moved half a scale from the one above, and
                // the edge of a scale is an arc.
                let b = spot.across / (size * 0.8);
                let row = b.floor();
                let shift = if wrap(row, 2.0) >= 1.0 { 0.5 } else { 0.0 };
                let c = (b - row) * 2.0 - 1.0;
                let a = wrap(spot.along + (shift - 0.4 * c * c) * size, size);
                // Not on the belly, nor where the surface turns away.
                if mark.ramp == 0 && n[2] > 0.35 {
                    if a < 1.0 {
                        bias -= 1;
                        mark.fine = true;
                    } else if a < 2.0 && facing > 0.8 {
                        bias += 1;
                        mark.fine = true;
                    }
                }
            }
            Skin::Belly { ramp, from, ribs } => {
                if spot.half > 0.0 && spot.across / spot.half > from {
                    mark.ramp = ramp + 1;
                    // Lit from around: an underside is pale before it is dark.
                    bias += 1;
                    if ribs > 0.0 && wrap(spot.along, ribs) < 1.0 {
                        bias -= 1;
                        mark.fine = true;
                    }
                }
            }
            Skin::Stripes {
                ramp,
                every,
                wide,
                lean,
            } => {
                let bend = if spot.half > 0.0 {
                    spot.across / spot.half * lean
                } else {
                    0.0
                };
                if wrap(spot.along + bend, every) < wide {
                    mark.ramp = ramp + 1;
                }
            }
            Skin::Spots {
                ramp,
                size,
                percent,
                seed,
            } => {
                let cell = size * 2.0;
                let (a, b) = (spot.along / cell, spot.across / cell);
                let place = (a.floor() as i64, b.floor() as i64);
                if chance(place.0, place.1, seed) < percent {
                    // Each a little off the middle of its place.
                    let off = |s| chance(place.0, place.1, seed ^ s) as f64 / 250.0 + 0.3;
                    let (x, y) = (a - a.floor() - off(77), b - b.floor() - off(991));
                    if (x * x + y * y) * cell * cell <= size * size / 4.0 {
                        mark.ramp = ramp + 1;
                        mark.fine = true;
                    }
                }
            }
        }
    }
    let length = if mark.ramp == 0 {
        own.len()
    } else {
        part.ramps[mark.ramp - 1].len()
    };
    // A face seen from the front takes the middle of the ramp; the darkest shade is
    // left for what the light does not reach, and the lightest for the highlight.
    let lit = ((facing + 0.25) * 0.72).max(0.0);
    let step = match part.flat {
        false => (lit * length as f64).floor() as i32,
        true => {
            let (x, y) = (toward[0], toward[1]);
            let from = (x * x + y * y).sqrt().max(1e-9);
            let side = (n[0] * x + n[1] * y) / from;
            length as i32 / 2 + i32::from(side > 0.45) - i32::from(side < -0.35)
        }
    };
    mark.step = step.saturating_add(bias).clamp(0, length as i32 - 1) as usize;
    mark
}

/// Merges patches of one or two pixels of a shade into the shade most around them in
/// the same part: specks that read as noise, and flicker from frame to frame.
fn clean(parts: &[Part], cells: &mut [Cell], w: i64, h: i64) {
    let mut seen = vec![false; cells.len()];
    for start in 0..cells.len() {
        let Some(mark) = cells[start] else {
            continue;
        };
        if seen[start] || mark.fine || !matches!(parts[mark.part].paint, Paint::Ramp(_)) {
            continue;
        }
        let mut patch = vec![start];
        let mut around: Vec<usize> = Vec::new();
        seen[start] = true;
        let mut next = 0;
        while next < patch.len() {
            let (x, y) = (patch[next] as i64 % w, patch[next] as i64 / w);
            next += 1;
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let j = (ny * w + nx) as usize;
                match cells[j] {
                    Some(m) if m == mark => {
                        if !seen[j] {
                            seen[j] = true;
                            patch.push(j);
                        }
                    }
                    Some(m) if m.part == mark.part && m.ramp == mark.ramp && patch.len() <= 2 => {
                        around.push(m.step);
                    }
                    _ => {}
                }
            }
        }
        if patch.len() <= 2 && !around.is_empty() {
            around.sort_unstable();
            let count = |s: usize| around.iter().filter(|&&o| o == s).count();
            // The most common; the darkest on a tie.
            let mut best = around[0];
            for &s in &around {
                if count(s) > count(best) {
                    best = s;
                }
            }
            for i in patch {
                cells[i] = Some(Mark { step: best, ..mark });
            }
        }
    }
}
