//! The text format: parsing and validation into a [`Document`].

mod animation;
mod chain;
mod character;
mod effect;
mod figure;
mod font;
mod group;
mod import;
mod iso;
mod lettering;
mod lex;
mod rig;
mod scenes;
mod screen;
mod sprite;
mod texture;
mod themes;
mod tiles;
mod track;
mod widgets;

use std::collections::HashMap;

use crate::lint::{Def, Detail, Kind, Sources};
use crate::{Color, Document, Error, ErrorCode, Limits, LintCode, Palette, Position, Sprite};
use animation::AnimationDef;
use import::Files;
pub(crate) use import::Loader;
pub use import::library;
pub(crate) fn scene_chain_name(source: &str, limits: &Limits) -> crate::Result<String> {
    Ok(chain::parse(
        lex::Token {
            text: source,
            pos: Position::new(1, 1),
        },
        limits,
    )?
    .canonical())
}
pub(crate) fn scene_chain(
    source: &str,
    doc: &Document,
    limits: &Limits,
    budget: &mut crate::scene::Budget,
) -> crate::Result<(String, Sprite)> {
    let chain = chain::parse(
        lex::Token {
            text: source,
            pos: Position::new(1, 1),
        },
        limits,
    )?;
    let sprite = doc.chain_base(chain.base.text).ok_or_else(|| {
        if chain.base.text.contains('.') {
            let e = tiles::unknown_document_base(chain.base, doc);
            Error::new(e.code, e.message)
        } else {
            Error::new(ErrorCode::UnknownName, "Unknown background sprite")
        }
    })?;
    let sprite = chain.apply_scene(
        sprite,
        &doc.palettes,
        limits,
        &mut chain::PaletteUses::new(),
        budget,
    )?;
    Ok((chain.canonical(), sprite))
}
use lex::{Node, Token};
use sprite::SpriteDef;
use tiles::{TilemapDef, TilesetDef};

/// The directives that start a definition.
const DIRECTIVES: &str = "`import`, `palette`, `sprite`, `figure`, `motion`, `effect`, `body`, `item`, `action`, `character`, `rig`, `iso`, `isomap`, `texture`, `animation`, `tileset`, \
    `tilemap`, `font`, `text`, `states`, `icons`, `theme`, `screen`, `surface`, `background`, `group` or `lint`";

/// Parses `text`, loading the files it imports through `loader`. Returns the
/// document, complete when there are no errors, and the errors ordered by file, then
/// position.
pub(crate) fn parse(
    text: &str,
    limits: &Limits,
    loader: Option<&mut Loader>,
) -> (Document, Vec<Error>) {
    parse_with(text, limits, loader, false)
}

