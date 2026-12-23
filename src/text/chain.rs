//! Modifier chains: a sprite's name followed by `:modifier`s, such as
//! `coin:flip_x:swap(dusk):outline(k)`.

use super::lex::Token;
use super::{Parsed, RESERVED_KEYS, check_name, check_sprite_name};
use crate::{Error, ErrorCode, Fill, Limits, Palette, Shadow, Sprite};

/// The modifiers, for error messages.
pub(crate) const MODIFIERS: &str = "`flip_x`, `flip_y`, `rot90`, `rot180`, `rot270`, \
    `offset(dx,dy)`, `pad(n)`, `scale(n)`, `shade(n)`, `fill(key)`, `fade(n)`, `swap(palette)`, `outline(key)`, `size(WxH)` or \
    `shadow(key,dx,dy)`";

#[derive(Clone, Debug)]
pub(crate) enum Op<'a> {
    FlipX,
    FlipY,
    /// Clockwise quarter turns, 1 to 3.
    Rotate(u32),
    Offset(i32, i32),
    Pad(u32),
    /// Each pixel enlarged to an n × n block, 2 to 8.
    Scale(u32),
    /// Each key moved along its ramp: darker below 0, lighter above.
    Shade(i32),
    /// Every pixel in one key.
    Fill(char),
    /// So many pixels of a hundred taken away, in a pattern.
    Fade(u32),
    Swap(Token<'a>),
    Outline(char),
    Size(u32, u32, Fill),
    Shadow(char, i32, i32, Shadow),
}

#[derive(Clone, Debug)]
pub(crate) struct Chain<'a> {
    pub base: Token<'a>,
    /// Each modifier with the token of its text, for errors.
    pub ops: Vec<(Token<'a>, Op<'a>)>,
}

