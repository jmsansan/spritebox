//! Paintings: art made stroke by stroke, each of them a line of text, looked at after
//! every one. What is wrong is changed where it is, and the rest is painted again.

use crate::brush::{self, Face, MATERIALS, Material, SIDES, Side};
use crate::{Color, Error, ErrorCode, Image, Limits, Position, Result, label};

const MOST_SIDE: u32 = 512;
const MOST_STROKES: usize = 4000;
const MOST_POINTS: usize = 256;
const MOST_LAYERS: usize = 64;
/// Steps to paint all of it, more or less.
const MOST_WORK: u64 = 1_200_000_000;

type Point = (f64, f64);
type Cells = Vec<Option<Color>>;

/// Art painted by strokes, one a line.
///
/// ```
/// let art: spritebox::Painting = "canvas 16x16
/// ramp leaf #234a3a #3f7d4e #8cc063
/// blob leaf@1 3,8 8,2 13,8 8,13
/// tone 1 5,4 9,4 6,8 on=leaf
/// ".parse()?;
/// let painted = art.paint()?;
/// assert_eq!(painted.image.width(), 16);
/// assert!(painted.marks[1].pixels > 0);
/// # Ok::<(), spritebox::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Painting {
    width: u32,
    height: u32,
    /// Where the corner of what has depth is seen.
    origin: Point,
    ramps: Vec<(String, Vec<Color>)>,
    strokes: Vec<Stroke>,
    /// The picture that it is painted over.
    base: Option<Image>,
}

/// A painting, painted.
#[derive(Clone, Debug)]
pub struct Painted {
    pub image: Image,
    /// What each stroke did, in order.
    pub marks: Vec<Mark>,
}

/// What a stroke changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mark {
    /// The line that it is on, from 1.
    pub line: usize,
    /// How many pixels of its layer it changed.
    pub pixels: u32,
    /// Where: `[x, y, width, height]`.
    pub area: Option<[u32; 4]>,
}

/// How [`Painting::view`] shows a painting.
#[derive(Clone, Debug, Default)]
pub struct ViewOptions {
    /// What it was, drawn on the left, to compare.
    pub before: Option<Image>,
    /// Another picture, drawn on the right as it is.
    pub beside: Option<Image>,
    /// The part to look at: `[x, y, width, height]`.
    pub area: Option<[u32; 4]>,
    /// Pixels for each pixel; what fits, when it is not given.
    pub zoom: Option<u32>,
}

#[derive(Clone, Debug)]
struct Stroke {
    line: usize,
    what: What,
    only: Only,
    mirror: Option<f64>,
}

/// Where a stroke may paint.
#[derive(Clone, Debug, Default)]
struct Only {
    /// Over the colors of a ramp, or where there is nothing.
    on: Option<Option<usize>>,
    /// Where another layer has something.
    within: Option<String>,
}

#[derive(Clone, Copy, Debug)]
enum Ink {
    Clear,
    Flat(Color),
    /// Steps along the ramp of what is there.
    Tone(i32),
}

#[derive(Clone, Debug)]
struct Lamp {
    at: Point,
    radius: f64,
    color: Color,
    power: f64,
}

#[derive(Clone, Debug)]
enum What {
    Origin,
    Ambient(Color),
    Lamp(Lamp),
    /// Faces of one material: each is so many steps lighter than its ramp says.
    Faces {
        faces: Vec<(Face, i32)>,
        material: Material,
        /// One of them for each piece.
        ramps: Vec<Vec<Color>>,
        size: Option<f64>,
        upright: bool,
        seed: u32,
    },
    Leaves(Point, Point, Vec<Color>, f64, u32),
    Tufts(Point, Point, Vec<Color>, u32),
    Layer(String, Option<String>, bool),
    Dots(Ink, Vec<Point>),
    /// Its width at both ends.
    Line(Ink, Vec<Point>, (f64, f64)),
    Shape(Ink, Vec<Point>),
    Oval(Ink, Point, Point),
    Fill(Ink, (i64, i64)),
    Swap(Color, Ink),
    Rim(Ink),
    Rows((i64, i64), Vec<String>, Vec<(char, Ink)>),
    /// The area, where to, and whether it stays there too and is turned round.
    Move([i64; 4], (i64, i64), bool, bool),
}

/// A word and its column.
#[derive(Clone, Copy)]
struct Word<'a> {
    text: &'a str,
    at: Position,
}

impl<'a> Word<'a> {
    fn error(&self, message: impl Into<String>) -> Error {
        Error::at(self.at, ErrorCode::Syntax, message)
    }
    fn number(&self, text: &str) -> Result<f64> {
        let n = text.parse::<f64>().ok();
        n.filter(|n| n.is_finite() && n.abs() <= 4096.0)
            .ok_or_else(|| self.error(format!("Expected a number up to 4096, not `{text}`")))
    }
    fn numbers<const N: usize>(&self, like: &str) -> Result<[f64; N]> {
        let found = self.text.split(',').map(|t| self.number(t));
        let found: Vec<f64> = found.collect::<Result<_>>()?;
        found
            .try_into()
            .map_err(|_| self.error(format!("Expected `{like}`, not `{}`", self.text)))
    }
    fn point(&self) -> Result<Point> {
        let [x, y] = self.numbers("X,Y")?;
        Ok((x, y))
    }
    fn cell(&self) -> Result<(i64, i64)> {
        let (x, y) = self.point()?;
        Ok((x.round() as i64, y.round() as i64))
    }
}

