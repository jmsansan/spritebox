//! Art against a picture whose look it is after: what each has that the other does not.

use std::collections::BTreeMap;

use crate::critique::Pixels;
use crate::from_image;
use crate::oklab::Lab;
use crate::{
    Color, Critique, Document, Error, ErrorCode, Image, ImportOptions, Limits, NoteCode, Result,
};

/// A picture that art is compared with, read at the size of its own pixels.
#[derive(Clone, Debug)]
pub struct Reference {
    image: Image,
    scale: u32,
    style: Style,
    pub(crate) bar: Bar,
}

/// What the notes of a critique let pass, in the measures of [`crate::Measures`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bar {
    pub flat: u32,
    pub noise: u32,
    pub values: u32,
}

impl Bar {
    pub const PLAIN: Bar = Bar {
        flat: 18,
        noise: 20,
        values: 18,
    };
}

/// How art looks, in numbers.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Style {
    /// Colors that take up 1 pixel of 200 or more.
    pub colors: u32,
    /// The lightness of the darkest and the lightest tenths, in percent.
    pub dark: u32,
    pub light: u32,
    /// How colorful it is, from 0 for greys to about 100 for the purest colors.
    pub color: u32,
    /// Neighbouring pixels that differ, in percent.
    pub detail: u32,
    /// Pixels deep in areas of one color, in percent.
    pub flat: u32,
    /// The border of the drawings that is dark, in percent, or `None` without a border.
    pub outline: Option<u32>,
    /// The height of the drawings for 100 of their width: the middle one's.
    pub tall: u32,
    /// Its colors, the most used first, with how much each takes up, in thousandths.
    pub palette: Vec<(Color, u32)>,
}

/// Something that differs, and what to do about it.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Difference {
    /// `colors`, `dark`, `light`, `color`, `detail`, `flat`, `outline`, `proportions`,
    /// `missing_color` or `strange_color`.
    pub code: &'static str,
    /// What the art and the reference measure.
    pub art: u32,
    pub reference: u32,
    pub message: String,
}

/// What [`Document::compare`] found.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Comparison {
    /// How near the measures are, 0 to 100. It says nothing of how good the drawing is.
    pub closeness: u32,
    pub art: Style,
    pub reference: Style,
    /// What differs most first.
    pub differences: Vec<Difference>,
    /// The reference and the art side by side, with their colors under them.
    pub board: Image,
}

impl Reference {
    /// Reads a picture, which may be enlarged or saved with loss.
    pub fn new(image: &Image) -> Result<Reference> {
        Self::new_with(image, None, &Limits::default())
    }

    /// Like [`Reference::new`], for a picture whose pixels each take up `scale` a side.
    pub fn new_with(image: &Image, scale: Option<u32>, limits: &Limits) -> Result<Reference> {
        limits.check_image(image.width(), image.height())?;
        let art = from_image::read(
            image,
            &ImportOptions {
                scale,
                colors: 96,
                ..ImportOptions::default()
            },
        )?;
        let pixels = Pixels::of(&art.image);
        if pixels.bounds().is_none() {
            return Err(Error::invalid("The picture has nothing drawn on it"));
        }
        let m = pixels.measure();
        let plain = Bar::PLAIN;
        Ok(Reference {
            style: Style::of(&[&pixels]),
            image: art.image,
            scale: (art.scale * 100.0 + 0.5).floor() as u32,
            // What the picture does, art in its style may do.
            bar: Bar {
                flat: plain.flat.max(m.flat + 6),
                noise: plain.noise.max(m.noise + 4),
                values: plain.values.min(m.values.saturating_sub(4)),
            },
        })
    }

    /// The picture at the size of its own pixels, without a plain background.
    pub fn image(&self) -> &Image {
        &self.image
    }

    /// Hundredths of a pixel of the picture that each pixel of the art took.
    pub fn scale(&self) -> u32 {
        self.scale
    }

    pub fn style(&self) -> &Style {
        &self.style
    }
}

