//! A critique: whether art reads, has form and moves, where lint checks its finish.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::compare::Bar;
use crate::lint::Kind;
use crate::oklab::Lab;
use crate::{Animation, Color, Document, Image, Position, Sprite};

/// What a [`Note`] is about. Match on the code rather than the message.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum NoteCode {
    /// Most of the sprite is large areas of one color: shapes without form.
    Flat,
    /// Neighbouring pixels mostly differ: noise in place of shapes.
    Noise,
    /// The drawing takes up very little of its canvas.
    Tiny,
    /// A piece of a rig reaches off the canvas and is cut.
    Cut,
    /// The colors are all about as light: the parts do not tell apart.
    Values,
    /// The shading has no direction: light in the middle, dark all around.
    Unlit,
    /// Parts of one sprite are lit from opposite sides.
    LightWithin,
    /// A sprite is lit from the opposite side to most of the file.
    LightAcross,
    /// An animation only moves one drawing around.
    Slides,
    /// An animation's frames all look the same.
    Still,
    /// The ground under the feet moves by a few pixels from frame to frame.
    Ground,
    /// The head, or whatever is at the top, is drawn a little differently in every
    /// frame: its pixels crawl.
    Boil,
    /// A loop's end is much further from its start than any frame from the next.
    LoopJump,
    /// Two characters have much the same outline.
    Alike,
}

impl NoteCode {
    pub const ALL: [NoteCode; 14] = [
        NoteCode::Flat,
        NoteCode::Noise,
        NoteCode::Tiny,
        NoteCode::Cut,
        NoteCode::Values,
        NoteCode::Unlit,
        NoteCode::LightWithin,
        NoteCode::LightAcross,
        NoteCode::Slides,
        NoteCode::Still,
        NoteCode::Ground,
        NoteCode::Boil,
        NoteCode::LoopJump,
        NoteCode::Alike,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NoteCode::Flat => "flat",
            NoteCode::Noise => "noise",
            NoteCode::Tiny => "tiny",
            NoteCode::Cut => "cut",
            NoteCode::Values => "values",
            NoteCode::Unlit => "unlit",
            NoteCode::LightWithin => "light_within",
            NoteCode::LightAcross => "light_across",
            NoteCode::Slides => "slides",
            NoteCode::Still => "still",
            NoteCode::Ground => "ground",
            NoteCode::Boil => "boil",
            NoteCode::LoopJump => "loop_jump",
            NoteCode::Alike => "alike",
        }
    }

    /// Whether the art fails without it, or only gains from it.
    pub fn weight(self) -> Weight {
        match self {
            NoteCode::Ground
            | NoteCode::Boil
            | NoteCode::LoopJump
            | NoteCode::LightWithin
            | NoteCode::Values
            | NoteCode::Alike => Weight::Consider,
            _ => Weight::Fix,
        }
    }
}

impl fmt::Display for NoteCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How much a note matters.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Weight {
    /// Redraw before going on.
    Fix,
    /// Look again; it may be meant.
    Consider,
}

impl Weight {
    pub fn as_str(self) -> &'static str {
        match self {
            Weight::Fix => "fix",
            Weight::Consider => "consider",
        }
    }
}

/// Something to look at again, in a sprite or an animation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    pub code: NoteCode,
    /// The sprite or animation.
    pub subject: String,
    /// What is wrong, with what was measured, and what to do.
    pub message: String,
    pub position: Option<Position>,
    /// The imported file that `position` is in.
    pub file: Option<String>,
}

/// What was measured of a sprite, in percent.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Measures {
    /// The pixels in the middle of 5×5 areas of one color.
    pub flat: u32,
    /// The pixels unlike all eight of their neighbours.
    pub noise: u32,
    /// The canvas that the drawing's bounds take up.
    pub filled: u32,
    /// The lightness between the dark and light tenths, outline apart.
    pub values: u32,
    /// Where the light is from, by how colors go along their ramps: from the left
    /// when `x` is below 0, from the top when `y` is.
    pub light: Option<(i32, i32)>,
    /// The shaded area lit from the left or the right, whichever is less.
    pub against: u32,
}

/// What [`Document::critique`] found.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Critique {
    /// What matters most first.
    pub notes: Vec<Note>,
    /// Each sprite judged, and what was measured of it.
    pub measures: Vec<(String, Measures)>,
}

