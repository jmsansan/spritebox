//! `effect NAME WxH`: slashes, bursts, rings, dust, sparks and blasts, frame by frame.

use std::rc::Rc;

use super::figure::{MOST_FRAMES, number, point, radii, whole_number};
use super::lex::{Node, Token};
use super::sprite::{Body, SpriteDef};
use super::{Header, Parsed, Parser, check_name, duplicate, size};
use crate::figure::Point;
use crate::fx::{Air, Look};
use crate::sprite::Layer;
use crate::trace::Marks;
use crate::{ErrorCode, Palette, Sprite};

pub(crate) struct EffectDef<'a> {
    width: u32,
    height: u32,
    palette: Option<Token<'a>>,
    outline: Option<Token<'a>>,
    items: Vec<Item<'a>>,
}

struct Item<'a> {
    name: Token<'a>,
    kind: Kind,
    at: Point,
    ramp: Token<'a>,
    rim: Option<Token<'a>>,
    outline: Option<Token<'a>>,
    seed: u32,
    /// Its first frame and its last, from 1.
    during: (u32, u32),
}

enum Kind {
    Slash {
        r: Point,
        turn: Point,
        wide: f64,
    },
    Stab {
        turn: f64,
        long: f64,
        wide: f64,
    },
    Burst {
        r: f64,
        rays: u32,
        turn: f64,
        pair: f64,
    },
    Ring {
        r: Point,
        wide: f64,
    },
    Dust {
        r: Point,
        count: u32,
        size: f64,
        rise: f64,
    },
    Sparks {
        r: f64,
        count: u32,
        size: f64,
        turn: f64,
        spread: f64,
        fall: f64,
    },
    Blast {
        r: f64,
        count: u32,
    },
}

const KINDS: &str = "`slash`, `stab`, `burst`, `ring`, `dust`, `sparks` or `blast`";

/// The keys of a ramp, dark to light.
pub(super) fn ramp_of(palette: &Palette, t: Token) -> Parsed<Vec<char>> {
    palette.ramp(t.text).map(|r| r.keys.clone()).ok_or_else(|| {
        let names: Vec<_> = palette.ramps.iter().map(|r| r.name.as_str()).collect();
        t.error(
            ErrorCode::UnknownName,
            format!(
                "Palette `{}` has no ramp `{}`; it has: {}",
                palette.name,
                t.text,
                if names.is_empty() {
                    "none".to_owned()
                } else {
                    names.join(", ")
                }
            ),
        )
    })
}

/// A key of a palette, or `RAMP@N`.
pub(super) fn key_of(palette: &Palette, t: Token) -> Parsed<char> {
    if let Some((name, step)) = t.text.split_once('@').filter(|(n, _)| !n.is_empty()) {
        // `RAMP@N`: a shade by its place, from the darkest, or back from the last.
        let ramp = palette.ramp(name).ok_or_else(|| {
            t.error(
                ErrorCode::UnknownName,
                format!("Palette `{}` has no ramp `{name}`", palette.name),
            )
        })?;
        let step = Token {
            text: step,
            pos: t.at(name.chars().count() + 1),
        };
        let n = whole_number(step, -256, 256)?;
        let last = ramp.keys.len() as i64 - 1;
        let n = if n < 0 { last + 1 + n } else { n };
        return Ok(ramp.keys[n.clamp(0, last) as usize]);
    }
    let mut chars = t.text.chars();
    match (chars.next(), chars.next()) {
        (Some(k), None) if palette.color(k).is_some() => Ok(k),
        (Some(k), None) => Err(t.error(
            ErrorCode::UnknownName,
            format!("Key `{k}` is not in palette `{}`", palette.name),
        )),
        _ => Err(t.error(
            ErrorCode::Syntax,
            format!("Expected one palette key, not `{}`", t.text),
        )),
    }
}