impl Style {
    fn of(all: &[&Pixels]) -> Style {
        let mut counts: BTreeMap<Color, i64> = BTreeMap::new();
        let (mut count, mut flat) = (0i64, 0i64);
        let (mut pairs, mut differ) = (0i64, 0i64);
        let (mut border, mut dark_border) = (0i64, 0i64);
        let mut tall = Vec::new();
        for p in all {
            let mut own = 0;
            for (x, y, c) in p.visible() {
                own += 1;
                *counts.entry(c).or_default() += 1;
                let next = [p.get(x + 1, y), p.get(x, y + 1)];
                for other in next.into_iter().flatten() {
                    pairs += 1;
                    differ += i64::from(other != c);
                }
                let open = |d: (i64, i64)| {
                    let (x, y) = (x + d.0, y + d.1);
                    p.index(x, y).is_some() && p.get(x, y).is_none()
                };
                if [(0, -1), (-1, 0), (1, 0), (0, 1)].into_iter().any(open) {
                    border += 1;
                    dark_border += i64::from(Lab::from_color(c).l < 4000);
                }
            }
            count += own;
            flat += p.measure().flat as i64 * own;
            if let Some((l, t, r, b)) = p.bounds() {
                tall.push((b - t) * 100 / (r - l).max(1));
            }
        }
        let count = count.max(1);
        let mut lights: Vec<(i32, i64)> = counts
            .iter()
            .map(|(c, n)| (Lab::from_color(*c).l, *n))
            .collect();
        lights.sort_unstable();
        let tenth = |from_dark: bool| {
            let mut left = count / 10;
            let find = |(l, n): &(i32, i64)| {
                left -= n;
                (left < 0).then_some(*l)
            };
            let found = if from_dark {
                lights.iter().find_map(find)
            } else {
                lights.iter().rev().find_map(find)
            };
            (found.unwrap_or(0) / 100) as u32
        };
        let chroma: i64 = counts
            .iter()
            .map(|(c, n)| Lab::from_color(*c).chroma() * n)
            .sum();
        tall.sort_unstable();
        let mut palette: Vec<(Color, u32)> = counts
            .iter()
            .map(|(c, n)| (*c, (n * 1000 / count) as u32))
            .collect();
        palette.sort_by_key(|&(c, n)| (std::cmp::Reverse(n), c));
        Style {
            colors: palette.iter().filter(|p| p.1 >= 5).count() as u32,
            dark: tenth(true),
            light: tenth(false),
            color: (chroma / count * 100 / 2600) as u32,
            detail: (differ * 100 / pairs.max(1)) as u32,
            flat: (flat / count) as u32,
            outline: (border * 40 > count).then(|| (dark_border * 100 / border.max(1)) as u32),
            tall: tall.get(tall.len() / 2).map_or(100, |&t| t as u32),
            palette,
        }
    }
}

/// Colors that take up some of one palette and are far from all of the other's, joined
/// when they are alike.
fn apart(of: &Style, from: &Style) -> Vec<(Color, u32, Color)> {
    let labs = |s: &Style, least: u32| -> Vec<(Lab, Color, u32)> {
        let some = s.palette.iter().filter(|p| p.1 >= least);
        some.map(|&(c, n)| (Lab::from_color(c), c, n)).collect()
    };
    let known = labs(from, 2);
    let mut found: Vec<(Lab, Color, u32, Color)> = Vec::new();
    for (lab, c, n) in labs(of, 2) {
        let Some(near) = known.iter().min_by_key(|k| k.0.distance(lab)) else {
            continue;
        };
        if near.0.distance(lab) < 900 {
            continue;
        }
        match found.iter_mut().find(|f| f.0.distance(lab) < 900) {
            Some(f) => f.2 += n,
            None => found.push((lab, c, n, near.1)),
        }
    }
    found.retain(|f| f.2 >= 15);
    found.sort_by_key(|f| (std::cmp::Reverse(f.2), f.1));
    found.truncate(5);
    found.into_iter().map(|f| (f.1, f.2, f.3)).collect()
}

