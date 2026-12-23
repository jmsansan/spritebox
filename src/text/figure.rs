//! `figure NAME WxH`: a sprite built from parts with a material, shaded by one light.

use std::rc::Rc;

use super::effect;
use super::lex::{Node, Token};
use super::sprite::{Body, SpriteDef};
use super::track::{self, Track};
use super::{Header, Parsed, Parser, check_name, duplicate, size};
use crate::figure::{self, Art, Bend, Hung, Light, Outline, Paint, Part, Point, Shape, Skin};
use crate::fx::{Air, Look, Strip};
use crate::rig::Grid;
use crate::sprite::{EMPTY, Layer};
use crate::trace::Marks;
use crate::{ErrorCode, Palette, Sprite};

pub(crate) struct FigureDef<'a> {
    width: u32,
    height: u32,
    palette: Option<Token<'a>>,
    light: Light,
    outline: Option<Token<'a>>,
    parts: Vec<PartDef<'a>>,
    pixels: Vec<PixelsDef<'a>>,
    /// Seen the other way round, but lit from the same side.
    mirror: bool,
}

/// A figure that moves by itself, over and over.
pub(crate) struct Motion<'a> {
    pub figure: Rc<FigureDef<'a>>,
    frames: u32,
    bend: Bend,
    /// What turns, in order: later ones are carried by those before.
    swings: Vec<Swing>,
    /// Parts by place that stand: the lowest of them stays where the lowest was.
    feet: Vec<usize>,
    /// Seen the other way round, but lit from the same side.
    mirror: bool,
    /// Parts and blocks of pixels, or all of it, and how they go.
    moves: Vec<(Token<'a>, Going)>,
    /// How wide and tall it all is, from the ground up.
    stretch: Option<Track>,
    /// Where the figure stands: what it is stretched from.
    ground: f64,
    /// How far down what comes nearer goes, when it is seen from the front, or up from
    /// behind: what turns then goes to and fro, not to the sides.
    depth: Option<f64>,
    /// Whether it ends, instead of beginning again.
    once: bool,
    trails: Vec<Trail<'a>>,
    /// Parts and blocks of pixels, and the frames, from 1, that they are shown in.
    shows: Vec<(Token<'a>, bool, u32, u32)>,
    behind: Vec<Behind>,
}

/// Parts by place that are drawn before another, in some frames, from 1.
struct Behind {
    parts: Vec<usize>,
    of: usize,
    from: u32,
    to: u32,
}

enum Going {
    /// Each way, over and over, and how much later than the rest.
    Drift(Point, f64),
    Keyed(Track),
}

/// What a blade leaves behind in the air.
struct Trail<'a> {
    /// The part whose far end draws it.
    part: usize,
    /// Its inner end and its tip, at rest.
    blade: (Point, Point),
    from: u32,
    to: u32,
    /// Frames that it takes to wear off.
    fade: u32,
    ramp: Token<'a>,
    rim: Option<Token<'a>>,
    outline: Option<Token<'a>>,
}

/// A figure in the middle of a motion.
struct Moment {
    /// How much of the cycle has gone, in degrees.
    phase: f64,
    /// The frame, counted from 1, and what is between.
    frame: f64,
    turns: Vec<(Place, f64)>,
    /// What keeps the lowest foot on the ground.
    down: f64,
    /// How far all of it has gone, and how wide and tall it is.
    all: Point,
    stretch: Option<Point>,
}

/// A point, and how much nearer it is than where it was drawn.
type Place = (Point, f64);

struct Swing {
    /// Whether it goes nearer and farther where the figure is seen from, not across.
    deep: bool,
    /// Parts by place, turned together around where the first is held.
    parts: Vec<usize>,
    /// Blocks of pixels by place, which go with the parts, upright.
    pixels: Vec<usize>,
    degrees: f64,
    /// How much later than the rest, in degrees of the cycle.
    later: f64,
    kind: Turning,
    /// Where it is held, when it is not where the first part is.
    at: Option<Point>,
}

enum Turning {
    /// Both ways, over and over.
    Swing,
    /// Only one way, as a knee does.
    Bend,
    /// Held there: a pose.
    Still,
    /// From key to key.
    Keyed(Track),
}