/// A sprite's visible colors, row by row, with a border of nothing around.
pub(crate) struct Pixels {
    width: i64,
    height: i64,
    cells: Vec<Option<Color>>,
    /// For each pixel, its ramp and how far up it is.
    steps: Vec<Option<(usize, i64)>>,
}

impl Pixels {
    /// Those of a picture, which has no ramps.
    pub fn of(image: &Image) -> Pixels {
        let (w, h) = (image.width(), image.height());
        let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
        let cells: Vec<_> = all
            .map(|(x, y)| image.pixel(x, y).filter(|c| c.a >= 128))
            .collect();
        Pixels {
            width: w as i64,
            height: h as i64,
            steps: vec![None; cells.len()],
            cells,
        }
    }

    fn new(sprite: &Sprite) -> Pixels {
        let image = sprite.render();
        let mut cells = Vec::new();
        let mut steps = Vec::new();
        for y in 0..sprite.height {
            for x in 0..sprite.width {
                cells.push(image.pixel(x, y).filter(|c| c.a >= 128));
                steps.push(sprite.top_layer(x, y).and_then(|layer| {
                    let i = y as usize * sprite.width as usize + x as usize;
                    let key = sprite.layers[layer].keys[i];
                    let ramps = &sprite.layer_palette(layer).ramps;
                    ramps.iter().enumerate().find_map(|(r, ramp)| {
                        let step = ramp.keys.iter().position(|&k| k == key)?;
                        // Told apart by layer too, as layers may differ in palette.
                        Some((layer * 1000 + r, step as i64))
                    })
                }));
            }
        }
        Pixels {
            width: sprite.width as i64,
            height: sprite.height as i64,
            cells,
            steps,
        }
    }

