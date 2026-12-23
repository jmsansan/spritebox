//! `body`, `item`, `action` and `character`: people from templates.
//!
//! Every body and item is drawn on one measure, that of [`Shape`]: a person of 40x62. A
//! character's lines are moved onto the proportions of its body, and written out as the
//! figures and motions that the rest of the parser knows. Words keep their places in the
//! text, so that errors and traces point to what was written.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use super::figure;
use super::lex::{Line, Node, Token};
use super::{Header, Parsed, Parser, check_name, duplicate, size};
use crate::figure::{Point, turn};
use crate::{Error, ErrorCode, Limits, Position};

/// A word of a line that a character makes, at the place of what it is made from.
#[derive(Clone)]
struct Word {
    text: String,
    pos: Position,
}

/// A line that a character makes, and those under it.
#[derive(Clone)]
pub(super) struct Made {
    words: Vec<Word>,
    children: Vec<Made>,
}

impl Made {
    pub fn node(&self) -> Node<'_> {
        Node {
            line: Line {
                indent: 0,
                raw: "",
                tokens: self
                    .words
                    .iter()
                    .map(|w| Token {
                        text: &w.text,
                        pos: w.pos,
                    })
                    .collect(),
            },
            children: self.children.iter().map(Made::node).collect(),
        }
    }

    /// How many bytes it takes, with its words' places.
    fn weight(&self) -> usize {
        let words: usize = self.words.iter().map(|w| w.text.len() + 48).sum();
        words + self.children.iter().map(Made::weight).sum::<usize>()
    }
}

fn copy(t: Token) -> Word {
    Word {
        text: t.text.to_owned(),
        pos: t.pos,
    }
}

/// The part of a body that a layer goes with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Region {
    Torso,
    Head,
    NearArm,
    FarArm,
    NearLeg,
    FarLeg,
}

/// The layers of a character, the farthest first, and what each goes with.
const LAYERS: [(&str, Region); 14] = [
    ("behind", Region::Torso),
    ("far_arm", Region::FarArm),
    ("far_forearm", Region::FarArm),
    ("far_leg", Region::FarLeg),
    ("far_shin", Region::FarLeg),
    ("near_leg", Region::NearLeg),
    ("near_shin", Region::NearLeg),
    ("torso", Region::Torso),
    ("near_arm", Region::NearArm),
    ("near_forearm", Region::NearArm),
    ("held", Region::NearArm),
    ("over", Region::Torso),
    ("head", Region::Head),
    // A hand, and what is in it, in front of the face.
    ("raised", Region::NearArm),
];

/// What an action turns, the joint it turns around, and the layers it carries. `head`
/// also carries what is behind it.
const JOINTS: [(&str, Point, &[&str]); 10] = [
    (
        "torso",
        (20.0, 41.0),
        &[
            "behind",
            "torso",
            "over",
            "head",
            "near_arm",
            "near_forearm",
            "held",
            "raised",
            "far_arm",
            "far_forearm",
        ],
    ),
    ("head", (20.5, 25.0), &["head"]),
    (
        "near_arm",
        NEAR_SHOULDER,
        &["near_arm", "near_forearm", "held", "raised"],
    ),
    (
        "near_forearm",
        (13.2, 33.6),
        &["near_forearm", "held", "raised"],
    ),
    ("held", (13.6, 40.0), &["held", "raised"]),
    ("far_arm", FAR_SHOULDER, &["far_arm", "far_forearm"]),
    ("far_forearm", (26.6, 33.4), &["far_forearm"]),
    ("near_leg", (NEAR_HIP, HIPS), &["near_leg", "near_shin"]),
    ("far_leg", (FAR_HIP, HIPS), &["far_leg", "far_shin"]),
    // The shins follow; see `joint`.
    ("near_shin", (NEAR_HIP, 47.7), &["near_shin"]),
];

const NEAR_SHOULDER: Point = (14.6, 28.5);
const FAR_SHOULDER: Point = (24.5, 28.5);
const NEAR_HIP: f64 = 17.0;
const FAR_HIP: f64 = 22.6;
const MIDDLE: f64 = 20.0;
const HIPS: f64 = 41.0;
const ANKLE: f64 = 54.0;
const SOLE: f64 = 59.0;
const NECK: Point = (20.5, 25.0);

fn joint(name: &str) -> Option<(Point, &'static [&'static str])> {
    if name == "all" {
        // Around where it stands: a fall.
        return Some(((MIDDLE, 57.0), &[]));
    }
    if name == "far_shin" {
        return Some(((FAR_HIP, 47.7), &["far_shin"]));
    }
    JOINTS
        .iter()
        .find(|j| j.0 == name)
        .map(|&(_, at, layers)| (at, layers))
}

/// Where a character is seen from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View {
    /// Between the front and a side, as the measure is; or between behind and a side.
    Quarter,
    Facing,
    Side,
    Away,
}

/// The proportions of a body, against the measure that everything is drawn on.
#[derive(Clone, Copy)]
struct Shape {
    size: (u32, u32),
    legs: (f64, f64),
    /// How far apart the legs are.
    apart: f64,
    torso: f64,
    /// How wide it is at the shoulders, the waist and the hips.
    wide: [f64; 3],
    /// Degrees that the back bends forward by, at the shoulders.
    lean: f64,
    arms: (f64, f64),
    /// How far apart the shoulders are.
    shoulders: f64,
    /// Degrees that the arms hang away from the body.
    out: f64,
    head: (f64, f64),
    tilt: f64,
    nod: Point,
    /// How it moves: its steps, its arms and its time, in percent.
    pace: (f64, f64, f64),
    view: View,
}

impl Shape {
    const ONE: Shape = Shape {
        size: (40, 62),
        legs: (1.0, 1.0),
        apart: 1.0,
        torso: 1.0,
        wide: [1.0; 3],
        lean: 0.0,
        arms: (1.0, 1.0),
        shoulders: 1.0,
        out: 0.0,
        head: (1.0, 1.0),
        tilt: 0.0,
        nod: (0.0, 0.0),
        pace: (1.0, 1.0, 1.0),
        view: View::Quarter,
    };

    fn center(&self) -> f64 {
        self.size.0 as f64 / 2.0
    }
    fn hips(&self) -> f64 {
        let foot = (SOLE - ANKLE) * self.foot();
        self.size.1 as f64 - 3.0 - (ANKLE - HIPS) * self.legs.0 - foot
    }
    /// Shoes keep their shape on short and long legs.
    fn foot(&self) -> f64 {
        (self.legs.1 + 1.0) / 2.0
    }
    fn width(&self, y: f64) -> f64 {
        let [top, middle, bottom] = self.wide;
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t.clamp(0.0, 1.0);
        if y < 34.5 {
            mix(top, middle, (y - 27.0) / 7.5)
        } else {
            mix(middle, bottom, (y - 34.5) / 7.5)
        }
    }
    fn on_torso(&self, p: Point) -> Point {
        let hips = (self.center(), self.hips());
        let at = (
            hips.0 + (p.0 - MIDDLE) * self.width(p.1),
            hips.1 + (p.1 - HIPS) * self.torso,
        );
        let bent = ((HIPS - p.1) / (HIPS - 27.0)).clamp(0.0, 1.0);
        turn(at, hips, self.lean * bent)
    }