/// [`parse`], that may keep where each pixel comes from.
pub(crate) fn parse_with(
    text: &str,
    limits: &Limits,
    loader: Option<&mut Loader>,
    trace: bool,
) -> (Document, Vec<Error>) {
    let mut errors = Vec::new();
    if text.len() > limits.max_text_bytes {
        errors.push(Error::at(
            Position::new(1, 1),
            ErrorCode::LimitExceeded,
            format!(
                "The text is {} bytes long, more than the limit of {}",
                text.len(),
                limits.max_text_bytes
            ),
        ));
        return (Document::default(), errors);
    }
    let files = Files::load(text, limits, loader, &mut errors);
    let lexed: Vec<Vec<Node>> = files
        .texts
        .iter()
        .enumerate()
        .map(|(i, t)| lex::lex(t, i as u32, &mut errors))
        .collect();
    let cast = character::expand(&lexed, limits);
    errors.extend(cast.errors);
    let made: HashMap<Position, Vec<Node>> = cast
        .made
        .iter()
        .map(|(&at, nodes)| (at, nodes.iter().map(character::Made::node).collect()))
        .collect();
    let mut generated_names = HashMap::new();
    let mut name_bytes = 0usize;
    for node in lexed
        .iter()
        .flatten()
        .filter(|n| matches!(n.keyword(), "states" | "icons" | "rig"))
    {
        if let Some(prefix) = node.line.tokens.get(1) {
            for child in &node.children {
                if node.keyword() == "rig" && child.keyword() != "pose" {
                    continue;
                }
                let index = usize::from(node.keyword() != "states");
                if let Some(name) = child.line.tokens.get(index) {
                    let length = prefix.text.len() + 1 + name.text.len();
                    if generated_names.len() >= limits.max_definitions
                        || length > limits.max_text_bytes.saturating_sub(name_bytes)
                    {
                        continue;
                    }
                    name_bytes += length;
                    generated_names.insert(name.pos, format!("{}.{}", prefix.text, name.text));
                }
            }
        }
    }
    // The frames of a motion have no lines of their own; they are kept at the columns
    // from its name on.
    let written = lexed.iter().flatten();
    // In the order written, so that the same names fit in the limits each time.
    let mut cast: Vec<_> = made.iter().collect();
    cast.sort_by_key(|c| c.0);
    let cast = cast.into_iter().flat_map(|c| c.1);
    for node in written.chain(cast).filter(|n| {
        let mut tokens = n.line.tokens.iter();
        matches!(n.keyword(), "motion" | "effect")
            || n.keyword() == "iso"
                && tokens.any(|t| t.text.starts_with("frames=") || t.text.starts_with("turns="))
    }) {
        let Some(name) = node.line.tokens.get(1) else {
            continue;
        };
        let made = match node.keyword() {
            "iso" => iso::made_names(node),
            _ => (1..=figure::frames(node))
                .map(|i| (i - 1, format!(".{i}")))
                .collect(),
        };
        for (i, end) in made {
            let length = name.text.len() + end.len();
            if generated_names.len() >= limits.max_definitions
                || length > limits.max_text_bytes.saturating_sub(name_bytes)
            {
                break;
            }
            name_bytes += length;
            generated_names.insert(name.at(i), format!("{}{end}", name.text));
        }
    }
    let mut parser = Parser {
        limits,
        errors,
        palettes: Vec::new(),
        sprites: Vec::new(),
        animations: Vec::new(),
        tilesets: Vec::new(),
        tilemaps: Vec::new(),
        fonts: Vec::new(),
        failed_fonts: Vec::new(),
        allows: Vec::new(),
        file_allows: Vec::new(),
        layer_counts: HashMap::new(),
        groups: Vec::new(),
        palette_uses: chain::PaletteUses::new(),
        tile_sprites: Vec::new(),
        tileset_tiles: Vec::new(),
        generated_names: &generated_names,
        cast: &made,
        characters: Vec::new(),
        floats: Vec::new(),
        effects: Vec::new(),
        widgets: Vec::new(),
        figure_work: 0,
        iso_frame: 0,
        iso_frames: 1,
        iso_since: 1,
        iso_ticks: 6,
        iso_ground: None,
        put_isos: Default::default(),
        depths: HashMap::new(),
        placements: Vec::new(),
        cut: Vec::new(),
        trail: crate::trace::Trail {
            on: trace,
            ..Default::default()
        },
        extra_definitions: 0,
        definitions_seen: 0,
        themes: Vec::new(),
        screens: Vec::new(),
        surfaces: Vec::new(),
        backgrounds: Vec::new(),
        scene_budget: crate::scene::Budget::new(limits),
    };
    // Imported definitions take the place of their `import`.
    let mut walk = Walk {
        lexed: &lexed,
        targets: &files.targets,
        walked: vec![false; lexed.len()],
        count: 0,
    };
    walk.walked[0] = true;
    walk.file(&mut parser, 0);
    let mut document = parser.resolve();
    document.sources = parser.sources(&files.names);
    document.trail = std::mem::take(&mut parser.trail);
    let mut errors = parser.errors;
    errors.sort_by_key(|e| e.position);
    // A line that several figures of a character are made from is wrong once.
    errors.dedup_by(|a, b| {
        a.position.is_some() && (a.position, a.code, &a.message) == (b.position, b.code, &b.message)
    });
    for e in &mut errors {
        if let Some(p) = e.position.filter(|p| p.file > 0) {
            e.file = files.names.get(p.file as usize).cloned();
        }
    }
    (document, errors)
}

struct Walk<'n, 'a> {
    lexed: &'n [Vec<Node<'a>>],
    targets: &'n HashMap<(u32, usize), u32>,
    walked: Vec<bool>,
    count: usize,
}

impl<'a> Walk<'_, 'a> {
    /// Parses the definitions of `file`, and of the files it imports where they are
    /// imported. Returns false once the limit of definitions is passed.
    fn file(&mut self, parser: &mut Parser<'a, '_>, file: u32) -> bool {
        let lexed = self.lexed;
        for node in &lexed[file as usize] {
            if node.keyword() == "import" {
                let line = node.line.first().pos.line;
                if let Some(&target) = self.targets.get(&(file, line)) {
                    if !self.walked[target as usize] {
                        self.walked[target as usize] = true;
                        if !self.file(parser, target) {
                            return false;
                        }
                    }
                }
                continue;
            }
            if self.count + parser.extra_definitions >= parser.limits.max_definitions {
                parser.errors.push(node.line.first().error(
                    ErrorCode::LimitExceeded,
                    format!(
                        "More than the limit of {} definitions",
                        parser.limits.max_definitions
                    ),
                ));
                return false;
            }
            self.count += 1;
            parser.definitions_seen = self.count;
            if let Err(e) = parser.definition(node) {
                parser.errors.push(e);
            }
        }
        true
    }
}

type Parsed<T> = std::result::Result<T, Error>;

/// Sprites that belong together, for lint: the kind and name of what holds them,
/// and each sprite's name at the place that names it.
type SetDef<'a> = (Kind, Token<'a>, Vec<crate::lint::Member>);

/// A palette as written, before `from=` is resolved.
struct PaletteDef<'a> {
    name: Token<'a>,
    from: Option<Token<'a>>,
    colors: Vec<(char, Color)>,
    /// Where each of `colors` is written.
    positions: Vec<Position>,
    ramps: Vec<RampDef<'a>>,
}

/// A `ramp` line of a palette: its name, and its keys as one word.
struct RampDef<'a> {
    name: Token<'a>,
    keys: Token<'a>,
}

impl RampDef<'_> {
    /// Each key, at its position.
    fn keys(&self) -> Vec<(char, Position)> {
        self.keys
            .text
            .chars()
            .enumerate()
            .map(|(i, k)| (k, self.keys.at(i)))
            .collect()
    }
}