fn words(line: &str, number: usize) -> Vec<Word<'_>> {
    let mut found = Vec::new();
    let mut start = None;
    for (column, (i, c)) in line.char_indices().chain([(line.len(), ' ')]).enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some((i, column)),
            (true, Some((from, at))) => {
                found.push(Word {
                    text: &line[from..i],
                    at: Position::new(number, at + 1),
                });
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn hex(word: &Word, text: &str) -> Result<Color> {
    text.parse::<Color>()
        .map_err(|_| word.error(format!("Expected a color such as `#e87657`, not `{text}`")))
}

impl std::str::FromStr for Painting {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let mut art = Painting {
            width: 0,
            height: 0,
            origin: (0.0, 0.0),
            ramps: Vec::new(),
            strokes: Vec::new(),
            base: None,
        };
        for (i, line) in text.lines().enumerate() {
            let words = words(line, i + 1);
            let Some((&first, rest)) = words.split_first() else {
                continue;
            };
            if first.text.starts_with(';') {
                continue;
            }
            match first.text {
                "canvas" if art.width == 0 => {
                    let size = rest.first().and_then(|w| w.text.split_once('x'));
                    let size = size.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    let fits = |n: &u32| (1..=MOST_SIDE).contains(n);
                    let size = size.filter(|(w, h)| fits(w) && fits(h));
                    (art.width, art.height) = size.ok_or_else(|| {
                        first.error(format!(
                            "Expected `canvas WIDTHxHEIGHT`, each 1 to {MOST_SIDE}"
                        ))
                    })?;
                }
                _ if art.width == 0 => {
                    return Err(first.error("A painting begins with `canvas WIDTHxHEIGHT`"));
                }
                "canvas" => return Err(first.error("There is one `canvas` already")),
                "ramp" => art.ramp(first, rest)?,
                _ => {
                    if art.strokes.len() >= MOST_STROKES {
                        return Err(Error::at(
                            first.at,
                            ErrorCode::LimitExceeded,
                            format!("More than {MOST_STROKES} strokes"),
                        ));
                    }
                    let stroke = art.stroke(first, rest)?;
                    if first.text == "origin" {
                        art.origin = rest[0].point()?;
                    }
                    art.strokes.push(stroke);
                }
            }
        }
        if art.width == 0 {
            return Err(Error::at(
                Position::new(1, 1),
                ErrorCode::Syntax,
                "A painting begins with `canvas WIDTHxHEIGHT`",
            ));
        }
        Ok(art)
    }
}

