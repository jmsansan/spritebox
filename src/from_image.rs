//! Art that exists already, as text: a picture's true pixels, its colors, and its sprites.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::oklab::Lab;
use crate::{Color, Error, ErrorCode, Image, Limits, Result};

/// How [`import_image`] reads a picture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportOptions {
    /// What the palette is called, and the sprites, with a number when there are several.
    pub name: String,
    /// How many pixels of the picture each pixel of the art takes; found when `None`.
    pub scale: Option<u32>,
    /// Cut a sheet into cells of this size, in pixels of the art: each row is an
    /// animation. Without it, each drawing apart from the others is a sprite.
    pub cell: Option<(u32, u32)>,
    /// Names for the rows of a sheet cut into cells, from the top.
    pub rows: Vec<String>,
    /// The colors kept at most, 2 to 128. Those most alike are joined.
    pub colors: usize,
    /// Keep a plain color around the art, which is otherwise made transparent.
    pub keep_background: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            name: "art".into(),
            scale: None,
            cell: None,
            rows: Vec::new(),
            colors: 64,
            keep_background: false,
        }
    }
}

/// A picture read by [`import_image`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Imported {
    /// A spritebox file that draws it.
    pub text: String,
    /// The art at its own size, with the colors of the text.
    pub image: Image,
    /// Hundredths of a pixel of the picture that each pixel of the art took.
    pub scale: u32,
    /// The plain color that was made transparent.
    pub background: Option<Color>,
    /// Whether the text draws exactly the picture's pixels, but for the background.
    pub exact: bool,
    /// The sprites, and where each is in `image`: left, top, width and height.
    pub sprites: Vec<(String, [u32; 4])>,
    /// The animations of a sheet cut into cells.
    pub animations: Vec<String>,
}

/// Turns a picture of pixel art into the text of a spritebox file, to correct it, animate
/// it, or draw more in its style. Enlarged art is brought back to its own pixels, even
/// when it was saved with loss or enlarged by a fraction; its colors are gathered in a
/// palette with ramps; and its drawings are told apart.
///
/// ```
/// use spritebox::{Color, Document, Image, ImportOptions, Limits, import_image};
///
/// // Two dots, enlarged three times.
/// let mut art = Image::new(5, 2)?;
/// art.set_pixel(0, 0, Color::rgb(200, 40, 40));
/// art.set_pixel(4, 1, Color::rgb(40, 40, 200));
/// let picture = art.scaled_with(3, &Limits::default())?;
///
/// let made = import_image(&picture, &ImportOptions::default())?;
/// assert_eq!((made.scale, made.exact), (300, true));
/// let document: Document = made.text.parse()?;
/// assert_eq!(document.sprites().len(), 2);
/// # Ok::<(), spritebox::Error>(())
/// ```
pub fn import_image(image: &Image, options: &ImportOptions) -> Result<Imported> {
    import_image_with(image, options, &Limits::default())
}

/// [`import_image`] within `limits`.
pub fn import_image_with(
    image: &Image,
    options: &ImportOptions,
    limits: &Limits,
) -> Result<Imported> {
    limits.check_image(image.width(), image.height())?;
    if !(2..=128).contains(&options.colors) {
        return Err(Error::invalid("Colors must be 2..=128"));
    }
    let plain = |n: &String| {
        let good = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        !n.is_empty() && n.chars().all(good)
    };
    if let Some(bad) = std::iter::once(&options.name)
        .chain(&options.rows)
        .find(|n| !plain(n))
    {
        return Err(Error::invalid(format!(
            "Name `{bad}` may only use letters, digits, `_` and `-`"
        )));
    }
    let art = read(image, options)?;
    let side = limits.max_sprite_side;
    let (boxes, of) = match options.cell {
        Some(cell) => (cells(&art.image, cell)?, Vec::new()),
        None => pieces(&art.image)?,
    };
    if boxes.is_empty() {
        return Err(Error::invalid("The picture has nothing drawn on it"));
    }
    if let Some(b) = boxes.iter().find(|b| b.at[2] > side || b.at[3] > side) {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "A drawing of {}x{} pixels is larger than the limit of {side} a side; \
                 if the picture is enlarged art, give its scale",
                b.at[2], b.at[3]
            ),
        ));
    }
    // Each row is an animation, besides the palette.
    let mut rows: Vec<u32> = boxes.iter().filter_map(|b| b.cell.map(|c| c.0)).collect();
    rows.dedup();
    if boxes.len() + rows.len() >= limits.max_definitions {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "{} drawings are more than the limit of {} definitions; import a part of the picture",
                boxes.len(),
                limits.max_definitions
            ),
        ));
    }
    let mut names: Vec<String> = rows.iter().map(|&r| row_name(options, r)).collect();
    names.sort_unstable();
    if let Some(two) = names.windows(2).find(|n| n[0] == n[1]) {
        return Err(Error::invalid(format!("Two rows are named `{}`", two[0])));
    }
    let made = write(art, boxes, &of, options);
    if made.text.len() > limits.max_text_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "The text would take {} bytes, more than the limit of {}; import a part of the picture",
                made.text.len(),
                limits.max_text_bytes
            ),
        ));
    }
    Ok(made)
}