/// A line of an effect.
fn item<'a>(node: &Node<'a>, size: (u32, u32), frames: u32) -> Parsed<Item<'a>> {
    let kind = node.line.first();
    if let Some(child) = node.children.first() {
        let first = child.line.first();
        return Err(first.error(ErrorCode::Syntax, "Unexpected indented line"));
    }
    let takes = match kind.text {
        "slash" => "`r=`, `from=`, `to=`, `wide=`, `rim=`",
        "stab" => "`turn=`, `long=`, `wide=`",
        "burst" => "`r=`, `rays=`, `turn=`, `long=`",
        "ring" => "`r=`, `wide=`",
        "dust" => "`r=`, `count=`, `size=`, `rise=`",
        "sparks" => "`r=`, `count=`, `size=`, `turn=`, `spread=`, `fall=`",
        "blast" => "`r=`, `count=`",
        other => {
            return Err(kind.error(
                ErrorCode::Syntax,
                format!("Unknown effect line `{other}`; expected {KINDS}"),
            ));
        }
    };
    let mut header = Header::new(node, kind.text)?;
    let name = header.name;
    if let Some(extra) = header.args.first() {
        return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
    }
    let missing = |key: &str| name.end_error(format!("A {} needs `{key}=`", kind.text));
    let ramp = header.option("ramp").ok_or_else(|| missing("ramp"))?;
    let middle = (size.0 as f64 / 2.0, size.1 as f64 / 2.0);
    let at = header.option("at").map_or(Ok(middle), point)?;
    let seed = header.option("seed");
    let seed = seed.map_or(Ok(1), |t| whole_number(t, 0, 65535))? as u32;
    let during = match header.option("during") {
        None => (1, frames),
        Some(t) => {
            let (a, b) = t.text.split_once('-').unwrap_or((t.text, t.text));
            let a = whole_number(Token { text: a, ..t }, 1, frames as i64)?;
            let b = whole_number(Token { text: b, ..t }, a, frames as i64)?;
            (a as u32, b as u32)
        }
    };
    let outline = header.option("outline");
    let rim = match kind.text {
        "slash" => header.option("rim"),
        _ => None,
    };
    let r = match kind.text {
        "stab" => (1.0, 1.0),
        _ => {
            let t = header.option("r").ok_or_else(|| missing("r"))?;
            if t.text.contains(',') && matches!(kind.text, "burst" | "sparks" | "blast") {
                return Err(t.error(ErrorCode::Syntax, "Expected one radius"));
            }
            radii(t)?
        }
    };
    let mut angle = |key: &str| header.option(key).map(number).transpose();
    let turn = angle("turn")?;
    let (from, to) = match kind.text {
        "slash" => (angle("from")?, angle("to")?),
        _ => (None, None),
    };
    // Sizes are never less than nothing.
    let mut length = |key: &str| -> Parsed<Option<f64>> {
        let Some(t) = header.option(key) else {
            return Ok(None);
        };
        let n = number(t)?;
        if n < 0.0 {
            return Err(t.error(ErrorCode::InvalidArgument, format!("`{key}=` is 0 or more")));
        }
        Ok(Some(n))
    };
    let made = match kind.text {
        "slash" => Kind::Slash {
            r,
            turn: (
                from.ok_or_else(|| missing("from"))?,
                to.ok_or_else(|| missing("to"))?,
            ),
            wide: length("wide")?.unwrap_or(r.0 * 0.4),
        },
        "stab" => Kind::Stab {
            turn: turn.unwrap_or(0.0),
            long: length("long")?.ok_or_else(|| missing("long"))?,
            wide: length("wide")?.unwrap_or(4.0),
        },
        "burst" => {
            let pair = length("long")?.unwrap_or(0.0);
            let rays = header.option("rays");
            Kind::Burst {
                r: r.0,
                rays: rays.map_or(Ok(7), |t| whole_number(t, 0, 64))? as u32,
                turn: turn.unwrap_or(0.0),
                pair,
            }
        }
        "ring" => Kind::Ring {
            r,
            wide: length("wide")?.unwrap_or(3.0),
        },
        "dust" | "blast" | "sparks" => {
            let count = header.option("count");
            let count = count.map_or(Ok(8), |t| whole_number(t, 1, 256))? as u32;
            let mut length = |key: &str, usual: f64| -> Parsed<f64> {
                header.option(key).map_or(Ok(usual), number)
            };
            match kind.text {
                "dust" => Kind::Dust {
                    r,
                    count,
                    size: length("size", 4.0)?.max(0.0),
                    rise: length("rise", 3.0)?,
                },
                "blast" => Kind::Blast { r: r.0, count },
                _ => Kind::Sparks {
                    r: r.0,
                    count,
                    size: length("size", 3.0)?.max(1.0),
                    turn: turn.unwrap_or(-90.0),
                    spread: length("spread", 360.0)?,
                    fall: length("fall", 0.0)?,
                },
            }
        }
        _ => unreachable!("the kinds are told apart above"),
    };
    if turn.is_some() && !takes.contains("`turn=`") {
        return Err(name.end_error(format!("A {} takes no `turn=`", kind.text)));
    }
    header.finish(
        kind.text,
        &format!("{takes}, `ramp=`, `at=`, `during=`, `outline=` or `seed=`"),
    )?;
    Ok(Item {
        name,
        kind: made,
        at,
        ramp,
        rim,
        outline,
        seed,
        during,
    })
}