impl<'a> Chain<'a> {
    /// Preflight every scene transformation, including its temporary key buffers.
    /// Effects charge a conservative 16 work units per source/output key cell.
    pub fn apply_scene(
        &self,
        base: &Sprite,
        palettes: &[Palette],
        limits: &Limits,
        uses: &mut PaletteUses,
        budget: &mut crate::scene::Budget,
    ) -> Parsed<Sprite> {
        let (mut w, mut h, mut layers) = (base.width, base.height, base.layers.len());
        let cells = |w: u32, h: u32, l: usize| w as u64 * h as u64 * l as u64;
        let mut peak = cells(w, h, layers);
        let mut work = peak;
        for (_, op) in &self.ops {
            let image_cells = w as u64 * h as u64;
            let old = cells(w, h, layers);
            let add = |v: u32, n: u32| {
                v.checked_add(n).ok_or_else(|| {
                    self.base
                        .error(ErrorCode::LimitExceeded, "Scene chain size overflow")
                })
            };
            match op {
                Op::Rotate(q) if q % 2 == 1 => (w, h) = (h, w),
                Op::Pad(n) => {
                    let n = n.checked_mul(2).ok_or_else(|| {
                        self.base
                            .error(ErrorCode::LimitExceeded, "Scene chain padding overflow")
                    })?;
                    w = add(w, n)?;
                    h = add(h, n)?;
                }
                Op::Size(a, b, _) => {
                    w = *a;
                    h = *b;
                }
                Op::Scale(n) => {
                    (w, h) = crate::effects::scaled_size(w, h, *n)
                        .map_err(|e| self.base.error(e.code, e.message))?;
                }
                Op::Outline(_) => {
                    layers = layers.checked_add(1).ok_or_else(|| {
                        self.base
                            .error(ErrorCode::LimitExceeded, "Scene chain layers overflow")
                    })?
                }
                Op::Shadow(_, x, y, _) => {
                    w = add(w, x.unsigned_abs())?;
                    h = add(h, y.unsigned_abs())?;
                    layers = layers.checked_add(1).ok_or_else(|| {
                        self.base
                            .error(ErrorCode::LimitExceeded, "Scene chain layers overflow")
                    })?;
                }
                _ => {}
            }
            base.effect_size(w, h, layers, limits)
                .map_err(|e| self.base.error(e.code, e.message))?;
            let step = old.checked_add(cells(w, h, layers)).ok_or_else(|| {
                self.base
                    .error(ErrorCode::LimitExceeded, "Scene chain storage overflow")
            })?;
            let temporary = if matches!(op, Op::Outline(_) | Op::Shadow(..)) {
                image_cells
            } else {
                0
            };
            peak = peak.max(step.checked_add(temporary).ok_or_else(|| {
                self.base
                    .error(ErrorCode::LimitExceeded, "Scene effect temporary overflow")
            })?);
            work = work
                .checked_add(step.checked_mul(16).ok_or_else(|| {
                    self.base
                        .error(ErrorCode::LimitExceeded, "Scene chain work overflow")
                })?)
                .ok_or_else(|| {
                    self.base
                        .error(ErrorCode::LimitExceeded, "Scene chain work overflow")
                })?;
        }
        budget
            .ensure_pixels(peak)
            .and_then(|_| budget.work(work))
            .and_then(|_| budget.pixels(cells(w, h, layers)))
            .map_err(|e| self.base.error(e.code, e.message))?;
        self.apply(base, palettes, limits, uses)
    }
    /// The chain written without spaces, which names the sprite it builds.
    pub fn canonical(&self) -> String {
        let mut name = self.base.text.to_owned();
        for (_, op) in &self.ops {
            name.push(':');
            match op {
                Op::FlipX => name.push_str("flip_x"),
                Op::FlipY => name.push_str("flip_y"),
                Op::Rotate(q) => name.push_str(&format!("rot{}", q * 90)),
                Op::Offset(dx, dy) => name.push_str(&format!("offset({dx},{dy})")),
                Op::Pad(n) => name.push_str(&format!("pad({n})")),
                Op::Scale(n) => name.push_str(&format!("scale({n})")),
                Op::Shade(n) => name.push_str(&format!("shade({n})")),
                Op::Fill(k) => name.push_str(&format!("fill({k})")),
                Op::Fade(n) => name.push_str(&format!("fade({n})")),
                Op::Swap(p) => name.push_str(&format!("swap({})", p.text)),
                Op::Outline(k) => name.push_str(&format!("outline({k})")),
                Op::Size(w, h, fill) => name.push_str(&format!(
                    "size({w}x{h}{})",
                    if *fill == Fill::Tile { ",tile" } else { "" }
                )),
                Op::Shadow(k, x, y, mode) => name.push_str(&format!(
                    "shadow({k},{x},{y}{})",
                    if *mode == Shadow::Long { ",long" } else { "" }
                )),
            }
        }
        name
    }

    /// The chain without its trailing `flip_x`, `flip_y` and `rot180`, and whether
    /// those flip the result horizontally and vertically (`rot180` flips both). An
    /// engine flips a sprite when it draws it, so frames state the flips instead of
    /// storing flipped pixels.
    pub fn split_flips(&self) -> (Chain<'a>, bool, bool) {
        let mut chain = self.clone();
        let (mut flip_x, mut flip_y) = (false, false);
        while let Some((_, op)) = chain.ops.last() {
            match op {
                Op::FlipX => flip_x = !flip_x,
                Op::FlipY => flip_y = !flip_y,
                Op::Rotate(2) => {
                    flip_x = !flip_x;
                    flip_y = !flip_y;
                }
                _ => break,
            }
            chain.ops.pop();
        }
        (chain, flip_x, flip_y)
    }