/// The art of a picture, at its own size.
pub(crate) struct Art {
    pub image: Image,
    pub scale: f64,
    pub background: Option<Color>,
    pub exact: bool,
}

pub(crate) fn read(image: &Image, options: &ImportOptions) -> Result<Art> {
    let (mut art, scale, mut exact) = match options.scale {
        Some(0) => return Err(Error::invalid("Scale must be at least 1")),
        Some(n) => {
            let whole = blocks(image) % n == 0;
            let grid = Grid {
                step: n as f64,
                at: (0.0, 0.0),
            };
            (sample(image, grid)?, n as f64, whole)
        }
        None => match blocks(image) {
            1 => match grid(image) {
                Some(grid) => (sample(image, grid)?, grid.step, false),
                None => (image.clone(), 1.0, true),
            },
            n => {
                let grid = Grid {
                    step: n as f64,
                    at: (0.0, 0.0),
                };
                (sample(image, grid)?, n as f64, true)
            }
        },
    };
    exact &= gather(&mut art, options.colors, !exact);
    let background = match options.keep_background {
        true => None,
        false => clear(&mut art),
    };
    Ok(Art {
        image: art,
        scale,
        background,
        exact,
    })
}

fn at(image: &Image, x: u32, y: u32) -> Color {
    let c = image.pixel(x, y).unwrap_or(Color::TRANSPARENT);
    if c.a == 0 { Color::TRANSPARENT } else { c }
}

/// The side of the largest squares of one color that make up the whole image.
fn blocks(image: &Image) -> u32 {
    fn common(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { common(b, a % b) }
    }
    let (w, h) = (image.width(), image.height());
    let mut side = common(w, h);
    let mut plain = true;
    for y in 0..h {
        for x in 0..w {
            let c = at(image, x, y);
            if x > 0 && at(image, x - 1, y) != c {
                side = common(side, x);
                plain = false;
            }
            if y > 0 && at(image, x, y - 1) != c {
                side = common(side, y);
                plain = false;
            }
        }
        if side == 1 {
            return 1;
        }
    }
    if plain { 1 } else { side }
}

/// Where the pixels of enlarged art are: the side of each, and the first line across and
/// down.
#[derive(Clone, Copy)]
struct Grid {
    step: f64,
    at: (f64, f64),
}

