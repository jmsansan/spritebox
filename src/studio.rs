//! `spritebox paint`: changes strokes of a painting and shows what came of it, in one
//! step. `spritebox mcp` does the same for an assistant, who gets the picture back.
//!
//! A painting is a PNG as any other, with its strokes in a chunk of its own. Programs
//! that change the picture drop the chunk, or leave one that does not match: then it is
//! painted over as it is.

use std::path::Path;
use std::process::ExitCode;

use spritebox::{Error, ErrorCode, Image, Painting, ViewOptions, png};

use crate::{EXIT_INVALID, EXIT_IO, pictures, quote};

/// Changes to a painting. A stroke is named by its line, counted as it was before all of
/// them, or by how it begins.
#[derive(Default)]
pub struct Session {
    pub file: String,
    /// The canvas of a painting that does not exist yet.
    pub new: Option<String>,
    /// Take the last stroke out.
    pub undo: bool,
    pub add: Vec<String>,
    pub set: Vec<(String, String)>,
    pub insert: Vec<(String, String)>,
    pub cut: Vec<String>,
    /// Other pictures to put in it, with where their top left corner goes.
    pub paste: Vec<(String, String)>,
    pub area: Option<[u32; 4]>,
    pub zoom: Option<u32>,
    pub beside: Option<String>,
}

pub struct Shown {
    pub report: String,
    pub view: Image,
}

pub fn strokes(text: &str) -> impl Iterator<Item = String> + '_ {
    let lines = text.lines().map(str::trim);
    lines.filter(|l| !l.is_empty()).map(str::to_owned)
}

/// A picture as a stroke, so that the painting needs no other file.
fn pasted(file: &str, at: &str) -> Result<String, Error> {
    let image = pictures::picture(file)?;
    // Only what there is of it.
    let there = |x: u32, y: u32| image.pixel(x, y).filter(|c| c.a > 0);
    let mut colors: Vec<spritebox::Color> = Vec::new();
    let mut rows = Vec::new();
    // Keys that are no space, `.`, `/` or `=`: letters first, then signs of other tongues.
    let key = |i: usize| match i {
        0..=25 => (b'a' + i as u8) as char,
        26..=51 => (b'A' + (i - 26) as u8) as char,
        _ => char::from_u32(0x4e00 + (i - 52) as u32).unwrap_or('?'),
    };
    for y in 0..image.height() {
        let mut row = String::new();
        for x in 0..image.width() {
            row.push(match there(x, y) {
                None => '.',
                Some(c) => {
                    let i = colors.iter().position(|&o| o == c).unwrap_or(colors.len());
                    if i == colors.len() {
                        colors.push(c);
                    }
                    if i >= 256 {
                        return Err(wrong(format!("`{file}` has more than 256 colors")));
                    }
                    key(i)
                }
            });
        }
        rows.push(row.trim_end_matches('.').to_owned());
    }
    if colors.is_empty() {
        return Err(wrong(format!("`{file}` is empty")));
    }
    let keys = colors.iter().enumerate();
    let keys: Vec<String> = keys.map(|(i, c)| format!("{}={c}", key(i))).collect();
    let rows = rows.join("/");
    Ok(format!(
        "rows {at} {} {}/",
        keys.join(" "),
        rows.trim_end_matches('/')
    ))
}

/// Enough of a stroke to know it by.
fn short(line: &str) -> String {
    match line.char_indices().nth(120) {
        Some((i, _)) => format!("{}...", &line[..i]),
        None => line.to_owned(),
    }
}

fn wrong(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidArgument, message)
}

impl Session {
    fn edits(&self) -> bool {
        let lines = [&self.set, &self.insert].map(Vec::len);
        let lines = [lines[0], lines[1], self.cut.len(), self.paste.len()];
        self.undo || !self.add.is_empty() || lines.iter().any(|&n| n > 0)
    }