impl Document {
    /// Compares the sprites and animations `names`, or all that a critique judges, with a
    /// picture whose look they are after: colors, light, detail, outlines, proportions.
    pub fn compare(&self, names: &[String], reference: &Reference) -> Result<Comparison> {
        let mut images: Vec<Image> = Vec::new();
        let judged: Vec<String>;
        let names = if names.is_empty() {
            let all = self.critique().measures.into_iter().map(|m| m.0);
            let all: Vec<String> = all.collect();
            // A critique leaves out what is small; when that is all there is, it counts.
            judged = if all.is_empty() {
                self.sprites().iter().map(|s| s.name().to_owned()).collect()
            } else {
                all
            };
            &judged
        } else {
            names
        };
        for name in names {
            // The first frame stands for an animation.
            let sprite = self.sprite(name).or_else(|| {
                let first = self.animation(name)?.frames().first()?;
                self.sprite(first.sprite())
            });
            let sprite = sprite.ok_or_else(|| {
                Error::new(
                    ErrorCode::UnknownName,
                    format!("The file has no sprite or animation `{name}`"),
                )
            })?;
            images.push(sprite.render());
        }
        let pixels: Vec<Pixels> = images.iter().map(Pixels::of).collect();
        let drawn: Vec<&Pixels> = pixels.iter().filter(|p| p.bounds().is_some()).collect();
        if drawn.is_empty() {
            return Err(Error::invalid("There is nothing drawn to compare"));
        }
        let (art, wanted) = (Style::of(&drawn), reference.style.clone());
        let mut differences = Vec::new();
        // How far apart, against how far would be wholly unlike.
        let mut scores: Vec<(u32, Option<usize>)> = Vec::new();
        let mut measure = |code, a: u32, b: u32, most: u32, more: &str, less: &str| {
            let far = a.abs_diff(b).min(most) * 100 / most;
            let mut place = None;
            if far >= 25 {
                place = Some(differences.len());
                differences.push(Difference {
                    code,
                    art: a,
                    reference: b,
                    message: if a < b { more } else { less }
                        .replace("{a}", &a.to_string())
                        .replace("{b}", &b.to_string()),
                });
            }
            scores.push((far, place));
        };
        measure(
            "dark",
            art.dark,
            wanted.dark,
            40,
            "The darkest tenth is at {a}% of lightness, and at {b}% in the reference: its shadows are lighter; lift them",
            "The darkest tenth is at {a}% of lightness, and at {b}% in the reference: deepen the shadows",
        );
        measure(
            "light",
            art.light,
            wanted.light,
            40,
            "The lightest tenth is at {a}% of lightness, and at {b}% in the reference: brighten the highlights",
            "The lightest tenth is at {a}% of lightness, and at {b}% in the reference: hold the highlights back",
        );
        measure(
            "color",
            art.color,
            wanted.color,
            40,
            "Colorfulness is {a}, and {b} in the reference: use purer colors",
            "Colorfulness is {a}, and {b} in the reference: use quieter colors",
        );
        measure(
            "detail",
            art.detail,
            wanted.detail,
            40,
            "{a}% of neighbouring pixels differ, and {b}% in the reference: add texture, folds and smaller shapes",
            "{a}% of neighbouring pixels differ, and {b}% in the reference: join small marks into larger shapes",
        );
        measure(
            "flat",
            art.flat,
            wanted.flat,
            40,
            "{a}% lies deep in areas of one color, and {b}% in the reference: leave larger plain areas",
            "{a}% lies deep in areas of one color, and {b}% in the reference: break the largest areas up with light and shade",
        );
        // As a share: 10 colors against 20 is as far as 20 against 40.
        let share = |n: u32| n * 100 / art.colors.max(wanted.colors).max(1);
        let (a, b) = (art.colors, wanted.colors);
        measure(
            "colors",
            share(a),
            share(b),
            100,
            &format!(
                "{a} colors do most of the work, and {b} in the reference: give the ramps more steps"
            ),
            &format!(
                "{a} colors do most of the work, and {b} in the reference: use fewer, and share them"
            ),
        );
        if let (Some(a), Some(b)) = (art.outline, wanted.outline) {
            measure(
                "outline",
                a,
                b,
                100,
                "{a}% of the border is dark, and {b}% in the reference: outline the drawings",
                "{a}% of the border is dark, and {b}% in the reference: leave the outline out, or color it",
            );
            let share = |n: u32| n * 100 / art.tall.max(wanted.tall).max(1);
            let (a, b) = (art.tall, wanted.tall);
            measure(
                "proportions",
                share(a),
                share(b),
                100,
                &format!(
                    "The drawings are {a} tall for 100 wide, and {b} in the reference: make them slimmer"
                ),
                &format!(
                    "The drawings are {a} tall for 100 wide, and {b} in the reference: make them wider"
                ),
            );
        }
        let percent = |n: u32| format!("{}.{}%", n / 10, n % 10);
        let mut unlike = 0;
        let mut colors = Vec::new();
        for (c, n, near) in apart(&wanted, &art) {
            unlike += n;
            colors.push(Difference {
                code: "missing_color",
                art: 0,
                reference: n,
                message: format!(
                    "The reference has {c} and the like over {}; the nearest here is {near}",
                    percent(n)
                ),
            });
        }
        for (c, n, near) in apart(&art, &wanted) {
            unlike += n;
            colors.push(Difference {
                code: "strange_color",
                art: n,
                reference: 0,
                message: format!(
                    "{c} and the like take up {} here, and the reference has nothing nearer than {near}",
                    percent(n)
                ),
            });
        }
        // Colors weigh as much as three other measures.
        let mean = (scores.iter().map(|s| s.0).sum::<u32>() + 3 * (unlike / 10).min(100))
            / (scores.len() as u32 + 3);
        let mut order: Vec<(u32, usize)> = scores
            .iter()
            .filter_map(|&(far, place)| Some((far, place?)))
            .collect();
        order.sort_by_key(|&(far, place)| (std::cmp::Reverse(far), place));
        let mut sorted: Vec<Difference> =
            order.iter().map(|&(_, i)| differences[i].clone()).collect();
        sorted.extend(colors);
        Ok(Comparison {
            closeness: 100 - mean,
            board: board(reference, &images, &art)?,
            art,
            reference: wanted,
            differences: sorted,
        })
    }