/// The grid of art that was enlarged by a fraction, blurred or saved with loss: where its
/// colors change. `None` when they change anywhere, as in a photo or in art at 1x.
fn grid(image: &Image) -> Option<Grid> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w < 24 || h < 24 {
        return None;
    }
    // How much changes between each column and the one before, and each row.
    let mut across = vec![0.0f64; w];
    let mut down = vec![0.0f64; h];
    let far = |a: Color, b: Color| {
        let one = |a: u8, b: u8| (a as f64 - b as f64).abs();
        let sum = one(a.r, b.r) + one(a.g, b.g) + one(a.b, b.b) + one(a.a, b.a);
        // What saving with loss does is no edge.
        if sum < 24.0 { 0.0 } else { sum }
    };
    for (y, down) in (0..).zip(&mut down) {
        for (x, across) in (0..).zip(&mut across) {
            let c = at(image, x, y);
            if x > 0 {
                *across += far(c, at(image, x - 1, y));
            }
            if y > 0 {
                *down += far(c, at(image, x, y - 1));
            }
        }
    }
    let total = |all: &[f64]| all.iter().sum::<f64>();
    let totals = (total(&across), total(&down));
    if totals.0 <= 0.0 || totals.1 <= 0.0 {
        return None;
    }
    // Of the changes, those on lines `step` apart, beyond what chance would put there.
    let held = |all: &[f64], total: f64, step: f64, phase: f64| {
        let wide = if step < 5.0 { 0i64 } else { 1 };
        let on = |i: i64| usize::try_from(i).map_or(0.0, |i| all.get(i).copied().unwrap_or(0.0));
        let (mut middle, mut sides) = (0.0, [0.0; 2]);
        let mut line = phase;
        while line < all.len() as f64 {
            let i = (line + 0.5).floor() as i64;
            middle += on(i);
            sides[0] += on(i - wide);
            sides[1] += on(i + wide);
            line += step;
        }
        // An edge that was blurred is strongest in its middle; two edges, one to each side
        // of it, are of a smaller grid.
        let sum = match wide {
            0 => middle,
            _ => middle + sides[0].min(middle) + sides[1].min(middle),
        };
        let chance = ((2 * wide + 1) as f64 / step).min(0.9);
        (sum / total - chance) / (1.0 - chance)
    };
    let best = |all: &[f64], total: f64, step: f64| {
        let tries = (step * 2.0).ceil() as usize;
        (0..tries)
            .map(|i| step * i as f64 / tries as f64)
            .map(|phase| (held(all, total, step, phase), phase))
            .fold((f64::MIN, 0.0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let long = w.max(h) as f64;
    let most = (w.min(h) as f64 / 8.0).min(64.0);
    let score = |step: f64| {
        let (x, y) = (best(&across, totals.0, step), best(&down, totals.1, step));
        let at = (x.1, y.1);
        ((x.0 + y.0) / 2.0, Grid { step, at })
    };
    let mut all: Vec<(f64, Grid)> = Vec::new();
    let mut step = 2.0;
    while step <= most {
        all.push(score(step));
        // Fine enough for the last line to be within half a pixel.
        step += (step * step / long / 2.0).min(0.25);
    }
    // Half the true step holds every change as well: the largest that does is it, and
    // the best of those about as large.
    let top = all.iter().map(|a| a.0).fold(f64::MIN, f64::max);
    let large = all.iter().rev().find(|a| a.0 >= top * 0.85)?.1.step;
    let near = all
        .iter()
        .filter(|a| a.1.step >= large * 0.9 && a.1.step <= large);
    let (found, grid) = near.fold((f64::MIN, all[0].1), |a, b| if b.0 > a.0 { *b } else { a });
    if found < 0.45 {
        return None;
    }
    // A whole step is likelier than one a hair from it.
    let whole = score((grid.step + 0.5).floor());
    let close = (grid.step - whole.1.step).abs() < 0.05 && whole.0 > found - 0.05;
    Some(if close { whole.1 } else { grid })
}

/// One pixel for each cell of a grid: the color that most of its middle has.
fn sample(image: &Image, grid: Grid) -> Result<Image> {
    let (w, h) = (image.width() as f64, image.height() as f64);
    // Cells that are cut by an edge count when most of them is there.
    let start = |phase: f64| {
        if phase > grid.step / 2.0 {
            phase - grid.step
        } else {
            phase
        }
    };
    let (left, top) = (start(grid.at.0), start(grid.at.1));
    let count = |size: f64, from: f64| ((size - from) / grid.step + 0.5).floor().max(1.0) as u32;
    let (columns, rows) = (count(w, left), count(h, top));
    let mut out = Image::new_with(
        columns,
        rows,
        &Limits {
            max_image_side: u32::MAX,
            max_image_pixels: u64::MAX,
            ..Limits::default()
        },
    )?;
    let span = |i: u32, from: f64, size: u32| {
        let a = from + i as f64 * grid.step;
        let edge = if grid.step >= 3.0 {
            grid.step / 4.0
        } else {
            0.0
        };
        let first = (a + edge).floor().clamp(0.0, (size - 1) as f64) as u32;
        let last = (a + grid.step - edge)
            .ceil()
            .clamp(first as f64 + 1.0, size as f64) as u32;
        // Sixteenths of each that are within the cell.
        (first..last).map(move |p| {
            let within = (a + grid.step).min(p as f64 + 1.0) - a.max(p as f64);
            (p, (within * 16.0 + 0.5).floor().clamp(0.0, 16.0) as u64)
        })
    };
    for y in 0..rows {
        for x in 0..columns {
            // Colors much alike count together, and the most common of them is it.
            let mut seen: Vec<(Color, [u64; 4], u64)> = Vec::new();
            for (py, tall) in span(y, top, image.height()) {
                for (px, wide) in span(x, left, image.width()) {
                    let much = tall * wide;
                    let c = at(image, px, py);
                    let alike = |o: Color| {
                        let d = |a: u8, b: u8| a.abs_diff(b) < 20;
                        d(c.r, o.r) && d(c.g, o.g) && d(c.b, o.b) && d(c.a, o.a)
                    };
                    match seen.iter_mut().find(|s| alike(s.0)) {
                        Some((_, sum, n)) => {
                            for (s, v) in sum.iter_mut().zip(c.to_array()) {
                                *s += v as u64 * much;
                            }
                            *n += much;
                        }
                        None => seen.push((c, c.to_array().map(|v| v as u64 * much), much)),
                    }
                }
            }
            let most = seen.iter().map(|s| s.2).max().unwrap_or(0);
            if let Some((_, sum, n)) = seen.iter().find(|s| s.2 == most && most > 0) {
                let [r, g, b, a] = sum.map(|s| ((s + n / 2) / n) as u8);
                out.set_pixel(x, y, Color::rgba(r, g, b, a));
            }
        }
    }
    Ok(out)
}

/// Joins colors until there are `most`, the rarer into the commoner; with `loose`, also
/// those that only saving with loss made different, and pixels are drawn or not. Returns
/// whether nothing changed.
fn gather(image: &mut Image, most: usize, loose: bool) -> bool {
    let mut counts: HashMap<Color, u32> = HashMap::new();
    let mut same = true;
    for y in 0..image.height() {
        for x in 0..image.width() {
            let was = at(image, x, y);
            let c = match (loose, was.a) {
                (true, 0..128) => Color::TRANSPARENT,
                (true, _) => Color { a: 255, ..was },
                _ => was,
            };
            if c != was {
                same = false;
                image.set_pixel(x, y, c);
            }
            if c.a > 0 {
                *counts.entry(c).or_default() += 1;
            }
        }
    }
    if counts.len() <= most && !loose {
        return same;
    }
    let mut colors: Vec<(Color, u32)> = counts.into_iter().collect();
    colors.sort_by_key(|&(c, n)| (std::cmp::Reverse(n), c));
    let far =
        |a: Lab, b: Lab, x: Color, y: Color| a.distance(b) + i64::from(x.a.abs_diff(y.a)) * 20;
    let mut near = if loose { 260 } else { 60 };
    let kept = loop {
        let mut kept: Vec<(Color, Lab)> = Vec::new();
        for &(c, _) in &colors {
            let lab = Lab::from_color(c);
            if !kept.iter().any(|k| far(k.1, lab, k.0, c) < near) {
                kept.push((c, lab));
                if kept.len() > most {
                    break;
                }
            }
        }
        if kept.len() <= most {
            break kept;
        }
        near = near * 5 / 4 + 1;
    };
    let nearest: HashMap<Color, Color> = colors
        .iter()
        .map(|&(c, _)| {
            let lab = Lab::from_color(c);
            let best = kept.iter().min_by_key(|k| far(k.1, lab, k.0, c));
            (c, best.map_or(c, |k| k.0))
        })
        .collect();
    for y in 0..image.height() {
        for x in 0..image.width() {
            let c = at(image, x, y);
            if let Some(&to) = nearest.get(&c).filter(|&&to| to != c) {
                same = false;
                image.set_pixel(x, y, to);
            }
        }
    }
    same
}

/// Makes a plain color around the art transparent, when all four corners have it.
fn clear(image: &mut Image) -> Option<Color> {
    let (w, h) = (image.width(), image.height());
    let c = at(image, 0, 0);
    let corners = [(w - 1, 0), (0, h - 1), (w - 1, h - 1)];
    if c.a == 0 || corners.iter().any(|&(x, y)| at(image, x, y) != c) {
        return None;
    }
    let mut seen = vec![false; w as usize * h as usize];
    let mut patch = Vec::new();
    let edge = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    let mut reach = |x: u32, y: u32, patch: &mut Vec<(u32, u32)>| {
        let i = y as usize * w as usize + x as usize;
        if !seen[i] && at(image, x, y) == c {
            seen[i] = true;
            patch.push((x, y));
        }
    };
    for (x, y) in edge {
        reach(x, y, &mut patch);
    }
    let mut next = 0;
    while next < patch.len() {
        let (x, y) = patch[next];
        next += 1;
        for (dx, dy) in [(0i64, -1i64), (-1, 0), (1, 0), (0, 1)] {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            if nx >= 0 && ny >= 0 && nx < w as i64 && ny < h as i64 {
                reach(nx as u32, ny as u32, &mut patch);
            }
        }
    }
    // Everything, or a thin frame, is the art itself.
    let all = w as usize * h as usize;
    if patch.len() == all || patch.len() * 10 < all {
        return None;
    }
    for (x, y) in patch {
        image.set_pixel(x, y, Color::TRANSPARENT);
    }
    Some(c)
}

/// A sprite to write: where it is, and its row and column in a sheet.
struct Piece {
    at: [u32; 4],
    cell: Option<(u32, u32)>,
}

fn cells(image: &Image, (w, h): (u32, u32)) -> Result<Vec<Piece>> {
    if w == 0 || h == 0 || w > image.width() || h > image.height() {
        return Err(Error::invalid(format!(
            "Cells of {w}x{h} do not fit in the art, which is {}x{}",
            image.width(),
            image.height()
        )));
    }
    let mut all = Vec::new();
    for row in 0..image.height() / h {
        for column in 0..image.width() / w {
            let (x, y) = (column * w, row * h);
            let drawn = (y..y + h).any(|y| (x..x + w).any(|x| at(image, x, y).a > 0));
            if drawn {
                all.push(Piece {
                    at: [x, y, w, h],
                    cell: Some((row, column)),
                });
            }
        }
    }
    Ok(all)
}

/// Each drawing that nothing joins to the others, in reading order, and which of them each
/// pixel is of, from 1.
fn pieces(image: &Image) -> Result<(Vec<Piece>, Vec<u32>)> {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let mut of = vec![0u32; (w * h) as usize];
    // Left, top, right and bottom, the last two not included, how many pixels, and the
    // drawing it was joined to.
    let mut all: Vec<([i64; 4], usize, usize)> = Vec::new();
    for start in 0..w * h {
        let drawn = |x: i64, y: i64| {
            x >= 0 && y >= 0 && x < w && y < h && at(image, x as u32, y as u32).a > 0
        };
        if of[start as usize] > 0 || !drawn(start % w, start / w) {
            continue;
        }
        let id = all.len() as u32 + 1;
        of[start as usize] = id;
        let mut patch = vec![start];
        let mut b = [start % w, start / w, start % w + 1, start / w + 1];
        let mut next = 0;
        while next < patch.len() {
            let (x, y) = (patch[next] % w, patch[next] / w);
            next += 1;
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                let (nx, ny) = (x + dx, y + dy);
                if drawn(nx, ny) && of[(ny * w + nx) as usize] == 0 {
                    of[(ny * w + nx) as usize] = id;
                    patch.push(ny * w + nx);
                }
            }
        }
        all.push((b, patch.len(), all.len()));
        if all.len() > 8192 {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "More than 8192 drawings apart; this is one scene, or a sheet to cut into cells",
            ));
        }
    }
    // Sparks, bubbles and what lies mostly within the box of a larger drawing are part of
    // it; the smallest are joined first.
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| (all[i].1, i));
    for (k, &i) in order.iter().enumerate() {
        let ([l, t, r, b], n, _) = all[i];
        let size = (r - l) * (b - t);
        let best = order[k + 1..]
            .iter()
            .filter_map(|&j| {
                let (o, m, _) = all[j];
                let across = (r.min(o[2]) - l.max(o[0])).max(0);
                let down = (b.min(o[3]) - t.max(o[1])).max(0);
                // How far apart the boxes are.
                let gap = (l.max(o[0]) - r.min(o[2])).max(t.max(o[1]) - b.min(o[3]));
                let inside = across * down * 10 >= size * 6;
                let spark = n * 12 <= m && gap <= 6;
                (inside || spark).then_some((gap, std::cmp::Reverse(m), j))
            })
            .min();
        if let Some((_, _, j)) = best {
            all[i].2 = j;
            let (o, m, _) = all[j];
            let both = [l.min(o[0]), t.min(o[1]), r.max(o[2]), b.max(o[3])];
            (all[j].0, all[j].1) = (both, n + m);
        }
    }
    // Rows are those that share most of their height.
    let mut whole: Vec<usize> = (0..all.len()).filter(|&i| all[i].2 == i).collect();
    whole.sort_by_key(|&i| (all[i].0[1], all[i].0[0]));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in whole {
        let b = all[i].0;
        let middle = (b[1] + b[3]) / 2;
        let same = |r: &&mut Vec<usize>| {
            let first = all[r[0]].0;
            first[1] <= middle && middle < first[3]
        };
        match rows.iter_mut().find(same) {
            Some(row) => row.push(i),
            None => rows.push(vec![i]),
        }
    }
    let mut made = Vec::new();
    let mut place = vec![0u32; all.len()];
    for mut row in rows {
        row.sort_by_key(|&i| all[i].0[0]);
        for i in row {
            let b = all[i].0;
            made.push(Piece {
                at: [b[0], b[1], b[2] - b[0], b[3] - b[1]].map(|n| n as u32),
                cell: None,
            });
            place[i] = made.len() as u32;
        }
    }
    for id in of.iter_mut().filter(|id| **id > 0) {
        let mut i = *id as usize - 1;
        while all[i].2 != i {
            i = all[i].2;
        }
        *id = place[i];
    }
    Ok((made, of))
}

