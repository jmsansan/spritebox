//! `rig NAME WxH`: pieces drawn by hand, posed around their pivots.

use std::rc::Rc;

use super::chain::{self, Chain};
use super::figure::{number, point, yes_no};
use super::lex::{Node, Token};
use super::sprite::{Body, SpriteDef};
use super::{Header, Parsed, Parser, check_name, duplicate, size};
use crate::rig::{Grid, Stand, leaves, place};
use crate::sprite::{EMPTY, Layer};
use crate::trace::Trail;
use crate::{ErrorCode, Palette, Sprite};

pub(crate) struct RigDef<'a> {
    width: u32,
    height: u32,
    palette: Option<Token<'a>>,
    /// The key drawn around the whole figure.
    outline: Option<Token<'a>>,
    /// The pieces that stand on the ground, and where it is.
    feet: Vec<usize>,
    ground: f64,
    pieces: Vec<Piece<'a>>,
    poses: Vec<Pose<'a>>,
}

struct Piece<'a> {
    name: Token<'a>,
    chain: Chain<'a>,
    pivot: (f64, f64),
    at: (f64, f64),
    /// The key that sets the piece apart from those behind it.
    edge: Option<Token<'a>>,
    /// Shown only in poses that say `hide=no`.
    hide: bool,
    /// The piece that carries this one, written before or after it.
    on: Option<usize>,
}

struct Pose<'a> {
    name: Token<'a>,
    /// For each piece, how it differs from the way it rests.
    changes: Vec<Change<'a>>,
    /// Moves the whole rig.
    shift: (f64, f64),
}

#[derive(Clone)]
struct Change<'a> {
    shift: (f64, f64),
    turn: f64,
    /// Another drawing of the piece, and its pivot.
    drawing: Option<(Chain<'a>, (f64, f64))>,
    hide: bool,
}

impl<'a> RigDef<'a> {
    /// The chains drawn in pose `pose`, by piece.
    pub(super) fn chains(&self, pose: usize) -> Vec<&Chain<'a>> {
        self.pieces
            .iter()
            .zip(&self.poses[pose].changes)
            .map(|(p, c)| c.drawing.as_ref().map_or(&p.chain, |(chain, _)| chain))
            .collect()
    }
}

/// The keys seen of `sprite`, which must be drawn with `palette` alone.
pub(super) fn flatten(sprite: &Sprite, palette: &Palette, at: Token) -> Parsed<Grid> {
    if sprite.layer_palettes().any(|p| p.name != palette.name) {
        return Err(at.error(
            ErrorCode::InvalidArgument,
            format!(
                "`{}` is not drawn with palette `{}` alone",
                at.text, palette.name
            ),
        ));
    }
    let traced = sprite.layers.iter().any(|l| !l.marks.0.is_empty());
    let mut grid = Grid::new(sprite.width, sprite.height).traced(traced);
    for y in 0..sprite.height {
        for x in 0..sprite.width {
            let key = sprite
                .key(x, y)
                .filter(|&k| palette.color(k).is_some_and(|c| c.a > 0));
            grid.set(x as i64, y as i64, key.unwrap_or(EMPTY));
            let layer = if traced { sprite.top_layer(x, y) } else { None };
            if let Some(layer) = layer {
                let i = y as usize * sprite.width as usize + x as usize;
                grid.marks[i] = (0, sprite.layers[layer].marks.get(i));
            }
        }
    }
    Ok(grid)
}

pub(super) fn grid_sprite(name: Token, grid: Grid, palette: &Palette, trail: &mut Trail) -> Sprite {
    let marks = trail.join(&grid.marks);
    Sprite {
        name: name.text.to_owned(),
        width: grid.width,
        height: grid.height,
        palette: palette.clone(),
        layers: vec![Layer {
            marks,
            ..Layer::new(None, grid.keys)
        }],
        slice: None,
    }
}