    pub fn index(&self, x: i64, y: i64) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.width && y < self.height)
            .then(|| (y * self.width + x) as usize)
    }

    pub fn get(&self, x: i64, y: i64) -> Option<Color> {
        self.index(x, y).and_then(|i| self.cells[i])
    }

    /// Left, top, right and bottom of what is visible, the last two not included.
    pub fn bounds(&self) -> Option<(i64, i64, i64, i64)> {
        let mut bounds: Option<(i64, i64, i64, i64)> = None;
        for (x, y, _) in self.visible() {
            let b = bounds.get_or_insert((x, y, x + 1, y + 1));
            *b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
        }
        bounds
    }

    pub fn visible(&self) -> impl Iterator<Item = (i64, i64, Color)> + '_ {
        self.cells
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.map(|c| (i as i64 % self.width, i as i64 / self.width, c)))
    }

    pub fn measure(&self) -> Measures {
        let (mut count, mut flat, mut noise) = (0i64, 0i64, 0i64);
        let mut lights = Vec::new();
        for (x, y, c) in self.visible() {
            count += 1;
            let near = |d: i64| self.get(x + d % 3 - 1, y + d / 3 - 1);
            if (0..9).filter(|&d| near(d) == Some(c)).count() == 1 {
                noise += 1;
            }
            // Inside: visible on all four sides.
            if [1, 3, 5, 7].iter().all(|&d| near(d).is_some()) {
                lights.push(Lab::from_color(c).l);
            }
            let same = |d: i64| self.get(x + d % 5 - 2, y + d / 5 - 2) == Some(c);
            flat += i64::from((0..25).all(same));
        }
        let percent = |part: i64, all: i64| (part * 100 / all.max(1)) as u32;
        lights.sort_unstable();
        let tenth = lights.len() / 10;
        let values = match lights.len() {
            0 => 0,
            n => (lights[n - 1 - tenth] - lights[tenth]) as i64,
        };
        let (l, t, r, b) = self.bounds().unwrap_or_default();
        let (light, against) = self.light();
        Measures {
            flat: percent(flat, count),
            noise: percent(noise, count),
            filled: percent((r - l) * (b - t), self.width * self.height),
            values: percent(values, 10000),
            light,
            against,
        }
    }

    /// Where the light is from, -100 to 100 each way, and the percent of the shaded
    /// area lit against it. Each patch of one ramp is a form: its light side is
    /// where the ramp's lighter keys are.
    fn light(&self) -> (Option<(i32, i32)>, u32) {
        let mut seen = vec![false; self.cells.len()];
        let mut forms: Vec<(i64, f64, f64)> = Vec::new();
        for start in 0..self.cells.len() {
            let Some((ramp, _)) = self.steps[start].filter(|_| self.cells[start].is_some()) else {
                continue;
            };
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut patch = vec![start];
            let mut next = 0;
            while next < patch.len() {
                let i = patch[next] as i64;
                next += 1;
                let (x, y) = (i % self.width, i / self.width);
                for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                    let Some(j) = self.index(x + dx, y + dy) else {
                        continue;
                    };
                    let same = self.steps[j].is_some_and(|(r, _)| r == ramp);
                    if same && !seen[j] && self.cells[j].is_some() {
                        seen[j] = true;
                        patch.push(j);
                    }
                }
            }
            if patch.len() < 24 {
                continue;
            }
            // How the step goes with the place, across and down.
            let n = patch.len() as f64;
            let all: Vec<[f64; 3]> = patch
                .iter()
                .map(|&i| {
                    let i64s = (i as i64 % self.width, i as i64 / self.width);
                    let step = self.steps[i].map_or(0, |(_, s)| s);
                    [i64s.0 as f64, i64s.1 as f64, step as f64]
                })
                .collect();
            let mean = [0, 1, 2].map(|k| all.iter().map(|v| v[k]).sum::<f64>() / n);
            let sum = |a: usize, b: usize| {
                all.iter()
                    .map(|v| (v[a] - mean[a]) * (v[b] - mean[b]))
                    .sum::<f64>()
            };
            let (xx, yy, ss) = (sum(0, 0), sum(1, 1), sum(2, 2));
            if xx > 0.0 && yy > 0.0 && ss > 0.0 {
                forms.push((
                    patch.len() as i64,
                    -sum(0, 2) / (xx * ss).sqrt(),
                    -sum(1, 2) / (yy * ss).sqrt(),
                ));
            }
        }
        let area: i64 = forms.iter().map(|f| f.0).sum();
        if area < 48 {
            return (None, 0);
        }
        let mean = |pick: fn(&(i64, f64, f64)) -> f64| {
            forms.iter().map(|f| f.0 as f64 * pick(f)).sum::<f64>() / area as f64
        };
        // Dark toward the right is light from the left: `x` below 0.
        let (x, y) = (-mean(|f| f.1), -mean(|f| f.2));
        // Told by the sides alone: forms lit from the left and from the right may
        // both be lit from the top.
        let sided = |left: bool| -> i64 {
            forms
                .iter()
                .filter(|f| f.1.abs() > 0.3 && (f.1 > 0.0) == left)
                .map(|f| f.0)
                .sum()
        };
        let against = sided(true).min(sided(false));
        // Signs as in `Measures::light`: the light is where the lighter keys are.
        (
            Some(((x * 100.0) as i32, (y * 100.0) as i32)),
            (against * 100 / area) as u32,
        )
    }

    /// The visible colors within the bounds, whatever their place on the canvas.
    fn shape(&self) -> (i64, Vec<Option<Color>>) {
        let (l, t, r, b) = self.bounds().unwrap_or_default();
        let cells = (t..b)
            .flat_map(|y| (l..r).map(move |x| (x, y)))
            .map(|(x, y)| self.get(x, y))
            .collect();
        (r - l, cells)
    }
}

impl Document {
    /// Judges what lint does not: whether sprites have form, stand out and share a
    /// light, and whether animations move. It measures a few things that go wrong when
    /// art is made fast; it cannot tell whether a knight looks like a knight, so look
    /// at the art too, with [`Document::look`].
    ///
    /// Sprites that others are made from, text, panels and full rectangles, such as
    /// ground textures, are left out.
    pub fn critique(&self) -> Critique {
        self.critique_by(&Bar::PLAIN)
    }

