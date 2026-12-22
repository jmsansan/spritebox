//! Figures: sprites built from named parts with a material, shaded by one light.
//!
//! Only `+ - * /`, comparisons, `floor` and `sqrt` are used on floating point, which
//! IEEE 754 rounds the same way everywhere, so the pixels are the same on every
//! platform.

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
    /// A line one pixel thick between two pixels, both included.
    Line {
        from: (i64, i64),
        to: (i64, i64),
    },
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
            Shape::Line { from, to } => {
                // Pixel x covers x..x+1, so its mirror image starts at 2·axis - x - 1.
                let flip = |p: (i64, i64)| ((2.0 * axis) as i64 - p.0 - 1, p.1);
                Shape::Line {
                    from: flip(*from),
                    to: flip(*to),
                }
            }
        }
    }

    /// How much work one pixel of the shape is.
    pub fn cost(&self) -> u64 {
        match self {
            Shape::Polygon { points, .. } => points.len() as u64,
            _ => 1,
        }
    }

    /// The normal of the surface at each covered pixel of row `y`.
    fn row(&self, y: u32, width: u32, mut put: impl FnMut(u32, [f64; 3])) {
        let cy = y as f64 + 0.5;
        match self {
            Shape::Ellipse { at, r } => {
                for x in 0..width {
                    round((x as f64 + 0.5 - at.0) / r.0, (cy - at.1) / r.1, |n| {
                        put(x, n)
                    });
                }
            }
            Shape::Capsule { from, to, r } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let length = dx * dx + dy * dy;
                for x in 0..width {
                    let (px, py) = (x as f64 + 0.5 - from.0, cy - from.1);
                    let t = if length > 0.0 {
                        ((px * dx + py * dy) / length).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let radius = r.0 + (r.1 - r.0) * t;
                    if radius > 0.0 {
                        round((px - dx * t) / radius, (py - dy * t) / radius, |n| {
                            put(x, n)
                        });
                    }
                }
            }
            Shape::Polygon { points, bevel } => {
                for x in 0..width {
                    if let Some(n) = face(points, *bevel, x as f64 + 0.5, cy) {
                        put(x, n);
                    }
                }
            }
            Shape::Line { from, to } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let steps = dx.abs().max(dy.abs());
                let y = y as i64;
                let mut each = |x: i64| {
                    if (0..width as i64).contains(&x) {
                        put(x as u32, [0.0, 0.0, 1.0]);
                    }
                };
                // Rounded to nearest, ties up, from whichever end is written first.
                let place = |i: i64, d: i64| (2 * i * d + steps).div_euclid(2 * steps.max(1));
                if dy.abs() == steps && steps > 0 {
                    let i = (y - from.1) * dy.signum();
                    if (0..=steps).contains(&i) {
                        each(from.0 + place(i, dx));
                    }
                } else {
                    for x in 0..width as i64 {
                        let i = (x - from.0) * if dx < 0 { -1 } else { 1 };
                        if (0..=steps).contains(&i) && from.1 + place(i, dy) == y {
                            each(x);
                        }
                    }
                }
            }
        }
    }
}

/// The normal of a unit sphere seen from the front at `(u, v)`, if it is there.
fn round(u: f64, v: f64, put: impl FnOnce([f64; 3])) {
    let d = u * u + v * v;
    if d <= 1.0 {
        put([u, v, (1.0 - d).sqrt()]);
    }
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
    /// Steps along the ramp added to the shading.
    pub tone: i32,
    pub outline: Outline,
    /// Whether it casts a contact shadow on the parts below.
    pub shadow: bool,
    /// Paint only where the part of this index, or its mirror image, shows.
    pub within: Option<usize>,
    /// Parts written as one share an index: a part and its mirror image.
    pub id: usize,
}

/// A pixel of a figure: the part it shows, by place, and its step on the ramp.
type Cell = Option<(usize, usize)>;

