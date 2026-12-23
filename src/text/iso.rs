//! `iso NAME WxH`, isometric solids and sprites, and `isomap NAME tile=WxH`, a map of
//! isometric tiles.

use super::chain::{self, Chain};
use super::figure::{number, point, radii, whole_number};
use super::lex::{Node, Token};
use super::rig::{flatten, grid_sprite};
use super::sprite::{Body, SpriteDef};
use super::{Header, Parsed, Parser, size};
use crate::iso::{Area, Cover, Roof, Scene, Side, Vec3, turned};
use crate::placement::{Facing, Placement};
use crate::rig::Grid;
use crate::{ErrorCode, Palette, Sprite};

pub(crate) struct IsoDef<'a> {
    width: u32,
    height: u32,
    palette: Option<Token<'a>>,
    origin: (f64, f64),
    outline: Option<Token<'a>>,
    items: Vec<Item<'a>>,
    /// Whether what is nearer covers what is farther, in whatever order it is written.
    sorted: bool,
    /// The ground it stands on, when it says.
    ground: Option<Ground>,
}

/// The tiles that an iso stands on, and the way it is turned.
#[derive(Clone, Copy)]
pub(super) struct Ground {
    /// Tiles along `x` and `y`, before it is turned.
    tiles: (u32, u32),
    /// The side of a tile.
    tile: u32,
    /// The way it faces as written, when it is drawn from its four sides.
    front: Option<Facing>,
    /// Quarter turns clockwise.
    turns: usize,
}

impl Ground {
    /// Its sides before it is turned.
    fn sides(&self) -> (f64, f64) {
        let side = |n: u32| (n * self.tile) as f64;
        (side(self.tiles.0), side(self.tiles.1))
    }
    fn place(&self, name: &str, origin: (f64, f64)) -> Placement {
        let (w, d) = self.tiles;
        Placement {
            name: name.to_owned(),
            origin: (origin.0 as i32, origin.1 as i32),
            footprint: if self.turns % 2 == 0 { (w, d) } else { (d, w) },
            tile: self.tile,
            facing: self.front.map(|f| f.turned(self.turns)),
        }
    }
}

/// The way an iso with `turns=` faces as written, for the names of its sides.
pub(super) fn front(node: &Node) -> Option<Facing> {
    let mut tokens = node.line.tokens.iter();
    let turns = tokens.find_map(|t| t.text.strip_prefix("turns="))?;
    Some(Facing::named(turns).unwrap_or(Facing::SouthEast))
}

/// The most frames of an animated iso: a scene is longer than a motion.
const MOST_FRAMES: usize = 128;

/// The names that an iso makes from its own: what follows it, and the column where each
/// is kept. One for each side, followed by those of its frames.
pub(super) fn made_names(node: &Node) -> Vec<(usize, String)> {
    let moving = node.line.tokens.iter();
    let moving = moving.clone().any(|t| t.text.starts_with("frames="));
    let count = if moving {
        super::figure::frames_up_to(node, MOST_FRAMES)
    } else {
        0
    };
    let Some(front) = front(node) else {
        return (0..count).map(|i| (i, format!(".{}", i + 1))).collect();
    };
    let mut names = Vec::new();
    for turn in 0..4 {
        let side = front.turned(turn).name();
        let from = turn * (count + 1);
        names.push((from, format!(".{side}")));
        names.extend((0..count).map(|i| (from + 1 + i, format!(".{side}.{}", i + 1))));
    }
    names
}

struct Item<'a> {
    /// Where its name is.
    pos: crate::Position,
    kind: ItemKind<'a>,
    at: Vec3,
    tone: i32,
    /// The key drawn around it over what is behind.
    edge: Option<Token<'a>>,
    /// Whether it is there in the frame being read.
    shown: bool,
}

