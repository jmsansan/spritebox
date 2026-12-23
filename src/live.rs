//! `spritebox live`: a page with the art of a file, drawn again when it changes, where
//! a click finds the lines that drew a pixel and leaves a note on them.
//!
//! It listens on this computer only. A page of another site cannot read it or leave
//! notes in it: whoever draws will do what the notes say.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use spritebox::{Document, Error, ErrorCode, Limits, Origin, Sprite, png};

use crate::notes::{self, Note};
use crate::quote;

const PAGE: &str = include_str!("live.html");
const PORT: u16 = 7717;
/// Bytes of a request at most.
const MOST: u64 = 32 * 1024;

/// The files read, by the name that imports them; the file itself is ``. `None` for
/// those that cannot be read.
type Texts = BTreeMap<String, Option<String>>;

/// What the page shows.
#[derive(Default)]
struct View {
    version: u64,
    /// The last that had no errors, and its files.
    document: Option<Document>,
    texts: Texts,
    /// What is wrong now, as JSON.
    errors: Vec<String>,
}

struct Live {
    file: String,
    port: u16,
    view: RwLock<Arc<View>>,
}

/// `spritebox live`: its arguments after the command. The error is bad usage.
pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let (mut file, mut port) = (None, None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--port" => {
                let value = iter.next().ok_or("--port needs a number")?;
                let number = value.parse::<u16>().ok();
                port = Some(number.ok_or(format!("--port must be 0..=65535, not `{value}`"))?);
            }
            _ if arg.starts_with("--") => return Err(format!("unknown option `{arg}`")),
            _ if file.is_none() => file = Some(arg.clone()),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    let file = file.ok_or("missing <file>")?;
    if file == "-" {
        return Err("live needs a file to watch, not standard input".into());
    }
    let io = |message: String| {
        eprintln!("spritebox: {message}");
        Ok(ExitCode::from(crate::EXIT_IO))
    };
    if let Err(e) = std::fs::metadata(&file) {
        return io(format!("Cannot read {file}: {e}"));
    }
    let bind = |port: u16| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    // Another may be showing another file.
    let listener = match port {
        Some(port) => bind(port),
        None => (PORT..PORT + 20)
            .find_map(|p| bind(p).ok())
            .map_or_else(|| bind(0), Ok),
    };
    let (listener, port) = match listener.and_then(|l| l.local_addr().map(|a| (l, a.port()))) {
        Ok(found) => found,
        Err(e) => return io(format!("Cannot listen: {e}")),
    };
    let mut texts = Texts::new();
    let first = load(&file, &mut texts, None);
    let live = Arc::new(Live {
        file: file.clone(),
        port,
        view: RwLock::new(Arc::new(first)),
    });
    println!("{file} is live at http://127.0.0.1:{port}/ (Ctrl-C to stop)");
    let _ = std::io::stdout().flush();
    let shared = Arc::clone(&live);
    std::thread::spawn(move || accept(&listener, &shared));
    // Files are read and drawn here, on the thread with the most stack.
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let same = texts.iter().all(|(name, text)| read(&file, name) == *text);
        if !same {
            let view = load(&file, &mut texts, Some(&live.view()));
            *live.view.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(view);
        }
    }
}

/// Where a file is, by the name that imports it.
fn place(file: &str, name: &str) -> PathBuf {
    if name.is_empty() {
        PathBuf::from(file)
    } else {
        crate::import_path(&crate::base_dir(file), name)
    }
}

fn read(file: &str, name: &str) -> Option<String> {
    if let Some(own) = name.strip_prefix("spritebox:") {
        return spritebox::library(own).map(str::to_owned);
    }
    std::fs::read_to_string(place(file, name)).ok()
}