impl Painting {
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }

    fn ramp(&mut self, first: Word, rest: &[Word]) -> Result<()> {
        let Some((name, colors)) = rest.split_first().filter(|(_, c)| !c.is_empty()) else {
            return Err(first.error("Expected `ramp NAME #DARK ... #LIGHT`"));
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let letter = name.text.starts_with(|c: char| c.is_ascii_alphabetic());
        if !name.text.chars().all(plain) || !letter || name.text == "none" {
            return Err(name
                .error("A ramp's name is a letter, then letters, digits and `_`; and not `none`"));
        }
        if self.ramps.iter().any(|(n, _)| n == name.text) || self.ramps.len() >= 64 {
            return Err(Error::at(
                name.at,
                ErrorCode::DuplicateName,
                format!("Ramp `{}` is written already, or there are 64", name.text),
            ));
        }
        let colors = colors.iter().take(16).map(|w| hex(w, w.text));
        let colors = colors.collect::<Result<_>>()?;
        self.ramps.push((name.text.to_owned(), colors));
        Ok(())
    }

    fn place(&self, word: &Word, name: &str) -> Result<usize> {
        self.ramps
            .iter()
            .position(|(n, _)| n == name)
            .ok_or_else(|| {
                let names: Vec<&str> = self.ramps.iter().map(|r| r.0.as_str()).collect();
                Error::at(
                    word.at,
                    ErrorCode::UnknownName,
                    format!(
                        "No ramp `{name}` is written before this; there are: {}",
                        names.join(", ")
                    ),
                )
            })
    }

    /// `none`, `#rrggbb`, `RAMP@N`, `RAMP` for its middle, or steps such as `-1`.
    fn ink(&self, word: &Word, text: &str) -> Result<Ink> {
        if text == "none" {
            return Ok(Ink::Clear);
        }
        if text.starts_with(|c: char| c == '-' || c == '+' || c.is_ascii_digit()) {
            return tone(word, text);
        }
        if text.starts_with('#') {
            return Ok(Ink::Flat(hex(word, text)?));
        }
        let (name, n) = match text.split_once('@') {
            None => (text, None),
            Some((name, n)) => (name, Some(n)),
        };
        let ramp = &self.ramps[self.place(word, name)?].1;
        let n = match n {
            None => ramp.len() / 2,
            Some(n) => n.parse().ok().filter(|&n| n < ramp.len()).ok_or_else(|| {
                word.error(format!(
                    "`{name}` goes from `{name}@0` to `{name}@{}`",
                    ramp.len() - 1
                ))
            })?,
        };
        Ok(Ink::Flat(ramp[n]))
    }

    fn plain(&self, word: &Word) -> Result<Color> {
        match self.ink(word, word.text)? {
            Ink::Flat(c) => Ok(c),
            _ => Err(word.error("Expected a color")),
        }
    }

    /// The same strokes over a picture, which must be as large as the canvas.
    pub fn over(mut self, picture: Image) -> Result<Painting> {
        if (picture.width(), picture.height()) != (self.width, self.height) {
            return Err(Error::invalid(format!(
                "The picture is {}x{}, and the canvas {}x{}",
                picture.width(),
                picture.height(),
                self.width,
                self.height
            )));
        }
        self.base = Some(picture);
        Ok(self)
    }

    fn stroke(&self, first: Word, rest: &[Word]) -> Result<Stroke> {
        let (mut args, mut options) = (Vec::new(), Vec::new());
        for &w in rest {
            match w.text.split_once('=') {
                Some((k, v))
                    if [
                        "w", "on", "in", "mirror", "under", "size", "seed", "run", "glows",
                    ]
                    .contains(&k)
                        && (k != "w" || first.text != "rows") =>
                {
                    let value = Word {
                        text: v,
                        at: Position::new(w.at.line, w.at.column + k.len() + 1),
                    };
                    if options.iter().any(|(o, _)| *o == k) {
                        return Err(w.error(format!("`{k}=` is given twice")));
                    }
                    options.push((k, value));
                }
                _ => args.push(w),
            }
        }
        let mut option = |k: &str| {
            let at = options.iter().position(|(o, _)| *o == k)?;
            Some(options.remove(at).1)
        };
        let need = |n: usize, like: &str| match args.get(n) {
            Some(w) => Ok(*w),
            None => Err(first.error(format!("Expected `{like}`"))),
        };
        let points = |from: usize, least: usize, like: &str| -> Result<Vec<Point>> {
            let found = args.get(from..).unwrap_or_default();
            if found.len() < least || found.len() > MOST_POINTS {
                return Err(first.error(format!("Expected `{like}`")));
            }
            found.iter().map(Word::point).collect()
        };
        let mut most = usize::MAX;
        let what = match first.text {
            "layer" => {
                most = 1;
                let name = need(0, "layer NAME [under=LAYER] [glows=yes]")?;
                let glows = option("glows").map(|w| match w.text {
                    "yes" => Ok(true),
                    "no" => Ok(false),
                    _ => Err(w.error("Expected `yes` or `no`")),
                });
                What::Layer(
                    name.text.to_owned(),
                    option("under").map(|w| w.text.to_owned()),
                    glows.transpose()?.unwrap_or(false),
                )
            }
            "dot" => {
                let like = "dot COLOR X,Y ...";
                let c = need(0, like)?;
                What::Dots(self.ink(&c, c.text)?, points(1, 1, like)?)
            }
            "line" | "curve" => {
                let like = format!("{} COLOR X,Y X,Y ... [w=WIDE,END]", first.text);
                let c = need(0, &like)?;
                let ink = self.ink(&c, c.text)?;
                let mut path = points(1, 2, &like)?;
                if first.text == "curve" {
                    path = smooth(&path, false);
                }
                let wide = match option("w") {
                    None => (1.0, 1.0),
                    Some(w) if w.text.contains(',') => w.point()?,
                    Some(w) => (w.number(w.text)?, w.number(w.text)?),
                };
                if !(0.0..=64.0).contains(&wide.0) || !(0.0..=64.0).contains(&wide.1) {
                    return Err(first.error("A line is up to 64 wide"));
                }
                What::Line(ink, path, wide)
            }
            "shape" | "blob" => {
                let like = format!("{} COLOR X,Y X,Y X,Y ...", first.text);
                let c = need(0, &like)?;
                let ink = self.ink(&c, c.text)?;
                let path = points(1, 3, &like)?;
                What::Shape(
                    ink,
                    if first.text == "blob" {
                        smooth(&path, true)
                    } else {
                        path
                    },
                )
            }
            "tone" => {
                let like = "tone STEPS X,Y X,Y X,Y ...";
                let n = need(0, like)?;
                What::Shape(tone(&n, n.text)?, smooth(&points(1, 3, like)?, true))
            }
            "oval" => {
                most = 3;
                let like = "oval COLOR X,Y WIDE,TALL";
                let c = need(0, like)?;
                let ink = self.ink(&c, c.text)?;
                What::Oval(ink, need(1, like)?.point()?, need(2, like)?.point()?)
            }
            "fill" => {
                most = 2;
                let like = "fill COLOR X,Y";
                let c = need(0, like)?;
                What::Fill(self.ink(&c, c.text)?, need(1, like)?.cell()?)
            }
            "swap" => {
                most = 2;
                let like = "swap COLOR COLOR";
                let (a, b) = (need(0, like)?, need(1, like)?);
                let Ink::Flat(from) = self.ink(&a, a.text)? else {
                    return Err(a.error("Expected a color to change"));
                };
                What::Swap(from, self.ink(&b, b.text)?)
            }
            "rim" => {
                most = 1;
                let c = need(0, "rim COLOR` or `rim STEPS")?;
                What::Rim(self.ink(&c, c.text)?)
            }
            "rows" => {
                let like = "rows X,Y K=COLOR ... ROW/ROW/...";
                let at = need(0, like)?.cell()?;
                let (rows, keys) = args[1..]
                    .split_last()
                    .ok_or_else(|| first.error(format!("Expected `{like}`")))?;
                let mut stands = Vec::new();
                for w in keys {
                    let mut chars = w.text.chars();
                    let (Some(k), Some('=')) = (chars.next(), chars.next()) else {
                        return Err(w.error("Expected a key and its color, such as `k=ink`"));
                    };
                    stands.push((k, self.ink(w, chars.as_str())?));
                }
                let known = |c: char| c == '.' || c == '/' || stands.iter().any(|s| s.0 == c);
                if let Some(c) = rows.text.chars().find(|&c| !known(c)) {
                    return Err(rows.error(format!("Key `{c}` has no color; write `{c}=COLOR`")));
                }
                What::Rows(
                    at,
                    rows.text.split('/').map(str::to_owned).collect(),
                    stands,
                )
            }
            "move" | "copy" | "flip" => {
                most = 2;
                let like = match first.text {
                    "flip" => "flip X,Y,WIDE,TALL",
                    _ => "move X,Y,WIDE,TALL RIGHT,DOWN",
                };
                let area = need(0, like)?.numbers::<4>("X,Y,WIDE,TALL")?;
                let by = match args.get(1) {
                    Some(w) => w.cell()?,
                    None if first.text == "flip" => (0, 0),
                    None => return Err(first.error(format!("Expected `{like}`"))),
                };
                let area = area.map(|n| n.round() as i64);
                What::Move(area, by, first.text == "copy", first.text == "flip")
            }
            "origin" => {
                most = 1;
                need(0, "origin X,Y")?.point()?;
                What::Origin
            }
            "ambient" => {
                most = 1;
                let c = need(0, "ambient COLOR")?;
                What::Ambient(self.plain(&c)?)
            }
            "light" => {
                most = 4;
                let like = "light COLOR X,Y RADIUS [PERCENT]";
                let c = need(0, like)?;
                let radius = need(2, like)?;
                let power = args.get(3).map_or(Ok(60.0), |w| w.number(w.text))?;
                What::Lamp(Lamp {
                    color: self.plain(&c)?,
                    at: need(1, like)?.point()?,
                    radius: radius.number(radius.text)?.max(1.0),
                    power: power.clamp(0.0, 200.0) / 100.0,
                })
            }
            "face" | "box" => {
                let solid = first.text == "box";
                let like = match solid {
                    true => "box X,Y,Z RIGHT,LEFT,UP MATERIAL RAMP",
                    false => "face SIDE X,Y,Z ACROSS,UP[,RISE] MATERIAL RAMP",
                };
                let k = usize::from(!solid);
                most = 4 + k;
                let (at, size) = (need(k, like)?, need(k + 1, like)?);
                let made = need(k + 2, like)?;
                let material = MATERIALS.iter().find(|m| m.0 == made.text);
                let material = material.ok_or_else(|| {
                    made.error(format!(
                        "There is no `{}`; the materials are: {}",
                        made.text,
                        MATERIALS.map(|m| m.0).join(", ")
                    ))
                })?;
                let ramp = need(k + 3, like)?;
                let names = ramp.text.split(',').take(16);
                let ramps = names.map(|n| Ok(self.ramps[self.place(&ramp, n)?].1.clone()));
                let ramps = ramps.collect::<Result<_>>()?;
                let faces = if solid {
                    let at = at.numbers::<3>("X,Y,Z")?;
                    let [a, b, c] = size.numbers::<3>("RIGHT,LEFT,UP")?;
                    let [x, y, z] = at;
                    let face = |side, at, size| Face::new(side, self.origin, at, size, 0.0);
                    vec![
                        (face(Side::Left, [x, y + b, z], (a, c)), 0),
                        (face(Side::Right, [x + a, y, z], (b, c)), -1),
                        (face(Side::Top, [x, y, z + c], (a, b)), 1),
                    ]
                } else {
                    let side = need(0, like)?;
                    let found = SIDES.iter().find(|s| s.0 == side.text);
                    let found = found.ok_or_else(|| {
                        let names = SIDES.map(|s| s.0).join(", ");
                        side.error(format!("A side is one of: {names}"))
                    })?;
                    let at = match found.1 {
                        Side::Flat => at.point().map(|(x, y)| [x, y, 0.0])?,
                        _ => at.numbers::<3>("X,Y,Z")?,
                    };
                    let (size, rise) = match size.text.split(',').count() {
                        3 => size
                            .numbers::<3>("ACROSS,UP,RISE")
                            .map(|[a, b, c]| ((a, b), c))?,
                        _ => (size.point()?, 0.0),
                    };
                    vec![(Face::new(found.1, self.origin, at, size, rise), 0)]
                };
                if faces.iter().any(|f| f.0.size.0 <= 0.0 || f.0.size.1 <= 0.0) {
                    return Err(size.error("A face is wider and taller than 0"));
                }
                let run = option("run").map(|w| match w.text {
                    "up" => Ok(true),
                    "across" => Ok(false),
                    _ => Err(w.error("Expected `run=up` or `run=across`")),
                });
                What::Faces {
                    faces,
                    material: material.1,
                    ramps,
                    size: option("size").map(|w| w.number(w.text)).transpose()?,
                    upright: run.transpose()?.unwrap_or(false),
                    seed: seed(option("seed"))?,
                }
            }
            "leaves" | "tufts" => {
                most = 3;
                let like = format!("{} RAMP X,Y WIDE,TALL", first.text);
                let ramp = need(0, &like)?;
                let ramp = self.ramps[self.place(&ramp, ramp.text)?].1.clone();
                let (at, r) = (need(1, &like)?.point()?, need(2, &like)?.point()?);
                let n = seed(option("seed"))?;
                if first.text == "leaves" {
                    let size = option("size").map(|w| w.number(w.text)).transpose()?;
                    let size = size.unwrap_or((r.0.abs().min(r.1.abs()) * 0.3).max(2.2));
                    What::Leaves(at, r, ramp, size, n)
                } else {
                    What::Tufts(at, r, ramp, n)
                }
            }
            other => {
                return Err(first.error(format!(
                    "Unknown stroke `{other}`; there are: ramp, layer, dot, line, curve, shape, blob, oval, tone, fill, swap, rim, rows, move, copy, flip, origin, face, box, leaves, tufts, light, ambient"
                )));
            }
        };
        if let Some(extra) = args.get(most) {
            return Err(extra.error(format!("Unexpected `{}`", extra.text)));
        }
        let on = option("on").map(|w| match w.text {
            "none" => Ok(None),
            name => self.place(&w, name).map(Some),
        });
        let only = Only {
            on: on.transpose()?,
            within: option("in").map(|w| w.text.to_owned()),
        };
        let mirror = option("mirror").map(|w| w.number(w.text)).transpose()?;
        if let Some((k, w)) = options.first() {
            return Err(w.error(format!("`{}` has no `{k}=`", first.text)));
        }
        Ok(Stroke {
            line: first.at.line,
            what,
            only,
            mirror,
        })
    }

    /// The color some steps along its ramp; what is of no ramp stays.
    fn step(&self, c: Color, steps: i32) -> Color {
        let find =
            |r: &(String, Vec<Color>)| Some((r.1.clone(), r.1.iter().position(|&o| o == c)?));
        let Some((ramp, i)) = self.ramps.iter().find_map(find) else {
            return c;
        };
        ramp[(i as i32 + steps).clamp(0, ramp.len() as i32 - 1) as usize]
    }

    /// Paints every stroke.
    pub fn paint(&self) -> Result<Painted> {
        let (w, h) = (self.width as i64, self.height as i64);
        let blank: Cells = vec![None; (w * h) as usize];
        let mut first = blank.clone();
        if let Some(base) = &self.base {
            for (i, c) in first.iter_mut().enumerate() {
                let c_ = base.pixel(i as u32 % self.width, i as u32 / self.width);
                *c = c_.filter(|c| c.a > 0);
            }
        }
        let mut layers: Vec<(String, Cells)> = vec![("base".into(), first)];
        let mut glowing: Vec<String> = Vec::new();
        let (mut ambient, mut lamps) = (None, Vec::new());
        let mut now = 0;
        let mut marks = Vec::new();
        let mut work = 0u64;
        for s in &self.strokes {
            let fail = |code, message: String| Error::at(Position::new(s.line, 1), code, message);
            work += (w * h) as u64 + effort(&s.what, (w, h));
            if work > MOST_WORK {
                return Err(fail(
                    ErrorCode::LimitExceeded,
                    "The strokes up to here take too long; use a smaller canvas or fewer points"
                        .into(),
                ));
            }
            let find = |name: &str| {
                layers.iter().position(|l| l.0 == name).ok_or_else(|| {
                    fail(
                        ErrorCode::UnknownName,
                        format!("No layer `{name}` is painted before this"),
                    )
                })
            };
            match &s.what {
                What::Origin => continue,
                What::Ambient(c) => {
                    ambient = Some(*c);
                    continue;
                }
                What::Lamp(lamp) => {
                    if lamps.len() >= 64 {
                        return Err(fail(ErrorCode::LimitExceeded, "More than 64 lights".into()));
                    }
                    lamps.push(lamp);
                    continue;
                }
                What::Layer(name, _, true) => glowing.push(name.clone()),
                _ => {}
            }
            if let What::Layer(name, under, _) = &s.what {
                let place = under.as_deref().map(find).transpose()?;
                now = match layers.iter().position(|l| l.0 == *name) {
                    Some(i) => i,
                    None if layers.len() >= MOST_LAYERS => {
                        return Err(fail(ErrorCode::LimitExceeded, "Too many layers".into()));
                    }
                    None => {
                        let i = place.unwrap_or(layers.len());
                        layers.insert(i, (name.clone(), blank.clone()));
                        i
                    }
                };
                continue;
            }
            let within = s.only.within.as_deref().map(find).transpose()?;
            let within = within.map(|i| layers[i].1.clone());
            let old = layers[now].1.clone();
            let new = &mut layers[now].1;
            let mut put = |x: i64, y: i64, ink: Ink| {
                let sides = [Some(x), s.mirror.map(|m| (2.0 * m) as i64 - 1 - x)];
                for x in sides.into_iter().flatten() {
                    if !(0..w).contains(&x) || !(0..h).contains(&y) {
                        continue;
                    }
                    let i = (y * w + x) as usize;
                    let over = match s.only.on {
                        None => true,
                        Some(None) => old[i].is_none(),
                        Some(Some(r)) => old[i].is_some_and(|c| self.ramps[r].1.contains(&c)),
                    };
                    if !over || within.as_ref().is_some_and(|l| l[i].is_none()) {
                        continue;
                    }
                    new[i] = match ink {
                        Ink::Clear => None,
                        Ink::Flat(c) => Some(c),
                        Ink::Tone(n) => old[i].map(|c| self.step(c, n)),
                    };
                }
            };
            draw(&s.what, &old, (w, h), &mut put);
            let mut mark = Mark {
                line: s.line,
                pixels: 0,
                area: None,
            };
            let mut edge = [u32::MAX, u32::MAX, 0, 0];
            for (i, _) in new
                .iter()
                .zip(&old)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
            {
                let (x, y) = (i as u32 % self.width, i as u32 / self.width);
                mark.pixels += 1;
                edge = [
                    edge[0].min(x),
                    edge[1].min(y),
                    edge[2].max(x),
                    edge[3].max(y),
                ];
            }
            if mark.pixels > 0 {
                let [l, t, r, b] = edge;
                mark.area = Some([l, t, r - l + 1, b - t + 1]);
            }
            marks.push(mark);
        }
        let mut image = Image::new(self.width, self.height)?;
        let lit = ambient.is_some() || !lamps.is_empty();
        for (name, cells) in &layers {
            let lit = lit && !glowing.contains(name);
            for (i, c) in cells.iter().enumerate() {
                if let Some(c) = *c {
                    let (x, y) = (i as u32 % self.width, i as u32 / self.width);
                    let c = if lit {
                        light(c, (x as f64, y as f64), ambient, &lamps)
                    } else {
                        c
                    };
                    image.set_pixel(x, y, c);
                }
            }
        }
        Ok(Painted { image, marks })
    }

    /// The painting enlarged between rulers, with what it was, at its own size and as a
    /// silhouette: what to look at after each stroke.
    pub fn view(&self, options: &ViewOptions) -> Result<Image> {
        view(&self.paint()?.image, options)
    }
}

