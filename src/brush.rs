//! Brushes: materials laid on the faces of things, and leaves and grass in clumps.

type Point = (f64, f64);

/// What a face is made of. Each says how light it is at a place, in steps from the
/// middle of a ramp.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Material {
    Plain,
    Planks,
    Bricks,
    Tiles,
    Plaster,
    Cobble,
    Grass,
    Folds,
    Fringe,
    Books,
    Stripes,
}

pub(crate) const MATERIALS: [(&str, Material); 11] = [
    ("plain", Material::Plain),
    ("planks", Material::Planks),
    ("bricks", Material::Bricks),
    ("tiles", Material::Tiles),
    ("plaster", Material::Plaster),
    ("cobble", Material::Cobble),
    ("grass", Material::Grass),
    ("folds", Material::Folds),
    ("fringe", Material::Fringe),
    ("books", Material::Books),
    ("stripes", Material::Stripes),
];

/// Which way a face looks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Side {
    /// As the picture is seen, with no depth.
    Flat,
    Left,
    Right,
    Top,
    /// A roof that rises away from the left face, or from the right one.
    SlopeLeft,
    SlopeRight,
}

pub(crate) const SIDES: [(&str, Side); 6] = [
    ("flat", Side::Flat),
    ("left", Side::Left),
    ("right", Side::Right),
    ("top", Side::Top),
    ("slope_left", Side::SlopeLeft),
    ("slope_right", Side::SlopeRight),
];

/// A face of a thing, with its place on the picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Face {
    /// Where `(0, 0)` is, and how far one step goes across and up it.
    pub at: Point,
    pub across: Point,
    pub up: Point,
    pub size: Point,
}

impl Face {
    /// `at` is `x, y, z`: right and down, left and down, and up.
    pub fn new(side: Side, origin: Point, at: [f64; 3], size: Point, rise: f64) -> Face {
        let [x, y, z] = at;
        let seen = |x: f64, y: f64, z: f64| (x - y, (x + y) / 2.0 - z);
        let from = seen(x, y, z);
        let lean = rise / size.1.max(1.0);
        let (across, up) = match side {
            Side::Flat => ((1.0, 0.0), (0.0, -1.0)),
            Side::Left => (seen(1.0, 0.0, 0.0), seen(0.0, 0.0, 1.0)),
            Side::Right => (seen(0.0, 1.0, 0.0), seen(0.0, 0.0, 1.0)),
            Side::Top => (seen(1.0, 0.0, 0.0), seen(0.0, 1.0, 0.0)),
            Side::SlopeLeft => (seen(1.0, 0.0, 0.0), seen(0.0, -1.0, lean)),
            Side::SlopeRight => (seen(0.0, 1.0, 0.0), seen(-1.0, 0.0, lean)),
        };
        Face {
            at: match side {
                Side::Flat => (x, y + size.1),
                _ => (origin.0 + from.0, origin.1 + from.1),
            },
            across,
            up,
            size,
        }
    }

    /// The pixels it covers, with where on it they are.
    pub fn each(&self, (w, h): (i64, i64), mut put: impl FnMut(i64, i64, f64, f64)) {
        let (a, b) = (self.across, self.up);
        let det = a.0 * b.1 - a.1 * b.0;
        if det.abs() < 1e-6 {
            return;
        }
        let corner =
            |u: f64, v: f64| (self.at.0 + a.0 * u + b.0 * v, self.at.1 + a.1 * u + b.1 * v);
        let (s, t) = self.size;
        let all = [
            corner(0.0, 0.0),
            corner(s, 0.0),
            corner(0.0, t),
            corner(s, t),
        ];
        let span = |of: fn(&Point) -> f64, most: i64| {
            let low = all.iter().map(of).fold(f64::MAX, f64::min);
            let high = all.iter().map(of).fold(f64::MIN, f64::max);
            (low.floor() as i64).max(0)..(high.ceil() as i64 + 1).min(most)
        };
        for y in span(|p| p.1, h) {
            for x in span(|p| p.0, w) {
                let (dx, dy) = (x as f64 + 0.5 - self.at.0, y as f64 + 0.5 - self.at.1);
                let u = (dx * b.1 - dy * b.0) / det;
                let v = (dy * a.0 - dx * a.1) / det;
                if (0.0..s).contains(&u) && (0.0..t).contains(&v) {
                    put(x, y, u, v);
                }
            }
        }
    }
}