impl<'a> Parser<'a, '_> {
    /// Adds to the work of drawing figures, rigs and isometric art.
    pub(super) fn charge(&mut self, name: Token, work: u64) -> bool {
        let before = self.figure_work;
        self.figure_work = before.saturating_add(work);
        let limit = self.limits.max_scene_work;
        if self.figure_work > limit && before <= limit {
            self.errors.push(name.error(
                ErrorCode::LimitExceeded,
                format!("Drawing takes more than the limit of {limit} units of work"),
            ));
        }
        self.figure_work <= limit
    }

    pub(super) fn rig(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "rig")?;
        let name = header.name;
        let size_token = *header
            .args
            .first()
            .ok_or_else(|| name.end_error("Expected the rig's size, such as `48x48`".into()))?;
        if let Some(extra) = header.args.get(1) {
            return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
        }
        let (width, height) = size(size_token, self.limits.max_sprite_side)?;
        let palette = header.option("palette");
        let outline = header.option("outline");
        let feet = header.option("feet");
        let ground = header.option("ground");
        header.finish("rig", "`palette=`, `outline=`, `feet=` or `ground=`")?;
        let (feet, ground) = match (feet, ground) {
            (None, None) => (None, 0.0),
            (Some(f), Some(g)) => {
                let y = number(g)?;
                if y.fract() != 0.0 {
                    return Err(g.error(ErrorCode::InvalidArgument, "The ground is a whole row"));
                }
                (Some(f), y)
            }
            (Some(t), None) | (None, Some(t)) => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    "`feet=PIECE,...` and `ground=Y` go together",
                ));
            }
        };
        let mut pieces: Vec<Piece> = Vec::new();
        let mut on: Vec<Option<Token>> = Vec::new();
        for child in node.children.iter().filter(|c| c.keyword() == "piece") {
            let (piece, carrier) = self.piece(child)?;
            if let Some(first) = pieces.iter().find(|p| p.name.text == piece.name.text) {
                return Err(duplicate(piece.name, "Piece", first.name.pos));
            }
            pieces.push(piece);
            on.push(carrier);
        }
        for (i, carrier) in on.iter().enumerate() {
            if let Some(t) = carrier {
                let found = pieces.iter().position(|p| p.name.text == t.text);
                pieces[i].on = Some(found.ok_or_else(|| {
                    t.error(
                        ErrorCode::UnknownName,
                        format!("Unknown piece `{}`", t.text),
                    )
                })?);
            }
        }
        let mut standing = Vec::new();
        for (t, text) in feet
            .iter()
            .flat_map(|t| t.text.split(',').map(move |n| (t, n)))
        {
            let found = pieces.iter().position(|p| p.name.text == text);
            standing.push(found.ok_or_else(|| {
                t.error(ErrorCode::UnknownName, format!("Unknown piece `{text}`"))
            })?);
        }
        for i in 0..pieces.len() {
            let (mut at, mut steps) = (pieces[i].on, 0);
            while let Some(j) = at {
                steps += 1;
                if steps > pieces.len() {
                    return Err(pieces[i].name.error(
                        ErrorCode::Cycle,
                        format!("Piece `{}` is carried by itself", pieces[i].name.text),
                    ));
                }
                at = pieces[j].on;
            }
        }
        let mut poses: Vec<Pose> = Vec::new();
        for child in &node.children {
            match child.keyword() {
                "piece" => {}
                "pose" => {
                    let pose = self.pose(child, &pieces, &poses)?;
                    if let Some(first) = poses.iter().find(|p| p.name.text == pose.name.text) {
                        return Err(duplicate(pose.name, "Pose", first.name.pos));
                    }
                    poses.push(pose);
                }
                other => {
                    return Err(child.line.first().error(
                        ErrorCode::Syntax,
                        format!("Unknown rig line `{other}`; expected `piece` or `pose`"),
                    ));
                }
            }
        }
        if pieces.is_empty() || poses.is_empty() {
            return Err(name.end_error("A rig needs `piece` lines and `pose` blocks".into()));
        }
        let rig = Rc::new(RigDef {
            width,
            height,
            palette,
            outline,
            feet: standing,
            ground,
            pieces,
            poses,
        });
        for i in 0..rig.poses.len() {
            let generated = self.generated(rig.poses[i].name)?;
            self.sprites.push(SpriteDef {
                name: generated,
                slice: None,
                body: Body::Pose(rig.clone(), i),
            });
        }
        Ok(())
    }

    /// `piece NAME CHAIN pivot=X,Y at=X,Y [on=PIECE]`.
    fn piece(&mut self, node: &Node<'a>) -> Parsed<(Piece<'a>, Option<Token<'a>>)> {
        let mut header = Header::new(node, "piece")?;
        let name = header.name;
        let usage = "write `piece NAME SPRITE pivot=X,Y at=X,Y`";
        let &[source] = &header.args[..] else {
            return Err(name.end_error(format!("Expected one sprite; {usage}")));
        };
        let chain = chain::parse(source, self.limits)?;
        let mut need = |key: &str| {
            header
                .option(key)
                .ok_or_else(|| name.error(ErrorCode::Syntax, format!("Missing `{key}=`; {usage}")))
                .and_then(point)
        };
        let (pivot, at) = (need("pivot")?, need("at")?);
        let on = header.option("on");
        let edge = header.option("edge");
        let hide = header.option("hide").map(yes_no).transpose()?;
        header.finish("piece", "`pivot=`, `at=`, `on=`, `edge=` or `hide=`")?;
        let piece = Piece {
            name,
            chain,
            pivot,
            at,
            edge,
            hide: hide.unwrap_or(false),
            on: None,
        };
        Ok((piece, on))
    }

    /// `pose NAME [from=POSE [to=POSE at=PERCENT]]`, then what changes, by piece.
    fn pose(
        &mut self,
        node: &Node<'a>,
        pieces: &[Piece<'a>],
        poses: &[Pose<'a>],
    ) -> Parsed<Pose<'a>> {
        let mut header = Header::new(node, "pose")?;
        let name = header.name;
        if let Some(extra) = header.args.first() {
            return Err(extra.error(ErrorCode::Syntax, format!("Unexpected `{}`", extra.text)));
        }
        let find = |t: Token| {
            poses.iter().find(|p| p.name.text == t.text).ok_or_else(|| {
                t.error(
                    ErrorCode::UnknownName,
                    format!("No pose `{}` is written before this one", t.text),
                )
            })
        };
        let from = header.option("from").map(find).transpose()?;
        let to = header.option("to");
        let at = header.option("at");
        header.finish("pose", "`from=`, `to=` or `at=`")?;
        let mut pose = Pose {
            name,
            changes: match from {
                Some(p) => p.changes.clone(),
                None => pieces
                    .iter()
                    .map(|p| Change {
                        shift: (0.0, 0.0),
                        turn: 0.0,
                        drawing: None,
                        hide: p.hide,
                    })
                    .collect(),
            },
            shift: from.map_or((0.0, 0.0), |p| p.shift),
        };
        match (from, to, at) {
            (_, None, None) => {}
            (Some(_), Some(to), at) => {
                let to = find(to)?;
                let part = match at {
                    None => 0.5,
                    Some(t) => {
                        let v = number(t)?;
                        if !(0.0..=100.0).contains(&v) {
                            return Err(t.error(
                                ErrorCode::InvalidArgument,
                                "Between two poses, `at=` is 0 to 100 percent",
                            ));
                        }
                        v / 100.0
                    }
                };
                let mix = |a: f64, b: f64| a + (b - a) * part;
                let mix2 = |a: (f64, f64), b: (f64, f64)| (mix(a.0, b.0), mix(a.1, b.1));
                pose.shift = mix2(pose.shift, to.shift);
                for (a, b) in pose.changes.iter_mut().zip(&to.changes) {
                    a.shift = mix2(a.shift, b.shift);
                    a.turn = mix(a.turn, b.turn);
                    if part >= 0.5 {
                        a.drawing = b.drawing.clone();
                        a.hide = b.hide;
                    }
                }
            }
            _ => {
                return Err(name.error(
                    ErrorCode::Syntax,
                    "A pose between two takes `from=POSE to=POSE`, and `at=PERCENT`",
                ));
            }
        }
        for child in &node.children {
            let tokens = &child.line.tokens;
            let piece = tokens[0];
            check_name(piece)?;
            let index = pieces.iter().position(|p| p.name.text == piece.text);
            if index.is_none() && piece.text != "all" {
                let names: Vec<_> = pieces.iter().map(|p| p.name.text).collect();
                return Err(piece.error(
                    ErrorCode::UnknownName,
                    format!(
                        "Unknown piece `{}`; the rig has {}, and `all`",
                        piece.text,
                        names.join(", ")
                    ),
                ));
            }
            let (mut drawing, mut pivot) = (None, None);
            for t in &tokens[1..] {
                let (key, value) = t.text.split_once('=').unwrap_or((t.text, ""));
                let value = Token {
                    text: value,
                    pos: t.at(key.chars().count() + 1),
                };
                match (key, index) {
                    ("move", Some(i)) => pose.changes[i].shift = point(value)?,
                    ("move", None) => pose.shift = point(value)?,
                    ("turn", Some(i)) => pose.changes[i].turn = number(value)?,
                    ("hide", Some(i)) => pose.changes[i].hide = yes_no(value)?,
                    ("use", Some(_)) => drawing = Some(chain::parse(value, self.limits)?),
                    ("pivot", Some(_)) => pivot = Some((point(value)?, value)),
                    _ => {
                        return Err(t.error(
                            ErrorCode::Syntax,
                            format!(
                                "Unexpected `{}`; expected `move=X,Y`{}",
                                t.text,
                                if index.is_some() {
                                    ", `turn=DEGREES`, `use=SPRITE`, `pivot=X,Y` or `hide=yes`"
                                } else {
                                    ""
                                }
                            ),
                        ));
                    }
                }
            }
            match (index, drawing, pivot) {
                (Some(i), Some(chain), p) => {
                    let pivot = p.map_or(pieces[i].pivot, |(p, _)| p);
                    pose.changes[i].drawing = Some((chain, pivot));
                }
                (_, None, Some((_, t))) => {
                    return Err(t.error(
                        ErrorCode::Syntax,
                        "`pivot=` goes with `use=`: it is the pivot of the other drawing",
                    ));
                }
                _ => {}
            }
        }
        Ok(pose)
    }

    /// Draws pose `index`, given the sprite of each of its pieces.
    pub(super) fn pose_sprite(
        &mut self,
        name: Token,
        rig: &RigDef,
        index: usize,
        drawings: &[Sprite],
        palettes: &[Palette],
    ) -> Option<Sprite> {
        let palette = self.sprite_palette(name, rig.palette, palettes)?;
        let area = rig.width as u64 * rig.height as u64;
        // A turned piece is also enlarged eight times each way.
        let work = drawings.iter().fold(0u64, |sum, s| {
            sum.saturating_add(2 * area + 160 * s.width as u64 * s.height as u64)
        });
        if !self.charge(name, work) {
            return None;
        }
        let key = |t: Option<Token>| -> Parsed<Option<char>> {
            let Some(t) = t else { return Ok(None) };
            let mut chars = t.text.chars();
            match (chars.next(), chars.next()) {
                (Some(k), None) if palette.color(k).is_some() => Ok(Some(k)),
                _ => Err(t.error(
                    ErrorCode::UnknownName,
                    format!("Key `{}` is not in palette `{}`", t.text, palette.name),
                )),
            }
        };
        let edges = rig.pieces.iter().map(|p| key(p.edge));
        let keys = edges
            .collect::<Parsed<Vec<_>>>()
            .and_then(|e| Ok((e, key(rig.outline)?)));
        let (edges, outline) = match keys {
            Ok(keys) => keys,
            Err(e) => {
                // Every pose would say the same.
                if index == 0 {
                    self.errors.push(e);
                }
                return None;
            }
        };
        let pose = &rig.poses[index];
        let mut grids = Vec::new();
        for (i, chain) in rig.chains(index).into_iter().enumerate() {
            match flatten(&drawings[i], palette, chain.base) {
                Ok(grid) => grids.push(grid),
                Err(e) => {
                    self.errors.push(e);
                    return None;
                }
            }
        }
        let on = self.trail.on;
        let pens = rig.pieces.iter().map(|p| self.trail.mark(p.name.pos, 0));
        let pens: Vec<u32> = pens.collect();
        let drawn = |i: usize, down: f64| {
            let mut out = Grid::new(rig.width, rig.height).traced(on);
            out.pen = pens[i];
            let change = &pose.changes[i];
            if !change.hide {
                let pivot = change
                    .drawing
                    .as_ref()
                    .map_or(rig.pieces[i].pivot, |(_, p)| *p);
                let mut stand = stand(rig, pose, i);
                stand.at.1 += down;
                place(&mut out, &grids[i], pivot, stand);
            }
            out
        };
        // The lowest foot stands on the ground; `all move=` then lifts the rig off it.
        let lowest = rig.feet.iter().filter_map(|&i| {
            let grid = drawn(i, -pose.shift.1);
            let last = grid.keys.iter().rposition(|&k| k != EMPTY)?;
            Some(last as f64 / rig.width as f64)
        });
        let down = lowest
            .map(|y| rig.ground - y.floor() - 1.0)
            .fold(None, |least: Option<f64>, d| {
                Some(least.map_or(d, |l| l.min(d)))
            })
            .unwrap_or(0.0);
        for (i, piece) in rig.pieces.iter().enumerate() {
            let change = &pose.changes[i];
            let pivot = change.drawing.as_ref().map_or(piece.pivot, |(_, p)| *p);
            let mut stand = stand(rig, pose, i);
            stand.at.1 += down;
            if !change.hide && leaves((rig.width, rig.height), &grids[i], pivot, stand) {
                self.cut
                    .push((name.text.to_owned(), piece.name.text.to_owned()));
            }
        }
        let mut canvas = Grid::new(rig.width, rig.height).traced(on);
        for (i, edge) in edges.iter().enumerate() {
            let mut drawn = drawn(i, down);
            if let Some(edge) = *edge {
                let bare = drawn.clone();
                drawn.outline(edge);
                // Only over what is behind: the rig's own outline does the rest.
                for (k, (now, below)) in drawn
                    .keys
                    .iter_mut()
                    .zip(bare.keys.iter().zip(&canvas.keys))
                {
                    if *k != *now && *below == EMPTY {
                        *k = EMPTY;
                    }
                }
            }
            canvas.draw(&drawn, 0, 0);
        }
        if let Some(k) = outline {
            canvas.outline(k);
        }
        Some(grid_sprite(name, canvas, palette, &mut self.trail))
    }
}

/// Where piece `i` stands in `pose`, carried by the pieces it is on.
fn stand(rig: &RigDef, pose: &Pose, i: usize) -> Stand {
    let (piece, change) = (&rig.pieces[i], &pose.changes[i]);
    let own = Stand {
        at: (piece.at.0 + change.shift.0, piece.at.1 + change.shift.1),
        turn: change.turn,
    };
    match piece.on {
        Some(j) => own.carried(rig.pieces[j].at, stand(rig, pose, j)),
        None => Stand {
            at: (own.at.0 + pose.shift.0, own.at.1 + pose.shift.1),
            ..own
        },
    }
}