struct Parser<'a, 'l> {
    surfaces: Vec<scenes::SurfaceDef<'a>>,
    backgrounds: Vec<scenes::BackgroundDef<'a>>,
    scene_budget: crate::scene::Budget,
    screens: Vec<screen::ScreenDef<'a>>,
    themes: Vec<themes::ThemeDef<'a>>,
    generated_names: &'a HashMap<Position, String>,
    /// The figures and motions of each character, by the place of its name.
    cast: &'a HashMap<Position, Vec<Node<'a>>>,
    characters: Vec<String>,
    /// Motions of what swims or hangs in the air.
    floats: Vec<String>,
    /// Animations that are effects, which have no form to judge.
    effects: Vec<String>,
    widgets: Vec<widgets::WidgetDef<'a>>,
    /// The work of drawing the figures so far.
    figure_work: u64,
    /// The frame of an animated iso that is being read.
    iso_frame: usize,
    /// How many it has.
    iso_frames: usize,
    /// The first frame of the line being read, from 1, and the ticks of each frame.
    iso_since: usize,
    iso_ticks: u32,
    /// The ground of the iso that is being read, and how far it is turned.
    iso_ground: Option<iso::Ground>,
    /// The isos that others put, whose depths are kept for them.
    put_isos: std::collections::HashSet<&'a str>,
    /// How near each pixel of an iso is, from its origin; see [`crate::iso::Scene`].
    depths: HashMap<String, Vec<f32>>,
    placements: Vec<crate::Placement>,
    /// Where pixels come from.
    trail: crate::trace::Trail,
    /// Poses and their pieces that reach off the canvas; see [`Sources`].
    cut: Vec<(String, String)>,
    extra_definitions: usize,
    definitions_seen: usize,
    limits: &'l Limits,
    errors: Vec<Error>,
    palettes: Vec<PaletteDef<'a>>,
    sprites: Vec<SpriteDef<'a>>,
    animations: Vec<AnimationDef<'a>>,
    tilesets: Vec<TilesetDef<'a>>,
    tilemaps: Vec<TilemapDef<'a>>,
    fonts: Vec<(Token<'a>, crate::Font)>,
    /// Fonts with errors, which were reported, kept so their names are known.
    failed_fonts: Vec<Token<'a>>,
    /// The lint codes that definitions allow with `lint=`, by kind and name.
    allows: Vec<(Kind, Token<'a>, Vec<LintCode>)>,
    /// The lint codes that `lint allow` allows, by file.
    file_allows: Vec<(u32, Vec<LintCode>)>,
    /// For each sprite with a size that was built, by the position of its name: how
    /// many layers each of its written layers made.
    layer_counts: HashMap<Position, Vec<usize>>,
    groups: Vec<group::GroupDef<'a>>,
    /// Keys that chains used from palettes they swapped away from.
    palette_uses: chain::PaletteUses,
    /// The tiles that chains can start from, named `TILESET.TILE`, once built.
    tile_sprites: Vec<Sprite>,
    /// Each tileset's name, the first of each name, with the names of the tiles that
    /// chains can start from.
    tileset_tiles: Vec<(String, Vec<String>)>,
}

/// The words of a definition's first line after its keyword and name: positional
/// arguments and `key=value` options.
struct Header<'a> {
    name: Token<'a>,
    args: Vec<Token<'a>>,
    options: Vec<(Token<'a>, Token<'a>)>,
}

impl<'a> Header<'a> {
    fn new(node: &Node<'a>, what: &str) -> Parsed<Self> {
        let tokens = &node.line.tokens;
        let name = *tokens
            .get(1)
            .ok_or_else(|| tokens[0].end_error(format!("Expected a name for the {what}")))?;
        if ["sprite", "figure", "motion"].contains(&what) {
            check_sprite_name(name)?;
        } else {
            check_name(name)?;
        }
        let mut args = Vec::new();
        let mut options = Vec::new();
        for &token in &tokens[2..] {
            match token.text.split_once('=') {
                Some((key, value)) if !key.is_empty() => {
                    let key_token = Token {
                        text: key,
                        pos: token.pos,
                    };
                    let value_token = Token {
                        text: value,
                        pos: token.at(key.chars().count() + 1),
                    };
                    if options.iter().any(|(k, _): &(Token, Token)| k.text == key) {
                        return Err(token
                            .error(ErrorCode::Syntax, format!("Option `{key}` is given twice")));
                    }
                    options.push((key_token, value_token));
                }
                _ => {
                    if !options.is_empty() {
                        return Err(token.error(
                            ErrorCode::Syntax,
                            format!("Unexpected `{}` after the options", token.text),
                        ));
                    }
                    args.push(token);
                }
            }
        }
        Ok(Self {
            name,
            args,
            options,
        })
    }

    /// Takes the value of option `key`; [`Header::finish`] rejects the ones not taken.
    fn option(&mut self, key: &str) -> Option<Token<'a>> {
        let index = self.options.iter().position(|(k, _)| k.text == key)?;
        Some(self.options.remove(index).1)
    }