enum ItemKind<'a> {
    Solid {
        size: Vec3,
        covers: [CoverDef<'a>; 3],
        /// Quarter turns of the top's texture.
        turns: usize,
    },
    Roof {
        size: Vec3,
        kind: Roof,
        slope: CoverDef<'a>,
        end: CoverDef<'a>,
    },
    Column {
        r: (f64, f64),
        height: f64,
        ramp: Token<'a>,
    },
    Ball {
        r: f64,
        ramp: Token<'a>,
    },
    /// Moves the shades of the ground by `steps`.
    Shadow {
        area: Area,
        steps: i32,
    },
    /// Another iso sprite, its origin at the item's place.
    Put(Chain<'a>, (f64, f64)),
    Sprite(Chain<'a>),
    /// An awning, over a wall on the right or the left.
    Slope {
        size: Vec3,
        to: Side,
        cover: CoverDef<'a>,
    },
    /// Darkens what is drawn by some steps, but for lights: places and reaches.
    Night {
        steps: i32,
        lights: Vec<(Vec3, f64)>,
    },
}

#[derive(Clone)]
enum CoverDef<'a> {
    Ramp(Token<'a>),
    Texture(Chain<'a>),
}

pub(crate) struct IsomapDef<'a> {
    tile: (u32, u32),
    palette: Option<Token<'a>>,
    legend: Vec<(char, Vec<Stamp<'a>>)>,
    rows: Vec<Token<'a>>,
}

struct Stamp<'a> {
    chain: Chain<'a>,
    shift: (i64, i64),
}

impl<'a> IsoDef<'a> {
    pub(super) fn chains(&self) -> Vec<&Chain<'a>> {
        fn cover<'c, 'a>(c: &'c CoverDef<'a>) -> Option<&'c Chain<'a>> {
            match c {
                CoverDef::Texture(chain) => Some(chain),
                CoverDef::Ramp(_) => None,
            }
        }
        let mut chains = Vec::new();
        for item in &self.items {
            match &item.kind {
                ItemKind::Solid { covers, .. } => chains.extend(covers.iter().filter_map(cover)),
                ItemKind::Roof { slope, end, .. } => {
                    chains.extend([slope, end].into_iter().filter_map(cover));
                }
                ItemKind::Slope { cover: c, .. } => chains.extend(cover(c)),
                ItemKind::Sprite(chain) | ItemKind::Put(chain, _) => chains.push(chain),
                _ => {}
            }
        }
        chains
    }
}

impl<'a> IsomapDef<'a> {
    pub(super) fn chains(&self) -> Vec<&Chain<'a>> {
        self.legend
            .iter()
            .flat_map(|(_, stamps)| stamps.iter().map(|s| &s.chain))
            .collect()
    }
}

fn split3<'a>(token: Token<'a>, by: char, example: &str) -> Parsed<Vec3> {
    let mut out = [0.0; 3];
    let parts: Vec<&str> = token.text.split(by).collect();
    if parts.len() != 3 {
        return Err(token.error(
            ErrorCode::Syntax,
            format!("Expected `{example}`, not `{}`", token.text),
        ));
    }
    let mut offset = 0;
    for (value, text) in out.iter_mut().zip(parts) {
        *value = number(Token {
            text,
            pos: token.at(offset),
        })?;
        offset += text.chars().count() + 1;
    }
    Ok(out)
}