/// 0 to 1, always the same for the same numbers.
pub(crate) fn chance(i: i64, j: i64, seed: u32) -> f64 {
    let mut n = (i as u32)
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add((j as u32).wrapping_mul(0x85eb_ca77))
        .wrapping_add(seed.wrapping_mul(0xc2b2_ae3d));
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    (n ^ (n >> 15)) as f64 / 4_294_967_296.0
}

/// Patches: near places are alike.
fn patch(x: f64, y: f64, seed: u32) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (f, g) = (ease(x - i), ease(y - j));
    let at = |a: i64, b: i64| chance(i as i64 + a, j as i64 + b, seed);
    let top = at(0, 0) * (1.0 - f) + at(1, 0) * f;
    let low = at(0, 1) * (1.0 - f) + at(1, 1) * f;
    top * (1.0 - g) + low * g
}

/// How light a material is at a place of a face, in steps from the middle of its ramp;
/// and a chance, 0 to 1, that is the same for all of a piece, such as a tile. `None` is
/// where it has nothing. The face is `tall`, and there are so many `kinds` of pieces.
pub(crate) fn shade(
    what: Material,
    (u, v): Point,
    tall: f64,
    size: Option<f64>,
    seed: u32,
    kinds: usize,
) -> Option<(i32, f64)> {
    let at = |default: f64| size.unwrap_or(default).max(1.0);
    let yes = |b: bool| i32::from(b);
    let mut piece = 0.0;
    let step = match what {
        Material::Plain => 0,
        Material::Stripes => {
            // Each kind in turn, not by chance.
            let wide = at(6.0);
            let i = (u / wide).floor();
            piece = ((i as i64).rem_euclid(kinds as i64) as f64 + 0.5) / kinds as f64;
            -yes(u - i * wide >= wide - 1.0)
        }
        Material::Fringe => {
            // It hangs from above.
            let down = tall - v;
            let deep = tall * (0.35 + 0.65 * patch(u / at(3.0), 0.0, seed))
                - 2.0 * chance(u.floor() as i64 / 2, 0, seed + 1);
            if down >= deep.max(1.0) {
                return None;
            }
            -yes(down > deep - 1.5)
        }
        Material::Books => {
            let shelf = at(14.0);
            let r = (v / shelf).floor();
            let g = v - r * shelf;
            let i = (u / 4.0).floor();
            let e = u - i * 4.0;
            let (i, r) = (i as i64, r as i64);
            let high = shelf * (0.55 + 0.33 * chance(i, r, seed));
            if g >= high || chance(i, r, seed + 1) < 0.1 {
                return None;
            }
            piece = chance(i, r, seed + 9);
            let band = (0.6..0.75).contains(&(g / high)) && chance(i, r, seed + 2) > 0.4;
            yes(e < 1.0) - 2 * yes(e >= 3.0) + 2 * yes(band && e < 3.0)
        }
        Material::Planks => {
            let wide = at(6.0);
            let i = (v / wide).floor();
            let g = v - i * wide;
            let long = wide * 6.0;
            let along = u + chance(i as i64, 0, seed) * long;
            let board = (along / long).floor();
            let joint = along - board * long;
            piece = chance(i as i64, board as i64, seed + 9);
            let nail = (2.0..3.0).contains(&joint) && (2.0..3.0).contains(&g);
            if g < 1.0 || joint < 1.0 || nail {
                return Some((-2, piece));
            }
            let own = chance(i as i64, board as i64, seed + 1);
            let grain = chance((along / 7.0) as i64, i as i64 * 97 + g as i64, seed + 2);
            yes(own > 0.72) - yes(own < 0.25) + yes(g >= wide - 1.0)
                - yes(g < wide - 1.0 && grain > 0.84)
        }
        Material::Bricks => {
            let tall = at(4.0);
            let r = (v / tall).floor();
            let g = v - r * tall;
            let wide = tall * 2.0;
            let along = u + if r as i64 % 2 == 0 { 0.0 } else { wide / 2.0 };
            let i = (along / wide).floor();
            piece = chance(i as i64, r as i64, seed + 9);
            if g < 1.0 || along - i * wide < 1.0 {
                return Some((-2, 0.0));
            }
            let own = chance(i as i64, r as i64, seed);
            yes(own > 0.7) - yes(own < 0.25) + yes(g >= tall - 1.0 && own > 0.35)
        }
        Material::Tiles => {
            let tall = at(5.5);
            let wide = tall * 1.27;
            let r = (v / tall).floor();
            let g = v - r * tall;
            let along = u + if r as i64 % 2 == 0 { 0.0 } else { wide / 2.0 };
            let i = (along / wide).floor();
            let e = along - i * wide;
            let half = (e - wide / 2.0) / (wide / 2.0);
            let edge = 0.4 + half * half * tall * 0.28;
            piece = chance(i as i64, r as i64, seed + 9);
            let own = chance(i as i64, r as i64, seed);
            let base = yes(own > 0.74) - yes(own < 0.2);
            if g < edge {
                -3
            } else if g < edge + 1.0 {
                base + 1
            } else if e < 1.0 {
                base - 2
            } else {
                base - yes(g > tall - 1.1)
            }
        }
        Material::Plaster => {
            let by = at(8.0);
            let n = patch(u / by, v / by, seed);
            piece = patch(u / 20.0, v / 20.0, seed + 9);
            let crack = patch(u / 2.0, v / 5.0, seed + 1);
            -yes(n < 0.22) - yes(crack < 0.04)
        }
        Material::Cobble => {
            let by = at(8.0);
            let (i, j) = ((u / by).floor() as i64, (v / by).floor() as i64);
            let mut near = [(f64::MAX, 0, 0, (0.0, 0.0)); 2];
            for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))) {
                let x = (a as f64 + 0.2 + 0.6 * chance(a, b, seed)) * by;
                let y = (b as f64 + 0.2 + 0.6 * chance(a, b, seed + 1)) * by;
                let d = ((u - x) * (u - x) + (v - y) * (v - y)).sqrt();
                if d < near[0].0 {
                    near = [(d, a, b, (u - x, v - y)), near[0]];
                } else if d < near[1].0 {
                    near[1] = (d, a, b, (0.0, 0.0));
                }
            }
            let gap = near[1].0 - near[0].0;
            if gap < 1.5 {
                return Some((-2, 0.0));
            }
            piece = chance(near[0].1, near[0].2, seed + 9);
            let own = chance(near[0].1, near[0].2, seed + 2);
            let light = gap < 3.2 && near[0].3.0 - near[0].3.1 < 0.0;
            yes(own > 0.65) - yes(own < 0.25) + yes(light)
        }
        Material::Grass => {
            let by = at(26.0);
            piece = patch(u / by, v / by, seed + 9);
            let n = patch(u / by, v / by, seed) * 0.7
                + patch(u / by * 3.0, v / by * 3.0, seed + 1) * 0.3;
            yes(n > 0.56) - yes(n < 0.3)
        }
        Material::Folds => {
            let by = at(5.0);
            let n = patch(
                u / by + patch(v / (by * 3.0), 0.0, seed) * 0.8,
                0.0,
                seed + 1,
            );
            yes(n > 0.72) - yes(n < 0.42) - yes(n < 0.18)
        }
    };
    Some((step, piece))
}