/// Hues by name, for ramps.
const HUES: [(&str, Color); 9] = [
    ("red", Color::rgb(0xc8, 0x30, 0x30)),
    ("orange", Color::rgb(0xd0, 0x78, 0x30)),
    ("yellow", Color::rgb(0xe8, 0xc8, 0x38)),
    ("green", Color::rgb(0x40, 0xa0, 0x40)),
    ("teal", Color::rgb(0x28, 0xa0, 0x98)),
    ("blue", Color::rgb(0x38, 0x68, 0xc8)),
    ("violet", Color::rgb(0x80, 0x48, 0xc0)),
    ("purple", Color::rgb(0xa8, 0x38, 0xa0)),
    ("pink", Color::rgb(0xe0, 0x58, 0x90)),
];

/// The colors of one material, as far as they tell: of a hue, and each lighter than the
/// one before.
struct Shades {
    name: String,
    colors: Vec<Color>,
}

fn ramps(colors: &[Color]) -> Vec<Shades> {
    let hue = |c: Color| -> &'static str {
        let lab = Lab::from_color(c);
        if lab.chroma() < 250 {
            return "gray";
        }
        // The nearest by the angle between them.
        let near = |(_, h): &&(&str, Color)| {
            let h = Lab::from_color(*h);
            let dot = h.a as i64 * lab.a as i64 + h.b as i64 * lab.b as i64;
            dot * 1000 / (h.chroma().max(1) * lab.chroma())
        };
        HUES.iter().max_by_key(near).map_or("gray", |h| h.0)
    };
    let mut sorted: Vec<(Lab, Color)> = colors
        .iter()
        .filter(|c| c.a == 255)
        .map(|&c| (Lab::from_color(c), c))
        .collect();
    sorted.sort_by_key(|(l, c)| (l.l, *c));
    let mut all: Vec<(&str, Vec<(Lab, Color)>)> = Vec::new();
    for (lab, c) in sorted {
        let hue = hue(c);
        // Two of a lightness are of two materials.
        let next = all
            .iter_mut()
            .filter(|(h, r)| *h == hue && lab.l - r[r.len() - 1].0.l >= 250)
            .min_by_key(|(_, r)| r[r.len() - 1].0.distance(lab));
        match next {
            Some((_, ramp)) => ramp.push((lab, c)),
            None => all.push((hue, vec![(lab, c)])),
        }
    }
    let mut made: Vec<Shades> = Vec::new();
    for (hue, ramp) in all.into_iter().filter(|r| r.1.len() > 1) {
        let taken = made
            .iter()
            .filter(|m| m.name.split('_').next() == Some(hue));
        let name = match taken.count() {
            0 => hue.to_owned(),
            n => format!("{hue}_{}", n + 1),
        };
        made.push(Shades {
            name,
            colors: ramp.into_iter().map(|r| r.1).collect(),
        });
    }
    made
}