impl Motion<'_> {
    /// What it is like at a frame, counted from 0, or between two.
    fn moment(&self, frame: f64) -> Moment {
        let count = self.frames as f64;
        let frame = if self.once {
            frame.clamp(0.0, count - 1.0)
        } else {
            frame
        };
        let phase = 360.0 * frame / count;
        // A cycle that is drawn late goes on from its end.
        let frame = 1.0 + frame - count * (frame / count).floor();
        let turns = self.turns(phase, frame);
        let lowest = |f: &dyn Fn(usize) -> f64| {
            let feet = self.feet.iter();
            feet.map(|&i| f(i)).fold(f64::MIN, f64::max)
        };
        let shape = |i: usize| &self.figure.parts[i].shape;
        let down = if self.feet.is_empty() {
            0.0
        } else {
            // What is nearer stands no lower for it.
            let now = |i: usize, down: f64| {
                let place = |q: Point| {
                    let p = self.turned(&turns, q, |s| s.parts.contains(&i)).0;
                    (p.0, p.1 + down)
                };
                shape(i).map(place).lowest()
            };
            let rest = lowest(&|i| shape(i).lowest());
            let down = rest - lowest(&|i| now(i, 0.0));
            // Drawn pixels go by whole ones: once more, for what was rounded away.
            down + rest - lowest(&|i| now(i, down))
        };
        Moment {
            down,
            all: self.gone("all", phase, frame),
            stretch: self.stretch.as_ref().map(|s| s.at(frame)),
            phase,
            frame,
            turns,
        }
    }

    /// How far a part or a block has gone from its place.
    fn gone(&self, name: &str, phase: f64, frame: f64) -> Point {
        let moves = self.moves.iter().filter(|m| m.0.text == name);
        moves.fold((0.0, 0.0), |sum, (_, going)| match going {
            Going::Drift(far, later) => {
                let part = crate::rig::sin_cos(phase - later).0;
                (sum.0 + far.0 * part, sum.1 + far.1 * part)
            }
            Going::Keyed(track) => {
                let far = track.at(frame);
                (sum.0 + far.0, sum.1 + far.1)
            }
        })
    }

    /// Where a point of a part is at a moment.
    fn place(&self, part: usize, by: Point, p: Point, now: &Moment) -> Point {
        let p = self.carried(part, &now.turns, p);
        let bend = Bend {
            phase: now.phase,
            ..self.bend
        };
        self.whole(bend.point((p.0 + by.0, p.1 + by.1 + now.down)), now)
    }

    /// Moved and stretched with all the rest.
    fn whole(&self, p: Point, now: &Moment) -> Point {
        let p = match now.stretch {
            Some((wide, tall)) => {
                let middle = self.figure.width as f64 / 2.0;
                (
                    middle + (p.0 - middle) * wide,
                    self.ground + (p.1 - self.ground) * tall,
                )
            }
            None => p,
        };
        (p.0 + now.all.0, p.1 + now.all.1)
    }

    /// The shape of a part in a frame, bent, and trailing when it is loose.
    fn shaped(&self, id: usize, now: &Moment) -> Shape {
        let part = &self.figure.parts[id];
        let by = |m: &Moment| self.gone(part.name.text, m.phase, m.frame);
        let gone = by(now);
        let still = |p: Point| self.place(id, gone, p, now);
        // What is painted on a loose part goes with it.
        let host = part.within.and_then(|t| {
            let parts = self.figure.parts[..id].iter();
            parts.rev().find(|q| q.name.text == t.text)
        });
        let (loose, hung) = match (part.drag, host) {
            (None, Some(host)) => (host.drag, host.shape.hung()),
            (own, _) => (own, part.shape.hung()),
        };
        let mut shape = match loose {
            None => part.shape.map(still),
            Some((lag, fall)) => {
                let frame = now.frame - 1.0;
                let late: Vec<(Moment, Point)> = (0..=2 * STEPS)
                    .map(|i| self.moment(frame - lag * i as f64 / STEPS as f64))
                    .map(|m| {
                        let gone = by(&m);
                        (m, gone)
                    })
                    .collect();
                part.shape.map(|p| self.trailing(id, p, &hung, &late, fall))
            }
        };
        if let (Shape::Ellipse { r, .. }, Some((wide, tall))) = (&mut shape, now.stretch) {
            *r = (r.0 * wide, r.1 * tall);
        }
        shape
    }

    /// Where a point of a loose part is: it goes where it would have been before, more
    /// so the farther from what holds it, a little past it, and as far from it as ever.
    fn trailing(
        &self,
        id: usize,
        p: Point,
        hung: &Hung,
        late: &[(Moment, Point)],
        fall: f64,
    ) -> Point {
        let (held, loose) = hung.point(p);
        let i = (loose * STEPS as f64 + 0.5).floor() as usize;
        let at = |i: usize, p: Point| self.place(id, late[i].1, p, &late[i].0);
        let top = at(0, held);
        let (was, before) = (at(i, p), at(2 * i, p));
        let past = |a: f64, b: f64| a + 0.35 * (a - b);
        let v = (past(was.0, before.0) - top.0, past(was.1, before.1) - top.1);
        // Left alone, it hangs as it was drawn.
        let fall = fall * loose;
        let v = (
            v.0 + (p.0 - held.0 - v.0) * fall,
            v.1 + (p.1 - held.1 - v.1) * fall,
        );
        let (long, now) = (figure::away(p, held), figure::away(v, (0.0, 0.0)));
        if now < 0.01 {
            return top;
        }
        // It lies on the ground instead of going through it.
        let floor = (self.ground - 1.5).max(top.1);
        (
            top.0 + v.0 / now * long,
            (top.1 + v.1 / now * long).min(floor),
        )
    }

    /// The turns of each swing at a moment: around where, and how far.
    fn turns(&self, phase: f64, frame: f64) -> Vec<(Place, f64)> {
        let mut turns: Vec<(Place, f64)> = Vec::new();
        for swing in &self.swings {
            let first = swing.parts[0];
            let pivot = || self.figure.parts[first].shape.pivot();
            let held = swing.at.unwrap_or_else(pivot);
            let held = self.turned(&turns, held, |s| s.parts.contains(&first));
            let wave = crate::rig::sin_cos(phase - swing.later).0;
            let angle = match &swing.kind {
                Turning::Swing => swing.degrees * wave,
                Turning::Bend => swing.degrees * wave.max(0.0),
                Turning::Still => swing.degrees,
                Turning::Keyed(track) => track.at(frame).0,
            };
            turns.push((held, angle));
        }
        turns
    }

    /// Where a point goes with the first `turns`, of the swings that carry it.
    fn turned(&self, turns: &[(Place, f64)], p: Point, with: impl Fn(&Swing) -> bool) -> Place {
        let swings = self.swings.iter().zip(turns).filter(|(s, _)| with(s));
        swings.fold((p, 0.0), |(p, near), (s, &((held, deep), angle))| {
            if !s.deep {
                return (figure::turn(p, held, angle), near);
            }
            // Seen from the front, what went to the right comes nearer.
            let (near, y) = figure::turn((near, p.1), (deep, held.1), angle);
            ((p.0, y), near)
        })
    }

    /// Where it is seen.
    fn seen(&self, (p, near): Place) -> Point {
        (p.0, p.1 + near * self.depth.unwrap_or(0.0))
    }

    /// A point of a part, after the first `turns`.
    fn carried(&self, part: usize, turns: &[(Place, f64)], p: Point) -> Point {
        self.seen(self.turned(turns, p, |s| s.parts.contains(&part)))
    }

    /// The middle of a block of pixels, after `turns`.
    fn carried_pixels(&self, block: usize, turns: &[(Place, f64)], p: Point) -> Point {
        self.seen(self.turned(turns, p, |s| s.pixels.contains(&block)))
    }
}

/// How finely the delay of a loose part is told apart along it.
const STEPS: usize = 8;

/// How many frames a motion has; 8 when it does not say, or not well.
pub(super) fn frames(node: &Node) -> usize {
    frames_up_to(node, MOST_FRAMES)
}

/// How far down a pixel nearer is, seen from the front and a little above.
const NEARER: f64 = 0.22;

/// The most frames of a motion or an effect.
pub(super) const MOST_FRAMES: usize = 32;

/// As [`frames`], for what may have more.
pub(super) fn frames_up_to(node: &Node, most: usize) -> usize {
    node.line
        .tokens
        .iter()
        .find_map(|t| t.text.strip_prefix("frames="))
        .and_then(|n| n.parse().ok())
        .filter(|n| (2..=most).contains(n))
        .unwrap_or(8)
}

pub(super) struct PartDef<'a> {
    name: Token<'a>,
    shape: Shape,
    mirror: Option<f64>,
    paint: PaintDef<'a>,
    skins: Vec<Skin>,
    /// The ramps that skins use, by name.
    ramps: Vec<Token<'a>>,
    rim: i32,
    edge: Option<Token<'a>>,
    tone: i32,
    flat: bool,
    outline: Option<Token<'a>>,
    shadow: bool,
    within: Option<Token<'a>>,
    /// Seen only in the frames of a motion that show it.
    hidden: bool,
    /// How many frames late its far end is, and how much it hangs, 0 to 1.
    drag: Option<(f64, f64)>,
}

enum PaintDef<'a> {
    Ramp(Token<'a>),
    Key(Token<'a>),
    /// Rows of keys, and those that stand for others.
    Drawn(Vec<Token<'a>>, Vec<(char, Token<'a>)>),
}

/// Hand-placed pixels, over every part.
pub(super) struct PixelsDef<'a> {
    name: Token<'a>,
    hidden: bool,
    at: (i64, i64),
    rows: Vec<Token<'a>>,
    /// Keys that stand for others in its rows.
    keys: Vec<(char, Token<'a>)>,
}

const SHAPES: &str =
    "`ellipse`, `capsule`, `rect`, `polygon`, `line`, `tube`, `blob`, `fin` or `art`";

/// A number of pixels, with up to two decimals.
pub(super) fn number(token: Token) -> Parsed<f64> {
    let digits = token.text.strip_prefix('-').unwrap_or(token.text);
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |t: &str, max: usize| {
        !t.is_empty() && t.len() <= max && t.bytes().all(|b| b.is_ascii_digit())
    };
    if !plain(whole, 5) || !plain(decimals, 2) {
        return Err(token.error(
            ErrorCode::Syntax,
            format!(
                "Expected a number of pixels such as `12` or `4.5`, not `{}`",
                token.text
            ),
        ));
    }
    token
        .text
        .parse()
        .map_err(|_| token.error(ErrorCode::Syntax, "Expected a number"))
}

/// `X,Y`.
pub(super) fn point(token: Token) -> Parsed<Point> {
    let (x, y) = token.text.split_once(',').ok_or_else(|| {
        token.error(
            ErrorCode::Syntax,
            format!("Expected `X,Y`, not `{}`", token.text),
        )
    })?;
    let y = Token {
        text: y,
        pos: token.at(x.chars().count() + 1),
    };
    Ok((number(Token { text: x, ..token })?, number(y)?))
}

/// `R`, or `A,B`; each more than zero.
pub(super) fn radii(token: Token) -> Parsed<Point> {
    let r = if token.text.contains(',') {
        point(token)?
    } else {
        let r = number(token)?;
        (r, r)
    };
    if r.0 <= 0.0 || r.1 <= 0.0 {
        return Err(token.error(ErrorCode::InvalidArgument, "A radius must be more than 0"));
    }
    Ok(r)
}