/// Leaves in clumps on a round mass, dark within and lit from above and the left:
/// `put(x, y, step)`, where 0 is the middle of the ramp.
pub(crate) fn leaves(c: Point, r: Point, size: f64, seed: u32, mut put: impl FnMut(i64, i64, i32)) {
    let (rx, ry) = (r.0.abs().clamp(1.0, 256.0), r.1.abs().clamp(1.0, 256.0));
    let edge = 0.8;
    for j in -ry as i64..=ry as i64 {
        for i in -rx as i64..=rx as i64 {
            let (u, v) = (i as f64 / rx, j as f64 / ry);
            let rough = patch(i as f64 / 3.0, j as f64 / 3.0, seed);
            if u * u + v * v < edge + 0.25 * rough {
                let step = if v < 0.3 { -2 } else { -3 };
                put(c.0.round() as i64 + i, c.1.round() as i64 + j, step);
            }
        }
    }
    let w = size.clamp(1.0, 32.0);
    let count = ((rx * ry / (w * w) * 2.2) as i64).clamp(4, 2000);
    let round = |i: i64, j: i64, s: u32| {
        // Even over the disc, without sines.
        let mut k = 0;
        loop {
            let x = chance(i, j * 8 + k, s) * 2.0 - 1.0;
            let y = chance(i, j * 8 + k, s + 1) * 2.0 - 1.0;
            if x * x + y * y <= 1.0 || k == 7 {
                return (x, y);
            }
            k += 1;
        }
    };
    let mut clumps: Vec<(i64, i64)> = (0..count)
        .map(|i| ((round(i, 0, seed + 2).1 * 1000.0) as i64, i))
        .collect();
    clumps.sort_unstable();
    for (_, i) in clumps {
        let (x, y) = round(i, 0, seed + 2);
        let light = -x * 0.5 - y * 0.9;
        let base = -0.5 + light * 1.7 + (chance(i, 1, seed + 4) - 0.5) * 0.8;
        let at = (c.0 + x * rx * 0.92, c.1 + y * ry * 0.92);
        for m in 0..((w * w * 1.3) as i64).max(4) {
            let (dx, dy) = round(m, i + 1, seed + 5);
            let step = base + (-dx * 0.45 - dy) * 1.2;
            let leaf = LEAVES[(chance(m, i, seed + 7) * LEAVES.len() as f64) as usize];
            for &(lx, ly, by) in leaf {
                put(
                    (at.0 + dx * w * 1.3).round() as i64 + lx,
                    (at.1 + dy * w * 0.85).round() as i64 + ly,
                    (step + by).round() as i32,
                );
            }
        }
    }
}