    /// The text with its changes, which of its lines are new, and which old ones went.
    fn changed(&self, text: &str) -> Result<(String, Vec<usize>, Vec<usize>), Error> {
        let old: Vec<&str> = text.lines().collect();
        let line = |name: &String| match name.trim().parse::<usize>() {
            Ok(n) if (1..=old.len()).contains(&n) => Ok(n),
            Ok(n) => Err(wrong(format!(
                "There is no line {n}: the painting has {}",
                old.len()
            ))),
            Err(_) => {
                let begin = name.trim();
                let found = |whole: bool| -> Vec<usize> {
                    let like = |l: &str| {
                        let rest = l.strip_prefix(begin).filter(|_| !begin.is_empty());
                        rest.is_some_and(|r| !whole || r.is_empty() || r.starts_with(' '))
                    };
                    (1..)
                        .zip(&old)
                        .filter(|(_, l)| like(l))
                        .map(|(n, _)| n)
                        .collect()
                };
                // `ramp hair` is that one, though there is a `ramp hair2`.
                let all = Some(found(true)).filter(|f| !f.is_empty());
                match all.unwrap_or_else(|| found(false))[..] {
                    [n] => Ok(n),
                    [] => Err(wrong(format!("No stroke begins with `{name}`"))),
                    ref all => Err(wrong(format!(
                        "{} strokes begin with `{name}`, on lines {}",
                        all.len(),
                        all.iter()
                            .take(20)
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))),
                }
            }
        };
        let named = |all: &[(String, String)]| -> Result<Vec<(usize, String)>, Error> {
            all.iter().map(|(n, t)| Ok((line(n)?, t.clone()))).collect()
        };
        let (set, insert) = (named(&self.set)?, named(&self.insert)?);
        let cut = self.cut.iter().map(line).collect::<Result<Vec<_>, _>>()?;
        if self.undo && old.len() < 2 {
            return Err(wrong("There is no stroke to undo"));
        }
        let gone = set.iter().map(|s| s.0).chain(cut.iter().copied());
        let mut gone: Vec<usize> = gone.chain(self.undo.then_some(old.len())).collect();
        gone.sort_unstable();
        gone.dedup();
        let mut lines: Vec<(String, bool)> = Vec::new();
        for (i, &line) in old.iter().enumerate() {
            let at = |s: &&(usize, String)| s.0 == i + 1;
            for (_, text) in insert.iter().filter(at) {
                lines.extend(strokes(text).map(|l| (l, true)));
            }
            if cut.contains(&(i + 1)) || self.undo && i + 1 == old.len() {
                continue;
            }
            match set.iter().rfind(at) {
                Some((_, text)) => lines.extend(strokes(text).map(|l| (l, true))),
                None => lines.push((line.to_owned(), false)),
            }
        }
        lines.extend(self.add.iter().flat_map(|t| strokes(t)).map(|l| (l, true)));
        for (file, at) in &self.paste {
            lines.push((pasted(file, at)?, true));
        }
        let fresh = lines.iter().enumerate().filter(|(_, l)| l.1);
        let fresh = fresh.map(|(i, _)| i + 1).collect();
        let text: Vec<String> = lines.into_iter().map(|l| l.0).collect();
        Ok((text.join("\n") + "\n", fresh, gone))
    }