pub(super) fn whole(token: Token) -> Parsed<(i64, i64)> {
    let p = point(token)?;
    if p.0.fract() != 0.0 || p.1.fract() != 0.0 {
        return Err(token.error(
            ErrorCode::InvalidArgument,
            format!("Expected whole pixels, not `{}`", token.text),
        ));
    }
    Ok((p.0 as i64, p.1 as i64))
}

pub(super) fn whole_number(token: Token, least: i64, most: i64) -> Parsed<i64> {
    let n = token.text.parse::<i64>().ok();
    n.filter(|n| (least..=most).contains(n)).ok_or_else(|| {
        token.error(
            ErrorCode::InvalidArgument,
            format!("Expected {least} to {most}, not `{}`", token.text),
        )
    })
}

pub(super) fn yes_no(token: Token) -> Parsed<bool> {
    match token.text {
        "yes" => Ok(true),
        "no" => Ok(false),
        other => Err(token.error(
            ErrorCode::Syntax,
            format!("Expected `yes` or `no`, not `{other}`"),
        )),
    }
}

impl<'a> Parser<'a, '_> {
    pub(super) fn figure(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "figure")?;
        let name = header.name;
        let size_token = *header.args.first().ok_or_else(|| {
            name.end_error("Expected the figure's size, such as `32x40`".to_owned())
        })?;
        if let Some(extra) = header.args.get(1) {
            return Err(extra.error(
                ErrorCode::Syntax,
                format!("Unexpected `{}` after the figure's size", extra.text),
            ));
        }
        let (width, height) = size(size_token, self.limits.max_sprite_side)?;
        let palette = header.option("palette");
        if let Some(palette) = palette {
            check_name(palette)?;
        }
        let light = match header.option("light") {
            None => Light::NAMES[0].1,
            Some(t) => Light::NAMES
                .iter()
                .find(|(n, _)| *n == t.text)
                .map(|&(_, l)| l)
                .ok_or_else(|| {
                    let names: Vec<_> = Light::NAMES.iter().map(|(n, _)| *n).collect();
                    t.error(
                        ErrorCode::InvalidArgument,
                        format!("Unknown light `{}`; expected {}", t.text, names.join(", ")),
                    )
                })?,
        };
        let outline = header.option("outline");
        let mirror = header.option("mirror").map(yes_no).transpose()?;
        let lint = header.option("lint");
        header.finish(
            "figure",
            "`palette=`, `light=`, `outline=`, `mirror=` or `lint=`",
        )?;
        self.lint_option(crate::lint::Kind::Sprite, name, lint)?;

        let mut def = FigureDef {
            width,
            height,
            palette,
            light,
            outline,
            parts: Vec::new(),
            pixels: Vec::new(),
            mirror: mirror.unwrap_or(false),
        };
        // Every line is checked, so that all its errors are reported at once.
        let mut ok = true;
        let mut names: Vec<Token> = Vec::new();
        for child in &node.children {
            let keyword = child.line.first();
            let result = match keyword.text {
                "part" => part(child).map(|p| {
                    names.push(p.name);
                    def.parts.push(p);
                }),
                "pixels" => pixels(child).map(|(name, p)| {
                    names.push(name);
                    def.pixels.push(p);
                }),
                other => Err(keyword.error(
                    ErrorCode::Syntax,
                    format!("Unknown figure line `{other}`; expected `part` or `pixels`"),
                )),
            };
            if let Err(e) = result {
                self.errors.push(e);
                ok = false;
            }
        }
        for (i, n) in names.iter().enumerate() {
            if let Some(first) = names[..i].iter().find(|f| f.text == n.text) {
                self.errors.push(duplicate(*n, "Part", first.pos));
                ok = false;
            }
        }
        if node.children.is_empty() {
            return Err(name.end_error(format!(
                "Figure `{}` needs `part` lines under it",
                name.text
            )));
        }
        // Kept without its bad lines, so that its uses are not reported as unknown.
        self.sprites.push(SpriteDef {
            name,
            slice: None,
            body: Body::Figure(Rc::new(def), ok),
        });
        Ok(())
    }

    /// `motion NAME FIGURE [frames=N] [ticks=N] [rise=FAR,LENGTH,HELD] [sway=...]
    /// [bob=FAR]`, with `swing PART DEGREES [LATER]`, `hide` and `show PART FROM-TO`.
    pub(super) fn motion(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "motion")?;
        let name = header.name;
        let of = *header
            .args
            .first()
            .ok_or_else(|| name.end_error("Expected the figure that moves".to_owned()))?;
        let once = header.args.get(1).is_some_and(|t| t.text == "once");
        if let Some(extra) = header.args.get(1 + usize::from(once)) {
            return Err(extra.error(
                ErrorCode::Syntax,
                format!("Unexpected `{}`; expected `once` or options", extra.text),
            ));
        }
        let figure = self
            .sprites
            .iter()
            .find(|s| s.name.text == of.text)
            .and_then(|s| match &s.body {
                Body::Figure(f, _) => Some(f.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                of.error(
                    ErrorCode::UnknownName,
                    format!("No figure `{}` is written before this", of.text),
                )
            })?;
        let count = match header.option("frames") {
            None => 8,
            Some(t) => whole_number(t, 2, MOST_FRAMES as i64)? as u32,
        };
        let ticks = match header.option("ticks") {
            None => 6,
            Some(t) => whole_number(t, 1, 3600)? as u32,
        };
        let mut wave = |option: &str| -> Parsed<Option<(f64, f64, f64)>> {
            let Some(t) = header.option(option) else {
                return Ok(None);
            };
            let mut start = 0;
            let mut numbers = Vec::new();
            for text in t.text.split(',') {
                numbers.push(number(Token {
                    text,
                    pos: t.at(start),
                })?);
                start += text.chars().count() + 1;
            }
            match numbers[..] {
                [far, length, held] if length.abs() >= 1.0 => Ok(Some((far, length, held))),
                _ => Err(t.error(
                    ErrorCode::Syntax,
                    format!("Expected `{option}=FAR,LENGTH,HELD`, such as `{option}=3,60,50`"),
                )),
            }
        };
        let (rise, sway) = (wave("rise")?, wave("sway")?);
        let bob = match header.option("bob") {
            None => (0.0, 1.0),
            Some(t) if t.text.contains(',') => point(t)?,
            Some(t) => (number(t)?, 1.0),
        };
        let feet = header.option("feet");
        let mirror = header.option("mirror").map(yes_no).transpose()?;
        let depth = match header.option("view") {
            None => None,
            Some(t) if t.text == "side" => Some(0.0),
            Some(t) if t.text == "front" => Some(NEARER),
            Some(t) if t.text == "back" => Some(-NEARER),
            Some(t) => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    format!("Expected `front`, `back` or `side`, not `{}`", t.text),
                ));
            }
        };
        if let Some(extra) = node.children.get(256) {
            return Err(extra
                .line
                .first()
                .error(ErrorCode::LimitExceeded, "More than 256 lines in a motion"));
        }
        let lint = header.option("lint");
        header.finish(
            "motion",
            "`frames=`, `ticks=`, `rise=`, `sway=`, `bob=`, `feet=`, `mirror=`, `view=` or `lint=`",
        )?;
        self.lint_option(crate::lint::Kind::Animation, name, lint)?;
        let group = |t: Token<'a>| -> Parsed<Vec<usize>> {
            t.text
                .split(',')
                .map(|one| {
                    let place = figure.parts.iter().position(|p| p.name.text == one);
                    place.ok_or_else(|| {
                        t.error(
                            ErrorCode::UnknownName,
                            format!("Figure `{}` has no part `{one}`", of.text),
                        )
                    })
                })
                .collect()
        };
        let feet = feet.map_or(Ok(Vec::new()), group)?;
        let (mut swings, mut moves, mut shows) = (Vec::new(), Vec::new(), Vec::new());
        let (mut stretch, mut trails, mut behind) = (None, Vec::new(), Vec::new());
        // The ticks of each frame, and the sprites shown instead of some.
        let mut times = vec![ticks; count as usize];
        let mut others: Vec<Option<Token<'a>>> = vec![None; count as usize];
        for child in &node.children {
            let tokens = &child.line.tokens;
            let first = tokens[0];
            let (Some(&part), Some(&value)) = (tokens.get(1), tokens.get(2)) else {
                return Err(first.error(
                    ErrorCode::Syntax,
                    "Expected `swing PART DEGREES [LATER]`, `turn PART FRAME:DEGREES ...`, `move PART X,Y [LATER]`, `hide PART FROM-TO`, `show PART FROM-TO`, `behind PART OTHER [FROM-TO]`, `hold FRAMES TICKS`, `stretch all FRAME:WIDE,TALL ...` or `trail PART FROM-TO ramp=NAME`",
                ));
            };
            let span = |t: Token<'a>| -> Parsed<(u32, u32)> {
                let (from, to) = t.text.split_once('-').unwrap_or((t.text, t.text));
                let from = whole_number(Token { text: from, ..t }, 1, count as i64)?;
                let to = whole_number(Token { text: to, ..t }, from, count as i64)?;
                Ok((from as u32, to as u32))
            };
            let known = figure.parts.iter().any(|p| p.name.text == part.text)
                || figure.pixels.iter().any(|p| p.name.text == part.text);
            let unknown = || {
                part.error(
                    ErrorCode::UnknownName,
                    format!("Figure `{}` has no part `{}`", of.text, part.text),
                )
            };
            match first.text {
                "swing" | "bend" | "turn" | "raise" => {
                    let mut more = tokens[3..].to_vec();
                    let at = more.iter().position(|t| t.text.starts_with("at="));
                    let at = at.map(|i| {
                        let t = more.remove(i);
                        point(Token {
                            text: &t.text[3..],
                            pos: t.at(3),
                        })
                    });
                    let keyed = ["turn", "raise"].contains(&first.text) && track::is_key(&value);
                    let kind = match first.text {
                        _ if keyed => {
                            let keys: Vec<Token> =
                                std::iter::once(value).chain(more.drain(..)).collect();
                            Turning::Keyed(Track::parse(&keys, false, count)?)
                        }
                        "swing" => Turning::Swing,
                        "bend" => Turning::Bend,
                        _ => Turning::Still,
                    };
                    let most = usize::from(matches!(kind, Turning::Swing | Turning::Bend));
                    if let Some(extra) = more.get(most) {
                        return Err(
                            extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text))
                        );
                    }
                    let later = more.first().map_or(Ok(0.0), |&t| number(t))?;
                    // Blocks of pixels may be named after the parts.
                    let block = |name: &str| figure.pixels.iter().position(|p| p.name.text == name);
                    let names = || part.text.split(',');
                    let mut parts = Vec::new();
                    for (i, name) in names().enumerate() {
                        if i == 0 || block(name).is_none() {
                            parts.extend(group(Token { text: name, ..part })?);
                        }
                    }
                    // What turns as it walks goes to and fro; what is raised, to a side.
                    let raised = first.text == "raise";
                    swings.push(Swing {
                        deep: depth.is_some_and(|d| (d == 0.0) == raised),
                        parts,
                        pixels: names().skip(1).filter_map(block).collect(),
                        degrees: if keyed { 0.0 } else { number(value)? },
                        later,
                        kind,
                        at: at.transpose()?,
                    });
                }
                "move" if (known || part.text == "all") && track::is_key(&value) => {
                    let track = Track::parse(&tokens[2..], true, count)?;
                    moves.push((part, Going::Keyed(track)));
                }
                "move" if known || part.text == "all" => {
                    let later = tokens.get(3).map_or(Ok(0.0), |&t| number(t))?;
                    moves.push((part, Going::Drift(point(value)?, later)));
                }
                "stretch" if part.text == "all" && track::is_key(&value) => {
                    if stretch.is_some() {
                        return Err(first.error(ErrorCode::Syntax, "`stretch` is given twice"));
                    }
                    let track = Track::parse(&tokens[2..], true, count)?;
                    let fits = |v: f64| (0.1..=8.0).contains(&v);
                    if let Some(i) = track.values().position(|v| !fits(v.0) || !fits(v.1)) {
                        return Err(tokens[2 + i].error(
                            ErrorCode::InvalidArgument,
                            "A figure is stretched 0.1 to 8 times its size",
                        ));
                    }
                    stretch = Some(track);
                }
                "stretch" => {
                    return Err(part.error(
                        ErrorCode::Syntax,
                        "Expected `stretch all FRAME:WIDE,TALL ...`, such as `stretch all 1:1,1 3:1.2,0.8 5:1,1`",
                    ));
                }
                "behind" => {
                    let parts = group(part)?;
                    let of = group(value)?;
                    if of.len() != 1 || parts.contains(&of[0]) {
                        return Err(value.error(
                            ErrorCode::InvalidArgument,
                            "Expected one other part, such as `behind hand body 2-6`",
                        ));
                    }
                    if let Some(extra) = tokens.get(4) {
                        return Err(
                            extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text))
                        );
                    }
                    let (from, to) = tokens.get(3).map_or(Ok((1, count)), |&t| span(t))?;
                    behind.push(Behind {
                        parts,
                        of: of[0],
                        from,
                        to,
                    });
                }
                "hold" => {
                    let (from, to) = span(part)?;
                    let ticks = whole_number(value, 1, 3600)? as u32;
                    times[from as usize - 1..to as usize].fill(ticks);
                }
                "use" => {
                    let (from, to) = span(part)?;
                    super::check_sprite_name(value)?;
                    others[from as usize - 1..to as usize].fill(Some(value));
                }
                "trail" => {
                    let (from, to) = span(value)?;
                    // Its options, without the parts, which are no name.
                    let mut line = child.line.clone();
                    line.tokens.splice(1..3, [first]);
                    let children = Vec::new();
                    let mut words = Header::new(&Node { line, children }, "trail")?;
                    let ramp = words
                        .option("ramp")
                        .ok_or_else(|| value.end_error("A trail needs `ramp=NAME`".to_owned()))?;
                    let (rim, outline) = (words.option("rim"), words.option("outline"));
                    let fade = words.option("fade");
                    let fade = fade.map_or(Ok(3), |t| whole_number(t, 0, 32))? as u32;
                    let at = words.option("at").map(point).transpose()?;
                    words.finish("trail", "`ramp=`, `rim=`, `outline=`, `fade=` or `at=`")?;
                    // Of all the parts, the point farthest from where it is held.
                    let parts = group(part)?;
                    let held = at.unwrap_or_else(|| figure.parts[parts[0]].shape.pivot());
                    let mut best = (parts[0], held);
                    for &i in &parts {
                        for p in figure.parts[i].shape.points() {
                            if figure::away(p, held) > figure::away(best.1, held) {
                                best = (i, p);
                            }
                        }
                    }
                    trails.push(Trail {
                        part: best.0,
                        blade: (figure::lerp(held, best.1, 0.4), best.1),
                        from,
                        to,
                        fade,
                        ramp,
                        rim,
                        outline,
                    });
                }
                "hide" | "show" if known => {
                    let (from, to) = value
                        .text
                        .split_once('-')
                        .unwrap_or((value.text, value.text));
                    let from = whole_number(
                        Token {
                            text: from,
                            ..value
                        },
                        1,
                        count as i64,
                    )?;
                    let to = whole_number(Token { text: to, ..value }, from, count as i64)?;
                    shows.push((part, first.text == "show", from as u32, to as u32));
                }
                "move" | "hide" | "show" => return Err(unknown()),
                other => {
                    return Err(first.error(
                        ErrorCode::Syntax,
                        format!(
                            "Unknown motion line `{other}`; expected `swing`, `bend`, `turn`, `raise`, `move`, `stretch`, `hide`, `show`, `behind`, `hold`, `use` or `trail`"
                        ),
                    ));
                }
            }
        }
        if feet.is_empty() && (rise.is_some() || sway.is_some() || bob.0 != 0.0) {
            self.floats.push(name.text.to_owned());
        }
        let size = (figure.width as f64, figure.height as f64);
        let ground = match feet.is_empty() {
            true => (0..figure.parts.len()).collect(),
            false => feet.clone(),
        };
        let ground = ground.into_iter().map(|i| figure.parts[i].shape.lowest());
        let ground = ground.fold(f64::MIN, f64::max).max(0.0);
        let motion = Rc::new(Motion {
            depth,
            stretch,
            ground,
            once,
            trails,
            figure,
            frames: count,
            bend: Bend {
                rise,
                sway,
                bob: bob.0,
                times: bob.1,
                phase: 0.0,
                size,
            },
            swings,
            feet,
            mirror: mirror.unwrap_or(false),
            moves,
            shows,
            behind,
        });
        let mut names = Vec::new();
        for i in 0..count {
            let made = self.generated(Token {
                text: name.text,
                pos: name.at(i as usize),
            })?;
            names.push(made);
            self.sprites.push(SpriteDef {
                name: made,
                slice: None,
                body: Body::Moved(motion.clone(), i),
            });
        }
        for (name, other) in names.iter_mut().zip(others) {
            *name = other.unwrap_or(*name);
        }
        self.generated_animation(name, &names, &times, !once);
        Ok(())
    }

    pub(super) fn figure_sprite(
        &mut self,
        name: Token,
        def: &FigureDef,
        motion: Option<(&Motion, u32)>,
        palettes: &[Palette],
    ) -> Option<(Sprite, usize)> {
        let palette = self.sprite_palette(name, def.palette, palettes)?;
        let mut errors = Vec::new();
        let key = |t: Token| effect::key_of(palette, t);
        let outline = |t: Token| match t.text {
            "auto" => Ok(Outline::Auto),
            "none" => Ok(Outline::None),
            _ => key(t).map(Outline::Key),
        };
        let all = match def.outline.map(outline).transpose() {
            Ok(o) => o.unwrap_or(Outline::Auto),
            Err(e) => {
                errors.push(e);
                Outline::Auto
            }
        };
        let now = motion.map(|(m, i)| m.moment(i as f64));
        let now = motion.map(|m| m.0).zip(now);
        // The last line about a frame decides; without one, what the figure says.
        let shown = |name: Token, hidden: bool| {
            let line = motion.and_then(|(m, i)| {
                let on = |s: &&(Token, bool, u32, u32)| {
                    s.0.text == name.text && (s.2..=s.3).contains(&(i + 1))
                };
                m.shows.iter().rev().find(on).map(|s| s.1)
            });
            line.unwrap_or(!hidden)
        };
        let mirror = motion.is_some_and(|(m, _)| m.mirror) != def.mirror;
        let middle = def.width as f64 / 2.0;
        let mut parts: Vec<Part> = Vec::new();
        let mut work = 0u64;
        for (id, p) in def.parts.iter().enumerate() {
            let make = || -> Parsed<Part> {
                let ramp = |t: Token| effect::ramp_of(palette, t);
                let paint = match &p.paint {
                    PaintDef::Key(t) => Paint::Key(key(*t)?),
                    PaintDef::Ramp(t) => Paint::Ramp(ramp(*t)?),
                    PaintDef::Drawn(rows, keys) => {
                        let mut drawn: Vec<(char, Option<char>)> = Vec::new();
                        for row in rows {
                            for (dx, k) in row.text.chars().enumerate() {
                                if drawn.iter().any(|d| d.0 == k) {
                                    continue;
                                }
                                let to = match keys.iter().find(|s| s.0 == k) {
                                    Some(&(_, t)) => key(t)?,
                                    None => k,
                                };
                                let color = palette.color(to).ok_or_else(|| {
                                    crate::Error::at(
                                        row.at(dx),
                                        ErrorCode::UnknownName,
                                        format!("Key `{to}` is not in palette `{}`", palette.name),
                                    )
                                })?;
                                drawn.push((k, (color.a > 0).then_some(to)));
                            }
                        }
                        Paint::Drawn(drawn)
                    }
                };
                let ramps = p.ramps.iter().map(|&t| ramp(t)).collect::<Parsed<_>>()?;
                let edge = match p.edge {
                    None => Outline::None,
                    Some(t) => outline(t)?,
                };
                let within = match p.within {
                    None => None,
                    Some(t) => Some(
                        def.parts[..id]
                            .iter()
                            .position(|q| q.name.text == t.text)
                            .ok_or_else(|| {
                                t.error(
                                    ErrorCode::UnknownName,
                                    format!("No part `{}` is written before this one", t.text),
                                )
                            })?,
                    ),
                };
                let shape = match &now {
                    Some((m, now)) => m.shaped(id, now),
                    None => p.shape.clone(),
                };
                Ok(Part {
                    shape,
                    skins: p.skins.clone(),
                    ramps,
                    rim: p.rim,
                    edge,
                    tone: p.tone,
                    flat: p.flat,
                    outline: p.outline.map(outline).transpose()?.unwrap_or(match paint {
                        Paint::Drawn(_) => Outline::None,
                        _ => all,
                    }),
                    // Markings painted on a part lie on it, and cast nothing.
                    shadow: p.shadow && within.is_none(),
                    within,
                    id,
                    paint,
                })
            };
            match make() {
                Ok(_) if !shown(p.name, p.hidden) => {}
                Ok(part) => {
                    let loose = |q: &PartDef| q.drag.is_some();
                    if p.within.is_some() || loose(p) {
                        // Told again for each of the moments that it trails behind.
                        let turns = motion.map_or(0, |(m, _)| (m.swings.len() + 1) as u64);
                        work += 2 * turns * turns * STEPS as u64;
                    }
                    work += part.shape.cost(def.width, def.height)
                        * if p.mirror.is_some() { 2 } else { 1 };
                    let seen = |shape: Shape| {
                        if mirror {
                            shape.mirrored(middle)
                        } else {
                            shape
                        }
                    };
                    if let Some(axis) = p.mirror {
                        parts.push(Part {
                            shape: seen(part.shape.mirrored(axis)),
                            ..part.clone()
                        });
                    }
                    parts.push(Part {
                        shape: seen(part.shape.clone()),
                        ..part
                    });
                }
                Err(e) => errors.push(e),
            }
        }
        for b in motion.iter().flat_map(|(m, i)| {
            let now = i + 1;
            m.behind
                .iter()
                .filter(move |b| (b.from..=b.to).contains(&now))
        }) {
            let (back, mut rest): (Vec<Part>, Vec<Part>) =
                parts.into_iter().partition(|p| b.parts.contains(&p.id));
            // What is hidden has nothing behind it.
            let at = rest.iter().position(|p| p.id >= b.of);
            let at = at.unwrap_or(rest.len());
            rest.splice(at..at, back);
            parts = rest;
        }
        let (width, height) = (def.width as usize, def.height as usize);
        let mut top = vec![EMPTY; width * height];
        let mut top_marks = vec![0; if self.trail.on { top.len() } else { 0 }];
        for (id, block) in def.pixels.iter().enumerate() {
            if !shown(block.name, block.hidden) {
                continue;
            }
            let pen = self.trail.mark(block.name.pos, 0);
            let mut stands = Vec::new();
            for &(k, t) in &block.keys {
                match key(t) {
                    Ok(to) => stands.push((k, to)),
                    Err(e) => errors.push(e),
                }
            }
            let mut at = (block.at.0 as f64 + 0.5, block.at.1 as f64 + 0.5);
            if let Some((m, now)) = &now {
                let by = m.gone(block.name.text, now.phase, now.frame);
                let from = (
                    by.0 + block.at.0 as f64,
                    by.1 + block.at.1 as f64 + now.down,
                );
                let wide = block.rows.iter().map(|r| r.text.chars().count()).max();
                let half = (
                    wide.unwrap_or(0) as f64 / 2.0,
                    block.rows.len() as f64 / 2.0,
                );
                let middle = (block.at.0 as f64 + half.0, block.at.1 as f64 + half.1);
                let to = m.carried_pixels(id, &now.turns, middle);
                at = (from.0 + to.0 - middle.0, from.1 + to.1 - middle.1);
                let bend = Bend {
                    phase: now.phase,
                    ..m.bend
                };
                at = bend.point((at.0 + 0.5, at.1 + 0.5));
                // It keeps its size: only its middle is stretched away.
                let half = (half.0 - 0.5, half.1 - 0.5);
                let to = m.whole((at.0 + half.0, at.1 + half.1), now);
                at = (to.0 - half.0, to.1 - half.1);
            }
            let at = (at.0.floor() as i64, at.1.floor() as i64);
            for (dy, row) in block.rows.iter().enumerate() {
                for (dx, k) in row.text.chars().enumerate() {
                    let k = stands.iter().find(|s| s.0 == k).map_or(k, |s| s.1);
                    let Some(color) = palette.color(k) else {
                        errors.push(crate::Error::at(
                            row.at(dx),
                            ErrorCode::UnknownName,
                            format!("Key `{k}` is not in palette `{}`", palette.name),
                        ));
                        break;
                    };
                    let (x, y) = (at.0 + dx as i64, at.1 + dy as i64);
                    let x = if mirror { width as i64 - 1 - x } else { x };
                    let (x, y) = (x, y);
                    if color.a > 0
                        && (0..width as i64).contains(&x)
                        && (0..height as i64).contains(&y)
                    {
                        let i = y as usize * width + x as usize;
                        top[i] = k;
                        if let Some(m) = top_marks.get_mut(i) {
                            *m = pen;
                        }
                    }
                }
            }
        }
        if !self.charge(name, work) {
            return None;
        }
        if !errors.is_empty() {
            self.errors.extend(errors);
            return None;
        }
        // A ramp is used whole, though a small part may show only some of its keys.
        for part in &parts {
            if let Paint::Ramp(ramp) = &part.paint {
                for &k in ramp.iter().chain(part.ramps.iter().flatten()) {
                    self.palette_uses.insert((palette.name.clone(), k));
                }
            }
        }
        let drawn = figure::draw(&parts, def.width, def.height, def.light, |k| {
            palette.color(k).is_none_or(|c| c.a == 0)
        });
        let mut marks = Vec::new();
        if self.trail.on {
            let places = def.parts.iter().map(|p| p.name.pos);
            let pens: Vec<u32> = places.map(|p| self.trail.mark(p, 0)).collect();
            let pen = |cell: &Option<(char, usize)>| cell.map_or(0, |(_, i)| pens[parts[i].id]);
            marks = drawn.iter().map(pen).collect();
        }
        let keys = drawn.into_iter().map(|k| k.map_or(EMPTY, |(k, _)| k));
        let mut layers = vec![Layer {
            marks: Marks(marks),
            ..Layer::new(Some("parts".into()), keys.collect())
        }];
        if !def.pixels.is_empty() {
            layers.push(Layer {
                marks: Marks(top_marks),
                ..Layer::new(Some("pixels".into()), top)
            });
        }
        for trail in motion.iter().flat_map(|(m, _)| &m.trails).rev() {
            let Some((m, i)) = motion else { continue };
            let air = self.trail_air(trail, m, i + 1, palette, mirror);
            match air {
                Ok(Some(air)) => {
                    let keys = air.cells.iter().map(|k| k.unwrap_or(EMPTY)).collect();
                    let mark = self.trail.mark(trail.ramp.pos, 0);
                    let marks = match self.trail.on {
                        true => air.cells.iter().map(|k| k.map_or(0, |_| mark)).collect(),
                        false => Vec::new(),
                    };
                    layers.insert(
                        0,
                        Layer {
                            marks: Marks(marks),
                            ..Layer::new(Some("trail".into()), keys)
                        },
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    self.errors.push(e);
                    return None;
                }
            }
        }
        if layers.len() > self.limits.max_layers {
            self.errors.push(name.error(
                ErrorCode::LimitExceeded,
                format!("More than the limit of {} layers", self.limits.max_layers),
            ));
            return None;
        }
        let sprite = Sprite {
            name: name.text.to_owned(),
            width: def.width,
            height: def.height,
            palette: palette.clone(),
            layers,
            slice: None,
        };
        Some((sprite, 0))
    }

    /// What a blade has left in the air at a frame, counted from 1.
    fn trail_air(
        &mut self,
        trail: &Trail,
        motion: &Motion,
        frame: u32,
        palette: &Palette,
        mirror: bool,
    ) -> Parsed<Option<Air>> {
        let ramp = effect::ramp_of(palette, trail.ramp)?;
        for &k in &ramp {
            self.palette_uses.insert((palette.name.clone(), k));
        }
        let rim = trail.rim.map(|t| effect::key_of(palette, t)).transpose()?;
        let edge = match trail.outline.map(|t| t.text) {
            Some("none") => None,
            None | Some("auto") => Some(ramp[0]),
            Some(_) => trail
                .outline
                .map(|t| effect::key_of(palette, t))
                .transpose()?,
        };
        if frame < trail.from || frame > trail.to + trail.fade {
            return Ok(None);
        }
        let figure = &motion.figure;
        // From just before it was drawn, so that its first frame has some.
        let from = trail.from as f64 - 1.5;
        let last = frame.min(trail.to) as f64 - 1.0;
        let samples = 24 * (last - from).ceil().max(1.0) as usize;
        let turns = motion.swings.len() as u64 + 1;
        let canvas = figure.width as u64 * figure.height as u64;
        if !self.charge(trail.ramp, canvas * 4 + samples as u64 * turns * turns / 4) {
            return Ok(None);
        }
        let name = figure.parts[trail.part].name.text;
        let line = (0..=samples).map(|i| {
            let now = motion.moment(from + (last - from) * i as f64 / samples as f64);
            let by = motion.gone(name, now.phase, now.frame);
            let place = |p| {
                let p = motion.place(trail.part, by, p, &now);
                // Where it would go under the ground, it goes along it.
                let deep = (p.1 - motion.ground + 1.0).max(0.0);
                (p.0, p.1 - deep * 0.85)
            };
            (place(trail.blade.0), place(trail.blade.1))
        });
        let strip = Strip {
            line: line.collect(),
            worn: frame.saturating_sub(trail.to) as f64 / (trail.fade + 1) as f64,
            pointed: false,
        };
        if !self.charge(trail.ramp, strip.work()) {
            return Ok(None);
        }
        let mut air = Air::new(figure.width, figure.height);
        let look = Look {
            ramp: &ramp,
            rim,
            seed: trail.from,
        };
        air.strip(&look, &strip);
        if mirror {
            air.mirror();
        }
        if let Some(edge) = edge {
            air.outline(edge);
        }
        Ok(Some(air))
    }
}