impl<'a> Parser<'a, '_> {
    /// `effect NAME WxH [loop] [palette=] [frames=] [ticks=] [outline=]`.
    pub(super) fn effect(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "effect")?;
        let name = header.name;
        let size_token = *header.args.first().ok_or_else(|| {
            name.end_error("Expected the effect's size, such as `64x48`".to_owned())
        })?;
        let looping = header.args.get(1).is_some_and(|t| t.text == "loop");
        if let Some(extra) = header.args.get(1 + usize::from(looping)) {
            return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
        }
        let (width, height) = size(size_token, self.limits.max_sprite_side)?;
        let palette = header.option("palette");
        if let Some(palette) = palette {
            check_name(palette)?;
        }
        let outline = header.option("outline");
        let frames = header.option("frames");
        let frames = frames.map_or(Ok(8), |t| whole_number(t, 2, MOST_FRAMES as i64))? as u32;
        let ticks = header.option("ticks");
        let ticks = ticks.map_or(Ok(3), |t| whole_number(t, 1, 3600))? as u32;
        let lint = header.option("lint");
        header.finish(
            "effect",
            "`palette=`, `frames=`, `ticks=`, `outline=` or `lint=`",
        )?;
        self.lint_option(crate::lint::Kind::Animation, name, lint)?;
        if node.children.is_empty() {
            return Err(name.end_error(format!("An effect needs lines under it: {KINDS}")));
        }
        let mut items: Vec<Item> = Vec::new();
        let mut ok = true;
        for child in &node.children {
            match item(child, (width, height), frames) {
                Ok(item) => {
                    if let Some(first) = items.iter().find(|i| i.name.text == item.name.text) {
                        self.errors
                            .push(duplicate(item.name, "Effect line", first.name.pos));
                    }
                    items.push(item);
                }
                Err(e) => {
                    self.errors.push(e);
                    ok = false;
                }
            }
        }
        let def = Rc::new(EffectDef {
            width,
            height,
            palette,
            outline,
            items,
        });
        let mut names = Vec::new();
        for i in 0..frames {
            let made = self.generated(Token {
                text: name.text,
                pos: name.at(i as usize),
            })?;
            names.push(made);
            self.sprites.push(SpriteDef {
                name: made,
                slice: None,
                body: Body::Effect(def.clone(), i, ok),
            });
        }
        self.effects.push(name.text.to_owned());
        self.generated_animation(name, &names, &vec![ticks; names.len()], looping);
        Ok(())
    }

    pub(super) fn effect_sprite(
        &mut self,
        name: Token,
        def: &EffectDef,
        frame: u32,
        palettes: &[Palette],
    ) -> Option<Sprite> {
        let palette = self.sprite_palette(name, def.palette, palettes)?;
        let canvas = def.width as u64 * def.height as u64;
        let mut all = Air::new(def.width, def.height);
        let mut marks = vec![0; if self.trail.on { all.cells.len() } else { 0 }];
        let mut ok = true;
        for item in &def.items {
            let line = item.outline.or(def.outline);
            let look = ramp_of(palette, item.ramp).and_then(|ramp| {
                let rim = item.rim.map(|t| key_of(palette, t)).transpose()?;
                let edge = match line {
                    None => Some(ramp[0]),
                    Some(t) if t.text == "auto" => Some(ramp[0]),
                    Some(t) if t.text == "none" => None,
                    Some(t) => Some(key_of(palette, t)?),
                };
                Ok((ramp, rim, edge))
            });
            let (ramp, rim, edge) = match look {
                Ok(look) => look,
                Err(e) => {
                    self.errors.push(e);
                    ok = false;
                    continue;
                }
            };
            for &k in &ramp {
                self.palette_uses.insert((palette.name.clone(), k));
            }
            let (from, to) = item.during;
            if !(from..=to).contains(&(frame + 1)) {
                continue;
            }
            // The middle of the frame, so that the first has something and so has the last.
            let t = (frame + 1 - from) as f64 + 0.5;
            let t = t / (to - from + 1) as f64;
            if !self.charge(name, item.work(canvas)) {
                return None;
            }
            let mut air = Air::new(def.width, def.height);
            let look = Look {
                ramp: &ramp,
                rim,
                seed: item.seed,
            };
            item.draw(&mut air, &look, t);
            if let Some(edge) = edge {
                air.outline(edge);
            }
            let mark = self.trail.mark(item.name.pos, 0);
            for (i, key) in air.cells.into_iter().enumerate() {
                if key.is_some() {
                    all.cells[i] = key;
                    if let Some(m) = marks.get_mut(i) {
                        *m = mark;
                    }
                }
            }
        }
        let keys = all.cells.into_iter();
        let keys = keys.map(|k| k.unwrap_or(crate::sprite::EMPTY)).collect();
        ok.then(|| Sprite {
            name: name.text.to_owned(),
            width: def.width,
            height: def.height,
            palette: palette.clone(),
            layers: vec![Layer {
                marks: Marks(marks),
                ..Layer::new(None, keys)
            }],
            slice: None,
        })
    }
}