/// Reads and draws the file, keeping what `before` showed if it has errors now.
fn load(file: &str, texts: &mut Texts, before: Option<&View>) -> View {
    texts.clear();
    let main = read(file, "");
    texts.insert(String::new(), main.clone());
    let mut loader = |name: &str| {
        let text = read(file, name);
        texts.insert(name.to_owned(), text.clone());
        let missing = || format!("Cannot read {}", place(file, name).display());
        text.ok_or_else(|| Error::new(ErrorCode::Io, missing()))
    };
    let result = match main {
        Some(text) => Document::parse_traced(&text, &Limits::default(), &mut loader),
        None => Err(vec![Error::new(
            ErrorCode::Io,
            format!("Cannot read {file} as text"),
        )]),
    };
    let version = before.map_or(0, |b| b.version) + 1;
    match result {
        Ok(document) => View {
            version,
            document: Some(document),
            texts: texts.clone(),
            errors: Vec::new(),
        },
        Err(errors) => {
            let errors = errors.iter().take(50).map(|e| {
                let name = e.file.as_deref().unwrap_or("");
                let line = e.position.map_or(0, |p| p.line);
                format!(
                    "{{\"file\":{},\"line\":{line},\"message\":{}}}",
                    quote(&place(file, name).display().to_string()),
                    quote(&e.message)
                )
            });
            View {
                version,
                // Cloned only when a file breaks, not when it is drawn.
                document: before.and_then(|b| b.document.clone()),
                texts: before.map(|b| b.texts.clone()).unwrap_or_default(),
                errors: errors.collect(),
            }
        }
    }
}

fn accept(listener: &TcpListener, live: &Arc<Live>) {
    static BUSY: AtomicUsize = AtomicUsize::new(0);
    struct Guest;
    impl Drop for Guest {
        fn drop(&mut self) {
            BUSY.fetch_sub(1, Ordering::Relaxed);
        }
    }
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let guest = Guest;
        if BUSY.fetch_add(1, Ordering::Relaxed) >= 64 {
            continue;
        }
        let live = Arc::clone(live);
        std::thread::spawn(move || {
            let _guest = guest;
            let _ = live.answer(&stream);
        });
    }
}

struct Answer {
    status: &'static str,
    kind: &'static str,
    body: Vec<u8>,
}

fn json(body: String) -> Answer {
    Answer {
        status: "200 OK",
        kind: "application/json",
        body: body.into_bytes(),
    }
}

fn refuse(status: &'static str) -> Answer {
    Answer {
        status,
        kind: "text/plain; charset=utf-8",
        body: status.into(),
    }
}