/// Draws `parts`, the farthest first. `None` where nothing is drawn. `cuts` says
/// whether a key is transparent.
pub(crate) fn draw(
    parts: &[Part],
    width: u32,
    height: u32,
    light: Light,
    cuts: impl Fn(char) -> bool,
) -> Vec<Option<char>> {
    let toward = light.vector();
    let mut cells: Vec<Cell> = vec![None; width as usize * height as usize];
    for (i, part) in parts.iter().enumerate() {
        let cut = matches!(part.paint, Paint::Key(k) if cuts(k));
        for y in 0..height {
            part.shape.row(y, width, |x, n| {
                let cell = &mut cells[(y * width + x) as usize];
                if let Some(id) = part.within {
                    if cell.is_none_or(|(j, _)| parts[j].id != id) {
                        return;
                    }
                }
                *cell = if cut {
                    None
                } else {
                    Some((i, step(part, n, toward)))
                };
            });
        }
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
    let mut keys = Vec::with_capacity(cells.len());
    for y in 0..h {
        for x in 0..w {
            keys.push(match at(x, y) {
                Some((i, step)) => match &parts[i].paint {
                    Paint::Key(k) => Some(*k),
                    Paint::Ramp(ramp) => {
                        // Under the edge of a nearer part, on the side away from the
                        // light, its contact shadow.
                        let covers = |c: Cell| {
                            c.is_some_and(|(j, _)| {
                                j > i && parts[j].id != parts[i].id && parts[j].shadow
                            })
                        };
                        let drop = if light.y != 0 && covers(at(x, y + light.y as i64)) {
                            2
                        } else if light.x != 0 && covers(at(x + light.x as i64, y)) {
                            1
                        } else {
                            0
                        };
                        Some(ramp[step.saturating_sub(drop)])
                    }
                },
                None => [(0, -1), (-1, 0), (1, 0), (0, 1)]
                    .iter()
                    .filter_map(|&(dx, dy)| at(x + dx, y + dy))
                    .filter_map(|(i, _)| match (parts[i].outline, &parts[i].paint) {
                        (Outline::None, _) => None,
                        (Outline::Key(k), _) | (Outline::Auto, &Paint::Key(k)) => Some((i, k)),
                        (Outline::Auto, Paint::Ramp(ramp)) => Some((i, ramp[0])),
                    })
                    // The nearest part's outline wins where two meet.
                    .max_by_key(|&(i, _)| i)
                    .map(|(_, k)| k),
            });
        }
    }
    keys
}

/// The step of the ramp for a surface with normal `n`.
fn step(part: &Part, n: [f64; 3], toward: [f64; 3]) -> usize {
    let Paint::Ramp(ramp) = &part.paint else {
        return 0;
    };
    let facing = n[0] * toward[0] + n[1] * toward[1] + n[2] * toward[2];
    // A face seen from the front takes the middle of the ramp; the darkest shade is
    // left for what the light does not reach, and the lightest for the highlight.
    let lit = ((facing + 0.25) * 0.72).max(0.0);
    let step = (lit * ramp.len() as f64).floor() as i32;
    step.saturating_add(part.tone)
        .clamp(0, ramp.len() as i32 - 1) as usize
}

/// Merges patches of one or two pixels of a shade into the shade most around them in
/// the same part: specks that read as noise, and flicker from frame to frame.
fn clean(parts: &[Part], cells: &mut [Cell], w: i64, h: i64) {
    let mut seen = vec![false; cells.len()];
    for start in 0..cells.len() {
        let Some((part, step)) = cells[start] else {
            continue;
        };
        if seen[start] || !matches!(parts[part].paint, Paint::Ramp(_)) {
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
                    Some((p, s)) if p == part && s == step => {
                        if !seen[j] {
                            seen[j] = true;
                            patch.push(j);
                        }
                    }
                    Some((p, s)) if p == part && patch.len() <= 2 => around.push(s),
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
                cells[i] = Some((part, best));
            }
        }
    }
}