/// Keys for colors, the plainest first.
fn keys() -> impl Iterator<Item = char> {
    ('a'..='z')
        .chain('A'..='Z')
        .chain('0'..='9')
        .chain("!$%&*+-/<>?@^_~|".chars())
        .chain('\u{c0}'..='\u{24f}')
        .filter(|c| c.is_alphanumeric() || c.is_ascii())
}

/// The name of a row of a sheet, and of its animation.
fn row_name(options: &ImportOptions, row: u32) -> String {
    let named = options.rows.get(row as usize).cloned();
    named.unwrap_or_else(|| format!("{}_{}", options.name, row + 1))
}

fn write(art: Art, boxes: Vec<Piece>, of: &[u32], options: &ImportOptions) -> Imported {
    let image = &art.image;
    let mut counts: HashMap<Color, u32> = HashMap::new();
    for y in 0..image.height() {
        for x in 0..image.width() {
            let c = at(image, x, y);
            if c.a > 0 {
                *counts.entry(c).or_default() += 1;
            }
        }
    }
    let mut colors: Vec<Color> = counts.into_keys().collect();
    colors.sort_unstable();
    let ramps = ramps(&colors);
    let in_ramps: Vec<Color> = ramps.iter().flat_map(|r| r.colors.clone()).collect();
    let alone = colors.iter().filter(|c| !in_ramps.contains(c));
    let key_of: HashMap<Color, char> = in_ramps
        .iter()
        .chain(alone.clone())
        .copied()
        .zip(keys())
        .collect();
    let key = |c: Color| key_of.get(&c).copied().unwrap_or('.');
    let name = &options.name;
    let mut text = String::new();
    let scale = write_number(art.scale);
    let _ = writeln!(
        text,
        "; Made from a picture{}: {}x{} pixels, {} colors.",
        if art.scale == 1.0 {
            String::new()
        } else {
            format!(" enlarged {scale} times")
        },
        image.width(),
        image.height(),
        colors.len()
    );
    let _ = writeln!(text, "palette {name}\n  .  transparent");
    for ramp in &ramps {
        for &c in &ramp.colors {
            let _ = writeln!(text, "  {}  {c}", key(c));
        }
        let keys: String = ramp.colors.iter().map(|&c| key(c)).collect();
        let _ = writeln!(text, "  ramp {} {keys}", ramp.name);
    }
    for &c in alone {
        let _ = writeln!(text, "  {}  {c}", key(c));
    }
    let mut sprites: Vec<(String, [u32; 4])> = Vec::new();
    let mut animations = Vec::new();
    // The sprites of each row of a sheet.
    let mut rows: Vec<(u32, Vec<String>)> = Vec::new();
    let alone = boxes.len() == 1;
    for (i, piece) in boxes.iter().enumerate() {
        let made = match piece.cell {
            Some((row, column)) => format!("{}.{}", row_name(options, row), column + 1),
            None if alone => name.clone(),
            None => format!("{name}_{}", i + 1),
        };
        let [x, y, w, h] = piece.at;
        let _ = writeln!(text, "\nsprite {made} {w}x{h} palette={name}");
        for py in y..y + h {
            text.push_str("  ");
            // A neighbour that reaches into its box is left out.
            text.extend((x..x + w).map(|px| {
                let place = py as usize * image.width() as usize + px as usize;
                let own = of.get(place).is_none_or(|&o| o == i as u32 + 1);
                if own { key(at(image, px, py)) } else { '.' }
            }));
            text.push('\n');
        }
        if let Some((row, _)) = piece.cell {
            match rows.last_mut().filter(|r| r.0 == row) {
                Some(r) => r.1.push(made.clone()),
                None => rows.push((row, vec![made.clone()])),
            }
        }
        sprites.push((made, piece.at));
    }
    for (row, frames) in rows.into_iter().filter(|r| r.1.len() > 1) {
        let name = row_name(options, row);
        let _ = writeln!(text, "\nanimation {name} loop");
        for frame in frames {
            let _ = writeln!(text, "  {frame} 6");
        }
        animations.push(name);
    }
    Imported {
        text,
        scale: (art.scale * 100.0 + 0.5).floor() as u32,
        background: art.background,
        exact: art.exact,
        sprites,
        animations,
        image: art.image,
    }
}

fn write_number(n: f64) -> String {
    let text = format!("{n:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