    pub(crate) fn critique_by(&self, bar: &Bar) -> Critique {
        let used: HashSet<&str> = self
            .sources
            .defs
            .iter()
            .flat_map(|d| &d.deps)
            .filter(|(kind, _)| *kind == Kind::Sprite)
            .map(|(_, name)| name.as_str())
            // Tiles are seen side by side, not one by one.
            .chain(
                self.sources
                    .sets
                    .iter()
                    .filter(|s| s.kind == Kind::Tileset)
                    .flat_map(|s| &s.members)
                    .flat_map(|m| m.sources.iter().map(String::as_str)),
            )
            .collect();
        let framed: HashSet<&str> = self
            .animations
            .iter()
            .flat_map(|a| a.frames())
            .map(|f| f.sprite())
            // A group's sprites are seen side by side, whatever is made from them.
            .chain(
                self.groups
                    .iter()
                    .flat_map(|g| g.members())
                    .map(String::as_str),
            )
            .collect();
        let mut critique = Critique::default();
        let mut found: Vec<(NoteCode, String, String)> = Vec::new();
        let mut pixels: BTreeMap<&str, Pixels> = BTreeMap::new();
        // What is left in the air has neither form nor weight to judge.
        let airy = |name: &str| {
            let base = name.rsplit_once('.').map_or(name, |n| n.0);
            self.effects.iter().any(|e| e == base)
        };
        for sprite in self.sprites.iter().chain(&self.frame_sprites) {
            let name = sprite.name();
            if airy(name) {
                continue;
            }
            if (used.contains(name) && !framed.contains(name))
                || sprite.slice.is_some()
                || sprite.layers.iter().any(|l| l.text)
            {
                continue;
            }
            let p = Pixels::new(sprite);
            let Some((l, t, r, b)) = p.bounds() else {
                continue;
            };
            if framed.contains(name) || p.cells.iter().any(Option::is_none) {
                if sprite.width >= 12 && sprite.height >= 12 {
                    let m = p.measure();
                    critique.measures.push((name.to_owned(), m));
                    if (r - l).min(b - t) >= 8 || m.filled < 12 {
                        found.extend(judge(name, &m, bar));
                    }
                }
                pixels.insert(name, p);
            }
        }
        for (pose, piece) in &self.sources.cut {
            found.push((
                NoteCode::Cut,
                pose.clone(),
                format!("The edge of the canvas cuts `{piece}` in `{pose}`; make the canvas larger, or move the pose"),
            ));
        }
        self.judge_light(&critique.measures, &mut found);
        for animation in &self.animations {
            let frames: Vec<&Pixels> = animation
                .frames()
                .iter()
                .filter_map(|f| pixels.get(f.sprite()))
                .collect();
            if frames.len() == animation.frames().len() {
                found.extend(judge_motion(animation, &frames));
            }
        }
        // The animation that a frame made by a motion is of.
        let moving = |name: &str| {
            let (base, frame) = name.rsplit_once('.')?;
            frame.parse::<u32>().ok()?;
            self.animation(base)
        };
        // A fire is not seen from behind the hearth: one side that moves is enough.
        let still: HashSet<String> = found
            .iter()
            .filter(|f| f.0 == NoteCode::Still)
            .map(|f| f.1.clone())
            .collect();
        let sides = |name: &str| -> Option<Vec<String>> {
            self.placement(name)?.facing?;
            let (base, _) = name.rsplit_once('.')?;
            let all = crate::Facing::ALL.iter();
            Some(all.map(|f| format!("{base}.{}", f.name())).collect())
        };
        found.retain(|f| {
            f.0 != NoteCode::Still
                || sides(&f.1).is_none_or(|s| s.iter().all(|n| still.contains(n)))
        });
        // What swims has no feet to keep on the ground, nor a head to keep still.
        found.retain(|f| {
            !matches!(f.0, NoteCode::Ground | NoteCode::Boil) || !self.floats.contains(&f.1)
        });
        // What only a few frames of a motion do goes by too fast to matter.
        let mut counts: BTreeMap<(NoteCode, &str), usize> = BTreeMap::new();
        for f in &found {
            if let Some(a) = moving(&f.1) {
                *counts.entry((f.0, a.name())).or_default() += 1;
            }
        }
        let rare: HashSet<(NoteCode, String)> = found
            .iter()
            .filter(|f| f.0 != NoteCode::Cut)
            .filter(|f| {
                moving(&f.1).is_some_and(|a| counts[&(f.0, a.name())] * 3 < a.frames().len())
            })
            .map(|f| (f.0, f.1.clone()))
            .collect();
        found.retain(|f| !rare.contains(&(f.0, f.1.clone())));
        found.extend(crate::compare::alike(self));
        // One note for an animation, not one for each of its frames.
        let owner = |name: &str| {
            self.animations
                .iter()
                .find(|a| a.frames().iter().any(|f| f.sprite() == name))
                .map(|a| a.name().to_owned())
        };
        let mut said = HashSet::new();
        for (code, subject, message) in found {
            let subject = owner(&subject).unwrap_or(subject);
            if !said.insert((code, subject.clone())) {
                continue;
            }
            let position = self
                .sources
                .defs
                .iter()
                .find(|d| d.name == subject && matches!(d.kind, Kind::Sprite | Kind::Animation))
                .map(|d| d.pos);
            critique.notes.push(Note {
                code,
                file: position
                    .filter(|p| p.file > 0)
                    .and_then(|p| self.sources.files.get(p.file as usize).cloned()),
                subject,
                message,
                position,
            });
        }
        critique
            .notes
            .sort_by_key(|n| (n.code.weight(), n.position.is_none(), n.position, n.code));
        critique
    }