    /// Where a point of the measure is on this body.
    fn place(&self, region: Region, p: Point) -> Point {
        let arm = |shoulder: Point, out: f64| {
            // Where it hangs from, in halves of the way between both shoulders.
            let (x, out) = match self.view {
                View::Quarter => (MIDDLE + (shoulder.0 - MIDDLE) * self.shoulders, out),
                View::Side => (MIDDLE + (shoulder.0 - MIDDLE) * 0.1, 0.0),
                _ => {
                    let half = (FAR_SHOULDER.0 - NEAR_SHOULDER.0) / 2.0 * self.shoulders;
                    let side = if shoulder.0 < MIDDLE { -half } else { half };
                    (MIDDLE + side, out)
                }
            };
            let at = self.on_torso((x, shoulder.1));
            let q = (
                at.0 + (p.0 - shoulder.0) * self.arms.1,
                at.1 + (p.1 - shoulder.1) * self.arms.0,
            );
            turn(q, at, out)
        };
        let leg = |hip: f64| {
            let to = match self.view {
                View::Quarter => (hip - MIDDLE) * self.apart,
                View::Side => (hip - MIDDLE) * 0.2,
                _ => (FAR_HIP - NEAR_HIP) / 2.0 * self.apart * (hip - MIDDLE).signum(),
            };
            let x = self.center() + to;
            // Feet that point here, or away, are short.
            let (along, down) = match self.view {
                View::Facing if p.1 > ANKLE => (0.0, 0.2),
                View::Away if p.1 > ANKLE => (0.0, -0.1),
                _ => (1.0, 0.0),
            };
            let p = (hip + (p.0 - hip) * along, p.1 + (p.0 - hip).max(0.0) * down);
            let y = if p.1 < ANKLE {
                (p.1 - HIPS) * self.legs.0
            } else {
                (ANKLE - HIPS) * self.legs.0 + (p.1 - ANKLE) * self.foot()
            };
            (x + (p.0 - hip) * self.legs.1, self.hips() + y)
        };
        match region {
            Region::Torso => self.on_torso(p),
            Region::NearArm => arm(NEAR_SHOULDER, self.out),
            Region::FarArm => arm(FAR_SHOULDER, -self.out),
            Region::NearLeg => leg(NEAR_HIP),
            Region::FarLeg => leg(FAR_HIP),
            Region::Head => {
                let neck = self.on_torso(NECK);
                let q = (
                    neck.0 + (p.0 - NECK.0) * self.head.0,
                    neck.1 + (p.1 - NECK.1) * self.head.1,
                );
                let q = turn(q, neck, self.tilt);
                (q.0 + self.nod.0, q.1 + self.nod.1)
            }
        }
    }

    /// How much wider and taller small things are at a place.
    fn scale(&self, region: Region, y: f64) -> Point {
        match region {
            Region::Torso => (self.width(y), self.torso),
            Region::NearArm | Region::FarArm => (self.arms.1, self.arms.0),
            Region::NearLeg | Region::FarLeg if y > ANKLE => (self.legs.1, self.foot()),
            Region::NearLeg | Region::FarLeg => (self.legs.1, self.legs.0),
            Region::Head => self.head,
        }
    }

    /// How much thicker tubes are at a place.
    fn thick(&self, region: Region, y: f64) -> f64 {
        match region {
            Region::Torso => (self.width(y) + self.torso) / 2.0,
            Region::Head => (self.head.0 + self.head.1) / 2.0,
            Region::NearArm | Region::FarArm => self.arms.1,
            Region::NearLeg | Region::FarLeg => self.legs.1,
        }
    }
}

/// The sides that a layer is seen from.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Seen {
    Both,
    Front,
    Back,
    /// From just there, instead of what is seen from the front or from behind.
    Only(View),
}

/// Lines of a body, an item or a character on one layer.
struct Block<'n, 'a> {
    layer: usize,
    region: Region,
    seen: Seen,
    lines: &'n [Node<'a>],
}

type Slots<'a> = Vec<(Token<'a>, Token<'a>)>;

struct Body<'n, 'a> {
    name: Token<'a>,
    shape: Shape,
    /// Its own, after those of the body it is made from.
    blocks: Vec<&'n Node<'a>>,
}

/// The definitions that characters are made from, wherever they are written.
struct Shelf<'n, 'a> {
    bodies: Vec<Body<'n, 'a>>,
    items: Vec<&'n Node<'a>>,
    actions: Vec<&'n Node<'a>>,
    /// The ramps of every palette.
    ramps: HashSet<&'a str>,
}

fn is_layer(word: &str) -> bool {
    word == "hat" || LAYERS.iter().any(|l| l.0 == word)
}

/// `LAYER [front|back|facing|side|away] [with=head|torso]`, and its parts.
fn block<'n, 'a>(node: &'n Node<'a>) -> Parsed<Block<'n, 'a>> {
    let tokens = &node.line.tokens;
    let first = tokens[0];
    // A hat is on the head, after everything else there.
    let word = if first.text == "hat" {
        "head"
    } else {
        first.text
    };
    let layer = LAYERS.iter().position(|l| l.0 == word).ok_or_else(|| {
        let names: Vec<_> = LAYERS.iter().map(|l| l.0).collect();
        first.error(
            ErrorCode::Syntax,
            format!(
                "Unknown layer `{}`; expected {} or hat",
                first.text,
                names.join(", ")
            ),
        )
    })?;
    let (mut seen, mut region) = (Seen::Both, LAYERS[layer].1);
    for t in &tokens[1..] {
        match t.text {
            "front" => seen = Seen::Front,
            "back" => seen = Seen::Back,
            "facing" => seen = Seen::Only(View::Facing),
            "side" => seen = Seen::Only(View::Side),
            "away" => seen = Seen::Only(View::Away),
            "with=head" => region = Region::Head,
            "with=torso" => region = Region::Torso,
            _ => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    format!(
                        "Unexpected `{}`; a layer takes `front`, `back`, `facing`, `side` or `away`, and `with=head` or `with=torso`",
                        t.text
                    ),
                ));
            }
        }
    }
    if node.children.is_empty() {
        return Err(first.end_error(format!("Layer `{}` needs parts under it", first.text)));
    }
    Ok(Block {
        layer: if first.text == "hat" {
            LAYERS.len()
        } else {
            layer
        },
        region,
        seen,
        lines: &node.children,
    })
}

/// A number between two others.
fn within(t: Token, least: f64, most: f64) -> Parsed<f64> {
    let n = figure::number(t)?;
    if n < least || n > most {
        return Err(t.error(
            ErrorCode::InvalidArgument,
            format!("Expected {least} to {most}, not `{}`", t.text),
        ));
    }
    Ok(n)
}