    /// Makes the changes, unless something in them is wrong, and shows the painting.
    pub fn run(&self) -> Result<Shown, Error> {
        let path = Path::new(&self.file);
        if path.extension().is_none_or(|e| e != "png") {
            return Err(wrong(format!("`{}` must end in .png", self.file)));
        }
        let mut news = String::new();
        let mut was = None;
        let (old, base) = match (std::fs::read(path), &self.new) {
            (Ok(_), Some(_)) => return Err(wrong(format!("{} exists already", self.file))),
            (Ok(bytes), None) => {
                let image = pictures::picture(&self.file)?;
                let (strokes, base, sum) = kept(&bytes);
                // Not painted again to see: another version may paint a little otherwise.
                let same = sum == Some(check(image.pixels()));
                was = Some(image.clone());
                match strokes {
                    Some(text) if same => (text, base),
                    other => {
                        // Its colors are still of use.
                        let ramps = other.unwrap_or_default();
                        let ramps = ramps.lines().filter(|l| l.starts_with("ramp "));
                        let mut text = format!("canvas {}x{}\n", image.width(), image.height());
                        ramps.for_each(|l| text += &format!("{l}\n"));
                        news = "The picture has no strokes of its own, or was changed elsewhere: this paints over it as it is.\n".into();
                        (text, Some(image))
                    }
                }
            }
            (Err(e), Some(size)) if e.kind() == std::io::ErrorKind::NotFound => {
                (format!("canvas {size}\n"), None)
            }
            (Err(e), _) => {
                let message = format!("Cannot read {}: {e}", self.file);
                return Err(Error::new(ErrorCode::Io, message));
            }
        };
        let (text, fresh, gone) = match self.edits() {
            true => self.changed(&old)?,
            false => (old.clone(), Vec::new(), Vec::new()),
        };
        // A mistake in a stroke is told with the stroke, and nothing is written.
        let told = |mut e: Error| {
            let line = e.position.and_then(|p| text.lines().nth(p.line - 1));
            if let Some(line) = line {
                e.message = format!(
                    "{}\n  {}\nNothing was changed.",
                    e.message,
                    short(line.trim())
                );
            }
            e
        };
        let art = parse(&text, base.as_ref()).map_err(told)?;
        let painted = art.paint().map_err(told)?;
        let beside = self.beside.as_deref().map(pictures::picture).transpose()?;
        let view = spritebox::view(
            &painted.image,
            &ViewOptions {
                before: was
                    .filter(|_| self.edits())
                    .filter(|i| i.pixels().chunks_exact(4).any(|c| c[3] > 0)),
                beside,
                area: self.area,
                zoom: self.zoom,
            },
        )?;
        if self.edits() || self.new.is_some() {
            std::fs::write(path, keep(&painted.image, &text, base.as_ref())).map_err(|e| {
                Error::new(ErrorCode::Io, format!("Cannot write {}: {e}", self.file))
            })?;
        }
        let mut report = news;
        // What went out, so that a wrong number is seen at once.
        for n in gone {
            let line = old.lines().nth(n - 1).unwrap_or_default();
            report += &format!("{n} was: {}\n", short(line));
        }
        for (i, line) in text.lines().enumerate() {
            let n = i + 1;
            if !fresh.is_empty() && !fresh.contains(&n) {
                continue;
            }
            let mark = painted.marks.iter().find(|m| m.line == n);
            let did = match mark.map(|m| (m.pixels, m.area)) {
                Some((n, Some([x, y, w, h]))) => format!("  -> {n} pixels, {w}x{h} at {x},{y}"),
                Some(_) => "  -> changed nothing".to_owned(),
                None => String::new(),
            };
            report += &format!("{n}: {}{did}\n", short(line.trim_end()));
        }
        Ok(Shown { report, view })
    }
}

fn parse(text: &str, base: Option<&Image>) -> Result<Painting, Error> {
    let art: Painting = text.parse()?;
    match base {
        Some(base) => art.over(base.clone()),
        None => Ok(art),
    }
}

/// Chunks of a PNG that others may leave out, and must not copy when they change it.
const STROKES: &[u8; 4] = b"spBS";
const BASE: &[u8; 4] = b"spBP";
/// A sum of the pixels, to know whether others have changed them.
const SUM: &[u8; 4] = b"spBC";

fn check(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut sum, &b| {
        sum ^= b as u32;
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg());
        }
        sum
    })
}

/// A PNG of the art, with its strokes and what they are painted over.
fn keep(image: &Image, strokes: &str, base: Option<&Image>) -> Vec<u8> {
    let mut bytes = image.to_png();
    // Before the last chunk, which has nothing but its name.
    let end = bytes.split_off(bytes.len() - 12);
    let base = base.map(Image::to_png);
    let sum = check(image.pixels()).to_be_bytes();
    let chunks = [
        (STROKES, Some(strokes.as_bytes())),
        (BASE, base.as_deref()),
        (SUM, Some(&sum[..])),
    ];
    for (name, data) in chunks {
        let Some(data) = data else { continue };
        let named = [&name[..], data].concat();
        bytes.extend((data.len() as u32).to_be_bytes());
        bytes.extend(&named);
        bytes.extend(check(&named).to_be_bytes());
    }
    bytes.extend(end);
    bytes
}

fn kept(bytes: &[u8]) -> (Option<String>, Option<Image>, Option<u32>) {
    let (mut strokes, mut base, mut sum) = (None, None, None);
    let mut rest = bytes.get(8..).unwrap_or_default();
    while let Some((head, more)) = rest.split_first_chunk::<8>() {
        let long = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(data) = more.get(..long) else { break };
        match &head[4..] {
            name if name == STROKES => strokes = String::from_utf8(data.to_vec()).ok(),
            name if name == BASE => base = png::decode(data).ok(),
            name if name == SUM => sum = data.try_into().ok().map(u32::from_be_bytes),
            _ => {}
        }
        rest = more.get(long + 4..).unwrap_or_default();
    }
    (strokes, base, sum)
}