/// The values of `a=1&b=two+words`.
fn form(text: &str) -> BTreeMap<String, String> {
    let decode = |text: &str| {
        let (mut out, mut bytes) = (Vec::new(), text.bytes());
        while let Some(b) = bytes.next() {
            out.push(match b {
                b'+' => b' ',
                b'%' => {
                    let mut digit = || (bytes.next().unwrap_or(b'0') as char).to_digit(16);
                    let (high, low) = (digit().unwrap_or(0), digit().unwrap_or(0));
                    (high * 16 + low) as u8
                }
                b => b,
            });
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    let pairs = text.split('&').filter_map(|p| p.split_once('='));
    pairs.map(|(k, v)| (decode(k), decode(v))).collect()
}

impl Live {
    fn view(&self) -> Arc<View> {
        Arc::clone(&self.view.read().unwrap_or_else(|e| e.into_inner()))
    }

    fn answer(&self, stream: &TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(20)))?;
        let mut reader = BufReader::new(stream.take(MOST));
        let mut first = String::new();
        reader.read_line(&mut first)?;
        let (mut host, mut origin, mut length) = (String::new(), String::new(), 0u64);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            let Some((name, value)) = line.trim_end().split_once(':') else {
                break;
            };
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "host" => host = value.to_owned(),
                "origin" => origin = value.to_owned(),
                "content-length" => length = value.parse().unwrap_or(u64::MAX),
                _ => {}
            }
        }
        let mut words = first.split_whitespace();
        let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        // The names of this computer: not one that another site points here.
        let ours = ["127.0.0.1", "localhost"].map(|h| format!("{h}:{}", self.port));
        // All of it is read, even to refuse it: closing before would lose the answer.
        let mut body = Vec::new();
        reader.take(length).read_to_end(&mut body)?;
        let answer = if !ours.contains(&host) {
            refuse("403 Forbidden")
        } else if method == "GET" {
            self.get(path, &form(query))
        } else if method == "POST" {
            if origin != format!("http://{host}") {
                refuse("403 Forbidden")
            } else if length > MOST / 2 {
                refuse("413 Content Too Large")
            } else {
                self.post(path, &form(&String::from_utf8_lossy(&body)))
            }
        } else {
            refuse("405 Method Not Allowed")
        };
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
             Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: same-origin\r\n\
             Content-Security-Policy: default-src 'none'; img-src 'self' blob: data:; \
             connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
             frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n",
            answer.status,
            answer.kind,
            answer.body.len()
        )?;
        stream.write_all(&answer.body)?;
        stream.flush()
    }

    fn get(&self, path: &str, query: &BTreeMap<String, String>) -> Answer {
        let view = self.view();
        let name = query.get("name").map_or("", String::as_str);
        match path {
            "/" => Answer {
                status: "200 OK",
                kind: "text/html; charset=utf-8",
                body: PAGE.into(),
            },
            "/poll" => {
                let notes = notes::read(&notes::path(&self.file)).unwrap_or_default();
                let notes: Vec<String> = notes.iter().map(note_json).collect();
                json(format!(
                    "{{\"version\":{},\"notes\":[{}]}}",
                    view.version,
                    notes.join(",")
                ))
            }
            "/state" => json(self.state(&view)),
            "/image" => match view.document.as_ref().and_then(|d| image(d, name)) {
                Some(image) => Answer {
                    status: "200 OK",
                    kind: "image/png",
                    body: png::encode(&image),
                },
                None => refuse("404 Not Found"),
            },
            "/trace" => match self.trace(&view, name) {
                Some(text) => json(text),
                None => refuse("404 Not Found"),
            },
            _ => refuse("404 Not Found"),
        }
    }

    /// A line of the text, and where it is, as `FILE:LINE  TEXT`.
    fn line(&self, view: &View, origin: &Origin) -> (String, usize, String) {
        let name = origin.file.as_deref().unwrap_or("");
        let line = origin.position.line;
        let text = view.texts.get(name).and_then(Option::as_ref);
        let text = text.and_then(|t| t.lines().nth(line.saturating_sub(1)));
        let text = text.unwrap_or("").trim().chars().take(200).collect();
        (place(&self.file, name).display().to_string(), line, text)
    }

    fn state(&self, view: &View) -> String {
        let mut views = Vec::new();
        if let Some(document) = &view.document {
            let mut add = |name: &str, kind: &str, size: (u32, u32), frames: String| {
                let origin = document.definition(name);
                let position = origin.as_ref().map(|o| o.position);
                let (file, line, _) = origin.map_or_else(Default::default, |o| {
                    let own = o.file.is_none();
                    let (file, line, text) = self.line(view, &o);
                    (if own { String::new() } else { file }, line, text)
                });
                let text = format!(
                    "{{\"name\":{},\"kind\":\"{kind}\",\"width\":{},\"height\":{},\
                     \"file\":{},\"line\":{line},\"frames\":[{frames}]}}",
                    quote(name),
                    size.0,
                    size.1,
                    quote(&file)
                );
                views.push((position.is_none(), position, text));
            };
            let still =
                |name: &str| format!("{{\"name\":{},\"ticks\":1,\"flip\":[1,1]}}", quote(name));
            let mut made = std::collections::HashSet::new();
            for a in document.animations() {
                let Some(first) = a
                    .frames()
                    .first()
                    .and_then(|f| sprite(document, f.sprite()))
                else {
                    continue;
                };
                let frames: Vec<String> = a
                    .frames()
                    .iter()
                    .map(|f| {
                        let own = f.sprite().strip_prefix(a.name());
                        if own.is_some_and(|n| n.starts_with('.')) {
                            made.insert(f.sprite());
                        }
                        let flip = |on: bool| if on { -1 } else { 1 };
                        format!(
                            "{{\"name\":{},\"ticks\":{},\"flip\":[{},{}]}}",
                            quote(f.sprite()),
                            f.ticks(),
                            flip(f.flip_x()),
                            flip(f.flip_y())
                        )
                    })
                    .collect();
                let size = (first.width(), first.height());
                add(a.name(), "animation", size, frames.join(","));
            }
            for s in document.screens() {
                add(s.name(), "screen", s.size(), still(s.name()));
            }
            for m in document.tilemaps() {
                if let Some(set) = document.tileset(m.tileset()) {
                    let side = |n: u32, tile: u32| n.saturating_mul(tile);
                    let size = (
                        side(m.width(), set.tile_width()),
                        side(m.height(), set.tile_height()),
                    );
                    add(m.name(), "map", size, still(m.name()));
                }
            }
            for s in document.sprites() {
                if !made.contains(s.name()) {
                    let size = (s.width(), s.height());
                    add(s.name(), "sprite", size, still(s.name()));
                }
            }
        }
        // In the order of the text, with imported files after it.
        views.sort_by_key(|v| (v.0, v.1));
        let views: Vec<String> = views.into_iter().map(|v| v.2).collect();
        format!(
            "{{\"version\":{},\"file\":{},\"errors\":[{}],\"views\":[{}]}}",
            view.version,
            quote(&self.file),
            view.errors.join(","),
            views.join(",")
        )
    }

    fn trace(&self, view: &View, name: &str) -> Option<String> {
        let trace = view.document.as_ref()?.trace(name)?;
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &p in &trace.pixels {
            match runs.last_mut() {
                Some((id, count)) if *id == p => *count += 1,
                _ => runs.push((p, 1)),
            }
        }
        let runs: Vec<String> = runs.iter().map(|(id, n)| format!("{id},{n}")).collect();
        let paths = trace.paths.iter().map(|path| {
            let steps = path.iter().map(|o| {
                let (file, line, text) = self.line(view, o);
                format!(
                    "{{\"file\":{},\"line\":{line},\"text\":{}}}",
                    quote(&file),
                    quote(&text)
                )
            });
            format!("[{}]", steps.collect::<Vec<_>>().join(","))
        });
        Some(format!(
            "{{\"width\":{},\"height\":{},\"runs\":[{}],\"paths\":[{}]}}",
            trace.width,
            trace.height,
            runs.join(","),
            paths.collect::<Vec<_>>().join(",")
        ))
    }

    fn post(&self, path: &str, body: &BTreeMap<String, String>) -> Answer {
        let get = |key: &str| body.get(key).map_or("", |v| v.trim());
        let number = |key: &str| get(key).parse::<u32>().ok();
        let file = notes::path(&self.file);
        let result = match path {
            "/note" => {
                let text: String = get("text").chars().take(4000).collect();
                if text.is_empty() {
                    return refuse("400 Bad Request");
                }
                let mut note = Note {
                    view: get("view").to_owned(),
                    text,
                    ..Note::default()
                };
                let view = self.view();
                if let (Some(x), Some(y), Some(document)) =
                    (number("x"), number("y"), &view.document)
                {
                    let name = get("frame");
                    note.spot = format!("frame {name}, pixel {x},{y}");
                    if name == note.view {
                        note.spot = format!("pixel {x},{y}");
                    }
                    let trace = document.trace(name).unwrap_or_default();
                    let mut path = trace.at(x, y).to_vec();
                    // The line that was meant, then those around it.
                    path.truncate(number("level").unwrap_or(0) as usize + 1);
                    let lines = path.iter().rev().map(|o| {
                        let (file, line, text) = self.line(&view, o);
                        format!("{file}:{line}  {text}")
                    });
                    note.lines = lines.collect::<Vec<_>>().join("\n");
                }
                notes::add(&file, note).map(|id| id.is_some())
            }
            "/remove" => notes::change(&file, |notes| {
                let count = notes.len();
                notes.retain(|n| Some(n.id) != number("id"));
                notes.len() < count
            }),
            _ => return refuse("404 Not Found"),
        };
        match result {
            Ok(true) => json("{}".into()),
            Ok(false) => refuse("409 Conflict"),
            Err(e) => {
                eprintln!("spritebox: {}: {e}", file.display());
                refuse("500 Internal Server Error")
            }
        }
    }
}

fn sprite<'d>(document: &'d Document, name: &str) -> Option<&'d Sprite> {
    let frame = || document.frame_sprites().iter().find(|s| s.name() == name);
    document.sprite(name).or_else(frame)
}

fn image(document: &Document, name: &str) -> Option<spritebox::Image> {
    if let Some(screen) = document.screen(name) {
        return Some(screen);
    }
    if let Some(sprite) = sprite(document, name) {
        return Some(sprite.render());
    }
    let map = document.tilemap(name)?;
    map.render(document.tileset(map.tileset())?).ok()
}

fn note_json(n: &Note) -> String {
    let first = n.lines.lines().next().unwrap_or("");
    format!(
        "{{\"id\":{},\"done\":{},\"view\":{},\"spot\":{},\"line\":{},\"text\":{},\"reply\":{}}}",
        n.id,
        n.done,
        quote(&n.view),
        quote(&n.spot),
        quote(first),
        quote(&n.text),
        quote(&n.reply)
    )
}