/// The proportions that a body's line sets. Returns false for other lines.
fn proportion(node: &Node, shape: &mut Shape) -> Parsed<bool> {
    let first = node.line.first();
    let allowed: &[&str] = match first.text {
        "legs" => &["tall", "wide", "apart"],
        "torso" if node.children.is_empty() => &["tall", "wide", "lean"],
        "arms" => &["tall", "wide", "apart", "out"],
        "head" if node.children.is_empty() => &["tall", "wide", "tilt", "at"],
        "pace" => &["stride", "swing", "time"],
        _ => return Ok(false),
    };
    if let Some(child) = node.children.first() {
        return Err(child
            .line
            .first()
            .error(ErrorCode::Syntax, "Unexpected indented line"));
    }
    for t in &node.line.tokens[1..] {
        let Some((key, value)) = t.text.split_once('=').filter(|o| allowed.contains(&o.0)) else {
            return Err(t.error(
                ErrorCode::Syntax,
                format!(
                    "Unexpected `{}`; `{}` takes {}",
                    t.text,
                    first.text,
                    allowed
                        .iter()
                        .map(|a| format!("`{a}=`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        };
        let value = Token {
            text: value,
            pos: t.at(key.len() + 1),
        };
        let part = || within(value, 0.3, 3.0);
        match (first.text, key) {
            ("legs", "tall") => shape.legs.0 = part()?,
            ("legs", "wide") => shape.legs.1 = part()?,
            ("legs", _) => shape.apart = part()?,
            ("torso", "tall") => shape.torso = part()?,
            ("torso", "wide") => {
                let mut start = 0;
                let mut all = Vec::new();
                for text in value.text.split(',') {
                    let one = Token {
                        text,
                        pos: value.at(start),
                    };
                    all.push(within(one, 0.3, 3.0)?);
                    start += text.chars().count() + 1;
                }
                shape.wide = match all[..] {
                    [one] => [one; 3],
                    [a, b, c] => [a, b, c],
                    _ => {
                        return Err(value.error(
                            ErrorCode::Syntax,
                            "Expected `wide=N`, or `wide=SHOULDERS,WAIST,HIPS`",
                        ));
                    }
                };
            }
            ("torso", _) => shape.lean = within(value, -45.0, 45.0)?,
            ("arms", "tall") => shape.arms.0 = part()?,
            ("arms", "wide") => shape.arms.1 = part()?,
            ("arms", "apart") => shape.shoulders = part()?,
            ("arms", _) => shape.out = within(value, -45.0, 60.0)?,
            ("head", "tall") => shape.head.1 = part()?,
            ("head", "wide") => shape.head.0 = part()?,
            ("head", "tilt") => shape.tilt = within(value, -45.0, 45.0)?,
            ("head", _) => shape.nod = figure::point(value)?,
            (_, "stride") => shape.pace.0 = within(value, 0.0, 3.0)?,
            (_, "swing") => shape.pace.1 = within(value, 0.0, 3.0)?,
            _ => shape.pace.2 = within(value, 0.2, 5.0)?,
        }
    }
    Ok(true)
}

/// `body NAME WxH [from=BODY]`.
fn body<'n, 'a>(
    node: &'n Node<'a>,
    shelf: &Shelf<'n, 'a>,
    limits: &Limits,
) -> Parsed<Body<'n, 'a>> {
    let mut header = Header::new(node, "body")?;
    let name = header.name;
    let from = header.option("from");
    let base = match from {
        None => None,
        Some(t) => Some(
            shelf
                .bodies
                .iter()
                .find(|b| b.name.text == t.text)
                .ok_or_else(|| {
                    t.error(
                        ErrorCode::UnknownName,
                        format!("No body `{}` is written before this", t.text),
                    )
                })?,
        ),
    };
    let size_token = *header
        .args
        .first()
        .ok_or_else(|| name.end_error("Expected the body's size, such as `40x62`".into()))?;
    if let Some(extra) = header.args.get(1) {
        return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
    }
    let size = size(size_token, limits.max_sprite_side)?;
    header.finish("body", "`from=`")?;
    let mut shape = Shape {
        size,
        ..base.map_or(Shape::ONE, |b| b.shape)
    };
    let mut blocks = base.map_or(Vec::new(), |b| b.blocks.clone());
    for child in &node.children {
        if !proportion(child, &mut shape)? {
            block(child)?;
            blocks.push(child);
        }
    }
    if blocks.is_empty() {
        return Err(name.end_error(format!(
            "Body `{}` needs layers with its parts, or `from=` another body",
            name.text
        )));
    }
    Ok(Body {
        name,
        shape,
        blocks,
    })
}

/// What a name in a line stands for: the value that the character gives it, or its item,
/// which may name another of the item's colors, or one of the character's.
fn slot(name: &str, own: &Slots, defaults: &Slots, shared: &Slots) -> Option<String> {
    let find = |slots: &Slots, name: &str| -> Option<String> {
        let found = slots.iter().find(|(k, _)| k.text == name);
        found.map(|(_, v)| v.text.to_owned())
    };
    let split = |text: &str| match text.split_once('@') {
        Some((base, step)) => (base.to_owned(), Some(step.to_owned())),
        None => (text.to_owned(), None),
    };
    let (mut base, mut step) = split(name);
    // The first step said is the nearest to where it is used.
    let mut follow = |value: String, base: &mut String| {
        let (next, its) = split(&value);
        step = step.take().or(its);
        *base = next;
    };
    let mut found = false;
    // What the character says of an item names its own colors, or a ramp.
    let mut worn = false;
    if let Some(value) = find(own, &base) {
        follow(value, &mut base);
        (found, worn) = (true, true);
    }
    for _ in 0..3 {
        if worn {
            break;
        }
        let Some(value) = find(defaults, &base) else {
            break;
        };
        let before = base.clone();
        follow(value, &mut base);
        found = true;
        if let Some(value) = find(own, &base).filter(|_| base != before) {
            follow(value, &mut base);
            worn = true;
        }
        if base == before {
            break;
        }
    }
    if let Some(value) = find(shared, &base) {
        follow(value, &mut base);
        found = true;
    }
    found.then(|| match step {
        Some(step) => format!("{base}@{step}"),
        None => base,
    })
}

/// A number of pixels as text, with two decimals at most.
fn write(n: f64) -> String {
    let n = (n * 100.0).round() / 100.0;
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// Numbers between commas, or nothing when they are not that; the parser of figures then
/// says what is wrong with them.
fn numbers(text: &str, count: usize) -> Option<Vec<f64>> {
    let pos = Position::new(1, 1);
    let all: Vec<f64> = text
        .split(',')
        .map(|text| figure::number(Token { text, pos }).ok())
        .collect::<Option<_>>()?;
    (all.len() == count).then_some(all)
}

/// Puts lines of a layer onto a body.
struct Fit<'s> {
    shape: &'s Shape,
    region: Region,
    /// How far the lines reach: left, top and right.
    reach: Cell<(f64, f64, f64)>,
}

impl Fit<'_> {
    /// Where a point is on the body, with `r` around it.
    fn place(&self, p: Point, r: f64) -> Point {
        let p = self.shape.place(self.region, p);
        let (left, top, right) = self.reach.get();
        self.reach
            .set((left.min(p.0 - r), top.min(p.1 - r), right.max(p.0 + r)));
        p
    }

    fn point(&self, text: &str) -> Option<String> {
        let n = numbers(text, 2)?;
        let p = self.place((n[0], n[1]), 0.0);
        Some(format!("{},{}", write(p.0), write(p.1)))
    }

    fn pixel(&self, text: &str) -> Option<String> {
        let n = numbers(text, 2)?;
        let p = self.shape.place(self.region, (n[0] + 0.5, n[1] + 0.5));
        Some(format!("{},{}", p.0.floor(), p.1.floor()))
    }

    fn knot(&self, text: &str) -> Option<String> {
        let n = numbers(text, 3)?;
        let r = n[2] * self.shape.thick(self.region, n[1]);
        let p = self.place((n[0], n[1]), r);
        Some(format!("{},{},{}", write(p.0), write(p.1), write(r)))
    }

    fn axis(&self, text: &str) -> Option<String> {
        let x = numbers(text, 1)?[0];
        let axis = self.shape.place(self.region, (x, HIPS)).0;
        Some(write((axis * 2.0).round() / 2.0))
    }

    /// That something this big, by halves, is around a point of the body.
    fn reaches(&self, at: Point, half: Point) {
        let (left, top, right) = self.reach.get();
        self.reach.set((
            left.min(at.0 - half.0),
            top.min(at.1 - half.1),
            right.max(at.0 + half.0),
        ));
    }

    /// Drawn rows on a body of other proportions: some are left out, or drawn twice.
    /// A head keeps its pixels, so that its face stays one.
    fn rows(&self, rows: &mut Vec<Vec<Word>>, y: f64) {
        if self.region == Region::Head {
            return;
        }
        let by = self.shape.scale(self.region, y);
        let size = |n: usize, by: f64| ((n as f64 * by + 0.5).floor() as usize).max(1);
        let from = |i: usize, by: f64, n: usize| {
            (((i as f64 + 0.5) / by).floor() as usize).min(n.saturating_sub(1))
        };
        let tall = size(rows.len(), by.1);
        if tall != rows.len() {
            *rows = (0..tall)
                .map(|i| rows[from(i, by.1, rows.len())].clone())
                .collect();
        }
        for word in rows.iter_mut().filter_map(|r| r.first_mut()) {
            let keys: Vec<char> = word.text.chars().collect();
            let wide = size(keys.len(), by.0);
            if wide != keys.len() {
                let key = |i| keys[from(i, by.0, keys.len())];
                word.text = (0..wide).map(key).collect();
            }
        }
    }

    /// The words of a shape, from its kind on.
    fn part(&self, words: &mut Vec<Word>) -> Option<()> {
        let kind = words.get(2)?.text.clone();
        let option = |words: &[Word], key: &str| -> Option<(usize, String)> {
            let i = words
                .iter()
                .position(|w| w.text.split_once('=').is_some_and(|(k, _)| k == key))?;
            Some((i, words[i].text[key.len() + 1..].to_owned()))
        };
        let shape = self.shape;
        match kind.as_str() {
            "tube" | "blob" | "polygon" | "fin" => {
                for w in words[3..].iter_mut().filter(|w| !w.text.contains('=')) {
                    w.text = match kind.as_str() {
                        "tube" => self.knot(&w.text)?,
                        _ => self.point(&w.text)?,
                    };
                }
                if let Some((i, tips)) = option(words, "tips") {
                    let tips: Vec<String> = tips
                        .split('/')
                        .map(|t| self.point(t))
                        .collect::<Option<_>>()?;
                    words[i].text = format!("tips={}", tips.join("/"));
                }
            }
            "ellipse" => {
                let (at, place) = option(words, "at")?;
                let y = numbers(&place, 2)?[1];
                words[at].text = format!("at={}", self.point(&place)?);
                let (i, r) = option(words, "r")?;
                let r = numbers(&r, 2).or_else(|| numbers(&r, 1).map(|n| vec![n[0]; 2]))?;
                let by = shape.scale(self.region, y);
                let middle = numbers(&place, 2)?;
                self.place((middle[0], middle[1]), (r[0] * by.0).max(r[1] * by.1));
                words[i].text = format!("r={},{}", write(r[0] * by.0), write(r[1] * by.1));
            }
            "capsule" => {
                let (from, a) = option(words, "from")?;
                let (to, b) = option(words, "to")?;
                let (i, r) = option(words, "r")?;
                let r = numbers(&r, 2).or_else(|| numbers(&r, 1).map(|n| vec![n[0]; 2]))?;
                let thick = |t: &str| Some(shape.thick(self.region, numbers(t, 2)?[1]));
                words[i].text = format!(
                    "r={},{}",
                    write(r[0] * thick(&a)?),
                    write(r[1] * thick(&b)?)
                );
                words[from].text = format!("from={}", self.point(&a)?);
                words[to].text = format!("to={}", self.point(&b)?);
            }
            "line" => {
                for key in ["from", "to"] {
                    let (i, at) = option(words, key)?;
                    words[i].text = format!("{key}={}", self.pixel(&at)?);
                }
            }
            "rect" => {
                // Turned, it is no longer a rectangle.
                let (at, place) = option(words, "at")?;
                let (i, size) = option(words, "size")?;
                let p = numbers(&place, 2)?;
                let (w, h) = size.split_once('x')?;
                let (w, h) = (numbers(w, 1)?[0], numbers(h, 1)?[0]);
                if w <= 0.0 || h <= 0.0 {
                    return None;
                }
                let pos = words[at].pos;
                let corners = [
                    (p[0], p[1]),
                    (p[0] + w, p[1]),
                    (p[0] + w, p[1] + h),
                    (p[0], p[1] + h),
                ];
                let corners = corners.map(|p| {
                    let q = self.place(p, 0.0);
                    Word {
                        text: format!("{},{}", write(q.0), write(q.1)),
                        pos,
                    }
                });
                words[2].text = "polygon".into();
                words.remove(at.max(i));
                words.remove(at.min(i));
                words.splice(3..3, corners);
            }
            _ => return None,
        }
        if let Some((i, axis)) = option(words, "mirror") {
            words[i].text = format!("mirror={}", self.axis(&axis)?);
        }
        Some(())
    }
}

/// Who a line belongs to: its name for its parts, and what its colors stand for.
struct Owner<'n, 'a> {
    /// Nothing for the body.
    prefix: Option<&'a str>,
    own: Slots<'a>,
    defaults: Slots<'a>,
    blocks: Vec<Block<'n, 'a>>,
    /// The colors that its lines ended up with.
    used: RefCell<Vec<String>>,
}

impl<'a> Owner<'_, 'a> {
    fn name(&self, part: &str) -> String {
        match self.prefix {
            Some(prefix) => format!("{prefix}-{part}"),
            None => part.to_owned(),
        }
    }

    fn has(&self, part: &str) -> bool {
        let lines = self.blocks.iter().flat_map(|b| b.lines);
        lines
            .filter_map(|l| l.line.tokens.get(1))
            .any(|t| t.text == part)
    }

    /// A line of the layer on a body, as a figure's.
    fn line(&self, node: &Node<'a>, fit: &Fit, shared: &Slots) -> Made {
        let stands = |text: &str| {
            let color = slot(text, &self.own, &self.defaults, shared);
            let color = color.unwrap_or_else(|| text.to_owned());
            self.used.borrow_mut().push(color.clone());
            color
        };
        let mut words: Vec<Word> = node.line.tokens.iter().map(|&t| copy(t)).collect();
        if let Some(name) = words.get_mut(1).filter(|w| !w.text.is_empty()) {
            name.text = self.name(&name.text);
        }
        let art = words.get(2).is_some_and(|w| w.text == "art") && !node.children.is_empty();
        if words[0].text == "pixels" || art {
            let mut rows: Vec<Vec<Word>> = node
                .children
                .iter()
                .map(|row| row.line.tokens.iter().map(|&t| copy(t)).collect())
                .collect();
            let word = |key: &str| words.iter().find_map(|w| w.text.strip_prefix(key));
            // What is stiff keeps its pixels on every body.
            if art && word("stiff=").is_none() {
                let top = word("at=")
                    .and_then(|t| numbers(t, 2))
                    .map_or(0.0, |n| n[1]);
                fit.rows(&mut rows, top + node.children.len() as f64 / 2.0);
            }
            self.pixels(node, fit, &rows, &stands, &mut words);
            if art {
                self.art(fit, &stands, &mut words);
            }
            let children = rows.into_iter().map(|words| Made {
                words,
                children: Vec::new(),
            });
            return Made {
                words,
                children: children.collect(),
            };
        }
        let written = words.clone();
        if fit.part(&mut words).is_none() {
            words = written;
        }
        for w in words.iter_mut().skip(2) {
            let Some((key, value)) = w.text.split_once('=') else {
                continue;
            };
            let value = match key {
                "ramp" | "key" | "edge" | "outline" => stands(value),
                "belly" | "stripes" | "spots" => match value.split_once(',') {
                    Some((ramp, rest)) => format!("{},{rest}", stands(ramp)),
                    None => continue,
                },
                "in" if self.has(value) => self.name(value),
                _ => continue,
            };
            w.text = format!("{key}={value}");
        }
        Made {
            words,
            children: node.children.iter().map(plain).collect(),
        }
    }

    /// Pixels keep their size: their middle is put where it goes.
    fn pixels(
        &self,
        node: &Node<'a>,
        fit: &Fit,
        drawn: &[Vec<Word>],
        stands: &impl Fn(&str) -> String,
        words: &mut Vec<Word>,
    ) {
        let rows = || node.children.iter().map(|r| r.line.tokens[0].text);
        let count = |r: &str| r.chars().count();
        let wide = rows().map(count).max().unwrap_or(0) as f64;
        let half = (wide / 2.0, node.children.len() as f64 / 2.0);
        // How big they are on this body.
        let wide = drawn.iter().map(|r| count(&r[0].text)).max().unwrap_or(0) as f64;
        let size = (wide / 2.0, drawn.len() as f64 / 2.0);
        for w in words.iter_mut() {
            let at = w.text.strip_prefix("at=").and_then(|t| numbers(t, 2));
            if let Some(n) = at {
                let p = fit.shape.place(fit.region, (n[0] + half.0, n[1] + half.1));
                let place = |p: f64, half: f64| (p - half + 0.5).floor();
                w.text = format!("at={},{}", place(p.0, size.0), place(p.1, size.1));
                fit.reaches(p, size);
            }
        }
        // Those that the block says itself, which may be the item's colors.
        let mut said = Vec::new();
        for w in words.iter_mut() {
            let Some(pairs) = w.text.strip_prefix("keys=") else {
                continue;
            };
            let pairs = pairs.split(',').map(|pair| match pair.split_once(':') {
                Some((k, value)) => {
                    said.extend(k.chars());
                    format!("{k}:{}", stands(value))
                }
                None => pair.to_owned(),
            });
            w.text = format!("keys={}", pairs.collect::<Vec<_>>().join(","));
        }
        // The keys that stand for others.
        let mut keys: Vec<char> = rows().flat_map(str::chars).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.retain(|k| !said.contains(k));
        let swaps: Vec<String> = keys
            .into_iter()
            .filter_map(|k| {
                let text = k.to_string();
                let value = stands(&text);
                (value != text).then(|| format!("{k}:{value}"))
            })
            .collect();
        if swaps.is_empty() {
            return;
        }
        let swaps = swaps.join(",");
        match words.iter_mut().find(|w| w.text.starts_with("keys=")) {
            Some(w) => w.text = format!("{},{swaps}", w.text),
            None => words.push(Word {
                text: format!("keys={swaps}"),
                pos: node.line.first().pos,
            }),
        }
    }
}

impl Owner<'_, '_> {
    /// The other options of drawn rows. What is on a head goes with the neck, as one.
    fn art(&self, fit: &Fit, stands: &impl Fn(&str) -> String, words: &mut Vec<Word>) {
        let mut free = fit.region == Region::Head;
        // What covers the body hangs from the hips, and does not lean with it there.
        let mut hem = fit.region == Region::Torso;
        for w in words.iter_mut().skip(3) {
            let Some((key, value)) = w.text.split_once('=') else {
                continue;
            };
            let value = match key {
                "edge" | "outline" => stands(value),
                "in" if self.has(value) => self.name(value),
                "stiff" => {
                    (free, hem) = (false, false);
                    let Some(at) = fit.point(value) else { continue };
                    at
                }
                "hem" => {
                    hem = false;
                    let Some(y) = numbers(value, 1) else { continue };
                    write(fit.shape.place(fit.region, (MIDDLE, y[0])).1)
                }
                "drag" => {
                    (free, hem) = (false, false);
                    continue;
                }
                "mirror" => match fit.axis(value) {
                    Some(axis) => axis,
                    None => continue,
                },
                _ => continue,
            };
            w.text = format!("{key}={value}");
        }
        if hem {
            words.push(Word {
                text: format!("hem={}", write(fit.shape.hips())),
                pos: words[2].pos,
            });
        }
        if free {
            let neck = fit.shape.place(Region::Head, NECK);
            words.push(Word {
                text: format!("stiff={},{}", write(neck.0), write(neck.1)),
                pos: words[2].pos,
            });
        }
    }
}

fn plain(node: &Node) -> Made {
    Made {
        words: node.line.tokens.iter().map(|&t| copy(t)).collect(),
        children: node.children.iter().map(plain).collect(),
    }
}

/// `key=value` words from `from` on.
fn options<'a>(node: &Node<'a>, from: usize) -> Parsed<Slots<'a>> {
    let mut slots: Slots<'a> = Vec::new();
    for &t in node.line.tokens.iter().skip(from) {
        let Some((key, value)) = t.text.split_once('=').filter(|(k, _)| !k.is_empty()) else {
            return Err(t.error(
                ErrorCode::Syntax,
                format!("Expected `COLOR=RAMP`, not `{}`", t.text),
            ));
        };
        if slots.iter().any(|(k, _)| k.text == key) {
            return Err(t.error(ErrorCode::Syntax, format!("`{key}` is given twice")));
        }
        slots.push((
            Token { text: key, ..t },
            Token {
                text: value,
                pos: t.at(key.chars().count() + 1),
            },
        ));
    }
    Ok(slots)
}

/// An error at the first color that is neither a key, nor a ramp, nor another color.
fn no_ramp(slots: &Slots, shelf: &Shelf, known: impl Fn(&str) -> bool) -> Parsed<()> {
    for (_, value) in slots {
        let name = value.text.split('@').next().unwrap_or_default();
        if name.chars().count() > 1 && !shelf.ramps.contains(name) && !known(name) {
            let mut all: Vec<&str> = shelf.ramps.iter().copied().collect();
            all.sort_unstable();
            return Err(value.error(
                ErrorCode::UnknownName,
                format!(
                    "No palette has a ramp `{name}`; there are: {}",
                    all.join(", ")
                ),
            ));
        }
    }
    Ok(())
}

/// Takes the value of `key` from options.
fn take<'a>(slots: &mut Slots<'a>, key: &str) -> Option<Token<'a>> {
    let i = slots.iter().position(|(k, _)| k.text == key)?;
    Some(slots.remove(i).1)
}