    /// Sprites lit from the other side than most of the file's.
    fn judge_light(
        &self,
        measures: &[(String, Measures)],
        found: &mut Vec<(NoteCode, String, String)>,
    ) {
        let sided: Vec<(&str, i32)> = measures
            .iter()
            .filter_map(|(n, m)| m.light.map(|l| (n.as_str(), l.0)))
            .filter(|(_, x)| x.abs() >= 20)
            .collect();
        let left = sided.iter().filter(|(_, x)| *x < 0).count();
        let right = sided.len() - left;
        if left.min(right) == 0 {
            return;
        }
        // On a tie the first drawn sets the light.
        let from_left = left > right || (left == right && sided[0].1 < 0);
        let (most, other) = if from_left {
            ("left", "right")
        } else {
            ("right", "left")
        };
        for (name, _) in sided.iter().filter(|(_, x)| (*x < 0) != from_left) {
            found.push((
                NoteCode::LightAcross,
                (*name).to_owned(),
                format!(
                    "`{name}` is lit from the {other}, and most of the file from the {most}; \
                     shade it again rather than flip it"
                ),
            ));
        }
    }
}

fn judge(name: &str, m: &Measures, bar: &Bar) -> Vec<(NoteCode, String, String)> {
    let mut found = Vec::new();
    let mut say = |code, message| found.push((code, name.to_owned(), message));
    if m.filled < 12 {
        say(
            NoteCode::Tiny,
            format!(
                "`{name}` takes up {}% of its canvas; draw it larger, or make the canvas fit",
                m.filled
            ),
        );
    }
    if m.flat >= bar.flat {
        say(
            NoteCode::Flat,
            format!(
                "{}% of `{name}` lies deep in areas of one color; give its shapes a light and \
                 a dark side, and break up the largest",
                m.flat
            ),
        );
    }
    if m.noise >= bar.noise {
        say(
            NoteCode::Noise,
            format!(
                "{}% of the pixels of `{name}` are unlike all their neighbours; group them into \
                 shapes of one color",
                m.noise
            ),
        );
    }
    if m.values < bar.values {
        say(
            NoteCode::Values,
            format!(
                "The inside of `{name}` spans {}% of lightness; seen in greys its parts run \
                 together, so set them further apart",
                m.values
            ),
        );
    }
    if m.light.is_some_and(|(x, y)| x.abs() < 6 && y.abs() < 6) {
        say(
            NoteCode::Unlit,
            format!("The shading of `{name}` has no direction; light it from one side"),
        );
    }
    // A turned piece takes its shading with it: posed limbs reach 30.
    if m.against >= 35 {
        say(
            NoteCode::LightWithin,
            format!(
                "{}% of the shaded area of `{name}` is lit against the rest; shade every part \
                 from one side",
                m.against
            ),
        );
    }
    found
}

/// How much of the top of a drawing, in percent, crawls before it is said.
const CRAWLS: u32 = 9;

