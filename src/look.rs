//! Close views of sprites, to judge them by eye rather than to list a file.

use crate::oklab::Lab;
use crate::{Color, Document, Error, ErrorCode, Image, Limits, Result, label};

const PAGE: Color = Color::rgb(0x22, 0x24, 0x2c);
const DARK: Color = Color::rgb(0x3a, 0x3e, 0x4a);
const LIGHT: Color = Color::rgb(0xc8, 0xcc, 0xd4);
const TEXT: Color = Color::rgb(0xf0, 0xf0, 0xf0);
const GAP: u32 = 8;
const TITLE: u32 = label::HEIGHT * 2 + 6;

/// What [`Document::look`] draws.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LookOptions {
    /// Sprites and animations by name; all the sprites when empty.
    pub names: Vec<String>,
    /// Pixels per sprite pixel, 1..=64. Default 8.
    pub scale: u32,
}

impl Default for LookOptions {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            scale: 8,
        }
    }
}

struct Row {
    title: String,
    views: Vec<Image>,
}

impl Document {
    /// Draws each sprite at 1× and enlarged with no grid: on dark, on light, as a
    /// silhouette and in greys of the same lightness. An animation is drawn frame by
    /// frame. A sprite that reads in all of them reads in a game.
    pub fn look(&self, options: &LookOptions) -> Result<Image> {
        self.look_with(options, &Limits::default())
    }

    /// Like [`Document::look`], with explicit [`Limits`].
    pub fn look_with(&self, options: &LookOptions, limits: &Limits) -> Result<Image> {
        let scale = options.scale;
        if !(1..=64).contains(&scale) {
            return Err(Error::invalid("Scale must be 1..=64"));
        }
        let names: Vec<&str> = if options.names.is_empty() {
            self.sprites.iter().map(|s| s.name()).collect()
        } else {
            options.names.iter().map(String::as_str).collect()
        };
        // Measured before anything is drawn.
        let mut plan = Vec::new();
        let (mut width, mut height) = (0u64, GAP as u64);
        for name in names {
            let (sizes, title) = if let Some(s) = self.sprite(name) {
                let (w, h) = (s.width() as u64, s.height() as u64);
                (
                    vec![(w, h, 1), (w, h, 4)],
                    format!("{name} {}x{}", s.width(), s.height()),
                )
            } else if let Some(a) = self.animation(name) {
                let sizes = a
                    .frames()
                    .iter()
                    .filter_map(|f| self.sprite(f.sprite()))
                    .map(|s| (s.width() as u64, s.height() as u64, 1))
                    .collect();
                (sizes, format!("{name} {} frames", a.frames().len()))
            } else {
                return Err(Error::new(
                    ErrorCode::UnknownName,
                    format!("The file has no sprite or animation `{name}`"),
                ));
            };
            let animated = self.sprite(name).is_none();
            let mut across = GAP as u64;
            let mut tall = 0;
            for (i, &(w, h, n)) in sizes.iter().enumerate() {
                let s = if i == 0 && !animated { 1 } else { scale as u64 };
                across += (w * s + GAP as u64) * n;
                tall = tall.max(h * s);
            }
            width = width
                .max(across)
                .max(label::width(&title, 2) as u64 + 2 * GAP as u64);
            height += TITLE as u64 + tall + GAP as u64;
            plan.push((name, title));
        }
        let clip = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
        let (width, height) = (clip(width), clip(height));
        Image::check_size(width, height, limits)?;
        let mut page = Image::new_with(width, height, limits)?;
        page.fill_rect(0, 0, width, height, PAGE);
        let mut y = GAP;
        for (name, title) in plan {
            let row = self.look_row(name, title, scale);
            label::draw(&mut page, &row.title, GAP as i64, y as i64, 2, TEXT);
            y += TITLE;
            let mut x = GAP;
            for view in &row.views {
                page.copy_from(view, x as i64, y as i64);
                x += view.width() + GAP;
            }
            y += row.views.iter().map(Image::height).max().unwrap_or(0) + GAP;
        }
        Ok(page)
    }

    fn look_row(&self, name: &str, title: String, scale: u32) -> Row {
        let views = if let Some(sprite) = self.sprite(name) {
            let image = sprite.render();
            vec![
                view(&image, 1, |c| c.over(DARK)),
                view(&image, scale, |c| c.over(DARK)),
                view(&image, scale, |c| c.over(LIGHT)),
                view(&image, scale, |c| {
                    Color {
                        r: 0,
                        g: 0,
                        b: 0,
                        ..c
                    }
                    .over(LIGHT)
                }),
                view(&image, scale, |c| gray(c.over(DARK))),
            ]
        } else {
            self.animation(name)
                .iter()
                .flat_map(|a| self.frames_of(a))
                .map(|(image, _)| view(&image, scale, |c| c.over(DARK)))
                .collect()
        };
        Row { title, views }
    }
}

/// `image` enlarged, each pixel's color changed by `paint`.
fn view(image: &Image, scale: u32, paint: impl Fn(Color) -> Color) -> Image {
    let mut out = Image::blank(image.width() * scale, image.height() * scale);
    for y in 0..image.height() {
        for x in 0..image.width() {
            let color = paint(image.pixel(x, y).unwrap_or(Color::TRANSPARENT));
            out.fill_rect((x * scale) as i64, (y * scale) as i64, scale, scale, color);
        }
    }
    out
}

/// The grey as light as `c`.
fn gray(c: Color) -> Color {
    let l = Lab::from_color(c).l;
    Lab { l, a: 0, b: 0 }.to_color().unwrap_or(c)
}