/// The sides of a character, in the order their figures are made: the way it faces,
/// whether from behind, whether the other way round, and from where it is seen. Each
/// four go round.
const SIDES: [(&str, bool, bool, View); 8] = [
    ("se", false, false, View::Quarter),
    ("sw", false, true, View::Quarter),
    ("nw", true, true, View::Quarter),
    ("ne", true, false, View::Quarter),
    // Drawn only when they are asked for.
    ("s", false, false, View::Facing),
    ("w", false, true, View::Side),
    ("n", true, false, View::Away),
    ("e", false, false, View::Side),
];

/// What is drawn for them: from where, and whether from behind.
const VIEWS: [(View, bool); 5] = [
    (View::Quarter, false),
    (View::Quarter, true),
    (View::Facing, false),
    (View::Side, false),
    (View::Away, true),
];

/// The one of [`VIEWS`] that a side is.
fn seen_as(back: bool, of: View) -> usize {
    let view = VIEWS.iter().position(|v| *v == (of, back));
    view.unwrap_or(0)
}

/// Columns kept for the names that each animation of a character makes.
const NAMES: usize = 40;

/// Everything that the characters of all the files make, by the place of their name.
#[derive(Default)]
pub(super) struct Cast {
    pub made: HashMap<Position, Vec<Made>>,
    pub errors: Vec<Error>,
}