fn seed(word: Option<Word>) -> Result<u32> {
    let Some(w) = word else { return Ok(1) };
    let n = w.text.parse().ok().filter(|n| *n < 1_000_000);
    n.ok_or_else(|| w.error("A seed is a whole number under 1000000"))
}

/// A color under the light of all, and of what lamps are near: in seven steps, so that
/// it stays pixel art. Between two lamps, it takes the color of both.
fn light(c: Color, (x, y): Point, ambient: Option<Color>, lamps: &[&Lamp]) -> Color {
    let part = |c: Color| [c.r, c.g, c.b].map(|v| v as f64 / 255.0);
    let all = part(ambient.unwrap_or(Color::WHITE));
    let (mut sum, mut color) = (0.0, [0.0; 3]);
    for lamp in lamps {
        let (dx, dy) = (x - lamp.at.0, (y - lamp.at.1) * 1.15);
        let far = (dx * dx + dy * dy).sqrt() / lamp.radius;
        if far < 1.0 {
            let near = lamp.power * (1.0 - far) * (1.0 - 0.3 * far);
            sum += near;
            for (total, v) in color.iter_mut().zip(part(lamp.color)) {
                *total += v * near;
            }
        }
    }
    let step = (sum.min(1.0) * 7.0).round() / 7.0;
    let own = [c.r, c.g, c.b];
    let mut out = [0u8; 3];
    for i in 0..3 {
        let warm = if sum > 0.0 {
            color[i] / sum * 1.25
        } else {
            0.0
        };
        let by = all[i] + (warm - all[i]).max(0.0) * step;
        out[i] = (own[i] as f64 * by).round().clamp(0.0, 255.0) as u8;
    }
    Color::rgba(out[0], out[1], out[2], c.a)
}