impl<'a> Parser<'a, '_> {
    pub(super) fn iso(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "iso")?;
        let name = header.name;
        let palette = header.option("palette");
        let ground = self.iso_ground(&mut header)?;
        let origin = header.option("origin");
        let tall = header.option("height");
        let ((width, height), origin) = match (&header.args[..], ground, tall) {
            (&[size_token], _, None) => {
                let origin = origin.ok_or_else(|| {
                    name.error(
                        ErrorCode::Syntax,
                        "An iso needs `origin=X,Y`: where 0,0,0, the far corner of the ground, is drawn",
                    )
                })?;
                let at = point(origin)?;
                if ground.is_some() && (at.0.fract() != 0.0 || at.1.fract() != 0.0) {
                    return Err(origin.error(
                        ErrorCode::InvalidArgument,
                        "The origin of an iso with a footprint is a whole pixel",
                    ));
                }
                (size(size_token, self.limits.max_sprite_side)?, at)
            }
            // The canvas that holds its volume, with room for an outline and eaves.
            (&[], Some(g), Some(t)) if origin.is_none() => {
                const ROOM: u32 = 4;
                let max = self.limits.max_sprite_side;
                let tall = whole_number(t, 1, 1024)? as u32;
                let across = (g.tiles.0 + g.tiles.1) * g.tile;
                let canvas = (across + 2 * ROOM, across / 2 + tall + 2 * ROOM);
                if canvas.0 > max || canvas.1 > max {
                    return Err(t.error(
                        ErrorCode::LimitExceeded,
                        format!(
                            "Its canvas is {}x{}, more than the limit of {max} a side",
                            canvas.0, canvas.1
                        ),
                    ));
                }
                let left = ROOM + g.tiles.1 * g.tile;
                (canvas, (left as f64, (ROOM + tall) as f64))
            }
            _ => {
                return Err(name.end_error(
                    "Expected a size and `origin=X,Y`, such as `iso hut 64x64 origin=32,20`, \
                     or `footprint=CxR height=N` alone"
                        .into(),
                ));
            }
        };
        let front = ground.and_then(|g| g.front);
        let sorted = match header.option("order") {
            None => front.is_some(),
            Some(t) if t.text == "depth" => true,
            Some(t) if t.text == "written" && front.is_none() => false,
            Some(t) => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    "An order is `depth`, or `written` for an iso without `turns=`",
                ));
            }
        };
        let outline = header.option("outline");
        let moving = match header.option("frames") {
            None => false,
            Some(t) => whole_number(t, 2, MOST_FRAMES as i64).map(|_| true)?,
        };
        let ticks = header.option("ticks");
        let ticks = ticks.map_or(Ok(6), |t| whole_number(t, 1, 3600))? as u32;
        header.finish(
            "iso",
            "`palette=`, `origin=`, `height=`, `footprint=`, `tile=`, `turns=`, `order=`, \
             `outline=`, `frames=` or `ticks=`",
        )?;
        if node.children.is_empty() {
            return Err(name.end_error("An iso needs solids or sprites under it".into()));
        }
        let count = if moving {
            super::figure::frames_up_to(node, MOST_FRAMES)
        } else {
            1
        };
        self.iso_frames = count;
        self.iso_ticks = ticks;
        let step = if moving { count + 1 } else { 1 };
        for turn in 0..if front.is_some() { 4 } else { 1 } {
            let ground = ground.map(|g| Ground { turns: turn, ..g });
            // What is left of the origin is as deep as the ground.
            let origin = match ground {
                Some(g) if turn % 2 == 1 => {
                    let (w, d) = g.sides();
                    (origin.0 - d + w, origin.1)
                }
                _ => origin,
            };
            let made = |i: usize| Token {
                text: name.text,
                pos: name.at(turn * step + i),
            };
            let side = match front {
                Some(_) => self.generated(made(0))?,
                None => name,
            };
            if let Some(g) = ground {
                self.placements.push(g.place(side.text, origin));
            }
            self.iso_ground = ground;
            let mut names = Vec::new();
            for frame in 0..count {
                self.iso_frame = frame;
                let (mut items, mut ok) = (Vec::new(), true);
                for child in &node.children {
                    match self.iso_item(child) {
                        Ok(item) if !item.shown => {}
                        Ok(item) => items.push(item),
                        Err(e) => {
                            self.errors.push(e);
                            ok = false;
                        }
                    }
                }
                let made = match moving {
                    true => self.generated(made(frame + usize::from(front.is_some())))?,
                    false => side,
                };
                names.push(made);
                self.sprites.push(SpriteDef {
                    name: made,
                    slice: None,
                    body: Body::Iso(
                        IsoDef {
                            width,
                            height,
                            palette,
                            origin,
                            outline,
                            items,
                            sorted,
                            ground,
                        },
                        ok,
                    ),
                });
                // Its errors are the same in every frame, and from every side.
                if !ok {
                    return Ok(());
                }
            }
            if moving {
                self.generated_animation(side, &names, &vec![ticks; names.len()], true);
            }
        }
        Ok(())
    }

    /// `footprint=CxR [tile=N] [turns=se|sw|nw|ne]`.
    fn iso_ground(&self, header: &mut Header<'a>) -> Parsed<Option<Ground>> {
        let tile = header.option("tile");
        let turns = header.option("turns");
        let Some(footprint) = header.option("footprint") else {
            return match tile.or(turns) {
                None => Ok(None),
                Some(t) => Err(t.error(
                    ErrorCode::Syntax,
                    "`tile=` and `turns=` need `footprint=CxR`, the tiles it stands on",
                )),
            };
        };
        let tile = tile.map_or(Ok(16), |t| whole_number(t, 2, 128))? as u32;
        let front = turns.map(|t| {
            Facing::named(t.text).ok_or_else(|| {
                t.error(
                    ErrorCode::Syntax,
                    "`turns=` is the way it faces as written: `se` for the right, `sw` for the \
                     left, `nw` or `ne`",
                )
            })
        });
        Ok(Some(Ground {
            tiles: size(footprint, 64)?,
            tile,
            front: front.transpose()?,
            turns: 0,
        }))
    }

    /// A sprite and its modifiers, where `NAME.*` is the frame of a motion, or of
    /// another iso, for the frame being drawn.
    fn iso_chain(&self, token: Token<'a>) -> Parsed<Chain<'a>> {
        chain::parse_frames(token, self.limits, |t| {
            let Some(name) = t.text.strip_suffix(".*") else {
                return super::check_sprite_name(t).map(|()| t);
            };
            let of = |s: &&SpriteDef<'a>| {
                let rest = s.name.text.strip_prefix(name)?.strip_prefix('.')?;
                rest.parse::<usize>().ok()
            };
            let count = self.sprites.iter().filter_map(|s| of(&s)).max();
            let count = count.ok_or_else(|| {
                t.error(
                    ErrorCode::UnknownName,
                    format!("No motion or animated iso `{name}` is written before this"),
                )
            })?;
            // What ends is seen from the first frame of its line on, for as long as it
            // lasts, and then as it ended.
            let since = (self.iso_frame + 1).saturating_sub(self.iso_since) as u32;
            if let Some(text) = self.once_sprite(name, since.saturating_mul(self.iso_ticks)) {
                return Ok(Token { text, pos: t.pos });
            }
            let frame = self.iso_frame % count.max(1) + 1;
            let found = self.sprites.iter().find(|s| of(s) == Some(frame));
            Ok(Token {
                text: found.map_or(t.text, |s| s.name.text),
                pos: t.pos,
            })
        })
    }

    fn iso_item(&mut self, node: &Node<'a>) -> Parsed<Item<'a>> {
        let keyword = node.line.first();
        if let Some(child) = node.children.first() {
            let first = child.line.first();
            return Err(first.error(ErrorCode::Syntax, "Unexpected indented line"));
        }
        let mut header = Header::new(node, keyword.text)?;
        let name = header.name;
        let is_sprite = matches!(keyword.text, "sprite" | "put");
        // From one frame to another, all along when it does not say.
        let last = self.iso_frames as i64;
        let (first, until) = match header.option("during") {
            None => (1, last),
            Some(t) => {
                let (a, b) = t.text.split_once('-').unwrap_or((t.text, t.text));
                let a = whole_number(Token { text: a, ..t }, 1, last)?;
                (a, whole_number(Token { text: b, ..t }, a, last)?)
            }
        };
        self.iso_since = first as usize;
        if header.args.len() != usize::from(is_sprite) {
            return Err(name.end_error(if is_sprite {
                "Expected `sprite NAME CHAIN at=X,Y,Z`".into()
            } else {
                format!("Expected options after `{}`", name.text)
            }));
        }
        // How far it is turned, and the ground it is turned on.
        let (turns, ground) = match self.iso_ground {
            Some(g) => (g.turns, g.sides()),
            None => (0, (0.0, 0.0)),
        };
        let mut wide = (0.0, 0.0);
        let mut spread = |v: Vec3| {
            wide = (v[0], v[1]);
            let (_, (w, d)) = turned([0.0; 3], wide, ground, turns);
            [w, d, v[2]]
        };
        let mut need = |key: &str| {
            header.option(key).ok_or_else(|| {
                name.error(
                    ErrorCode::Syntax,
                    format!("A {} needs `{key}=`", keyword.text),
                )
            })
        };
        let at = if keyword.text == "night" {
            [0.0; 3]
        } else {
            split3(need("at")?, ',', "at=X,Y,Z")?
        };
        let mut volume = |t: Token<'a>| {
            let v = split3(t, 'x', "size=WxDxH")?;
            if v.iter().any(|n| *n <= 0.0) {
                return Err(t.error(ErrorCode::InvalidArgument, "Every size must be more than 0"));
            }
            Ok(spread(v))
        };
        let kind = match keyword.text {
            "box" => {
                let size = volume(need("size")?)?;
                let ramp = header.option("ramp");
                let mut face = |key: &str| self.cover(&mut header, key, ramp, name);
                let (top, left, right) = (face("top")?, face("left")?, face("right")?);
                // What the sides away from the viewer have, for when it is turned.
                let mut behind = |key: &str, front: &CoverDef<'a>| -> Parsed<CoverDef<'a>> {
                    Ok(match (header.option(key), ramp) {
                        (Some(t), _) => CoverDef::Texture(self.iso_chain(t)?),
                        (None, Some(ramp)) => CoverDef::Ramp(ramp),
                        (None, None) => front.clone(),
                    })
                };
                let left_back = behind("left_back", &left)?;
                let right_back = behind("right_back", &right)?;
                // By the sides they are on: see `Side::ALL`.
                let sides = [right, left, right_back, left_back];
                let seen = |side: Side| {
                    let from = Side::ALL.iter().position(|s| s.turned(turns) == side);
                    sides[from.unwrap_or(0)].clone()
                };
                ItemKind::Solid {
                    size,
                    covers: [top, seen(Side::Left), seen(Side::Right)],
                    turns,
                }
            }
            "roof" => {
                let size = volume(need("size")?)?;
                let ridge = need("ridge")?;
                let kind = match ridge.text {
                    "x" => Roof::AlongX,
                    "y" => Roof::AlongY,
                    "point" => Roof::Point,
                    other => {
                        return Err(ridge.error(
                            ErrorCode::Syntax,
                            format!("A ridge is `x`, `y` or `point`, not `{other}`"),
                        ));
                    }
                };
                let kind = match (kind, turns % 2) {
                    (Roof::AlongX, 1) => Roof::AlongY,
                    (Roof::AlongY, 1) => Roof::AlongX,
                    (kind, _) => kind,
                };
                let ramp = header.option("ramp");
                let slope = self.cover(&mut header, "slope", ramp, name)?;
                let end = match kind {
                    Roof::Point => slope.clone(),
                    _ => self.cover(&mut header, "end", ramp, name)?,
                };
                ItemKind::Roof {
                    size,
                    kind,
                    slope,
                    end,
                }
            }
            "slope" => {
                let size = volume(need("size")?)?;
                let side = need("side")?;
                let to = match side.text {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    "left_back" => Side::LeftBack,
                    "right_back" => Side::RightBack,
                    _ => {
                        return Err(side.error(
                            ErrorCode::Syntax,
                            "A side is `left`, `right`, `left_back` or `right_back`",
                        ));
                    }
                };
                let ramp = header.option("ramp");
                ItemKind::Slope {
                    size,
                    to: to.turned(turns),
                    cover: self.cover(&mut header, "slope", ramp, name)?,
                }
            }
            "night" => {
                let steps = whole_number(need("steps")?, 1, 8)? as i32;
                let mut lights = Vec::new();
                if let Some(t) = header.option("lights") {
                    let mut start = 0;
                    for text in t.text.split('/') {
                        let light = Token {
                            text,
                            pos: t.at(start),
                        };
                        start += text.chars().count() + 1;
                        let Some((place, reach)) = text.rsplit_once(',') else {
                            return Err(light.error(ErrorCode::Syntax, "Expected `X,Y,Z,REACH`"));
                        };
                        let reach = radii(Token {
                            text: reach,
                            pos: light.at(place.chars().count() + 1),
                        })?;
                        let place = Token {
                            text: place,
                            ..light
                        };
                        let place = split3(place, ',', "X,Y,Z,REACH")?;
                        lights.push((turned(place, (0.0, 0.0), ground, turns).0, reach.0));
                    }
                    if lights.len() > 64 {
                        return Err(t.error(ErrorCode::LimitExceeded, "More than 64 lights"));
                    }
                }
                ItemKind::Night { steps, lights }
            }
            "column" => {
                let r = need("r")?;
                // The top may come to a point: `r=8,0`.
                let r = match r.text.strip_suffix(",0") {
                    Some(base) => (radii(Token { text: base, ..r })?.0, 0.0),
                    None => radii(r)?,
                };
                let token = need("height")?;
                let height = number(token)?;
                if !(0.0..=1024.0).contains(&height) {
                    return Err(token.error(ErrorCode::InvalidArgument, "A height is 0 to 1024"));
                }
                ItemKind::Column {
                    r,
                    height,
                    ramp: need("ramp")?,
                }
            }
            "ball" => ItemKind::Ball {
                r: radii(need("r")?)?.0,
                ramp: need("ramp")?,
            },
            "shadow" | "glow" => {
                let area = match header.option("size") {
                    None => {
                        let r = header.option("r").ok_or_else(|| {
                            name.error(
                                ErrorCode::Syntax,
                                format!("A {} needs `r=` or `size=WxD`", keyword.text),
                            )
                        })?;
                        Area::Round(radii(r)?.0)
                    }
                    Some(t) => {
                        let (w, d) = size(t, 4096)?;
                        let [w, d, _] = spread([w as f64, d as f64, 0.0]);
                        Area::Square(w, d)
                    }
                };
                let steps = if keyword.text == "glow" { 1 } else { -1 };
                ItemKind::Shadow { area, steps }
            }
            "put" => {
                let mut chain = self.iso_chain(header.args[0])?;
                let find = |name: &str| {
                    let mut all = self.sprites.iter();
                    all.find_map(|s| match &s.body {
                        Body::Iso(iso, _) if s.name.text == name => Some((s.name.text, iso)),
                        _ => None,
                    })
                };
                let (text, mut iso) = find(chain.base.text)
                    .filter(|_| chain.ops.is_empty())
                    .ok_or_else(|| {
                        chain.base.error(
                            ErrorCode::UnknownName,
                            "Expected an `iso` written before this, without modifiers; one with \
                             `turns=` is put by its side, such as `chair.se`",
                        )
                    })?;
                if let Some(g) = iso.ground {
                    let (w, d) = g.place("", iso.origin).footprint;
                    spread([(w * g.tile) as f64, (d * g.tile) as f64, 0.0]);
                }
                if turns > 0 {
                    // Another of its sides is seen: `NAME.SIDE`, and the frame.
                    let seen = iso.ground.and_then(|g| {
                        let side = g.front?.turned(g.turns);
                        let mut parts: Vec<&str> = text.split('.').collect();
                        *parts.get_mut(1)? = side.turned(turns).name();
                        find(&parts.join("."))
                    });
                    let (text, other) = seen.ok_or_else(|| {
                        chain.base.error(
                            ErrorCode::InvalidArgument,
                            "What is put in an iso with `turns=` needs `turns=` as well",
                        )
                    })?;
                    chain.base.text = text;
                    iso = other;
                }
                let origin = iso.origin;
                self.put_isos.insert(chain.base.text);
                ItemKind::Put(chain, origin)
            }
            "sprite" => ItemKind::Sprite(self.iso_chain(header.args[0])?),
            other => {
                return Err(keyword.error(
                    ErrorCode::Syntax,
                    format!(
                        "Unknown iso line `{other}`; expected `box`, `roof`, `column`, `ball`, \
                         `slope`, `shadow`, `glow`, `night`, `put` or `sprite`"
                    ),
                ));
            }
        };
        let tone = match header.option("tone") {
            None => 0,
            Some(t) => {
                let v = number(t)?;
                if v.fract() != 0.0 || !(-8.0..=8.0).contains(&v) {
                    return Err(t.error(ErrorCode::InvalidArgument, "A tone is -8 to 8 steps"));
                }
                v as i32
            }
        };
        let edge = header.option("edge");
        let now = self.iso_frame as i64 + 1;
        let at = match header.option("to") {
            None => at,
            Some(t) => {
                let to = split3(t, ',', "to=X,Y,Z")?;
                let gone = (now - first) as f64 / (until - first + 1) as f64;
                let part = gone.clamp(0.0, 1.0);
                [0, 1, 2].map(|i| at[i] + (to[i] - at[i]) * part)
            }
        };
        let at = turned(at, wide, ground, turns).0;
        // Seen from some sides only, by the way it then faces.
        let mut seen = true;
        if let Some(t) = header.option("only") {
            let front = self.iso_ground.and_then(|g| g.front);
            let front = front.ok_or_else(|| {
                t.error(
                    ErrorCode::InvalidArgument,
                    "`only=` is for an iso with `turns=`",
                )
            })?;
            let mut sides = Vec::new();
            for side in t.text.split(',') {
                sides.push(Facing::named(side).ok_or_else(|| {
                    t.error(ErrorCode::Syntax, "Expected sides, such as `only=se,sw`")
                })?);
            }
            seen = sides.contains(&front.turned(turns));
        }
        header.finish(
            keyword.text,
            "`at=`, its size, its materials, `tone=`, `edge=`, `to=`, `during=` or `only=`",
        )?;
        Ok(Item {
            pos: name.pos,
            kind,
            at,
            tone,
            edge,
            shown: seen && (first..=until).contains(&now),
        })
    }

    fn cover(
        &self,
        header: &mut Header<'a>,
        key: &str,
        ramp: Option<Token<'a>>,
        name: Token<'a>,
    ) -> Parsed<CoverDef<'a>> {
        match (header.option(key), ramp) {
            (Some(t), _) => Ok(CoverDef::Texture(self.iso_chain(t)?)),
            (None, Some(ramp)) => Ok(CoverDef::Ramp(ramp)),
            (None, None) => Err(name.error(
                ErrorCode::Syntax,
                format!(
                    "`{}` needs `{key}=SPRITE`, or `ramp=NAME` for every face",
                    name.text
                ),
            )),
        }
    }

    /// Draws `def`, given the sprites of its chains, in order.
    pub(super) fn iso_sprite(
        &mut self,
        name: Token,
        def: &IsoDef,
        drawings: &[Sprite],
        palettes: &[Palette],
    ) -> Option<Sprite> {
        let palette = self.sprite_palette(name, def.palette, palettes)?;
        let area = def.width as u64 * def.height as u64;
        let work = def.items.iter().fold(0u64, |sum, item| {
            sum + area
                * match item.kind {
                    ItemKind::Column { height, .. } => height as u64 / 4 + 1,
                    ItemKind::Sprite(_) | ItemKind::Put(..) | ItemKind::Shadow { .. } => 1,
                    ItemKind::Night { ref lights, .. } => 2 + lights.len() as u64 / 2,
                    _ => 3,
                }
        });
        if !self.charge(name, work) {
            return None;
        }
        let drawn = self.draw_iso(name, def, drawings, palette);
        match drawn {
            Ok(grid) => Some(grid_sprite(name, grid, palette, &mut self.trail)),
            Err(e) => {
                self.errors.push(e);
                None
            }
        }
    }

    fn draw_iso(
        &mut self,
        name: Token,
        def: &IsoDef,
        drawings: &[Sprite],
        palette: &Palette,
    ) -> Parsed<Grid> {
        let ramp = |t: Token| {
            let found = palette.ramp(t.text);
            found.map(|r| r.keys.as_slice()).ok_or_else(|| {
                t.error(
                    ErrorCode::UnknownName,
                    format!("Palette `{}` has no ramp `{}`", palette.name, t.text),
                )
            })
        };
        let mut grids = Vec::new();
        for (sprite, chain) in drawings.iter().zip(def.chains()) {
            grids.push(flatten(sprite, palette, chain.base)?);
        }
        let mut grids = grids.iter();
        let mut cover =
            |c: &CoverDef| -> Parsed<Cover> {
                Ok(match c {
                    CoverDef::Ramp(t) => Cover::Ramp(ramp(*t)?),
                    // One grid was made for each texture, in this order.
                    CoverDef::Texture(chain) => Cover::Texture(grids.next().ok_or_else(|| {
                        chain.base.error(ErrorCode::UnknownName, "Missing texture")
                    })?),
                })
            };
        let mut scene = Scene {
            grid: Grid::new(def.width, def.height).traced(self.trail.on),
            origin: def.origin,
            palette,
            depth: vec![f32::MIN; def.width as usize * def.height as usize],
            sorted: def.sorted,
        };
        for item in &def.items {
            scene.grid.pen = self.trail.mark(item.pos, 0);
            // Drawn apart when it has an edge, to put it over the rest.
            let behind = item.edge.map(|_| scene.part());
            match &item.kind {
                ItemKind::Solid {
                    size,
                    covers,
                    turns,
                } => {
                    let [a, b, c] = covers;
                    let (a, b, c) = (cover(a)?, cover(b)?, cover(c)?);
                    scene.solid(item.at, *size, [&a, &b, &c], item.tone, *turns);
                }
                ItemKind::Roof {
                    size,
                    kind,
                    slope,
                    end,
                } => {
                    let (slope, end) = (cover(slope)?, cover(end)?);
                    scene.roof(item.at, *size, *kind, &slope, &end, item.tone);
                }
                ItemKind::Slope { size, to, cover: c } => {
                    let c = cover(c)?;
                    scene.slope(item.at, *size, *to, &c, item.tone);
                }
                ItemKind::Night { steps, lights } => scene.night(*steps, lights),
                ItemKind::Column { r, height, ramp: t } => {
                    scene.column(item.at, *r, *height, ramp(*t)?, item.tone);
                }
                ItemKind::Ball { r, ramp: t } => scene.ball(item.at, *r, ramp(*t)?, item.tone),
                ItemKind::Shadow { area, steps } => scene.shadow(item.at, *area, *steps),
                ItemKind::Put(chain, origin) => {
                    let Cover::Texture(grid) = cover(&CoverDef::Texture(chain.clone()))? else {
                        continue;
                    };
                    let (x, y) = scene.project(item.at);
                    let place = |a: f64, b: f64| (a - b + 0.5).floor() as i64;
                    let (x, y) = (place(x, origin.0), place(y, origin.1));
                    let inner = self.depths.get(chain.base.text);
                    let here = item.at[0] + item.at[1] + item.at[2];
                    scene.draw(grid, x, y, |sx, sy| {
                        let i = sy as usize * grid.width as usize + sx as usize;
                        inner.map_or(here, |d| here + d[i] as f64)
                    });
                }
                ItemKind::Sprite(chain) => {
                    let Cover::Texture(grid) = cover(&CoverDef::Texture(chain.clone()))? else {
                        continue;
                    };
                    scene.stand(item.at, grid);
                }
            }
            if let (Some(t), Some(below)) = (item.edge, behind) {
                let mut chars = t.text.chars();
                match (chars.next(), chars.next()) {
                    (Some(k), None) if palette.color(k).is_some() => scene.join(below, k),
                    _ => {
                        return Err(t.error(
                            ErrorCode::UnknownName,
                            format!("Key `{}` is not in palette `{}`", t.text, palette.name),
                        ));
                    }
                }
            }
        }
        if let Some(t) = def.outline {
            let mut chars = t.text.chars();
            match (chars.next(), chars.next()) {
                (Some(k), None) if palette.color(k).is_some() => scene.grid.outline(k),
                _ => {
                    return Err(t.error(
                        ErrorCode::UnknownName,
                        format!("Key `{}` is not in palette `{}`", t.text, palette.name),
                    ));
                }
            }
        }
        if self.put_isos.contains(name.text) {
            // Its outline is as near as what it goes around, which is near enough at 0.
            let depth = scene.depth.iter().map(|d| d.max(0.0)).collect();
            self.depths.insert(name.text.to_owned(), depth);
        }
        // A ramp counts as used whole.
        for ramp in &palette.ramps {
            if ramp.keys.iter().any(|k| scene.grid.keys.contains(k)) {
                for &k in &ramp.keys {
                    self.palette_uses.insert((palette.name.clone(), k));
                }
            }
        }
        Ok(scene.grid)
    }

    pub(super) fn isomap(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "isomap")?;
        let name = header.name;
        if let Some(extra) = header.args.first() {
            return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
        }
        let tile = header.option("tile").ok_or_else(|| {
            name.error(
                ErrorCode::Syntax,
                "An isomap needs `tile=WxH`, such as `tile=32x16`",
            )
        })?;
        let (w, h) = size(tile, self.limits.max_sprite_side)?;
        if w % 2 != 0 || h % 2 != 0 {
            return Err(tile.error(ErrorCode::InvalidArgument, "A tile's sides must be even"));
        }
        let palette = header.option("palette");
        header.finish("isomap", "`tile=` or `palette=`")?;
        let mut legend: Vec<(char, Vec<Stamp>)> = Vec::new();
        let mut rows = Vec::new();
        for child in &node.children {
            match child.keyword() {
                "legend" => {
                    for line in &child.children {
                        let entry = self.stamps(line)?;
                        if legend.iter().any(|(k, _)| *k == entry.0) {
                            return Err(line.line.first().error(
                                ErrorCode::DuplicateName,
                                format!("Key `{}` is in the legend twice", entry.0),
                            ));
                        }
                        legend.push(entry);
                    }
                }
                "map" => rows.extend(child.children.iter().map(|c| c.line.first())),
                other => {
                    return Err(child.line.first().error(
                        ErrorCode::Syntax,
                        format!("Unexpected `{other}`; expected `legend` or `map`"),
                    ));
                }
            }
        }
        for row in &rows {
            for (i, key) in row.text.chars().enumerate() {
                if !legend.iter().any(|(k, _)| *k == key) {
                    return Err(crate::Error::at(
                        row.at(i),
                        ErrorCode::UnknownName,
                        format!("Key `{key}` is not in the legend"),
                    ));
                }
            }
        }
        if rows.is_empty() {
            return Err(name.end_error("An isomap needs a `legend` and a `map`".into()));
        }
        self.sprites.push(SpriteDef {
            name,
            slice: None,
            body: Body::Isomap(IsomapDef {
                tile: (w, h),
                palette,
                legend,
                rows,
            }),
        });
        Ok(())
    }

    /// `KEY empty`, or `KEY CHAIN[@DX,DY]...`, the lowest first.
    fn stamps(&mut self, node: &Node<'a>) -> Parsed<(char, Vec<Stamp<'a>>)> {
        let tokens = &node.line.tokens;
        let mut chars = tokens[0].text.chars();
        let (Some(key), None) = (chars.next(), chars.next()) else {
            return Err(tokens[0].error(ErrorCode::Syntax, "A legend key is one character"));
        };
        if tokens.len() == 2 && tokens[1].text == "empty" {
            return Ok((key, Vec::new()));
        }
        if tokens.len() < 2 {
            return Err(tokens[0].end_error("Expected `empty` or sprites".into()));
        }
        let mut stamps = Vec::new();
        for &t in &tokens[1..] {
            let (text, shift) = match t.text.split_once('@') {
                None => (t.text, (0, 0)),
                Some((text, shift)) => {
                    let p = super::figure::whole(Token {
                        text: shift,
                        pos: t.at(text.chars().count() + 1),
                    })?;
                    (text, p)
                }
            };
            let chain = chain::parse(Token { text, pos: t.pos }, self.limits)?;
            stamps.push(Stamp { chain, shift });
        }
        Ok((key, stamps))
    }

    /// Draws the map from the far corner to the near one, each sprite standing on the
    /// near corner of its tile.
    pub(super) fn isomap_sprite(
        &mut self,
        name: Token,
        def: &IsomapDef,
        drawings: &[Sprite],
        palettes: &[Palette],
    ) -> Option<Sprite> {
        let palette = self.sprite_palette(name, def.palette, palettes)?;
        let mut grids = Vec::new();
        for (sprite, chain) in drawings.iter().zip(def.chains()) {
            match flatten(sprite, palette, chain.base) {
                Ok(grid) => grids.push(grid),
                Err(e) => {
                    self.errors.push(e);
                    return None;
                }
            }
        }
        // Each key's grids, with their shifts.
        let mut next = grids.iter();
        type Placed<'g> = (&'g Grid, (i64, i64));
        let legend: Vec<(char, Vec<Placed>)> = def
            .legend
            .iter()
            .map(|(k, stamps)| {
                let stamps = stamps.iter().filter_map(|s| Some((next.next()?, s.shift)));
                (*k, stamps.collect())
            })
            .collect();
        let (half_w, half_h) = (def.tile.0 as i64 / 2, def.tile.1 as i64 / 2);
        let mut cells: Vec<(i64, i64, char)> = Vec::new();
        for (r, row) in def.rows.iter().enumerate() {
            for (c, key) in row.text.chars().enumerate() {
                cells.push((r as i64 + c as i64, c as i64, key));
            }
        }
        cells.sort_unstable();
        // Every sprite's place: the ground of a whole diagonal before what stands on it.
        let mut placed: Vec<(&Grid, i64, i64)> = Vec::new();
        for &(sum, c, key) in &cells {
            let r = sum - c;
            let Some((_, stamps)) = legend.iter().find(|(k, _)| *k == key) else {
                continue;
            };
            for (grid, shift) in stamps {
                let x = (c - r) * half_w - grid.width as i64 / 2 + shift.0;
                let y = (sum + 2) * half_h - grid.height as i64 + shift.1;
                placed.push((grid, x, y));
            }
        }
        let left = placed.iter().map(|p| p.1).min().unwrap_or(0);
        let top = placed.iter().map(|p| p.2).min().unwrap_or(0);
        let right = placed.iter().map(|p| p.1 + p.0.width as i64).max();
        let bottom = placed.iter().map(|p| p.2 + p.0.height as i64).max();
        let (w, h) = (right.unwrap_or(1) - left, bottom.unwrap_or(1) - top);
        let side = self.limits.max_sprite_side as i64;
        if w > side || h > side {
            self.errors.push(name.error(
                ErrorCode::LimitExceeded,
                format!("The map is {w}x{h}, more than the limit of {side} a side"),
            ));
            return None;
        }
        let work = placed
            .iter()
            .map(|(g, ..)| g.width as u64 * g.height as u64)
            .fold(0u64, u64::saturating_add);
        if !self.charge(name, work) {
            return None;
        }
        let mut grid = Grid::new(w as u32, h as u32).traced(self.trail.on);
        for (piece, x, y) in placed {
            grid.draw(piece, x - left, y - top);
        }
        Some(grid_sprite(name, grid, palette, &mut self.trail))
    }
}