pub fn area(text: &str) -> Result<[u32; 4], String> {
    let numbers: Option<Vec<u32>> = text.split(',').map(|n| n.parse().ok()).collect();
    let area = numbers.and_then(|n| n.try_into().ok());
    area.ok_or(format!("the area is X,Y,W,H, not `{text}`"))
}

/// `spritebox paint`: its arguments after the command. The error is bad usage.
pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let mut session = Session::default();
    let (mut out, mut file) = (None, None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut next = || iter.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--do" => {
                let text = next()?;
                session.add.push(match text.as_str() {
                    "-" => std::io::read_to_string(std::io::stdin())
                        .map_err(|e| format!("cannot read standard input: {e}"))?,
                    _ => text,
                });
            }
            "--set" => session.set.push((next()?, next()?)),
            "--insert" => session.insert.push((next()?, next()?)),
            "--cut" => session.cut.push(next()?),
            "--paste" => session.paste.push((next()?, next()?)),
            "--new" => session.new = Some(next()?),
            "--undo" => session.undo = true,
            "--out" => out = Some(next()?),
            "--beside" => session.beside = Some(next()?),
            "--area" => session.area = Some(area(&next()?)?),
            "--zoom" => {
                let text = next()?;
                let n = text.parse().ok().filter(|n| (1..=64).contains(n));
                session.zoom = Some(n.ok_or(format!("--zoom must be 1..=64, not `{text}`"))?);
            }
            _ if arg.starts_with("--") => return Err(format!("unknown option `{arg}`")),
            _ if file.is_none() => file = Some(arg.clone()),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    session.file = file.ok_or("paint needs a file")?;
    let out = out.ok_or("paint needs --out <view.png>")?;
    // The view must not take the place of the painting, nor of its strokes.
    let real = |p: &str| std::fs::canonicalize(p).ok();
    if out == session.file || real(&out).is_some_and(|o| Some(o) == real(&session.file)) {
        return Err("--out is where to write the view, not the painting itself".into());
    }
    let done = session.run().and_then(|shown| {
        png::write_file(&out, &shown.view)?;
        Ok(shown)
    });
    Ok(match done {
        Ok(shown) => {
            print!("{}", shown.report);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: error[{}]: {}", session.file, e.code, e.message);
            ExitCode::from(match e.code {
                ErrorCode::Io => EXIT_IO,
                _ => EXIT_INVALID,
            })
        }
    })
}

// ---- For an assistant ----