fn tone(word: &Word, text: &str) -> Result<Ink> {
    let n = text.parse::<i32>().ok();
    n.filter(|n| (-16..=16).contains(n) && *n != 0)
        .map(Ink::Tone)
        .ok_or_else(|| word.error("Expected steps along the ramp, such as `-1` or `2`"))
}

/// A curve through the points, as a path of short lines.
fn smooth(points: &[Point], closed: bool) -> Vec<Point> {
    let n = points.len() as i64;
    let at = |i: i64| match closed {
        true => points[i.rem_euclid(n) as usize],
        false => points[i.clamp(0, n - 1) as usize],
    };
    let mut path = Vec::new();
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..8 {
            let t = k as f64 / 8.0;
            let f = |a: f64, b: f64, c: f64, d: f64| {
                let (m, n) = ((c - a) / 2.0, (d - b) / 2.0);
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * b
                    + (t3 - 2.0 * t2 + t) * m
                    + (3.0 * t2 - 2.0 * t3) * c
                    + (t3 - t2) * n
            };
            path.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
        }
    }
    if !closed {
        path.push(at(n - 1));
    }
    path
}

/// The pixels from one to the other, both included, one thick.
fn thin(a: Point, b: Point, mut put: impl FnMut(i64, i64)) {
    let (ax, ay) = (a.0.round() as i64, a.1.round() as i64);
    let (bx, by) = (b.0.round() as i64, b.1.round() as i64);
    let n = (bx - ax).abs().max((by - ay).abs());
    for i in 0..=n {
        let to = |a: i64, b: i64| {
            let d = (b - a) * i * 2 + if b < a { -n } else { n };
            a + if n == 0 { 0 } else { d / (2 * n) }
        };
        put(to(ax, bx), to(ay, by));
    }
}