/// `part NAME SHAPE ...`.
pub(super) fn part<'a>(node: &Node<'a>) -> Parsed<PartDef<'a>> {
    if node.line.tokens.get(2).is_some_and(|t| t.text == "art") {
        return art(node);
    }
    if let Some(child) = node.children.first() {
        return Err(child
            .line
            .first()
            .error(ErrorCode::Syntax, "Unexpected indented line under a part"));
    }
    let mut header = Header::new(node, "part")?;
    let name = header.name;
    let kind = *header
        .args
        .first()
        .ok_or_else(|| name.end_error(format!("Expected the part's shape: {SHAPES}")))?;
    let args = header.args.split_off(1);
    if !["polygon", "tube", "blob", "fin"].contains(&kind.text) {
        if let Some(extra) = args.first() {
            return Err(extra.error(
                ErrorCode::Syntax,
                format!("Unexpected `{}` after the shape", extra.text),
            ));
        }
    }
    let mut need = |key: &str| {
        header.option(key).ok_or_else(|| {
            kind.error(
                ErrorCode::Syntax,
                format!("Part `{}`, a {}, needs `{key}=`", name.text, kind.text),
            )
        })
    };
    let shape = match kind.text {
        "ellipse" => Shape::Ellipse {
            at: point(need("at")?)?,
            r: radii(need("r")?)?,
        },
        "capsule" => Shape::Capsule {
            from: point(need("from")?)?,
            to: point(need("to")?)?,
            r: radii(need("r")?)?,
        },
        "line" => Shape::Line {
            from: whole(need("from")?)?,
            to: whole(need("to")?)?,
        },
        "rect" => {
            let (x, y) = point(need("at")?)?;
            let token = need("size")?;
            let (w, h) = match token.text.split_once('x') {
                Some((w, h)) => (
                    number(Token { text: w, ..token })?,
                    number(Token {
                        text: h,
                        pos: token.at(w.chars().count() + 1),
                    })?,
                ),
                None => {
                    return Err(token.error(
                        ErrorCode::Syntax,
                        format!("Expected a size such as `8x6`, not `{}`", token.text),
                    ));
                }
            };
            if w <= 0.0 || h <= 0.0 {
                return Err(token.error(ErrorCode::InvalidArgument, "A size must be more than 0"));
            }
            Shape::Polygon {
                points: vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
                bevel: 1.5,
            }
        }
        "polygon" => {
            if args.len() < 3 {
                return Err(kind.error(
                    ErrorCode::Syntax,
                    "A polygon needs at least three points, such as `polygon 4,9 8,2 12,9 ramp=stone`",
                ));
            }
            Shape::Polygon {
                points: args.iter().map(|&t| point(t)).collect::<Parsed<_>>()?,
                bevel: 1.5,
            }
        }
        "tube" => {
            if args.len() < 2 {
                return Err(kind.error(
                    ErrorCode::Syntax,
                    "A tube needs at least two points with a radius, such as `tube 2,9,1 12,5,4 ramp=skin`",
                ));
            }
            let place = |t: Token<'a>| -> Parsed<(Point, f64)> {
                let (at, r) = t.text.rsplit_once(',').ok_or_else(|| {
                    t.error(ErrorCode::Syntax, "Expected `X,Y,RADIUS`".to_owned())
                })?;
                let r = Token {
                    text: r,
                    pos: t.at(at.chars().count() + 1),
                };
                let radius = number(r)?;
                if radius < 0.0 {
                    return Err(r.error(ErrorCode::InvalidArgument, "A radius cannot be negative"));
                }
                Ok((point(Token { text: at, ..t })?, radius))
            };
            Shape::Tube(args.iter().map(|&t| place(t)).collect::<Parsed<_>>()?)
        }
        "blob" => {
            if args.len() < 3 {
                return Err(kind.error(
                    ErrorCode::Syntax,
                    "A blob needs at least three points, such as `blob 2,9 8,2 14,9 ramp=skin`",
                ));
            }
            Shape::Blob(args.iter().map(|&t| point(t)).collect::<Parsed<_>>()?)
        }
        "fin" => {
            let base: Vec<Point> = args.iter().map(|&t| point(t)).collect::<Parsed<_>>()?;
            let token = need("tips")?;
            let mut tips = Vec::new();
            let mut start = 0;
            for text in token.text.split('/') {
                tips.push(point(Token {
                    text,
                    pos: token.at(start),
                })?);
                start += text.chars().count() + 1;
            }
            if base.is_empty() || (base.len() < 2 && tips.len() < 2) {
                return Err(kind.error(
                    ErrorCode::Syntax,
                    "A fin needs points along its base and its tips, such as `fin 4,9 12,9 tips=2,2/9,1 ramp=skin`",
                ));
            }
            let rays = match header.option("rays") {
                None => 0,
                Some(t) => whole_number(t, 0, 64)? as u32,
            };
            let notch = header.option("notch").map(number).transpose()?;
            Shape::Fin {
                base,
                tips,
                rays,
                notch: notch.unwrap_or(0.0).max(0.0),
            }
        }
        other => {
            return Err(kind.error(
                ErrorCode::Syntax,
                format!("Unknown shape `{other}`; expected {SHAPES}"),
            ));
        }
    };
    let bevel = match shape {
        Shape::Polygon { .. } => header.option("bevel"),
        _ => None,
    };
    let shape = match (shape, bevel) {
        (Shape::Polygon { points, .. }, Some(t)) => {
            let bevel = number(t)?;
            if bevel < 0.0 {
                return Err(t.error(ErrorCode::InvalidArgument, "A bevel cannot be negative"));
            }
            Shape::Polygon { points, bevel }
        }
        (shape, _) => shape,
    };
    let paint = match (header.option("ramp"), header.option("key")) {
        (Some(ramp), None) => PaintDef::Ramp(ramp),
        (None, Some(key)) => PaintDef::Key(key),
        (None, None) => {
            return Err(kind.error(
                ErrorCode::Syntax,
                format!(
                    "Part `{}` needs `ramp=NAME`, to be shaded, or `key=K`, to be flat",
                    name.text
                ),
            ));
        }
        (Some(_), Some(key)) => {
            return Err(key.error(
                ErrorCode::Syntax,
                "A part takes `ramp=` or `key=`, not both",
            ));
        }
    };
    let tone = match header.option("tone") {
        None => 0,
        Some(t) => t
            .text
            .parse::<i32>()
            .ok()
            .filter(|n| (-8..=8).contains(n))
            .ok_or_else(|| {
                t.error(
                    ErrorCode::InvalidArgument,
                    format!("A tone is -8 to 8 steps of the ramp, not `{}`", t.text),
                )
            })?,
    };
    let mirror = header.option("mirror").map(axis).transpose()?;
    let mut ramps = Vec::new();
    let mut skins = Vec::new();
    // In this order: stripes and spots lie over the belly, and scales over all.
    for option in ["belly", "stripes", "spots", "scales"] {
        let Some(t) = header.option(option) else {
            continue;
        };
        let mut start = 0;
        let mut fields = Vec::new();
        for text in t.text.split(',') {
            fields.push(Token {
                text,
                pos: t.at(start),
            });
            start += text.chars().count() + 1;
        }
        let form = match option {
            "belly" => "belly=RAMP,FROM[,RIBS]",
            "stripes" => "stripes=RAMP,EVERY,WIDE[,LEAN]",
            "spots" => "spots=RAMP,SIZE,PERCENT[,SEED]",
            _ => "scales=SIZE",
        };
        let counts = match option {
            "belly" => 2..=3,
            "scales" => 1..=1,
            _ => 3..=4,
        };
        if !counts.contains(&fields.len()) {
            return Err(t.error(ErrorCode::Syntax, format!("Expected `{form}`")));
        }
        let extra = |i: usize| fields.get(i).map_or(Ok(0.0), |&t| number(t));
        let size = |i: usize| -> Parsed<f64> {
            let n = number(fields[i])?;
            if n < 1.0 {
                return Err(fields[i].error(ErrorCode::InvalidArgument, "Expected 1 or more"));
            }
            Ok(n)
        };
        let ramp = ramps.len();
        skins.push(match option {
            "belly" => Skin::Belly {
                ramp,
                from: number(fields[1])?,
                ribs: extra(2)?,
            },
            "stripes" => Skin::Stripes {
                ramp,
                every: size(1)?,
                wide: number(fields[2])?,
                lean: extra(3)?,
            },
            "spots" => Skin::Spots {
                ramp,
                size: size(1)?,
                percent: whole_number(fields[2], 0, 100)? as u32,
                seed: extra(3)?.max(0.0) as u32,
            },
            _ => Skin::Scales(size(0)?),
        });
        if option != "scales" {
            ramps.push(fields[0]);
        }
    }
    if let (PaintDef::Key(t), false) = (&paint, skins.is_empty()) {
        return Err(t.error(
            ErrorCode::Syntax,
            "Belly, stripes, spots and scales need a part with `ramp=`",
        ));
    }
    let flat = match header.option("shade") {
        None => false,
        Some(t) => match t.text {
            "flat" => true,
            "round" => false,
            other => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    format!("Expected `shade=flat` or `shade=round`, not `{other}`"),
                ));
            }
        },
    };
    let rim = header
        .option("rim")
        .map(|t| whole_number(t, 0, 8))
        .transpose()?;
    let edge = header.option("edge");
    let outline = header.option("outline");
    let shadow = header.option("shadow").map(yes_no).transpose()?;
    let within = header.option("in");
    let drag = header.option("drag").map(drag).transpose()?;
    let hidden = header
        .option("hide")
        .map(yes_no)
        .transpose()?
        .unwrap_or(false);
    header.finish(
        kind.text,
        "the options of its shape, `ramp=`, `key=`, `tone=`, `shade=`, `mirror=`, `belly=`, `stripes=`, `spots=`, `scales=`, `rim=`, `edge=`, `outline=`, `shadow=`, `in=`, `drag=` or `hide=`",
    )?;
    Ok(PartDef {
        name,
        shape,
        mirror,
        paint,
        skins,
        ramps,
        rim: rim.unwrap_or(0) as i32,
        edge,
        tone,
        flat,
        outline,
        shadow: shadow.unwrap_or(true),
        within,
        hidden,
        drag,
    })
}