    fn finish(self, what: &str, allowed: &str) -> Parsed<()> {
        if let Some((key, _)) = self.options.first() {
            return Err(key.error(
                ErrorCode::Syntax,
                format!(
                    "Unknown option `{}` for a {what}; expected {allowed}",
                    key.text
                ),
            ));
        }
        Ok(())
    }
}

impl Token<'_> {
    fn end_error(&self, message: String) -> Error {
        Error::at(self.end(), ErrorCode::Syntax, message)
    }
}

fn check_name(token: Token) -> Parsed<()> {
    let valid = token
        .text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid || token.text.is_empty() {
        return Err(token.error(
            ErrorCode::Syntax,
            format!(
                "Name `{}` may only use letters, digits, `_` and `-`",
                token.text
            ),
        ));
    }
    Ok(())
}

fn check_sprite_name(token: Token) -> Parsed<()> {
    let mut offset = 0;
    for part in token.text.split('.') {
        check_name(Token {
            text: part,
            pos: token.at(offset),
        })?;
        offset += part.chars().count() + 1;
    }
    Ok(())
}

/// The color of `base=`: opaque, `#rrggbb`.
fn parse_base(token: Token) -> Parsed<Color> {
    let invalid = || {
        token.error(
            ErrorCode::InvalidArgument,
            format!("A ramp's base is an opaque `#rrggbb`, not `{}`", token.text),
        )
    };
    if token.text.len() != 7 {
        return Err(invalid());
    }
    token.text.parse().map_err(|_| invalid())
}

/// A lint code by name, or an error at `pos`.
fn lint_code(name: &str, pos: Position) -> Parsed<LintCode> {
    if name.is_empty() {
        return Err(Error::at(pos, ErrorCode::Syntax, "Expected a lint code"));
    }
    name.parse()
        .map_err(|e: Error| Error::at(pos, e.code, e.message))
}

/// Characters that cannot be palette keys, besides spaces and control characters.
const RESERVED_KEYS: &[char] = &[';', '(', ')', ',', '='];

/// Parses `WxH`, such as `16x16`.
fn size(token: Token, max: u32) -> Parsed<(u32, u32)> {
    let invalid = || {
        token.error(
            ErrorCode::Syntax,
            format!("Expected a size such as `16x16`, not `{}`", token.text),
        )
    };
    let (w, h) = token.text.split_once('x').ok_or_else(invalid)?;
    let number = |text: &str, offset: usize| -> Parsed<u32> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        let value: u64 = text.parse().unwrap_or(u64::MAX);
        if value == 0 {
            return Err(Error::at(
                token.at(offset),
                ErrorCode::InvalidArgument,
                "A size must be at least 1",
            ));
        }
        if value > max as u64 {
            return Err(Error::at(
                token.at(offset),
                ErrorCode::LimitExceeded,
                format!("Size {value} is more than the limit of {max}"),
            ));
        }
        Ok(value as u32)
    };
    Ok((number(w, 0)?, number(h, w.len() + 1)?))
}

