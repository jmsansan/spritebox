//! `figure NAME WxH`: a sprite built from parts with a material, shaded by one light.

use super::lex::{Node, Token};
use super::sprite::{Body, SpriteDef};
use super::{Header, Parsed, Parser, check_name, duplicate, size};
use crate::figure::{self, Light, Outline, Paint, Part, Point, Shape};
use crate::sprite::{EMPTY, Layer};
use crate::{ErrorCode, Palette, Sprite};

pub(crate) struct FigureDef<'a> {
    width: u32,
    height: u32,
    palette: Option<Token<'a>>,
    light: Light,
    outline: Option<Token<'a>>,
    parts: Vec<PartDef<'a>>,
    pixels: Vec<PixelsDef<'a>>,
}

struct PartDef<'a> {
    name: Token<'a>,
    shape: Shape,
    mirror: Option<f64>,
    paint: PaintDef<'a>,
    tone: i32,
    outline: Option<Token<'a>>,
    shadow: bool,
    within: Option<Token<'a>>,
}

enum PaintDef<'a> {
    Ramp(Token<'a>),
    Key(Token<'a>),
}

/// Hand-placed pixels, over every part.
struct PixelsDef<'a> {
    at: (i64, i64),
    rows: Vec<Token<'a>>,
}

const SHAPES: &str = "`ellipse`, `capsule`, `rect`, `polygon` or `line`";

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
        let lint = header.option("lint");
        header.finish("figure", "`palette=`, `light=`, `outline=` or `lint=`")?;
        self.lint_option(crate::lint::Kind::Sprite, name, lint)?;

        let mut def = FigureDef {
            width,
            height,
            palette,
            light,
            outline,
            parts: Vec::new(),
            pixels: Vec::new(),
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
            body: Body::Figure(def, ok),
        });
        Ok(())
    }

    pub(super) fn figure_sprite(
        &mut self,
        name: Token,
        def: &FigureDef,
        palettes: &[Palette],
    ) -> Option<(Sprite, usize)> {
        let palette = self.sprite_palette(name, def.palette, palettes)?;
        let mut errors = Vec::new();
        let key = |t: Token| -> Parsed<char> {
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
        };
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
        let mut parts: Vec<Part> = Vec::new();
        let mut work = 0u64;
        for (id, p) in def.parts.iter().enumerate() {
            let make = || -> Parsed<Part> {
                let paint = match p.paint {
                    PaintDef::Key(t) => Paint::Key(key(t)?),
                    PaintDef::Ramp(t) => {
                        Paint::Ramp(palette.ramp(t.text).map(|r| r.keys.clone()).ok_or_else(
                            || {
                                let names: Vec<_> =
                                    palette.ramps.iter().map(|r| r.name.as_str()).collect();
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
                            },
                        )?)
                    }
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
                Ok(Part {
                    shape: p.shape.clone(),
                    paint,
                    tone: p.tone,
                    outline: p.outline.map(outline).transpose()?.unwrap_or(all),
                    // Markings painted on a part lie on it, and cast nothing.
                    shadow: p.shadow && within.is_none(),
                    within,
                    id,
                })
            };
            match make() {
                Ok(part) => {
                    work += part.shape.cost() * if p.mirror.is_some() { 2 } else { 1 };
                    if let Some(axis) = p.mirror {
                        parts.push(Part {
                            shape: part.shape.mirrored(axis),
                            ..part.clone()
                        });
                    }
                    parts.push(part);
                }
                Err(e) => errors.push(e),
            }
        }
        let (width, height) = (def.width as usize, def.height as usize);
        let mut top = vec![EMPTY; width * height];
        for block in &def.pixels {
            for (dy, row) in block.rows.iter().enumerate() {
                for (dx, k) in row.text.chars().enumerate() {
                    let Some(color) = palette.color(k) else {
                        errors.push(crate::Error::at(
                            row.at(dx),
                            ErrorCode::UnknownName,
                            format!("Key `{k}` is not in palette `{}`", palette.name),
                        ));
                        break;
                    };
                    let (x, y) = (block.at.0 + dx as i64, block.at.1 + dy as i64);
                    if color.a > 0
                        && (0..width as i64).contains(&x)
                        && (0..height as i64).contains(&y)
                    {
                        top[y as usize * width + x as usize] = k;
                    }
                }
            }
        }
        if !self.charge(name, work.saturating_mul(width as u64 * height as u64)) {
            return None;
        }
        if !errors.is_empty() {
            self.errors.extend(errors);
            return None;
        }
        // A ramp is used whole, though a small part may show only some of its keys.
        for part in &parts {
            if let Paint::Ramp(ramp) = &part.paint {
                for &k in ramp {
                    self.palette_uses.insert((palette.name.clone(), k));
                }
            }
        }
        let drawn = figure::draw(&parts, def.width, def.height, def.light, |k| {
            palette.color(k).is_none_or(|c| c.a == 0)
        });
        let mut layers = vec![Layer::new(
            Some("parts".into()),
            drawn.into_iter().map(|k| k.unwrap_or(EMPTY)).collect(),
        )];
        if !def.pixels.is_empty() {
            layers.push(Layer::new(Some("pixels".into()), top));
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
}

/// `part NAME SHAPE ...`.
fn part<'a>(node: &Node<'a>) -> Parsed<PartDef<'a>> {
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
    if kind.text != "polygon" {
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
    let mirror = match header.option("mirror") {
        None => None,
        Some(t) => {
            let axis = number(t)?;
            if (axis * 2.0).fract() != 0.0 {
                return Err(t.error(
                    ErrorCode::InvalidArgument,
                    "A mirror's axis is a whole or half pixel",
                ));
            }
            Some(axis)
        }
    };
    let outline = header.option("outline");
    let shadow = header.option("shadow").map(yes_no).transpose()?;
    let within = header.option("in");
    header.finish(
        kind.text,
        "the options of its shape, `ramp=`, `key=`, `tone=`, `mirror=`, `outline=`, `shadow=` or `in=`",
    )?;
    Ok(PartDef {
        name,
        shape,
        mirror,
        paint,
        tone,
        outline,
        shadow: shadow.unwrap_or(true),
        within,
    })
}

/// `pixels NAME at=X,Y`, then rows of keys.
fn pixels<'a>(node: &Node<'a>) -> Parsed<(Token<'a>, PixelsDef<'a>)> {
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
    header.finish("block of pixels", "`at=`")?;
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
        return Err(name.end_error("Expected rows of keys under `pixels`".to_owned()));
    }
    Ok((name, PixelsDef { at, rows }))
}