pub(super) fn expand(lexed: &[Vec<Node>], limits: &Limits) -> Cast {
    let mut cast = Cast::default();
    let mut shelf = Shelf {
        bodies: Vec::new(),
        items: Vec::new(),
        actions: Vec::new(),
        ramps: lexed
            .iter()
            .flatten()
            .filter(|n| n.keyword() == "palette")
            .flat_map(|n| &n.children)
            .filter(|l| l.keyword() == "ramp")
            .filter_map(|l| Some(l.line.tokens.get(1)?.text))
            .collect(),
    };
    // Those of the last files loaded come first, as they are imported by the others.
    let nodes = || lexed.iter().rev().flatten();
    for node in nodes() {
        let Some(name) = node.line.tokens.get(1) else {
            continue;
        };
        let known: Vec<Token> = match node.keyword() {
            "body" => shelf.bodies.iter().map(|b| b.name).collect(),
            "item" => shelf.items.iter().map(|n| n.line.tokens[1]).collect(),
            "action" => shelf.actions.iter().map(|n| n.line.tokens[1]).collect(),
            _ => continue,
        };
        if let Some(first) = known.iter().find(|k| k.text == name.text) {
            let what = match node.keyword() {
                "body" => "Body",
                "item" => "Item",
                _ => "Action",
            };
            cast.errors.push(duplicate(*name, what, first.pos));
            continue;
        }
        match node.keyword() {
            "body" => match body(node, &shelf, limits) {
                Ok(b) => shelf.bodies.push(b),
                Err(e) => cast.errors.push(e),
            },
            "item" => shelf.items.push(node),
            _ => shelf.actions.push(node),
        }
    }
    let mut weight = 0;
    for node in nodes().filter(|n| n.keyword() == "character") {
        match character(node, &shelf) {
            Ok(made) => {
                weight += made.iter().map(Made::weight).sum::<usize>();
                let first = node.line.first();
                if weight > limits.max_text_bytes.saturating_mul(16) {
                    cast.errors.push(first.error(
                        ErrorCode::LimitExceeded,
                        "The characters make more figures than the limit of text allows",
                    ));
                    break;
                }
                cast.made.insert(node.line.tokens[1].pos, made);
            }
            Err(e) => cast.errors.push(e),
        }
    }
    cast
}