fn draw(what: &What, old: &Cells, (w, h): (i64, i64), put: &mut impl FnMut(i64, i64, Ink)) {
    let cell = |x: i64, y: i64| match (0..w).contains(&x) && (0..h).contains(&y) {
        true => old[(y * w + x) as usize],
        false => None,
    };
    let part_of = reach(what, (w, h));
    let all = move || {
        let [l, t, r, b] = part_of;
        (t..b).flat_map(move |y| (l..r).map(move |x| (x, y)))
    };
    match what {
        What::Layer(..) | What::Origin | What::Ambient(_) | What::Lamp(_) => {}
        What::Faces {
            faces,
            material,
            ramps,
            size,
            upright,
            seed,
        } => {
            for (face, lighter) in faces {
                face.each((w, h), |x, y, u, v| {
                    let (at, tall) = match upright {
                        true => ((v, u), face.size.0),
                        false => ((u, v), face.size.1),
                    };
                    let many = ramps.len();
                    let made = brush::shade(*material, at, tall, *size, *seed, many);
                    let Some((step, piece)) = made else { return };
                    let ramp = &ramps[(piece * ramps.len() as f64) as usize];
                    let i =
                        (ramp.len() as i32 / 2 + step + lighter).clamp(0, ramp.len() as i32 - 1);
                    put(x, y, Ink::Flat(ramp[i as usize]));
                });
            }
        }
        What::Leaves(at, r, ramp, size, seed) => {
            let pick = |step: i32| {
                let i = ramp.len() as i32 / 2 + step;
                Ink::Flat(ramp[i.clamp(0, ramp.len() as i32 - 1) as usize])
            };
            brush::leaves(*at, *r, *size, *seed, |x, y, step| put(x, y, pick(step)));
        }
        What::Tufts(at, r, ramp, seed) => {
            let pick = |step: i32| {
                let i = ramp.len() as i32 / 2 + step;
                Ink::Flat(ramp[i.clamp(0, ramp.len() as i32 - 1) as usize])
            };
            brush::tufts(*at, *r, *seed, |x, y, step| put(x, y, pick(step)));
        }
        What::Dots(ink, points) => {
            for p in points {
                put(p.0.round() as i64, p.1.round() as i64, *ink);
            }
        }
        What::Line(ink, path, (from, to)) if *from <= 1.0 && *to <= 1.0 => {
            let mut cells: Vec<(i64, i64)> = Vec::new();
            for pair in path.windows(2) {
                thin(pair[0], pair[1], |x, y| {
                    if cells.last() != Some(&(x, y)) {
                        cells.push((x, y));
                    }
                });
            }
            // A corner between two that touch already makes the line look thick.
            let mut i = 1;
            while i + 1 < cells.len() {
                let (a, b) = (cells[i - 1], cells[i + 1]);
                if (a.0 - b.0).abs() == 1 && (a.1 - b.1).abs() == 1 {
                    cells.remove(i);
                }
                i += 1;
            }
            for (x, y) in cells {
                put(x, y, *ink);
            }
        }
        What::Line(ink, path, (from, to)) => {
            let long = |p: &[Point]| away(p[0], p[1]);
            let total: f64 = path.windows(2).map(long).sum::<f64>().max(1e-6);
            for (x, y) in all() {
                let p = (x as f64, y as f64);
                let mut gone = 0.0;
                for pair in path.windows(2) {
                    let (t, d) = near(p, pair[0], pair[1]);
                    let part = (gone + long(pair) * t) / total;
                    gone += long(pair);
                    if d <= (from + (to - from) * part) / 2.0 {
                        put(x, y, *ink);
                        break;
                    }
                }
            }
        }
        What::Shape(ink, path) => {
            let mut covered = vec![false; (w * h) as usize];
            let pairs = || path.iter().zip(path.iter().skip(1).chain(path.first()));
            for (a, b) in pairs() {
                thin(*a, *b, |x, y| {
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        covered[(y * w + x) as usize] = true;
                    }
                });
            }
            for (x, y) in all() {
                let p = (x as f64, y as f64);
                let crossed = pairs().filter(|(a, b)| {
                    (a.1 > p.1) != (b.1 > p.1)
                        && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0
                });
                if covered[(y * w + x) as usize] || crossed.count() % 2 == 1 {
                    put(x, y, *ink);
                }
            }
        }
        What::Oval(ink, c, r) => {
            for (x, y) in all() {
                let part = |v: f64, r: f64| if v == 0.0 { 0.0 } else { v / r.abs().max(0.01) };
                let (u, v) = (part(x as f64 - c.0, r.0), part(y as f64 - c.1, r.1));
                if u * u + v * v <= 1.0 {
                    put(x, y, *ink);
                }
            }
        }
        What::Fill(ink, from) => {
            let color = cell(from.0, from.1);
            let mut seen = vec![false; (w * h) as usize];
            let mut next = vec![*from];
            while let Some((x, y)) = next.pop() {
                let inside = (0..w).contains(&x) && (0..h).contains(&y);
                if !inside || seen[(y * w + x) as usize] || cell(x, y) != color {
                    continue;
                }
                seen[(y * w + x) as usize] = true;
                put(x, y, *ink);
                next.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
        }
        What::Swap(from, ink) => {
            for (x, y) in all().filter(|&(x, y)| cell(x, y) == Some(*from)) {
                put(x, y, *ink);
            }
        }
        What::Rim(ink) => {
            // A color goes around it; steps, on its own edge.
            let within = matches!(ink, Ink::Tone(_));
            for (x, y) in all() {
                let sides = [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)];
                let edge = sides.iter().any(|&(x, y)| cell(x, y).is_none() == within);
                if cell(x, y).is_some() == within && edge {
                    put(x, y, *ink);
                }
            }
        }
        What::Rows(at, rows, keys) => {
            for (dy, row) in rows.iter().enumerate() {
                for (dx, c) in row.chars().enumerate() {
                    if let Some((_, ink)) = keys.iter().find(|k| k.0 == c) {
                        put(at.0 + dx as i64, at.1 + dy as i64, *ink);
                    }
                }
            }
        }
        What::Move([ax, ay, aw, ah], by, stays, turned) => {
            let cells = all()
                .filter(|(x, y)| (*ax..ax + aw).contains(x) && (*ay..ay + ah).contains(y))
                .collect::<Vec<_>>();
            if !stays {
                for &(x, y) in &cells {
                    put(x, y, Ink::Clear);
                }
            }
            for &(x, y) in &cells {
                let to = if *turned { 2 * ax + aw - 1 - x } else { x };
                if let Some(c) = cell(x, y) {
                    put(to + by.0, y + by.1, Ink::Flat(c));
                }
            }
        }
    }
}