/// A value of JSON.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Map(m) => m.iter().rfind(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn text(&self) -> Option<&str> {
        match self {
            Json::Text(t) => Some(t),
            _ => None,
        }
    }
    fn whole(&self) -> Option<u32> {
        match self {
            Json::Number(n) if n.fract() == 0.0 && (0.0..=1e6).contains(n) => Some(*n as u32),
            _ => None,
        }
    }
    fn list(&self) -> &[Json] {
        match self {
            Json::List(l) => l,
            _ => std::slice::from_ref(self),
        }
    }
    fn write(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Number(n) => n.to_string(),
            Json::Text(t) => quote(t),
            Json::List(l) => {
                let items: Vec<String> = l.iter().map(Json::write).collect();
                format!("[{}]", items.join(","))
            }
            Json::Map(m) => {
                let items = m.iter().map(|(k, v)| format!("{}:{}", quote(k), v.write()));
                format!("{{{}}}", items.collect::<Vec<_>>().join(","))
            }
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn parse(text: &str) -> Option<Json> {
        let mut r = Reader { text, at: 0 };
        let value = r.value(0)?;
        r.space();
        (r.at == text.len()).then_some(value)
    }
    fn space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }
    fn take(&mut self, what: &str) -> bool {
        self.space();
        let found = self.text[self.at..].starts_with(what);
        self.at += if found { what.len() } else { 0 };
        found
    }
    fn value(&mut self, deep: u32) -> Option<Json> {
        if deep > 32 {
            return None;
        }
        self.space();
        if self.take("{") {
            let mut map = Vec::new();
            if self.take("}") {
                return Some(Json::Map(map));
            }
            loop {
                self.space();
                let key = self.string()?;
                if !self.take(":") {
                    return None;
                }
                map.push((key, self.value(deep + 1)?));
                if self.take("}") {
                    return Some(Json::Map(map));
                }
                if !self.take(",") {
                    return None;
                }
            }
        }
        if self.take("[") {
            let mut list = Vec::new();
            if self.take("]") {
                return Some(Json::List(list));
            }
            loop {
                list.push(self.value(deep + 1)?);
                if self.take("]") {
                    return Some(Json::List(list));
                }
                if !self.take(",") {
                    return None;
                }
            }
        }
        for (word, value) in [
            ("null", Json::Null),
            ("true", Json::Bool(true)),
            ("false", Json::Bool(false)),
        ] {
            if self.take(word) {
                return Some(value);
            }
        }
        if self.text[self.at..].starts_with('"') {
            return self.string().map(Json::Text);
        }
        let rest = &self.text[self.at..];
        let number = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
        let end = rest.find(|c| !number(c)).unwrap_or(rest.len());
        self.at += end;
        rest[..end].parse().ok().map(Json::Number)
    }
    fn hex(&mut self) -> Option<u32> {
        let four = self.text.get(self.at..self.at + 4)?;
        self.at += 4;
        let digits = four.bytes().all(|b| b.is_ascii_hexdigit());
        u32::from_str_radix(four, 16).ok().filter(|_| digits)
    }
    fn string(&mut self) -> Option<String> {
        if !self.text[self.at..].starts_with('"') {
            return None;
        }
        self.at += 1;
        let mut out = String::new();
        loop {
            let c = self.text[self.at..].chars().next()?;
            self.at += c.len_utf8();
            match c {
                '"' => return Some(out),
                '\\' => {
                    let c = self.text[self.at..].chars().next()?;
                    self.at += c.len_utf8();
                    out.push(match c {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => {
                            let mut n = self.hex()?;
                            if (0xd800..0xdc00).contains(&n) {
                                if !self.text[self.at..].starts_with("\\u") {
                                    return None;
                                }
                                self.at += 2;
                                let low = self.hex()?.checked_sub(0xdc00).filter(|l| *l < 0x400)?;
                                n = 0x10000 + ((n - 0xd800) << 10) + low;
                            }
                            char::from_u32(n)?
                        }
                        '"' | '\\' | '/' => c,
                        _ => return None,
                    });
                }
                c => out.push(c),
            }
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| three.get(i).copied().unwrap_or(0) as usize;
        let n = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            out.push(match i <= three.len() {
                true => LETTERS[n >> (18 - 6 * i) & 63] as char,
                false => '=',
            });
        }
    }
    out
}

const TOOLS: &str = r##"[{"name":"paint","description":"Paint pixel art stroke by stroke and see it. The painting is a PNG that keeps its strokes inside. Returns the picture: before and now, enlarged between rulers whose numbers are pixels of the art, with what changed framed in pink. Without changes, only shows it. Paint a few strokes, look, and correct at once: `set` changes a stroke made before and paints the rest again.\nStrokes, one a line, painted in order; X,Y are pixels from the top left:\nramp NAME #DARK ... #LIGHT | layer NAME [under=LAYER] | dot COLOR X,Y ... | line COLOR X,Y X,Y ... [w=WIDE or w=START,END] | curve (a smooth line) | shape COLOR X,Y X,Y X,Y ... | blob (a smooth shape) | oval COLOR X,Y WIDE,TALL (its radii) | tone STEPS X,Y X,Y X,Y ... (lighter or darker along the ramp, in a smooth shape) | fill COLOR X,Y | swap COLOR COLOR | rim COLOR (a line around) or rim STEPS (its own edge lighter or darker) | rows X,Y k=COLOR ... kk./.k. (pixels, a row after each `/`) | move X,Y,W,H RIGHT,DOWN | copy | flip X,Y,W,H\nThings with depth, seen from a corner; X goes right and down, Y left and down, Z up: origin X,Y (where 0,0,0 is seen) | face SIDE X,Y,Z ACROSS,UP[,RISE] MATERIAL RAMP[,RAMP...] (one for each piece; SIDE: flat, with X,Y; left; right; top; slope_left, slope_right, for roofs) | box X,Y,Z RIGHT,LEFT,UP MATERIAL RAMP. MATERIAL: plain, planks, bricks, tiles, plaster, cobble, grass, folds, fringe (hangs from the top edge, ragged), books, stripes; with size=, seed=, run=up\nleaves RAMP X,Y WIDE,TALL [size=] [seed=] (a clump of a tree) | tufts RAMP X,Y WIDE,TALL (grass)\nLight for all of it, wherever it is said: ambient COLOR | light COLOR X,Y RADIUS [PERCENT]; what is on a `layer NAME glows=yes` keeps its colors\nCOLOR is RAMP@N (0 is the darkest), RAMP, #rrggbb, none, which erases, or steps such as -1, which darken what is there along its ramp. Every stroke may have on=RAMP (only over its colors), on=none (only where there is nothing), in=LAYER (only where it has something) and mirror=X.","inputSchema":{"type":"object","properties":{"file":{"type":"string","description":"The painting, a PNG; one made elsewhere is painted over"},"new":{"type":"string","description":"Make it, with a canvas such as 40x60"},"do":{"type":"array","items":{"type":"string"},"description":"Strokes to add at the end"},"set":{"type":"array","items":{"type":"object","properties":{"line":{"type":["integer","string"]},"stroke":{"type":"string"}},"required":["line","stroke"]},"description":"Strokes to put in place of others: `line` is the number of a line, or how it begins, such as `ramp hair`"},"insert":{"type":"array","items":{"type":"object","properties":{"line":{"type":["integer","string"]},"stroke":{"type":"string"}},"required":["line","stroke"]},"description":"Strokes to put before a line"},"cut":{"type":"array","items":{"type":["integer","string"]},"description":"Strokes to take out"},"paste":{"type":"array","items":{"type":"object","properties":{"file":{"type":"string"},"at":{"type":"string","description":"X,Y of its top left corner"}},"required":["file","at"]},"description":"Other PNGs to put on top, as strokes"},"area":{"type":"string","description":"Look at a part, X,Y,W,H, as large as it fits"},"zoom":{"type":"integer"},"beside":{"type":"string","description":"A PNG to show beside it, to compare"},"undo":{"type":"boolean","description":"Take the last stroke out"}},"required":["file"]}},{"name":"look","description":"See sprites or animations of a .spritebox file, enlarged, on dark, on light, as a silhouette and in greys.","inputSchema":{"type":"object","properties":{"file":{"type":"string"},"sprites":{"type":"array","items":{"type":"string"}},"scale":{"type":"integer"}},"required":["file"]}}]"##;