/// `mirror=X`.
fn axis(t: Token) -> Parsed<f64> {
    let axis = number(t)?;
    if (axis * 2.0).fract() != 0.0 {
        return Err(t.error(
            ErrorCode::InvalidArgument,
            "A mirror's axis is a whole or half pixel",
        ));
    }
    Ok(axis)
}

/// `part NAME art at=X,Y`, then rows of keys.
fn art<'a>(node: &Node<'a>) -> Parsed<PartDef<'a>> {
    let mut header = Header::new(node, "part")?;
    let name = header.name;
    if let Some(extra) = header.args.get(1) {
        return Err(extra.error(
            ErrorCode::Syntax,
            format!("Unexpected `{}` after `art`", extra.text),
        ));
    }
    let at = header.option("at").ok_or_else(|| {
        header.args[0].end_error("Art needs `at=X,Y`, its top left corner".to_owned())
    })?;
    let at = whole(at)?;
    let keys = header.option("keys").map(stands).transpose()?;
    let stiff = header.option("stiff").map(point).transpose()?;
    let hem = header.option("hem").map(number).transpose()?;
    let mirror = header.option("mirror").map(axis).transpose()?;
    let (edge, outline) = (header.option("edge"), header.option("outline"));
    let shadow = header.option("shadow").map(yes_no).transpose()?;
    let within = header.option("in");
    let drag = header.option("drag").map(drag).transpose()?;
    let hidden = header.option("hide").map(yes_no).transpose()?;
    header.finish(
        "art",
        "`at=`, `keys=`, `stiff=`, `hem=`, `mirror=`, `edge=`, `outline=`, `shadow=`, `in=`, `drag=` or `hide=`",
    )?;
    let rows = rows(node, name, "art")?;
    let count = |row: &Token| row.text.chars().count();
    let wide = count(&rows[0]);
    if let Some(row) = rows.iter().find(|r| count(r) != wide) {
        return Err(row.error(
            ErrorCode::InvalidArgument,
            format!(
                "This row has {} keys, and the first has {wide}; `.` is an empty pixel",
                count(row)
            ),
        ));
    }
    let mut grid = Grid::new(wide as u32, rows.len() as u32);
    for (y, row) in rows.iter().enumerate() {
        for (x, key) in row.text.chars().enumerate() {
            grid.set(x as i64, y as i64, key);
        }
    }
    Ok(PartDef {
        name,
        shape: Shape::Art(Art::new(grid, at, stiff, hem)),
        mirror,
        paint: PaintDef::Drawn(rows, keys.unwrap_or_default()),
        skins: Vec::new(),
        ramps: Vec::new(),
        rim: 0,
        edge,
        tone: 0,
        flat: false,
        outline,
        shadow: shadow.unwrap_or(true),
        within,
        hidden: hidden.unwrap_or(false),
        drag,
    })
}