    /// Applies the modifiers to `sprite`, the chain's base. Before each modifier, adds
    /// to `uses` the sprite's palette and keys then: every key that a step can depend
    /// on, though a later step may swap or move it out of the result.
    pub fn apply(
        &self,
        sprite: &Sprite,
        palettes: &[Palette],
        limits: &Limits,
        uses: &mut PaletteUses,
    ) -> Parsed<Sprite> {
        sprite
            .effect_size(sprite.width, sprite.height, sprite.layers.len(), limits)
            .map_err(|e| self.base.error(e.code, e.message))?;
        let mut sprite = sprite.clone();
        for (token, op) in &self.ops {
            let (mut w, mut h, mut layers) = (sprite.width, sprite.height, sprite.layers.len());
            match op {
                Op::Outline(_) => layers += 1,
                Op::Pad(n) => {
                    let twice = n
                        .checked_mul(2)
                        .ok_or_else(|| token.error(ErrorCode::LimitExceeded, "Padding overflow"))?;
                    w = w.checked_add(twice).ok_or_else(|| {
                        token.error(ErrorCode::LimitExceeded, "Padding width overflow")
                    })?;
                    h = h.checked_add(twice).ok_or_else(|| {
                        token.error(ErrorCode::LimitExceeded, "Padding height overflow")
                    })?;
                }
                Op::Size(width, height, _) => {
                    w = *width;
                    h = *height;
                }
                Op::Scale(n) => {
                    (w, h) = crate::effects::scaled_size(w, h, *n)
                        .map_err(|e| token.error(e.code, e.message))?;
                }
                Op::Shadow(_, x, y, _) => {
                    w = w.checked_add(x.unsigned_abs()).ok_or_else(|| {
                        token.error(ErrorCode::LimitExceeded, "Shadow width overflow")
                    })?;
                    h = h.checked_add(y.unsigned_abs()).ok_or_else(|| {
                        token.error(ErrorCode::LimitExceeded, "Shadow height overflow")
                    })?;
                    layers += 1;
                }
                _ => {}
            }
            sprite
                .effect_size(w, h, layers, limits)
                .map_err(|e| token.error(e.code, e.message))?;
            for (palette, key) in sprite.palette_keys() {
                uses.insert((palette.to_owned(), key));
            }
            sprite = match op {
                Op::FlipX => sprite.flip_x(),
                Op::FlipY => sprite.flip_y(),
                Op::Rotate(q) => sprite.rotate(*q),
                Op::Offset(dx, dy) => sprite.offset(*dx, *dy),
                Op::Pad(n) => sprite
                    .pad_within(*n, limits.max_sprite_side)
                    .map_err(|e| token.error(e.code, e.message))?,
                Op::Scale(n) => sprite
                    .scale_with(*n, limits)
                    .map_err(|e| token.error(e.code, e.message))?,
                Op::Shade(n) => sprite.shade(*n),
                Op::Fill(key) => sprite
                    .fill(*key)
                    .map_err(|e| token.error(e.code, e.message))?,
                Op::Fade(n) => sprite.fade(*n),
                Op::Swap(name) => {
                    let palette =
                        palettes
                            .iter()
                            .find(|p| p.name == name.text)
                            .ok_or_else(|| {
                                name.error(
                                    ErrorCode::UnknownName,
                                    format!("Unknown palette `{}`", name.text),
                                )
                            })?;
                    sprite
                        .with_palette(palette)
                        .map_err(|e| name.error(e.code, e.message))?
                }
                Op::Outline(key) => sprite
                    .outline(*key)
                    .map_err(|e| token.error(e.code, e.message))?,
                Op::Size(w, h, fill) => sprite
                    .resize_with(*w, *h, *fill, limits)
                    .map_err(|e| token.error(e.code, e.message))?,
                Op::Shadow(k, x, y, mode) => sprite
                    .shadow_with(*k, *x, *y, *mode, limits)
                    .map_err(|e| token.error(e.code, e.message))?,
            };
        }
        Ok(sprite)
    }
}

/// Palettes and the keys that sprites used from them midway through chains.
pub(crate) type PaletteUses = std::collections::BTreeSet<(String, char)>;