impl<'a> Parser<'a, '_> {
    fn definition(&mut self, node: &Node<'a>) -> Parsed<()> {
        match node.keyword() {
            "palette" => self.palette(node),
            "sprite" => self.sprite(node),
            "figure" => self.figure(node),
            "motion" => self.motion(node),
            "effect" => self.effect(node),
            "body" | "item" | "action" => self.template(node),
            "character" => self.character(node),
            "rig" => self.rig(node),
            "iso" => self.iso(node),
            "isomap" => self.isomap(node),
            "animation" => self.animation(node),
            "tileset" => self.tileset(node),
            "tilemap" => self.tilemap(node),
            "font" => self.font(node),
            "text" => self.text_sprite(node),
            "states" => self.states(node),
            "icons" => self.icons(node),
            "theme" => self.theme(node),
            "screen" => self.screen(node),
            "surface" => self.surface(node),
            "background" => self.background(node),
            "texture" => self.texture(node),
            "lint" => self.lint(node),
            "group" => self.group(node),
            other => Err(node.line.first().error(
                ErrorCode::Syntax,
                format!("Unknown directive `{other}`; expected {DIRECTIVES}"),
            )),
        }
    }

    fn palette(&mut self, node: &Node<'a>) -> Parsed<()> {
        let mut header = Header::new(node, "palette")?;
        if let Some(extra) = header.args.first() {
            return Err(extra.error(
                ErrorCode::Syntax,
                format!("Unexpected `{}` after the palette's name", extra.text),
            ));
        }
        let from = header.option("from");
        if let Some(from) = from {
            check_name(from)?;
        }
        let name = header.name;
        let lint = header.option("lint");
        header.finish("palette", "`from=` or `lint=`")?;
        self.lint_option(Kind::Palette, name, lint)?;
        let mut colors: Vec<(char, Color)> = Vec::new();
        let mut positions = Vec::new();
        let mut ramps: Vec<RampDef<'a>> = Vec::new();
        for child in &node.children {
            if child.keyword() == "ramp" {
                if let Err(e) = self.ramp(child, name, &mut colors, &mut positions, &mut ramps) {
                    self.errors.push(e);
                }
                continue;
            }
            match palette_entry(child) {
                Ok((key, color)) => {
                    // A key with a bad color stays defined, so that its uses are not
                    // reported as unknown too.
                    let color = color.unwrap_or_else(|e| {
                        self.errors.push(e);
                        Color::TRANSPARENT
                    });
                    if colors.iter().any(|&(k, _)| k == key) {
                        self.errors.push(child.line.first().error(
                            ErrorCode::DuplicateName,
                            format!("Key `{key}` is defined twice in palette `{}`", name.text),
                        ));
                    } else {
                        colors.push((key, color));
                        positions.push(child.line.first().pos);
                    }
                }
                Err(e) => self.errors.push(e),
            }
        }
        self.palettes.push(PaletteDef {
            name,
            from,
            colors,
            positions,
            ramps,
        });
        Ok(())
    }

    /// `ramp NAME KEYS`, the keys of one material dark to light; with `base=#rrggbb`
    /// and `shift=DEGREES`, which defines the keys with colors made around the base.
    fn ramp(
        &mut self,
        node: &Node<'a>,
        palette: Token<'a>,
        colors: &mut Vec<(char, Color)>,
        positions: &mut Vec<Position>,
        ramps: &mut Vec<RampDef<'a>>,
    ) -> Parsed<()> {
        let tokens = &node.line.tokens;
        let usage = "write `ramp NAME KEYS`, such as `ramp skin abcd`, dark to light";
        let name = *tokens
            .get(1)
            .ok_or_else(|| tokens[0].end_error(format!("Expected a ramp's name; {usage}")))?;
        check_name(name)?;
        let keys = *tokens
            .get(2)
            .ok_or_else(|| name.end_error(format!("Expected the ramp's keys; {usage}")))?;
        if keys.text.contains('=') {
            return Err(keys.error(
                ErrorCode::Syntax,
                format!("Expected the ramp's keys before its options; {usage}"),
            ));
        }
        let (mut base, mut shift) = (None, None);
        for &token in &tokens[3..] {
            match token.text.split_once('=') {
                Some(("base", text)) if base.is_none() => {
                    base = Some(Token {
                        text,
                        pos: token.at("base=".len()),
                    });
                }
                Some(("shift", text)) if shift.is_none() => {
                    shift = Some(Token {
                        text,
                        pos: token.at("shift=".len()),
                    });
                }
                _ => {
                    return Err(token.error(
                        ErrorCode::Syntax,
                        format!(
                            "Unexpected `{}`; a ramp takes `base=#rrggbb` and `shift=DEGREES`",
                            token.text
                        ),
                    ));
                }
            }
        }
        if let Some(child) = node.children.first() {
            return Err(child
                .line
                .first()
                .error(ErrorCode::Syntax, "Unexpected indented line under a ramp"));
        }
        // A ramp longer than a palette can be is refused before any work on its keys.
        if keys
            .text
            .chars()
            .nth(self.limits.max_palette_colors)
            .is_some()
        {
            return Err(keys.error(
                ErrorCode::LimitExceeded,
                format!(
                    "Ramp `{}` has more keys than the limit of {} a palette",
                    name.text, self.limits.max_palette_colors
                ),
            ));
        }
        let def = RampDef { name, keys };
        let written = def.keys();
        if written.len() < 2 {
            return Err(keys.error(ErrorCode::InvalidArgument, "A ramp has at least two keys"));
        }
        for (i, &(key, pos)) in written.iter().enumerate() {
            if key.is_control() || RESERVED_KEYS.contains(&key) {
                return Err(Error::at(
                    pos,
                    ErrorCode::InvalidArgument,
                    format!("`{key}` cannot be a palette key"),
                ));
            }
            if written[..i].iter().any(|&(k, _)| k == key) {
                return Err(Error::at(
                    pos,
                    ErrorCode::DuplicateName,
                    format!("Key `{key}` is twice in ramp `{}`", name.text),
                ));
            }
            if let Some(other) = ramps.iter().find(|r| r.keys.text.contains(key)) {
                return Err(Error::at(
                    pos,
                    ErrorCode::DuplicateName,
                    format!("Key `{key}` is in ramp `{}` already", other.name.text),
                ));
            }
        }
        if let Some(first) = ramps.iter().find(|r| r.name.text == name.text) {
            return Err(duplicate(name, "Ramp", first.name.pos));
        }
        if let Some(shift) = shift {
            if base.is_none() {
                return Err(Error::at(
                    shift.pos,
                    ErrorCode::Syntax,
                    "`shift=` turns the hues of a ramp made from `base=`; give a base",
                ));
            }
        }
        if let Some(base) = base {
            let color = parse_base(base)?;
            let shift = match shift {
                Some(t) => t
                    .text
                    .parse::<u32>()
                    .ok()
                    .filter(|s| *s <= 60 && t.text.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| {
                        t.error(
                            ErrorCode::InvalidArgument,
                            format!("A shift is 0 to 60 degrees, not `{}`", t.text),
                        )
                    })?,
                None => 20,
            };
            let made = crate::oklab::ramp(color, written.len(), shift);
            for (&(key, pos), color) in written.iter().zip(made) {
                if colors.iter().any(|&(k, _)| k == key) {
                    return Err(Error::at(
                        pos,
                        ErrorCode::DuplicateName,
                        format!("Key `{key}` is defined twice in palette `{}`", palette.text),
                    ));
                }
                colors.push((key, color));
                positions.push(pos);
            }
        }
        ramps.push(def);
        Ok(())
    }

    /// `lint allow CODE...`: codes not reported anywhere in this file.
    fn lint(&mut self, node: &Node<'a>) -> Parsed<()> {
        let tokens = &node.line.tokens;
        match tokens.get(1) {
            Some(t) if t.text == "allow" => {}
            Some(t) => {
                return Err(t.error(
                    ErrorCode::Syntax,
                    format!("Expected `lint allow CODE...`, not `lint {}`", t.text),
                ));
            }
            None => {
                return Err(tokens[0].end_error(
                    "Expected `allow` and the lint codes, such as `lint allow orphan_pixel`"
                        .to_owned(),
                ));
            }
        }
        if tokens.len() < 3 {
            return Err(tokens[1].end_error(
                "Expected the lint codes to allow, such as `lint allow orphan_pixel`".to_owned(),
            ));
        }
        if let Some(child) = node.children.first() {
            return Err(child
                .line
                .first()
                .error(ErrorCode::Syntax, "Unexpected indented line under `lint`"));
        }
        let codes = tokens[2..]
            .iter()
            .map(|t| lint_code(t.text, t.pos))
            .collect::<Parsed<Vec<_>>>()?;
        self.file_allows.push((tokens[0].pos.file, codes));
        Ok(())
    }

    /// Records the codes of a definition's `lint=allow(CODE,...)`.
    fn lint_option(&mut self, kind: Kind, name: Token<'a>, value: Option<Token<'a>>) -> Parsed<()> {
        let Some(token) = value else { return Ok(()) };
        let invalid = || {
            token.error(
                ErrorCode::Syntax,
                format!("Expected `lint=allow(CODE,...)`, not `lint={}`", token.text),
            )
        };
        let inner = token
            .text
            .strip_prefix("allow(")
            .and_then(|t| t.strip_suffix(')'))
            .ok_or_else(invalid)?;
        let mut codes = Vec::new();
        let mut offset = "allow(".len();
        for part in inner.split(',') {
            let lead = part.chars().take_while(|c| *c == ' ').count();
            codes.push(lint_code(part.trim(), token.at(offset + lead))?);
            offset += part.chars().count() + 1;
        }
        self.allows.push((kind, name, codes));
        Ok(())
    }

    /// What the document keeps of the text for lint: the definitions' positions, how
    /// they are built, and the codes they allow.
    fn sources(&self, files: &[String]) -> Sources {
        let allow = |kind: Kind, name: Token| -> Vec<LintCode> {
            self.allows
                .iter()
                .filter(|(k, n, _)| *k == kind && n.pos == name.pos)
                .flat_map(|(_, _, codes)| codes.iter().copied())
                .collect()
        };
        let mut defs = Vec::new();
        for (kind, name) in self
            .surfaces
            .iter()
            .map(|d| (Kind::Surface, d.name))
            .chain(self.backgrounds.iter().map(|d| (Kind::Background, d.name)))
        {
            defs.push(Def {
                kind,
                name: name.text.into(),
                pos: name.pos,
                allow: allow(kind, name),
                deps: Vec::new(),
                detail: Detail::Other,
            });
        }
        for screen in &self.screens {
            defs.push(Def {
                kind: Kind::Screen,
                name: screen.name.text.into(),
                pos: screen.name.pos,
                allow: allow(Kind::Screen, screen.name),
                deps: Vec::new(),
                detail: Detail::Other,
            });
        }
        for p in &self.palettes {
            defs.push(Def {
                kind: Kind::Palette,
                name: p.name.text.to_owned(),
                pos: p.name.pos,
                allow: allow(Kind::Palette, p.name),
                deps: p
                    .from
                    .iter()
                    .map(|t| (Kind::Palette, t.text.to_owned()))
                    .collect(),
                detail: Detail::Palette {
                    ramps: p
                        .ramps
                        .iter()
                        .map(|r| (r.name.text.to_owned(), r.name.pos, r.keys()))
                        .collect(),
                    from: p.from.map(|t| t.text.to_owned()),
                    keys: p
                        .colors
                        .iter()
                        .zip(&p.positions)
                        .map(|(&(key, _), &pos)| (key, pos))
                        .collect(),
                },
            });
        }
        for s in &self.sprites {
            defs.push(Def {
                kind: Kind::Sprite,
                name: s.name.text.to_owned(),
                pos: s.name.pos,
                allow: allow(Kind::Sprite, s.name),
                deps: s
                    .dependencies()
                    .iter()
                    .map(|t| (Kind::Sprite, t.text.to_owned()))
                    .collect(),
                detail: s.detail(self.layer_counts.get(&s.name.pos)),
            });
        }
        // Other definitions matter only for what they allow.
        for &(kind, name, ref codes) in &self.allows {
            if matches!(kind, Kind::Palette | Kind::Sprite) {
                continue;
            }
            defs.push(Def {
                kind,
                name: name.text.to_owned(),
                pos: name.pos,
                allow: codes.clone(),
                deps: Vec::new(),
                detail: Detail::Other,
            });
        }
        // Sprites that belong together: frames, groups and tiles. What holds them is a
        // definition too, so that its file's `lint allow` reaches it with no `lint=`.
        let mut sets = Vec::new();
        for (kind, name, members) in self
            .animation_sets()
            .into_iter()
            .chain(self.group_sets())
            .chain(self.tileset_sets())
            .chain(self.widget_sets())
        {
            if !defs.iter().any(|d| d.kind == kind && d.pos == name.pos) {
                defs.push(Def {
                    kind,
                    name: name.text.to_owned(),
                    pos: name.pos,
                    allow: Vec::new(),
                    deps: Vec::new(),
                    detail: Detail::Other,
                });
            }
            sets.push(crate::lint::Set {
                kind,
                name: name.text.to_owned(),
                members,
            });
        }
        let mut file_allows = vec![Vec::new(); files.len()];
        for (file, codes) in &self.file_allows {
            if let Some(allowed) = file_allows.get_mut(*file as usize) {
                allowed.extend(codes.iter().copied());
            }
        }
        Sources {
            files: files.to_vec(),
            file_allows,
            defs,
            palette_uses: self.palette_uses.clone(),
            sets,
            cut: self.cut.clone(),
        }
    }

    /// Resolves names and builds the document, recording errors.
    fn resolve(&mut self) -> Document {
        let palettes = self.resolve_palettes();
        let themes = self.resolve_themes(&palettes);
        let fonts = self.resolve_fonts();
        let sprites = self.resolve_sprites(&palettes, &fonts);
        let mut budget = self.limits.max_image_pixels;
        let sprites = self.spend(sprites, &mut budget);
        let (animations, frame_sprites) = self.resolve_animations(&palettes, &sprites);
        let frame_sprites = self.spend(frame_sprites, &mut budget);
        let tilesets = self.resolve_tilesets(&palettes, &sprites);
        let tilemaps = self.resolve_tilemaps(&tilesets);
        let groups = self.resolve_groups(&sprites);
        let (states, icon_sets) = self.resolve_widgets(&sprites);
        let screens =
            self.resolve_screens(&palettes, &sprites, (&tilesets, &tilemaps), &mut budget);
        let mut doc = Document {
            surfaces: Vec::new(),
            backgrounds: Vec::new(),
            screens,
            theme_bases: palettes.clone(),
            themes,
            palettes,
            sprites,
            frame_sprites,
            animations,
            tilesets,
            tilemaps,
            fonts,
            groups,
            states,
            icon_sets,
            placements: std::mem::take(&mut self.placements),
            characters: std::mem::take(&mut self.characters),
            floats: std::mem::take(&mut self.floats),
            effects: self.effects.clone(),
            sources: Sources::default(),
            trail: Default::default(),
        };
        self.resolve_scenes(&mut doc);
        doc
    }

    /// Keeps the sprites whose pixels fit in `budget`, and reports the first that does
    /// not.
    fn spend(&mut self, sprites: Vec<(Sprite, Position)>, budget: &mut u64) -> Vec<Sprite> {
        let mut kept = Vec::with_capacity(sprites.len());
        for (sprite, pos) in sprites {
            let pixels = sprite.width as u64 * sprite.height as u64 * sprite.layers.len() as u64;
            if pixels > *budget {
                self.errors.push(Error::at(
                    pos,
                    ErrorCode::LimitExceeded,
                    format!(
                        "The sprites have more than the limit of {} pixels in all",
                        self.limits.max_image_pixels
                    ),
                ));
                *budget = 0;
                break;
            }
            *budget -= pixels;
            kept.push(sprite);
        }
        kept
    }

    /// Resolves `from=`: a palette starts with the colors of the one it names, then
    /// replaces or adds its own.
    fn resolve_palettes(&mut self) -> Vec<Palette> {
        let mut index: HashMap<&str, usize> = HashMap::new();
        let mut usable = vec![true; self.palettes.len()];
        for (i, def) in self.palettes.iter().enumerate() {
            if let Some(&first) = index.get(def.name.text) {
                self.errors.push(duplicate(
                    def.name,
                    "Palette",
                    self.palettes[first].name.pos,
                ));
                usable[i] = false;
            } else {
                index.insert(def.name.text, i);
            }
        }
        let mut resolved: Vec<Option<Palette>> = vec![None; self.palettes.len()];
        // How many `from=` steps lead from each resolved palette to one without.
        let mut depth = vec![0usize; self.palettes.len()];
        for start in 0..self.palettes.len() {
            if !usable[start] || resolved[start].is_some() {
                continue;
            }
            // Follow `from=` to a palette without one, or to one already resolved.
            let mut chain = vec![start];
            let mut failed = false;
            loop {
                let current = &self.palettes[*chain.last().unwrap_or(&start)];
                let Some(from) = current.from else { break };
                let Some(&next) = index.get(from.text) else {
                    self.errors.push(from.error(
                        ErrorCode::UnknownName,
                        format!("Unknown palette `{}`", from.text),
                    ));
                    failed = true;
                    break;
                };
                if chain.contains(&next) {
                    self.errors.push(from.error(
                        ErrorCode::Cycle,
                        format!(
                            "Palette `{}` is copied from itself through `from=`",
                            current.name.text
                        ),
                    ));
                    failed = true;
                    break;
                }
                if resolved[next].is_some() || !usable[next] {
                    chain.push(next);
                    break;
                }
                chain.push(next);
            }
            let last = chain[chain.len() - 1];
            if failed || (!usable[last] && resolved[last].is_none()) {
                for &i in &chain {
                    usable[i] = false;
                }
                continue;
            }
            // Build from the base up.
            let mut base = resolved[last].clone();
            let unresolved = if base.is_some() {
                chain.len() - 1
            } else {
                chain.len()
            };
            let base_level = if base.is_some() { depth[last] + 1 } else { 0 };
            for (n, &i) in chain[..unresolved].iter().enumerate().rev() {
                let def = &self.palettes[i];
                let level = base_level + (unresolved - 1 - n);
                if level > self.limits.max_nesting {
                    let from = def.from.unwrap_or(def.name);
                    self.errors.push(from.error(
                        ErrorCode::LimitExceeded,
                        format!(
                            "Palettes copied from palettes more than the limit of {} deep",
                            self.limits.max_nesting
                        ),
                    ));
                    for &j in &chain[..=n] {
                        usable[j] = false;
                    }
                    break;
                }
                let (mut colors, mut ramps) =
                    base.take().map(|p| (p.colors, p.ramps)).unwrap_or_default();
                for &(key, color) in &def.colors {
                    match colors.iter_mut().find(|(k, _)| *k == key) {
                        Some(entry) => entry.1 = color,
                        None => colors.push((key, color)),
                    }
                }
                // A ramp of the palette copied is replaced by one of the same name;
                // the others keep their keys, which no ramp written here may share.
                let replaced: Vec<&str> = def.ramps.iter().map(|r| r.name.text).collect();
                for ramp in &def.ramps {
                    let keys = ramp.keys();
                    let shared = keys.iter().find_map(|&(key, pos)| {
                        ramps
                            .iter()
                            .filter(|r| !replaced.contains(&r.name.as_str()))
                            .find(|r| r.keys.contains(&key))
                            .map(|r| (key, pos, r.name.clone()))
                    });
                    if let Some((key, pos, other)) = shared {
                        self.errors.push(Error::at(
                            pos,
                            ErrorCode::DuplicateName,
                            format!(
                                "Key `{key}` is in ramp `{other}` already, which palette `{}` \
                                 copies",
                                def.name.text
                            ),
                        ));
                        continue;
                    }
                    let missing = keys
                        .iter()
                        .find(|(k, _)| !colors.iter().any(|(c, _)| c == k));
                    if let Some(&(key, pos)) = missing {
                        self.errors.push(Error::at(
                            pos,
                            ErrorCode::UnknownName,
                            format!(
                                "Key `{key}` of ramp `{}` is not in palette `{}`",
                                ramp.name.text, def.name.text
                            ),
                        ));
                        continue;
                    }
                    let made = crate::Ramp {
                        name: ramp.name.text.to_owned(),
                        keys: keys.iter().map(|&(k, _)| k).collect(),
                    };
                    match ramps.iter_mut().find(|r| r.name == made.name) {
                        Some(old) => *old = made,
                        None => ramps.push(made),
                    }
                }
                if colors.len() > self.limits.max_palette_colors {
                    self.errors.push(def.name.error(
                        ErrorCode::LimitExceeded,
                        format!(
                            "Palette `{}` has {} keys, more than the limit of {}",
                            def.name.text,
                            colors.len(),
                            self.limits.max_palette_colors
                        ),
                    ));
                    for &j in &chain[..=n] {
                        usable[j] = false;
                    }
                    break;
                }
                let palette = Palette {
                    name: def.name.text.to_owned(),
                    colors,
                    ramps,
                };
                resolved[i] = Some(palette.clone());
                depth[i] = level;
                base = Some(palette);
            }
        }
        resolved.into_iter().flatten().collect()
    }
}