/// `keys=K:KEY,...`: keys that stand for others in rows.
fn stands(t: Token) -> Parsed<Vec<(char, Token)>> {
    let mut keys = Vec::new();
    let mut start = 0;
    for one in t.text.split(',') {
        let mut chars = one.chars();
        match (chars.next(), chars.next()) {
            (Some(k), Some(':')) if one.len() > k.len_utf8() + 1 => keys.push((
                k,
                Token {
                    text: &one[k.len_utf8() + 1..],
                    pos: t.at(start + 2),
                },
            )),
            _ => {
                return Err(Token {
                    text: one,
                    pos: t.at(start),
                }
                .error(
                    ErrorCode::Syntax,
                    "Expected `keys=K:KEY,...`, such as `keys=i:blue@1`",
                ));
            }
        }
        start += one.chars().count() + 1;
    }
    Ok(keys)
}

/// Rows of keys under a line.
fn rows<'a>(node: &Node<'a>, name: Token, under: &str) -> Parsed<Vec<Token<'a>>> {
    let mut rows = Vec::new();
    for child in &node.children {
        let row = child.line.first();
        if let Some(extra) = child.line.tokens.get(1) {
            return Err(extra.error(ErrorCode::Syntax, "A row of pixels has no spaces"));
        }
        if let Some(below) = child.children.first() {
            return Err(below
                .line
                .first()
                .error(ErrorCode::Syntax, "Unexpected indented line"));
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err(name.end_error(format!("Expected rows of keys under `{under}`")));
    }
    Ok(rows)
}