/// Steps that a stroke takes, besides looking at the whole canvas once.
fn effort(what: &What, size: (i64, i64)) -> u64 {
    match what {
        What::Line(_, p, _) | What::Shape(_, p) => {
            let [l, t, r, b] = reach(what, size);
            let long: f64 = p.windows(2).map(|p| away(p[0], p[1])).sum();
            ((r - l) * (b - t)) as u64 * (1 + p.len() as u64 / 2) + long as u64
        }
        What::Leaves(_, r, ..) | What::Tufts(_, r, ..) => {
            let side = |r: f64| r.abs().clamp(1.0, 512.0);
            (side(r.0) * side(r.1) * 16.0) as u64
        }
        What::Faces { faces, .. } => (size.0 * size.1) as u64 * faces.len() as u64 * 4,
        _ => 0,
    }
}

/// The part of the canvas that a stroke may paint: `[left, top, right, bottom]`.
fn reach(what: &What, (w, h): (i64, i64)) -> [i64; 4] {
    let (points, more) = match what {
        What::Line(_, p, (a, b)) => (p.clone(), a.max(*b) / 2.0),
        What::Shape(_, p) => (p.clone(), 1.0),
        What::Oval(_, c, r) => (
            vec![
                (c.0 - r.0.abs(), c.1 - r.1.abs()),
                (c.0 + r.0.abs(), c.1 + r.1.abs()),
            ],
            1.0,
        ),
        _ => return [0, 0, w, h],
    };
    let edge = |of: fn(&Point) -> f64, start: f64, pick: fn(f64, f64) -> f64| {
        points.iter().map(of).fold(start, pick)
    };
    [
        ((edge(|p| p.0, f64::MAX, f64::min) - more).floor() as i64).clamp(0, w),
        ((edge(|p| p.1, f64::MAX, f64::min) - more).floor() as i64).clamp(0, h),
        ((edge(|p| p.0, f64::MIN, f64::max) + more).ceil() as i64 + 1).clamp(0, w),
        ((edge(|p| p.1, f64::MIN, f64::max) + more).ceil() as i64 + 1).clamp(0, h),
    ]
}

fn away(a: Point, b: Point) -> f64 {
    ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt()
}

/// Where along a line `p` is nearest to it, 0 to 1, and how far from it.
fn near(p: Point, a: Point, b: Point) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = match long < 1e-9 {
        true => 0.0,
        false => (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0.0, 1.0),
    };
    (t, away(p, (a.0 + dx * t, a.1 + dy * t)))
}

const PAGE: Color = Color::rgb(0x22, 0x24, 0x2c);
const PAPER: Color = Color::rgb(0x6f, 0x8f, 0x78);
const TEXT: Color = Color::rgb(0xf0, 0xf0, 0xf0);
const CHANGED: Color = Color::rgb(0xff, 0x4f, 0xd8);
const GAP: u32 = 10;
/// Room for the numbers of a ruler, on the left and above.
const RULER: (u32, u32) = (26, 14);
const TITLE: u32 = label::HEIGHT * 2 + 6;