fn painted(args: &Json) -> Result<(String, Image), String> {
    let text = |k: &str| args.get(k).and_then(Json::text).map(str::to_owned);
    let known = [
        "file", "new", "do", "set", "insert", "cut", "paste", "area", "zoom", "beside", "undo",
    ];
    if let Json::Map(m) = args {
        if let Some((k, _)) = m.iter().find(|(k, _)| !known.contains(&k.as_str())) {
            return Err(format!(
                "There is no `{k}`; there are: {}",
                known.join(", ")
            ));
        }
    }
    let many = |k: &str| args.get(k).map(Json::list).unwrap_or_default();
    let named = |j: &Json| match j {
        Json::Text(t) => Some(t.clone()),
        _ => j.whole().map(|n| n.to_string()),
    };
    let lines = |k: &str| -> Result<Vec<(String, String)>, String> {
        let one = |j: &Json| Some((named(j.get("line")?)?, j.get("stroke")?.text()?.to_owned()));
        let found: Option<Vec<_>> = many(k).iter().map(one).collect();
        found.ok_or(format!("`{k}` has a `line` and a `stroke` in each"))
    };
    let add: Option<Vec<String>> = many("do")
        .iter()
        .map(|j| j.text().map(str::to_owned))
        .collect();
    let cut: Option<Vec<String>> = many("cut").iter().map(named).collect();
    let paste = many("paste").iter().map(|j| {
        let part = |k: &str| j.get(k).and_then(Json::text).map(str::to_owned);
        Some((part("file")?, part("at")?))
    });
    let paste: Option<Vec<_>> = paste.collect();
    let session = Session {
        paste: paste.ok_or("`paste` has a `file` and an `at` in each")?,
        file: text("file").ok_or("Which `file`?")?,
        new: text("new"),
        undo: args.get("undo") == Some(&Json::Bool(true)),
        add: add.ok_or("`do` is a list of strokes")?,
        set: lines("set")?,
        insert: lines("insert")?,
        cut: cut.ok_or("`cut` is a list of lines")?,
        area: text("area").map(|t| area(&t)).transpose()?,
        zoom: args.get("zoom").and_then(Json::whole),
        beside: text("beside"),
    };
    let shown = session.run().map_err(|e| e.message)?;
    Ok((shown.report, shown.view))
}