/// Parses a chain from one word.
pub(crate) fn parse<'a>(token: Token<'a>, limits: &Limits) -> Parsed<Chain<'a>> {
    parse_frames(token, limits, |t| check_sprite_name(t).map(|()| t))
}

/// As [`parse`], with the sprite's name made from what is written by `name`.
pub(crate) fn parse_frames<'a>(
    token: Token<'a>,
    limits: &Limits,
    name: impl Fn(Token<'a>) -> Parsed<Token<'a>>,
) -> Parsed<Chain<'a>> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut start_chars = 0;
    for (chars, (i, c)) in token.text.char_indices().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                parts.push(Token {
                    text: &token.text[start..i],
                    pos: token.at(start_chars),
                });
                start = i + 1;
                start_chars = chars + 1;
            }
            _ => {}
        }
    }
    parts.push(Token {
        text: &token.text[start..],
        pos: token.at(start_chars),
    });
    let base = parts[0];
    if base.text.is_empty() {
        return Err(base.error(ErrorCode::Syntax, "Expected a sprite's name"));
    }
    let base = name(base)?;
    let mut ops = Vec::new();
    for &part in &parts[1..] {
        ops.push((part, modifier(part, limits)?));
    }
    Ok(Chain { base, ops })
}

fn modifier<'a>(part: Token<'a>, limits: &Limits) -> Parsed<Op<'a>> {
    if part.text.is_empty() {
        return Err(part.error(
            ErrorCode::Syntax,
            format!("Expected a modifier after `:`: {MODIFIERS}"),
        ));
    }
    let (name, args) = match part.text.find('(') {
        Some(open) => {
            if !part.text.ends_with(')') {
                return Err(Error::at(
                    part.end(),
                    ErrorCode::Syntax,
                    format!("Expected `)` to close `{}(`", &part.text[..open]),
                ));
            }
            let inner = &part.text[open + 1..part.text.len() - 1];
            let offset = part.text[..open + 1].chars().count();
            (&part.text[..open], Some(arguments(part, inner, offset)))
        }
        None => (part.text, None),
    };
    let no_args = |op: Op<'a>| -> Parsed<Op<'a>> {
        match &args {
            Some(_) => Err(part.error(ErrorCode::Syntax, format!("`{name}` takes no arguments"))),
            None => Ok(op),
        }
    };
    let expect = |count: usize, usage: &str| -> Parsed<Vec<Token<'a>>> {
        match &args {
            Some(list) if list.len() == count && list.iter().all(|a| !a.text.is_empty()) => {
                Ok(list.clone())
            }
            _ => Err(part.error(ErrorCode::Syntax, format!("Expected `{usage}`"))),
        }
    };
    match name {
        "flip_x" => no_args(Op::FlipX),
        "flip_y" => no_args(Op::FlipY),
        "rot90" => no_args(Op::Rotate(1)),
        "rot180" => no_args(Op::Rotate(2)),
        "rot270" => no_args(Op::Rotate(3)),
        "offset" => {
            let a = expect(2, "offset(dx,dy)")?;
            let max = limits.max_sprite_side as i64;
            Ok(Op::Offset(
                integer(a[0], -max, max)? as i32,
                integer(a[1], -max, max)? as i32,
            ))
        }
        "pad" => {
            let a = expect(1, "pad(n)")?;
            Ok(Op::Pad(
                integer(a[0], 1, limits.max_sprite_side as i64)? as u32
            ))
        }
        "scale" => {
            let a = expect(1, "scale(n)")?;
            Ok(Op::Scale(integer(a[0], 2, 8)? as u32))
        }
        "shade" => {
            let a = expect(1, "shade(n)")?;
            Ok(Op::Shade(integer(a[0], -8, 8)? as i32))
        }
        "swap" => {
            let a = expect(1, "swap(palette)")?;
            check_name(a[0])?;
            Ok(Op::Swap(a[0]))
        }
        "fade" => {
            let a = expect(1, "fade(n)")?;
            Ok(Op::Fade(integer(a[0], 0, 100)? as u32))
        }
        "outline" | "fill" => {
            let a = expect(1, &format!("{name}(key)"))?;
            let mut chars = a[0].text.chars();
            let key = chars.next().unwrap_or(' ');
            if chars.next().is_some() || RESERVED_KEYS.contains(&key) {
                return Err(a[0].error(
                    ErrorCode::Syntax,
                    format!("Expected one palette key, not `{}`", a[0].text),
                ));
            }
            Ok(match name {
                "fill" => Op::Fill(key),
                _ => Op::Outline(key),
            })
        }
        "size" => {
            let a = args
                .as_ref()
                .ok_or_else(|| part.error(ErrorCode::Syntax, "Expected `size(WxH[,tile])`"))?;
            if a.is_empty() || a.len() > 2 {
                return Err(part.error(ErrorCode::Syntax, "Expected `size(WxH[,tile])`"));
            }
            let (w, h) = super::size(a[0], limits.max_sprite_side)?;
            let fill = match a.get(1).map(|t| t.text) {
                None | Some("stretch") => Fill::Stretch,
                Some("tile") => Fill::Tile,
                _ => return Err(a[1].error(ErrorCode::InvalidArgument, "Expected stretch or tile")),
            };
            Ok(Op::Size(w, h, fill))
        }
        "shadow" => {
            let a = args.as_ref().ok_or_else(|| {
                part.error(
                    ErrorCode::Syntax,
                    "Expected `shadow(key,dx,dy[,hard|long])`",
                )
            })?;
            if !(3..=4).contains(&a.len()) {
                return Err(part.error(
                    ErrorCode::Syntax,
                    "Expected `shadow(key,dx,dy[,hard|long])`",
                ));
            }
            let mut chars = a[0].text.chars();
            let key = chars
                .next()
                .ok_or_else(|| a[0].error(ErrorCode::Syntax, "Expected one palette key"))?;
            if chars.next().is_some() || RESERVED_KEYS.contains(&key) {
                return Err(a[0].error(ErrorCode::Syntax, "Expected one palette key"));
            }
            let mode = match a.get(3).map(|t| t.text) {
                None | Some("hard") => Shadow::Hard,
                Some("long") => Shadow::Long,
                _ => return Err(a[3].error(ErrorCode::InvalidArgument, "Expected hard or long")),
            };
            Ok(Op::Shadow(
                key,
                integer(a[1], -8, 8)? as i32,
                integer(a[2], -8, 8)? as i32,
                mode,
            ))
        }
        _ => Err(part.error(
            ErrorCode::Syntax,
            format!("Unknown modifier `{name}`; expected {MODIFIERS}"),
        )),
    }
}

/// Splits `inner`, which starts `offset` characters into `part`, at commas, and trims
/// each argument.
fn arguments<'a>(part: Token<'a>, inner: &'a str, offset: usize) -> Vec<Token<'a>> {
    let mut out = Vec::new();
    let mut chars = offset;
    for piece in inner.split(',') {
        let leading = piece.len() - piece.trim_start().len();
        let text = piece.trim();
        out.push(Token {
            text,
            pos: part.at(chars + piece[..leading].chars().count()),
        });
        chars += piece.chars().count() + 1;
    }
    out
}

fn integer(token: Token, min: i64, max: i64) -> Parsed<i64> {
    let digits = token.text.strip_prefix('-').unwrap_or(token.text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(token.error(
            ErrorCode::Syntax,
            format!("Expected a whole number, not `{}`", token.text),
        ));
    }
    match token.text.parse::<i64>() {
        Ok(v) if (min..=max).contains(&v) => Ok(v),
        _ => Err(token.error(
            ErrorCode::InvalidArgument,
            format!("`{}` must be {min}..={max}", token.text),
        )),
    }
}