fn duplicate(name: Token, what: &str, first: Position) -> Error {
    name.error(
        ErrorCode::DuplicateName,
        format!(
            "{what} `{}` is already defined on line {}",
            name.text, first.line
        ),
    )
}

/// A palette line's key, and its color or the error in the color.
fn palette_entry(node: &Node) -> Parsed<(char, Parsed<Color>)> {
    let tokens = &node.line.tokens;
    let key_token = tokens[0];
    if let Some(child) = node.children.first() {
        return Err(child.line.first().error(
            ErrorCode::Syntax,
            "Unexpected indented line under a palette color",
        ));
    }
    let mut chars = key_token.text.chars();
    let key = chars.next().unwrap_or(' ');
    if chars.next().is_some() {
        return Err(key_token.error(
            ErrorCode::Syntax,
            format!(
                "A palette key is one character, not `{}`; write `KEY COLOR`",
                key_token.text
            ),
        ));
    }
    if key.is_control() || RESERVED_KEYS.contains(&key) {
        return Err(key_token.error(
            ErrorCode::InvalidArgument,
            format!("`{key}` cannot be a palette key"),
        ));
    }
    let color_token = *tokens
        .get(1)
        .ok_or_else(|| key_token.end_error(format!("Expected a color after key `{key}`")))?;
    if let Some(extra) = tokens.get(2) {
        return Err(extra.error(
            ErrorCode::Syntax,
            format!("Unexpected `{}` after the color", extra.text),
        ));
    }
    let color = color_token
        .text
        .parse()
        .map_err(|e: Error| color_token.error(e.code, e.message));
    Ok((key, color))
}