fn looked(args: &Json) -> Result<(String, Image), String> {
    let file = args
        .get("file")
        .and_then(Json::text)
        .ok_or("Which `file`?")?;
    let names = args.get("sprites").map(Json::list).unwrap_or_default();
    let names = names.iter().filter_map(|j| Some(j.text()?.to_owned()));
    let mut options = spritebox::LookOptions {
        names: names.collect(),
        ..Default::default()
    };
    if let Some(scale) = args.get("scale").and_then(Json::whole) {
        options.scale = scale;
    }
    let document = pictures::document(file).map_err(|e| match e.position {
        Some(p) => format!("{}:{}: {}", p.line, p.column, e.message),
        None => e.message,
    })?;
    let image = document.look(&options).map_err(|e| e.message)?;
    Ok((options.names.join(", "), image))
}

/// The answer to a message, or `None` when it wants none.
fn answer(line: &str) -> Option<String> {
    let failed = |id: &str, code: i32, message: &str| {
        Some(format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}}}}}",
            quote(message)
        ))
    };
    let Some(message) = Reader::parse(line) else {
        return failed("null", -32700, "This is not JSON");
    };
    let id = message.get("id")?.write();
    let method = message.get("method").and_then(Json::text).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Json::Null);
    let result = match method {
        "initialize" => {
            let version = params.get("protocolVersion").and_then(Json::text);
            format!(
                "{{\"protocolVersion\":{},\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"spritebox\",\"version\":{}}}}}",
                quote(version.unwrap_or("2025-06-18")),
                quote(env!("CARGO_PKG_VERSION"))
            )
        }
        "ping" => "{}".to_owned(),
        "tools/list" => format!("{{\"tools\":{TOOLS}}}"),
        "tools/call" => {
            let args = params.get("arguments").cloned().unwrap_or(Json::Null);
            let done = match params.get("name").and_then(Json::text) {
                Some("paint") => painted(&args),
                Some("look") => looked(&args),
                _ => return failed(&id, -32602, "There is no such tool"),
            };
            match done {
                Ok((report, image)) => format!(
                    "{{\"content\":[{{\"type\":\"image\",\"data\":\"{}\",\"mimeType\":\"image/png\"}},{{\"type\":\"text\",\"text\":{}}}]}}",
                    base64(&image.to_png()),
                    quote(&report)
                ),
                Err(e) => format!(
                    "{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":true}}",
                    quote(&e)
                ),
            }
        }
        _ => return failed(&id, -32601, "There is no such method"),
    };
    Some(format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}"
    ))
}

/// `spritebox mcp`: a server of the Model Context Protocol on standard input and output.
pub fn serve(args: &[String]) -> Result<ExitCode, String> {
    use std::io::{BufRead as _, Write as _};
    if let Some(extra) = args.first() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(text) = answer(&line) {
            if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_read_and_written() {
        let text = r#"{"a":[1,-2.5,true,null],"b":"x\"\n\u00e9\ud83d\ude00","c":{}}"#;
        let value = Reader::parse(text).unwrap();
        assert_eq!(value.get("b").unwrap().text(), Some("x\"\né😀"));
        assert_eq!(Reader::parse(&value.write()), Some(value));
        for bad in [
            "",
            "{",
            "[1,]",
            "{\"a\"}",
            "\"\\ud83d\"",
            "1 2",
            "nul",
            "\"\\u+123\"",
        ] {
            assert_eq!(Reader::parse(bad), None, "{bad}");
        }
        assert_eq!(Reader::parse(&"[".repeat(100_000)), None);
    }

    #[test]
    fn bytes_are_written_as_letters() {
        for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }

    #[test]
    fn messages_are_answered() {
        assert_eq!(answer(r#"{"method":"notifications/initialized"}"#), None);
        let hello = r#"{"id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        assert!(answer(hello).unwrap().contains("2025-03-26"));
        let list = answer(r#"{"id":"b","method":"tools/list"}"#).unwrap();
        let list = Reader::parse(&list).unwrap();
        let tools = list.get("result").unwrap().get("tools").unwrap();
        assert_eq!(tools.list().len(), 2);
        assert!(
            answer(r#"{"id":2,"method":"what"}"#)
                .unwrap()
                .contains("-32601")
        );
        assert!(answer("no").unwrap().contains("-32700"));
        let bad = r#"{"id":3,"method":"tools/call","params":{"name":"paint","arguments":{"file":"a.txt"}}}"#;
        assert!(answer(bad).unwrap().contains("isError"));
    }
}