/// `character NAME BODY [palette=] [outline=] [light=] [actions=A,B] [sides=se,sw] [COLOR=RAMP]...`,
/// with `wear ITEM [COLOR=RAMP]...` and layers of its own.
fn character<'a>(node: &Node<'a>, shelf: &Shelf<'_, 'a>) -> Parsed<Vec<Made>> {
    let tokens = &node.line.tokens;
    let name = *tokens
        .get(1)
        .ok_or_else(|| tokens[0].end_error("Expected a name for the character".into()))?;
    check_name(name)?;
    let of = *tokens
        .get(2)
        .filter(|t| !t.text.contains('='))
        .ok_or_else(|| {
            name.end_error("Expected the character's body, such as `character ada adult`".into())
        })?;
    let unknown = |t: Token, what: &str, names: Vec<&str>| {
        let known = match names.is_empty() {
            true => "there are none; `import spritebox:people` has some".to_owned(),
            false => format!("there are: {}", names.join(", ")),
        };
        t.error(
            ErrorCode::UnknownName,
            format!("No {what} `{}`; {known}", t.text),
        )
    };
    let body = shelf
        .bodies
        .iter()
        .find(|b| b.name.text == of.text)
        .ok_or_else(|| {
            let names = shelf.bodies.iter().map(|b| b.name.text).collect();
            unknown(of, "body", names)
        })?;
    let mut shared = options(node, 3)?;
    let actions = take(&mut shared, "actions");
    let sides = moving_sides(take(&mut shared, "sides"))?;
    // What every figure of it says.
    let mut common = Vec::new();
    for key in ["palette", "outline", "light", "lint"] {
        if let Some(t) = take(&mut shared, key) {
            common.push(Word {
                text: format!("{key}={}", t.text),
                pos: t.pos,
            });
        }
    }
    no_ramp(&shared, shelf, |_| false)?;
    let blocks = body
        .blocks
        .iter()
        .map(|n| block(n))
        .collect::<Parsed<_>>()?;
    let mut owners = vec![Owner {
        prefix: None,
        own: Vec::new(),
        defaults: Vec::new(),
        blocks,
        used: RefCell::default(),
    }];
    let mut own = Vec::new();
    for child in &node.children {
        let first = child.line.first();
        if first.text != "wear" {
            if !is_layer(first.text) {
                return Err(first.error(
                    ErrorCode::Syntax,
                    format!(
                        "Unknown character line `{}`; expected `wear`, or a layer such as `head`",
                        first.text
                    ),
                ));
            }
            own.push(block(child)?);
            continue;
        }
        let t = *child
            .line
            .tokens
            .get(1)
            .ok_or_else(|| first.end_error("Expected the item to wear".into()))?;
        let item = shelf
            .items
            .iter()
            .find(|n| n.line.tokens[1].text == t.text)
            .ok_or_else(|| {
                let names = shelf.items.iter().map(|n| n.line.tokens[1].text).collect();
                unknown(t, "item", names)
            })?;
        if owners.iter().any(|o| o.prefix == Some(t.text)) {
            return Err(t.error(
                ErrorCode::DuplicateName,
                format!("`{}` wears `{}` twice", name.text, t.text),
            ));
        }
        if let Some(under) = child.children.first() {
            return Err(under
                .line
                .first()
                .error(ErrorCode::Syntax, "Unexpected indented line under `wear`"));
        }
        let defaults = options(item, 2)?;
        let worn = options(child, 2)?;
        let known = |n: &str| defaults.iter().chain(&shared).any(|(k, _)| k.text == n);
        no_ramp(&worn, shelf, known)?;
        if let Some((k, _)) = worn
            .iter()
            .find(|(k, _)| !defaults.iter().any(|(d, _)| d.text == k.text))
        {
            let names: Vec<_> = defaults.iter().map(|(d, _)| d.text).collect();
            return Err(k.error(
                ErrorCode::UnknownName,
                format!(
                    "Item `{}` has no color `{}`; it has: {}",
                    t.text,
                    k.text,
                    if names.is_empty() {
                        "none".into()
                    } else {
                        names.join(", ")
                    }
                ),
            ));
        }
        owners.push(Owner {
            prefix: Some(t.text),
            own: worn,
            defaults,
            blocks: item.children.iter().map(block).collect::<Parsed<_>>()?,
            used: RefCell::default(),
        });
    }
    owners.push(Owner {
        prefix: Some("own"),
        own: Vec::new(),
        defaults: Vec::new(),
        blocks: own,
        used: RefCell::default(),
    });

    let chosen = chosen(actions, shelf, &unknown)?;
    // What it wears may reach out of the body's canvas, and so may what it does.
    let mut shape = body.shape;
    let (width, height) = (shape.size.0 as f64, shape.size.1 as f64);
    let (mut side, mut top) = (0.0f64, 0.0f64);
    let layers = owners
        .iter()
        .flat_map(|o| o.blocks.iter().map(move |b| (o, b)));
    for (owner, b) in layers {
        let fit = Fit {
            shape: &shape,
            region: b.region,
            reach: Cell::new((width, height, 0.0)),
        };
        // Cut to fit another part, a line reaches no further than that one.
        let marks = |l: &&Node| l.line.tokens.iter().any(|t| t.text.starts_with("in="));
        for line in b.lines.iter().filter(|l| !marks(l)) {
            owner.line(line, &fit, &shared);
        }
        let (left, up, right) = fit.reach.get();
        side = side.max(3.0 - left).max(right + 3.0 - width);
        top = top.max(3.0 - up);
    }
    // A color that nobody gave is said where the item is worn, not where it is written.
    let worn = node.children.iter().filter(|c| c.keyword() == "wear");
    let places = std::iter::once(of).chain(worn.map(|c| c.line.tokens[1]));
    for (owner, place) in owners.iter().zip(places) {
        for color in owner.used.borrow().iter() {
            let color = color.split('@').next().unwrap_or_default();
            let given = |(_, v): &(Token, Token)| v.text.split('@').next() == Some(color);
            if color.chars().count() > 1
                && !["auto", "none"].contains(&color)
                && !shelf.ramps.contains(color)
                && !shared.iter().chain(&owner.own).any(given)
            {
                return Err(place.error(
                    ErrorCode::UnknownName,
                    format!(
                        "`{}` takes the color `{color}`, and `{}` has none; add `{color}=` and a ramp or key to the character",
                        place.text, name.text
                    ),
                ));
            }
        }
    }
    let mut more = (0.0f64, 0.0f64);
    for t in chosen.iter().flat_map(|(_, n)| &n.line.tokens[2..]) {
        if let Some(text) = t.text.strip_prefix("room=") {
            let pos = t.at(5);
            let room = figure::point(Token { text, pos })?;
            more = (more.0.max(room.0), more.1.max(room.1));
        }
    }
    let grown = |n: f64| n.ceil().clamp(0.0, 512.0) as u32;
    shape.size.0 = shape
        .size
        .0
        .saturating_add(2 * grown(side.max(0.0) + more.0));
    shape.size.1 = shape.size.1.saturating_add(grown(top.max(0.0) + more.1));
    let body = Body {
        shape,
        name: body.name,
        blocks: Vec::new(),
    };

    let size = format!("{}x{}", body.shape.size.0, body.shape.size.1);
    let mut made = Vec::new();
    let spinning = |n: &Node| n.children.iter().any(|c| c.keyword() == "spin");
    // Who turns around is seen from everywhere, or from as many sides as it is asked for.
    let crossed = sides[4..].contains(&true);
    let cornered = sides[..4].contains(&true) || !crossed;
    let turns = chosen.iter().any(|(_, n)| spinning(n));
    let drawn = |i: usize| match i < 4 {
        true => cornered,
        false => sides[i] || (crossed && turns),
    };
    // The names of the parts seen from each view, with their layers, and their lines.
    let mut parts: [Vec<(usize, Region, String, bool)>; 5] = Default::default();
    let mut lines: [Vec<Made>; 5] = Default::default();
    for (view, (of, back)) in VIEWS.into_iter().enumerate() {
        let mut all = SIDES.iter().enumerate();
        if !all.any(|(i, s)| drawn(i) && seen_as(s.1, s.3) == view) {
            continue;
        }
        let shape = Shape {
            view: of,
            ..body.shape
        };
        let mut layers: Vec<usize> = (0..=LAYERS.len()).collect();
        if matches!(of, View::Facing | View::Away) {
            // One arm is as near as the other: both are over the torso.
            layers[1..8].rotate_left(2);
        }
        for layer in layers {
            for owner in &owners {
                let here = |b: &&Block| b.layer == layer;
                let own = owner.blocks.iter().filter(here);
                let own = own.clone().any(|b| b.seen == Seen::Only(of));
                let seen = owner.blocks.iter().filter(here).filter(|b| match b.seen {
                    Seen::Only(view) => view == of,
                    _ if own => false,
                    Seen::Both => true,
                    Seen::Front => !back,
                    Seen::Back => back,
                });
                for b in seen {
                    let fit = Fit {
                        shape: &shape,
                        region: b.region,
                        reach: Cell::default(),
                    };
                    for line in b.lines {
                        let line = owner.line(line, &fit, &shared);
                        if let Some(n) = line.words.get(1) {
                            let pixels = line.words[0].text == "pixels";
                            parts[view].push((layer, b.region, n.text.clone(), pixels));
                        }
                        lines[view].push(line);
                    }
                }
            }
        }
    }
    let word = |text: String, pos: Position| Word { text, pos };
    let built = of.pos;
    for (i, (side, back, mirror, of)) in SIDES.into_iter().enumerate() {
        if !drawn(i) {
            continue;
        }
        let mut words = vec![
            word("figure".into(), tokens[0].pos),
            word(format!("{}.{side}", name.text), name.at(i)),
            word(size.clone(), built),
        ];
        words.extend(common.iter().cloned());
        if mirror {
            words.push(word("mirror=yes".into(), name.pos));
        }
        made.push(Made {
            words,
            children: lines[seen_as(back, of)].clone(),
        });
    }
    let lint = common.iter().find(|w| w.text.starts_with("lint="));
    for (a, (action, node)) in chosen.into_iter().enumerate() {
        let frames = figure::frames(node) as i64;
        let spins = spinning(node);
        for (i, (side, back, _, of)) in SIDES.into_iter().enumerate() {
            let round = spins && if i < 4 { cornered } else { crossed };
            if !sides[i] && !round {
                continue;
            }
            let shape = Shape {
                view: of,
                ..body.shape
            };
            let pos = name.at(8 + (a * SIDES.len() + i) * NAMES);
            let mut words = vec![
                word("motion".into(), tokens[0].pos),
                word(format!("{}.{action}.{side}", name.text), pos),
                word(format!("{}.{side}", name.text), name.pos),
            ];
            let parts = &parts[seen_as(back, of)];
            for t in &node.line.tokens[2..] {
                words.extend(setting(*t, parts, &shape)?);
            }
            words.extend(lint.cloned());
            match of {
                View::Facing => words.push(word("view=front".into(), pos)),
                View::Away => words.push(word("view=back".into(), pos)),
                View::Side => words.push(word("view=side".into(), pos)),
                View::Quarter => {}
            }
            let mut children = Vec::new();
            let glow = shared.iter().find(|(k, _)| k.text == "trail").map(|s| s.1);
            for line in &node.children {
                let made = match line.keyword() {
                    "spin" => around(line, i, frames, &format!("{}.{action}", name.text))?,
                    "trail" => match glow {
                        Some(ramp) => swept(line, parts, &shape, ramp)?,
                        None => Vec::new(),
                    },
                    "behind" if !back => Vec::new(),
                    "behind" => beyond(line, parts)?,
                    _ => movement(line, parts, &shape)?,
                };
                children.extend(made);
            }
            made.push(Made { words, children });
        }
    }
    Ok(made)
}