const LEAVES: [&[(i64, i64, f64)]; 4] = [
    &[
        (1, 0, 0.0),
        (0, 1, 0.0),
        (1, 1, 0.4),
        (2, 1, 0.0),
        (1, 2, -1.0),
    ],
    &[(0, 0, 0.4), (1, 0, 0.0), (0, 1, 0.0), (1, 1, -1.0)],
    &[
        (1, 0, 0.4),
        (2, 0, 0.0),
        (0, 1, 0.0),
        (1, 1, 0.0),
        (1, 2, -1.0),
    ],
    &[(0, 0, 0.0), (1, 1, 0.0), (0, 2, -1.0)],
];

/// Blades of grass in drifts over an oval.
pub(crate) fn tufts(c: Point, r: Point, seed: u32, mut put: impl FnMut(i64, i64, i32)) {
    const BLADES: [&[(i64, i64, i32)]; 4] = [
        &[(0, 0, 1), (1, 1, 1), (1, 2, -1), (0, 1, -1)],
        &[
            (1, 0, 1),
            (3, 0, 1),
            (0, 1, 1),
            (2, 1, 1),
            (3, 1, -1),
            (1, 2, -1),
            (2, 2, -1),
        ],
        &[
            (2, 0, 1),
            (0, 1, 1),
            (2, 1, -1),
            (0, 2, 1),
            (1, 2, -1),
            (2, 2, -1),
        ],
        &[(0, 0, 1), (0, 1, -1)],
    ];
    let (rx, ry) = (r.0.abs().clamp(1.0, 512.0), r.1.abs().clamp(1.0, 512.0));
    for j in (-ry as i64..=ry as i64).step_by(3) {
        for i in (-rx as i64..=rx as i64).step_by(4) {
            let (u, v) = (i as f64 / rx, j as f64 / ry);
            let drift = patch(i as f64 / 14.0, j as f64 / 7.0, seed);
            if u * u + v * v > 1.0 || chance(i, j, seed + 1) > (drift - 0.3) * 1.5 {
                continue;
            }
            let x = c.0.round() as i64 + i + (chance(i, j, seed + 2) * 4.0) as i64;
            let y = c.1.round() as i64 + j + (chance(i, j, seed + 3) * 3.0) as i64;
            let up = i32::from(drift > 0.7);
            for &(dx, dy, step) in BLADES[(chance(i, j, seed + 4) * 4.0) as usize] {
                put(x + dx, y + dy - 2, step + if step > 0 { up } else { 0 });
            }
        }
    }
}