/// How much of the top third of a drawing, in percent, changes by scattered pixels in
/// the next frame, however far it moves by. Nothing for what is too small or large.
fn crawl(now: &Pixels, next: &Pixels) -> Option<u32> {
    let (l, t, r, b) = now.bounds()?;
    let (l2, t2, _, _) = next.bounds()?;
    let (wide, tall) = (r - l + 1, (b - t + 1) / 3);
    if tall < 8 || wide > 96 || tall > 64 {
        return None;
    }
    let changed = |by: (i64, i64), x: i64, y: i64| now.get(x, y) != next.get(x + by.0, y + by.1);
    let area = || (t..t + tall).flat_map(move |y| (l..=r).map(move |x| (x, y)));
    // Where it went: near to where its bounds, or its canvas, did.
    let by = [(0, 0), (l2 - l, t2 - t)]
        .into_iter()
        .flat_map(|(x, y)| (-2..=2).flat_map(move |i| (-2..=2).map(move |j| (x + i, y + j))))
        .min_by_key(|&by| area().filter(|&(x, y)| changed(by, x, y)).count())?;
    let alone = |x: i64, y: i64| {
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j)));
        // Itself, and two more at most.
        around.filter(|&(i, j)| changed(by, x + i, y + j)).count() <= 3
    };
    let inside = area()
        .filter(|&(x, y)| now.get(x, y).is_some())
        .count()
        .max(1);
    let crawling = area()
        .filter(|&(x, y)| changed(by, x, y) && alone(x, y))
        .count();
    Some((crawling * 100 / inside) as u32)
}

fn judge_motion(animation: &Animation, frames: &[&Pixels]) -> Vec<(NoteCode, String, String)> {
    let name = animation.name();
    let mut found = Vec::new();
    let mut say = |code, message| found.push((code, name.to_owned(), message));
    if frames.len() < 2 {
        return found;
    }
    let flips = |i: usize| {
        (
            animation.frames()[i].flip_x(),
            animation.frames()[i].flip_y(),
        )
    };
    let flipped = (0..frames.len()).any(|i| flips(i) != flips(0));
    let first = frames[0];
    if !flipped && frames.iter().all(|f| f.shape() == first.shape()) {
        if frames.iter().all(|f| f.cells == first.cells) {
            say(
                NoteCode::Still,
                format!("The frames of `{name}` all look the same"),
            );
        } else {
            say(
                NoteCode::Slides,
                format!(
                    "`{name}` moves one drawing around; change its shape or its pose, and leave \
                     moving it to the game"
                ),
            );
        }
        return found;
    }
    let bottoms: Vec<i64> = frames
        .iter()
        .filter_map(|f| f.bounds())
        .map(|b| b.3)
        .collect();
    let (low, high) = (
        bottoms.iter().min().copied().unwrap_or(0),
        bottoms.iter().max().copied().unwrap_or(0),
    );
    // What is done once may leap, kneel or fall.
    if animation.looping() && (1..=3).contains(&(high - low)) {
        say(
            NoteCode::Ground,
            format!(
                "The lowest pixel of `{name}` moves by {} between frames; keep the feet that \
                 carry weight on one line",
                high - low
            ),
        );
    }
    if !flipped && frames.len() >= 4 {
        let steps: Vec<u32> = frames
            .windows(2)
            .filter_map(|w| crawl(w[0], w[1]))
            .collect();
        let bad = steps.iter().filter(|&&n| n >= CRAWLS).count();
        if steps.len() + 1 == frames.len() && bad * 2 > steps.len() {
            let most = steps.iter().max().copied().unwrap_or(0);
            say(
                NoteCode::Boil,
                format!(
                    "The top of `{name}` is drawn anew in most frames: up to {most}% of its \
                     pixels change here and there; draw a head once and move it by whole pixels, \
                     as `art` in a figure does"
                ),
            );
        }
    }
    if animation.looping() && !flipped && frames.len() >= 4 {
        let gap =
            |a: &Pixels, b: &Pixels| a.cells.iter().zip(&b.cells).filter(|(p, q)| p != q).count();
        let mut steps: Vec<usize> = frames.windows(2).map(|w| gap(w[0], w[1])).collect();
        let end = gap(frames[frames.len() - 1], first);
        steps.sort_unstable();
        let most = steps[steps.len() - 1];
        if end * 2 > most * 3 {
            say(
                NoteCode::LoopJump,
                format!(
                    "`{name}` changes {end} pixels from its last frame to its first, and at most \
                     {most} between others; add a frame that leads back"
                ),
            );
        }
    }
    found
}