/// `drag=LAG[,FALL]`.
fn drag(t: Token) -> Parsed<(f64, f64)> {
    let (lag, fall) = if t.text.contains(',') {
        point(t)?
    } else {
        (number(t)?, 0.0)
    };
    if !(0.0..=16.0).contains(&lag) || !(0.0..=1.0).contains(&fall) {
        return Err(t.error(
            ErrorCode::InvalidArgument,
            "Expected `drag=LAG[,FALL]`: up to 16 frames late, and 0 to 1 of hanging down",
        ));
    }
    Ok((lag, fall))
}

/// `pixels NAME at=X,Y`, then rows of keys.
pub(super) fn pixels<'a>(node: &Node<'a>) -> Parsed<(Token<'a>, PixelsDef<'a>)> {
    let mut header = Header::new(node, "pixels")?;
    let name = header.name;
    if let Some(extra) = header.args.first() {
        return Err(extra.error(
            ErrorCode::Syntax,
            format!("Unexpected `{}` after the name", extra.text),
        ));
    }
    let at = header
        .option("at")
        .ok_or_else(|| name.end_error("Pixels need `at=X,Y`, their top left corner".to_owned()))?;
    let at = whole(at)?;
    let hidden = header
        .option("hide")
        .map(yes_no)
        .transpose()?
        .unwrap_or(false);
    let keys = header.option("keys").map(stands).transpose()?;
    header.finish("block of pixels", "`at=`, `keys=` or `hide=`")?;
    let rows = rows(node, name, "pixels")?;
    Ok((
        name,
        PixelsDef {
            name,
            hidden,
            at,
            rows,
            keys: keys.unwrap_or_default(),
        },
    ))
}