impl Item<'_> {
    /// How much work drawing it takes, on a canvas of this many pixels.
    fn work(&self, canvas: u64) -> u64 {
        let area = |a: f64, b: f64| (a.min(4096.0) * b.min(4096.0)) as u64 + 1;
        canvas
            * match &self.kind {
                Kind::Burst { rays, .. } => 4 + *rays as u64 / 2,
                _ => 4,
            }
            + match &self.kind {
                Kind::Slash { r, turn, wide } => {
                    let turns = ((turn.1 - turn.0).abs() / 360.0).min(300.0);
                    (area(r.0.max(r.1), *wide) as f64 * (turns * 26.0 + 1.0)) as u64
                }
                Kind::Ring { r, wide } => area(r.0.max(r.1) * 26.0, wide + 1.0),
                Kind::Dust { count, size, .. } => {
                    *count as u64 * (area(*size, *size) * 4).min(canvas)
                }
                Kind::Blast { r, count } => *count as u64 * (area(*r, *r) * 2).min(canvas),
                Kind::Sparks { count, size, .. } => *count as u64 * area(*size, 2.0),
                Kind::Stab { .. } | Kind::Burst { .. } => 0,
            }
    }

    fn draw(&self, air: &mut Air, look: &Look, t: f64) {
        let at = self.at;
        match self.kind {
            Kind::Slash { r, turn, wide } => air.slash(look, at, r, turn, wide, t),
            Kind::Stab { turn, long, wide } => air.stab(look, at, turn, long, wide, t),
            Kind::Burst {
                r,
                rays,
                turn,
                pair,
            } => air.burst(look, at, r, (rays, turn, pair), t),
            Kind::Ring { r, wide } => air.ring(look, at, r, wide, t),
            Kind::Dust {
                r,
                count,
                size,
                rise,
            } => air.dust(look, at, r, (count, size), rise, t),
            Kind::Sparks {
                r,
                count,
                size,
                turn,
                spread,
                fall,
            } => air.sparks(look, at, r, (turn, spread), (count, size, fall), t),
            Kind::Blast { r, count } => air.blast(look, at, r, count, t),
        }
    }
}