/// `sides=se,sw`: those that its actions are drawn from, in the order of [`SIDES`].
fn moving_sides(t: Option<Token>) -> Parsed<[bool; 8]> {
    let Some(t) = t else {
        return Ok([true, true, true, true, false, false, false, false]);
    };
    if t.text == "all" {
        return Ok([true; 8]);
    }
    let mut seen = [false; 8];
    let mut start = 0;
    for text in t.text.split(',') {
        let one = Token {
            text,
            pos: t.at(start),
        };
        start += text.chars().count() + 1;
        let i = SIDES.iter().position(|s| s.0 == text).ok_or_else(|| {
            one.error(
                ErrorCode::Syntax,
                format!("Unknown side `{text}`; expected s, se, e, ne, n, nw, w, sw or all"),
            )
        })?;
        seen[i] = true;
    }
    Ok(seen)
}

/// The actions that a character does, with their names.
fn chosen<'n, 'a>(
    actions: Option<Token<'a>>,
    shelf: &Shelf<'n, 'a>,
    unknown: &impl Fn(Token, &str, Vec<&str>) -> Error,
) -> Parsed<Vec<(&'a str, &'n Node<'a>)>> {
    let mut start = 0;
    let mut chosen = Vec::new();
    match actions {
        // What everyone does.
        None => {
            for action in &shelf.actions {
                let t = action.line.tokens[1];
                if ["walk", "idle"].contains(&t.text) {
                    chosen.push((t.text, *action));
                }
            }
        }
        Some(list) if list.text == "none" => {}
        Some(list) => {
            for text in list.text.split(',') {
                let t = Token {
                    text,
                    pos: list.at(start),
                };
                start += text.chars().count() + 1;
                let action = shelf
                    .actions
                    .iter()
                    .find(|n| n.line.tokens[1].text == text)
                    .ok_or_else(|| {
                        let names = shelf.actions.iter().map(|n| n.line.tokens[1].text);
                        unknown(t, "action", names.collect())
                    })?;
                if chosen.iter().any(|(n, _)| *n == text) {
                    return Err(t.error(
                        ErrorCode::DuplicateName,
                        format!("Action `{text}` is given twice"),
                    ));
                }
                chosen.push((text, action));
            }
        }
    }
    Ok(chosen)
}

type Parts = [(usize, Region, String, bool)];

/// The parts, or blocks of pixels, that a joint carries.
fn carried(name: &str, parts: &Parts, pixels: bool) -> Option<Vec<String>> {
    let layers = joint(name)?.1;
    let of = |p: &&(usize, Region, String, bool)| {
        let layer = LAYERS.get(p.0).map_or("head", |l| l.0);
        let held = match name {
            // Hair that falls behind goes with the head.
            "head" => p.1 == Region::Head,
            "all" => true,
            _ => layers.contains(&layer),
        };
        held && p.3 == pixels
    };
    Some(parts.iter().filter(of).map(|p| p.2.clone()).collect())
}

/// Ticks, as long as the body takes over them; what is no number is left as it is.
fn paced(ticks: &str, shape: &Shape) -> String {
    match ticks.parse::<f64>() {
        Ok(n) if n >= 1.0 => format!("{}", (n * shape.pace.2).round().clamp(1.0, 3600.0)),
        _ => ticks.to_owned(),
    }
}

/// An option of an action, as a motion's.
fn setting(t: Token, parts: &Parts, shape: &Shape) -> Parsed<Option<Word>> {
    let text = match t.text.split_once('=') {
        Some(("feet", names)) => {
            let mut all = Vec::new();
            for name in names.split(',') {
                all.extend(carried(name, parts, false).ok_or_else(|| {
                    t.error(
                        ErrorCode::UnknownName,
                        format!("No joint `{name}`; feet are `near_shin,far_shin`"),
                    )
                })?);
            }
            if all.is_empty() {
                return Ok(None);
            }
            format!("feet={}", all.join(","))
        }
        Some(("room", _)) => return Ok(None),
        Some(("ticks", n)) => format!("ticks={}", paced(n, shape)),
        _ => t.text.to_owned(),
    };
    Ok(Some(Word { text, pos: t.pos }))
}

/// `spin FROM-TO [TURNS]`: the frames in which it is seen from its other sides, as it
/// turns around. Side `i` of [`SIDES`] goes on to the next.
fn around(node: &Node, i: usize, frames: i64, of: &str) -> Parsed<Vec<Made>> {
    let tokens = &node.line.tokens;
    let Some(&span) = tokens.get(1) else {
        return Err(tokens[0].end_error("Expected the frames, such as `spin 4-7`".into()));
    };
    let (from, to) = span.text.split_once('-').unwrap_or((span.text, span.text));
    let from = figure::whole_number(Token { text: from, ..span }, 1, frames)?;
    let to = figure::whole_number(Token { text: to, ..span }, from, frames)?;
    let turns = match tokens.get(2) {
        None => 1,
        Some(&t) => figure::whole_number(t, -4, 4)?,
    };
    if let Some(extra) = tokens.get(3) {
        return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
    }
    let word = |text: String| Word {
        text,
        pos: span.pos,
    };
    let count = to - from + 1;
    let line = |k: i64| {
        // To the nearest quarter of a turn.
        let quarters = (2 * (k + 1) * 4 * turns + count + 1).div_euclid(2 * (count + 1));
        // From a corner to a corner, or from a side to a side.
        let side = SIDES[i / 4 * 4 + (i as i64 + quarters).rem_euclid(4) as usize].0;
        let frame = from + k;
        Made {
            words: vec![
                word("use".into()),
                word(frame.to_string()),
                word(format!("{of}.{side}.{frame}")),
            ],
            children: Vec::new(),
        }
    };
    Ok((0..count).map(line).collect())
}