    /// [`Document::critique`] for art after the look of a picture: what the picture does
    /// too, such as large plain areas, is let pass.
    pub fn critique_like(&self, reference: &Reference) -> Critique {
        self.critique_by(&reference.bar)
    }
}

const PAGE: Color = Color::rgb(0x2b, 0x2b, 0x34);
const GAP: u32 = 8;

/// The reference and the art, each with its colors under it.
fn board(reference: &Reference, images: &[Image], art: &Style) -> Result<Image> {
    // The art in rows about as wide as the reference.
    let theirs = &reference.image;
    let most = theirs.width().max(160);
    let mut places = Vec::new();
    let (mut x, mut y, mut row, mut wide) = (0, 0, 0, 0);
    for image in images {
        if x > 0 && x + image.width() > most {
            (x, y, row) = (0, y + row + GAP, 0);
        }
        if y > theirs.height().max(400) {
            break;
        }
        places.push((image, x, y));
        x += image.width() + GAP;
        row = row.max(image.height());
        wide = wide.max(x - GAP);
    }
    let tall = theirs.height().max(y + row);
    let swatches = |s: &Style, width: u32| {
        s.palette
            .len()
            .min(48)
            .div_ceil((width / 9).max(1) as usize) as u32
            * 9
    };
    let (left, right) = (theirs.width().max(72), wide.max(72));
    let under = swatches(&reference.style, left).max(swatches(art, right));
    let limits = Limits::default();
    let size = (left + right + 3 * GAP, tall + under + 3 * GAP);
    let mut page = Image::new_with(size.0, size.1, &limits)?;
    page.fill_rect(0, 0, size.0, size.1, PAGE);
    let mut put = |image: &Image, x: u32, y: u32| {
        for py in 0..image.height() {
            for px in 0..image.width() {
                let c = image.pixel(px, py).unwrap_or(Color::TRANSPARENT);
                page.blend_pixel((x + px) as i64, (y + py) as i64, c);
            }
        }
    };
    put(theirs, GAP, GAP);
    for (image, x, y) in places {
        put(image, left + 2 * GAP + x, GAP + y);
    }
    for (style, x, width) in [(&reference.style, GAP, left), (art, left + 2 * GAP, right)] {
        let columns = (width / 9).max(1);
        for (i, (c, _)) in style.palette.iter().take(48).enumerate() {
            let (cx, cy) = (i as u32 % columns, i as u32 / columns);
            let y = tall + 2 * GAP + cy * 9;
            page.fill_rect((x + cx * 9) as i64, y as i64, 8, 8, *c);
        }
    }
    let double = size.0.max(size.1) <= 700;
    page.scaled_with(if double { 2 } else { 1 }, &limits)
}

/// The notes that look at how a sprite's silhouette stands against others'.
pub(crate) fn alike(document: &Document) -> Vec<(NoteCode, String, String)> {
    let shapes: Vec<(&str, Vec<(i64, i64)>)> = document
        .characters
        .iter()
        .take(200)
        .filter_map(|name| {
            let image = document.sprite(&format!("{name}.se"))?.render();
            let p = Pixels::of(&image);
            let (l, _, r, b) = p.bounds()?;
            // Standing on one spot: the middle of their feet.
            let middle = (l + r) / 2;
            let cells = p.visible().map(|(x, y, _)| (x - middle, y - b));
            Some((name.as_str(), cells.collect()))
        })
        .collect();
    let mut found = Vec::new();
    for (i, (name, cells)) in shapes.iter().enumerate() {
        let own: std::collections::HashSet<_> = cells.iter().collect();
        let near = shapes[..i]
            .iter()
            .map(|(other, theirs)| {
                let both = theirs.iter().filter(|c| own.contains(c)).count();
                let any = cells.len() + theirs.len() - both;
                (both * 100 / any.max(1), *other)
            })
            .max_by_key(|n| n.0);
        if let Some((percent, other)) = near.filter(|n| n.0 >= 88) {
            found.push((
                NoteCode::Alike,
                format!("{name}.se"),
                format!(
                    "The outlines of `{name}` and `{other}` are {percent}% the same; give one \
                     another body, or a hat, hair or something to carry that changes its shape"
                ),
            ));
        }
    }
    found
}