/// Art enlarged between rulers: see [`Painting::view`]. The numbers are pixels of the art.
pub fn view(image: &Image, options: &ViewOptions) -> Result<Image> {
    let whole = [0, 0, image.width(), image.height()];
    let area = options.area.unwrap_or(whole);
    let fits = |at: u32, size: u32, most: u32| size > 0 && at < most && size <= most - at;
    if !fits(area[0], area[2], image.width()) || !fits(area[1], area[3], image.height()) {
        return Err(Error::invalid(format!(
            "The area reaches out of the art, which is {}x{}",
            image.width(),
            image.height()
        )));
    }
    let panels = 1 + u32::from(options.before.is_some());
    let zoom = match options.zoom {
        Some(z) if (1..=64).contains(&z) => z,
        Some(_) => return Err(Error::invalid("Zoom must be 1..=64")),
        None => (1400 / panels / area[2]).min(1000 / area[3]).clamp(1, 24),
    };
    // What is large is seen well already: only small when a part of it is looked at.
    let sizes: &[(u32, bool)] = match image.width().max(image.height()) {
        0..=160 => &[(1, false), (2, false), (2, true)],
        _ if area != whole => &[(1, false)],
        _ => &[],
    };
    let most = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let side = most * image.width();
    let small: u32 = sizes.iter().map(|s| s.0 * image.height() + GAP).sum();
    let beside = options.beside.as_ref().map(|b| {
        let fit = (area[3] * zoom / b.height().max(1)).clamp(1, zoom);
        (b, fit)
    });
    let panel = (
        area[2] as u64 * zoom as u64 + RULER.0 as u64,
        area[3] as u64 * zoom as u64 + RULER.1 as u64,
    );
    let gap = GAP as u64;
    let mut width = gap + (panel.0 + gap) * panels as u64 + side as u64 + gap;
    let mut tall = panel.1.max(small as u64);
    if let Some((b, fit)) = beside {
        width += b.width() as u64 * fit as u64 + gap;
        tall = tall.max(b.height() as u64 * fit as u64 + RULER.1 as u64);
    }
    let height = tall + TITLE as u64 + 2 * gap;
    let clip = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    let mut page = Image::new_with(clip(width), clip(height), &Limits::default())?;
    page.fill_rect(0, 0, clip(width), clip(height), PAGE);
    let top = (GAP + TITLE) as i64;
    let mut x = GAP as i64;
    let changed = options.before.as_ref().and_then(|b| difference(b, image));
    for (title, art) in [("before", options.before.as_ref()), ("now", Some(image))] {
        let Some(art) = art else { continue };
        label::draw(&mut page, title, x + RULER.0 as i64, GAP as i64, 2, TEXT);
        let (left, up) = (x + RULER.0 as i64, top + RULER.1 as i64);
        enlarge(&mut page, art, area, zoom, (left, up), |c| c.over(PAPER));
        rulers(&mut page, area, zoom, (left, up));
        if let Some([cx, cy, cw, ch]) = changed.filter(|_| title == "now") {
            // Around what changed, where it is seen.
            let at = |v: u32, from: u32, size: u32| (v.max(from) - from).min(size) as i64;
            let z = zoom as i64;
            let (l, r) = (at(cx, area[0], area[2]), at(cx + cw, area[0], area[2]));
            let (t, b) = (at(cy, area[1], area[3]), at(cy + ch, area[1], area[3]));
            let (w, h) = (((r - l) * z) as u32, ((b - t) * z) as u32);
            if w > 0 && h > 0 {
                let (l, t) = (left + l * z, up + t * z);
                page.fill_rect(l - 2, t - 2, w + 4, 2, CHANGED);
                page.fill_rect(l - 2, t + h as i64, w + 4, 2, CHANGED);
                page.fill_rect(l - 2, t, 2, h, CHANGED);
                page.fill_rect(l + w as i64, t, 2, h, CHANGED);
            }
        }
        x += (panel.0 + gap) as i64;
    }
    // At its own size, twice, and as a silhouette.
    let mut y = top + RULER.1 as i64;
    for &(by, dark) in sizes {
        enlarge(&mut page, image, whole, by, (x, y), |c| match dark {
            true => Color {
                r: 0,
                g: 0,
                b: 0,
                ..c
            }
            .over(TEXT),
            false => c.over(PAPER),
        });
        y += (image.height() * by + GAP) as i64;
    }
    x += (side + GAP) as i64;
    if let Some((b, fit)) = beside {
        let all = [0, 0, b.width(), b.height()];
        label::draw(&mut page, "beside", x, GAP as i64, 2, TEXT);
        enlarge(&mut page, b, all, fit, (x, top + RULER.1 as i64), |c| {
            c.over(PAPER)
        });
    }
    Ok(page)
}

fn enlarge(
    page: &mut Image,
    art: &Image,
    [ax, ay, aw, ah]: [u32; 4],
    zoom: u32,
    at: (i64, i64),
    color: impl Fn(Color) -> Color,
) {
    for y in 0..ah {
        for x in 0..aw {
            let c = art.pixel(ax + x, ay + y).unwrap_or(Color::TRANSPARENT);
            let (px, py) = ((x * zoom) as i64 + at.0, (y * zoom) as i64 + at.1);
            page.fill_rect(px, py, zoom, zoom, color(c));
        }
    }
}

/// Numbers every ten pixels, ticks every five, and faint lines where the numbers are.
fn rulers(page: &mut Image, [ax, ay, aw, ah]: [u32; 4], zoom: u32, at: (i64, i64)) {
    let line = Color {
        a: 0x38,
        ..Color::rgb(0xff, 0xff, 0xff)
    };
    let every = if zoom >= 3 { 10 } else { 50 };
    for (across, from, size, other) in [(true, ax, aw, ah), (false, ay, ah, aw)] {
        for n in (from..from + size).filter(|n| n % (every / 2) == 0) {
            let main = n % every == 0;
            let off = ((n - from) * zoom) as i64;
            let tick = if main { 4 } else { 2 };
            if across {
                page.fill_rect(at.0 + off, at.1 - tick, 1, tick as u32, TEXT);
            } else {
                page.fill_rect(at.0 - tick, at.1 + off, tick as u32, 1, TEXT);
            }
            if !main {
                continue;
            }
            for i in 0..(other * zoom) as i64 {
                let (x, y) = if across { (off, i) } else { (i, off) };
                page.blend_pixel(at.0 + x, at.1 + y, line);
            }
            let text = n.to_string();
            let wide = label::width(&text, 1) as i64;
            if across {
                label::draw(page, &text, at.0 + off, at.1 - 11, 1, TEXT);
            } else {
                label::draw(page, &text, at.0 - 6 - wide, at.1 + off, 1, TEXT);
            }
        }
    }
}

/// Where two pictures differ: `[x, y, width, height]`.
fn difference(a: &Image, b: &Image) -> Option<[u32; 4]> {
    let mut edge: Option<[u32; 4]> = None;
    for y in 0..b.height() {
        for x in 0..b.width() {
            if a.pixel(x, y) != b.pixel(x, y) {
                let [l, t, r, d] = edge.unwrap_or([x, y, x, y]);
                edge = Some([l.min(x), t.min(y), r.max(x), d.max(y)]);
            }
        }
    }
    edge.map(|[l, t, r, b]| [l, t, r - l + 1, b - t + 1])
}