/// `trail held FROM-TO`: what the thing it holds, or a hand, leaves in the air.
fn swept(node: &Node, parts: &Parts, shape: &Shape, ramp: Token) -> Parsed<Vec<Made>> {
    let tokens = &node.line.tokens;
    let (Some(&of), Some(_)) = (tokens.get(1), tokens.get(2)) else {
        return Err(tokens[0].end_error("Expected `trail held FROM-TO`".into()));
    };
    let (at, region) = placed(of)?;
    let all = carried(of.text, parts, false).unwrap_or_default();
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let at = shape.place(region, at);
    let mut words: Vec<Word> = tokens.iter().map(|&t| copy(t)).collect();
    words[1].text = all.join(",");
    let mut say = |text: String, pos: Position| words.push(Word { text, pos });
    say(format!("ramp={}", ramp.text), ramp.pos);
    say(format!("at={},{}", write(at.0), write(at.1)), of.pos);
    Ok(vec![Made {
        words,
        children: Vec::new(),
    }])
}

/// Where a joint is, and the region of the body it is on.
fn placed(of: Token) -> Parsed<(Point, Region)> {
    let (at, _) = joint(of.text).ok_or_else(|| {
        let names: Vec<_> = JOINTS.iter().map(|j| j.0).collect();
        of.error(
            ErrorCode::UnknownName,
            format!(
                "No joint `{}`; expected {}, far_shin or all",
                of.text,
                names.join(", ")
            ),
        )
    })?;
    let region = LAYERS
        .iter()
        .find(|l| l.0 == of.text)
        .map_or(Region::Torso, |l| l.1);
    Ok((at, region))
}

/// `behind near_forearm torso 2-6`: what is in front of the body, seen from behind.
fn beyond(node: &Node, parts: &Parts) -> Parsed<Vec<Made>> {
    let tokens = &node.line.tokens;
    let (Some(&of), Some(&other)) = (tokens.get(1), tokens.get(2)) else {
        return Err(tokens[0].end_error(
            "Expected `behind JOINT OTHER [FROM-TO]`, such as `behind near_forearm torso 2-6`"
                .into(),
        ));
    };
    for t in [of, other] {
        placed(t)?;
        if t.text == "all" {
            return Err(t.error(
                ErrorCode::InvalidArgument,
                "Something is behind something else, not all of it",
            ));
        }
    }
    let all = carried(of.text, parts, false).unwrap_or_default();
    let first = parts.iter().find(|p| {
        !p.3 && LAYERS.get(p.0).is_some_and(|l| l.0 == other.text) && !all.contains(&p.2)
    });
    let (false, Some(first)) = (all.is_empty(), first) else {
        return Ok(Vec::new());
    };
    let mut words = vec![
        copy(tokens[0]),
        Word {
            text: all.join(","),
            pos: of.pos,
        },
        Word {
            text: first.2.clone(),
            pos: other.pos,
        },
    ];
    words.extend(tokens[3..].iter().map(|&t| copy(t)));
    Ok(vec![Made {
        words,
        children: Vec::new(),
    }])
}

/// A line of an action, as the lines of a motion.
fn movement(node: &Node, parts: &Parts, shape: &Shape) -> Parsed<Vec<Made>> {
    let tokens = &node.line.tokens;
    let first = tokens[0];
    let Some(&of) = tokens.get(1) else {
        return Err(first.end_error("Expected what moves, such as `near_arm`".into()));
    };
    let mut made = Vec::new();
    let mut line = |name: String, rest: Vec<Word>| {
        let mut words = vec![
            copy(first),
            Word {
                text: name,
                pos: of.pos,
            },
        ];
        words.extend(rest);
        made.push(Made {
            words,
            children: Vec::new(),
        });
    };
    let rest = || tokens[2..].iter().map(|&t| copy(t)).collect::<Vec<_>>();
    // `eyes` is every part or block that some item calls so.
    let named = |name: &str| -> Vec<String> {
        let own = |p: &&(usize, Region, String, bool)| {
            p.2 == name || p.2.split_once('-').is_some_and(|(_, n)| n == name)
        };
        parts.iter().filter(own).map(|p| p.2.clone()).collect()
    };
    match first.text {
        "swing" | "bend" | "turn" | "raise" => {
            let (at, region) = placed(of)?;
            let all = carried(of.text, parts, false).unwrap_or_default();
            if all.is_empty() {
                return Ok(made);
            }
            let at = shape.place(region, at);
            let mut rest = rest();
            // Poses are the same for all; steps are as long as the body takes them.
            let by = match region {
                _ if ["turn", "raise"].contains(&first.text) => 1.0,
                Region::NearLeg | Region::FarLeg => shape.pace.0,
                Region::NearArm | Region::FarArm => shape.pace.1,
                _ => 1.0,
            };
            if let Some(w) = rest.first_mut() {
                if let Some(n) = numbers(&w.text, 1) {
                    w.text = write(n[0] * by);
                }
            }
            rest.push(Word {
                text: format!("at={},{}", write(at.0), write(at.1)),
                pos: of.pos,
            });
            // Faces are pixels: they follow the head that turns under them.
            let mut all = all;
            all.extend(carried(of.text, parts, true).unwrap_or_default());
            line(all.join(","), rest);
        }
        // All of it goes by as many pixels, whatever the body.
        "move" | "stretch" if of.text == "all" => line("all".into(), rest()),
        "hold" => {
            let mut rest = rest();
            if let Some(w) = rest.first_mut() {
                w.text = paced(&w.text, shape);
            }
            line(of.text.to_owned(), rest);
        }
        "move" => {
            let mut all = named(of.text);
            if joint(of.text).is_some() {
                all = carried(of.text, parts, false).unwrap_or_default();
                all.extend(carried(of.text, parts, true).unwrap_or_default());
            }
            for name in all {
                line(name, rest());
            }
        }
        "hide" | "show" => {
            for name in named(of.text) {
                line(name, rest());
            }
        }
        other => {
            return Err(first.error(
                ErrorCode::Syntax,
                format!(
                    "Unknown action line `{other}`; expected `swing`, `bend`, `turn`, `raise`, `move`, `stretch`, `hide`, `show`, `behind`, `hold`, `spin` or `trail`"
                ),
            ));
        }
    }
    Ok(made)
}

impl<'a> Parser<'a, '_> {
    /// The parts of a body or an item, checked where they are written, worn or not.
    pub(super) fn template(&mut self, node: &Node<'a>) -> Parsed<()> {
        let what = node.keyword();
        let name = Header::new(node, what)?.name;
        if what == "action" {
            return Ok(());
        }
        if what == "item" {
            options(node, 2)?;
            if node.children.is_empty() {
                return Err(name.end_error(format!(
                    "Item `{}` needs layers under it, such as `head`",
                    name.text
                )));
            }
        }
        for child in &node.children {
            let first = child.line.first();
            // A body's proportions have no lines under them.
            if what == "body" && (child.children.is_empty() || !is_layer(first.text)) {
                continue;
            }
            block(child)?;
            for line in &child.children {
                let checked = match line.keyword() {
                    "part" => figure::part(line).map(|_| ()),
                    "pixels" => figure::pixels(line).map(|_| ()),
                    other => Err(line.line.first().error(
                        ErrorCode::Syntax,
                        format!("Unknown line `{other}` in a layer; expected `part` or `pixels`"),
                    )),
                };
                if let Err(e) = checked {
                    self.errors.push(e);
                }
            }
        }
        Ok(())
    }

    /// The figures and motions of a character.
    pub(super) fn character(&mut self, node: &Node<'a>) -> Parsed<()> {
        let Some(name) = node.line.tokens.get(1) else {
            return Ok(());
        };
        let cast = self.cast;
        // Without them, its error is said already.
        let Some(made) = cast.get(&name.pos) else {
            return Ok(());
        };
        self.characters.push(name.text.to_owned());
        for node in made {
            let done = match node.keyword() {
                "figure" => self.figure(node),
                _ => self.motion(node),
            };
            if let Err(e) = done {
                self.errors.push(e);
            }
        }
        Ok(())
    }
}
