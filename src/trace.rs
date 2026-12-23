//! Where each pixel of a drawing comes from: the lines of the text that drew it, from
//! the outermost in. Kept only when asked for.

use std::collections::HashMap;

use crate::{Document, Position};

/// For each pixel of a layer, the place of its step in a [`Trail`] from 1, or 0. Empty
/// when nothing is traced. Marks do not count when sprites are compared.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks(pub Vec<u32>);

impl PartialEq for Marks {
    fn eq(&self, _: &Marks) -> bool {
        true
    }
}
impl Eq for Marks {}

impl Marks {
    pub fn get(&self, i: usize) -> u32 {
        self.0.get(i).copied().unwrap_or(0)
    }
}

/// Steps from a place in the text to what is drawn within it, each written once.
#[derive(Clone, Debug, Default)]
pub(crate) struct Trail {
    pub on: bool,
    /// A place, and the step within it, or 0.
    pub steps: Vec<(Position, u32)>,
    pub known: HashMap<(Position, u32), u32>,
}

impl PartialEq for Trail {
    fn eq(&self, _: &Trail) -> bool {
        true
    }
}
impl Eq for Trail {}

impl Trail {
    /// The mark of `inner` seen within the line at `pos`, or 0 when not tracing.
    pub fn mark(&mut self, pos: Position, inner: u32) -> u32 {
        if !self.on {
            return 0;
        }
        let steps = &mut self.steps;
        *self.known.entry((pos, inner)).or_insert_with(|| {
            steps.push((pos, inner));
            steps.len() as u32
        })
    }

    /// Joins the marks of a grid: those of its items, and those within them.
    pub fn join(&mut self, pairs: &[(u32, u32)]) -> Marks {
        let mut last = ((0, 0), 0);
        let marks = pairs.iter().map(|&(outer, inner)| {
            if outer == 0 || inner == 0 {
                return outer.max(inner);
            }
            if last.0 != (outer, inner) {
                let pos = self.steps[outer as usize - 1].0;
                last = ((outer, inner), self.mark(pos, inner));
            }
            last.1
        });
        Marks(marks.collect())
    }
}

/// A line of the text that drew a pixel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Origin {
    /// The imported file it is in, or `None` for the text parsed itself.
    pub file: Option<String>,
    pub position: Position,
}

/// Where each pixel of a drawing comes from.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Trace {
    pub width: u32,
    pub height: u32,
    /// For each pixel, row by row, a place in `paths` from 1, or 0 where nothing is
    /// drawn or known.
    pub pixels: Vec<u32>,
    /// Lines of the text, from the outermost to the one that drew the pixel.
    pub paths: Vec<Vec<Origin>>,
}

impl Trace {
    /// The lines that drew the pixel at `(x, y)`, the outermost first.
    pub fn at(&self, x: u32, y: u32) -> &[Origin] {
        if x >= self.width || y >= self.height {
            return &[];
        }
        match self.pixels[y as usize * self.width as usize + x as usize] {
            0 => &[],
            i => &self.paths[i as usize - 1],
        }
    }
}

impl Document {
    fn origin(&self, position: Position) -> Origin {
        let file = Some(position.file as usize).filter(|&f| f > 0);
        Origin {
            file: file.and_then(|f| self.sources.files.get(f).cloned()),
            position,
        }
    }

    /// Where a sprite, an animation or a screen is written. The frames of a motion
    /// are where the motion is.
    pub fn definition(&self, name: &str) -> Option<Origin> {
        let def = self.sources.defs.iter().find(|d| d.name == name);
        let screen = self.screens.iter().find(|s| s.name == name);
        let position = screen.map(|s| s.position).or(def.map(|d| d.pos))?;
        Some(self.origin(position))
    }

    /// Where each pixel of a sprite, a frame or a screen comes from. It is known only
    /// in documents from [`Document::parse_traced`].
    pub fn trace(&self, name: &str) -> Option<Trace> {
        let mut places: HashMap<(Option<Position>, u32), u32> = HashMap::new();
        let mut paths = Vec::new();
        let mut place = |item: Option<Position>, mark: u32| -> u32 {
            if item.is_none() && mark == 0 {
                return 0;
            }
            *places.entry((item, mark)).or_insert_with(|| {
                let mut path: Vec<Origin> = item.map(|p| self.origin(p)).into_iter().collect();
                let mut next = mark;
                while let Some(&(pos, inner)) =
                    self.trail.steps.get((next as usize).wrapping_sub(1))
                {
                    path.push(self.origin(pos));
                    next = inner;
                }
                paths.push(path);
                paths.len() as u32
            })
        };
        let visible = |s: &crate::Sprite, x: u32, y: u32| -> Option<u32> {
            let layer = s.top_layer(x, y)?;
            let i = y as usize * s.width as usize + x as usize;
            let key = s.layers[layer].keys[i];
            let color = s.layer_palette(layer).color(key)?;
            (color.a > 0).then(|| s.layers[layer].marks.get(i))
        };
        let frames = || self.frame_sprites.iter().find(|s| s.name == name);
        let (width, height, pixels) =
            if let Some(screen) = self.screens.iter().find(|s| s.name == name) {
                let (w, h) = (screen.width, screen.height);
                let mut pixels = vec![0; w as usize * h as usize];
                for item in &screen.items {
                    let (s, x0, y0) = (&item.sprite, item.x as i64, item.y as i64);
                    for y in y0.max(0)..(y0 + s.height as i64).min(h as i64) {
                        for x in x0.max(0)..(x0 + s.width as i64).min(w as i64) {
                            if let Some(m) = visible(s, (x - x0) as u32, (y - y0) as u32) {
                                pixels[y as usize * w as usize + x as usize] =
                                    place(Some(item.position), m);
                            }
                        }
                    }
                }
                (w, h, pixels)
            } else {
                let s = self.sprite(name).or_else(frames)?;
                let mut pixels = Vec::with_capacity(s.width as usize * s.height as usize);
                for y in 0..s.height {
                    for x in 0..s.width {
                        pixels.push(visible(s, x, y).map_or(0, |m| place(None, m)));
                    }
                }
                (s.width, s.height, pixels)
            };
        Some(Trace {
            width,
            height,
            pixels,
            paths,
        })
    }
}
