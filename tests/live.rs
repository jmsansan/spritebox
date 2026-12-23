//! Where pixels come from, and the live page and its notes.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use spritebox::{Document, Error, ErrorCode, Limits};

const ART: &str = "palette p
  .  transparent
  k  #14101c
  ramp red abcd base=#b13e53
figure ball 9x9 palette=p outline=none
  part low ellipse at=4,6 r=2 ramp=red
  part high ellipse at=4,2 r=2 ramp=red
  pixels eye at=4,2
    k
motion hop ball frames=2 bob=1
rig man 12x12 palette=p
  piece head ball pivot=4,4 at=6,6
  pose still
iso stand 24x24 origin=12,12 palette=p
  sprite it ball at=0,0,4
  box base at=0,0,0 size=4x4x2 ramp=red edge=k
iso town 40x40 origin=20,20 palette=p
  put here stand at=0,0,0
  night dark steps=1
screen s 50x50 palette=p
  town:flip_x at 5,5
";

fn traced(text: &str) -> Document {
    let mut none = |_: &str| Err(Error::new(ErrorCode::Io, "no imports"));
    Document::parse_traced(text, &Limits::default(), &mut none).unwrap()
}

/// The first words of each line that drew a pixel.
fn way(doc: &Document, name: &str, x: u32, y: u32) -> Vec<String> {
    let trace = doc.trace(name).unwrap();
    let words = |line: usize| {
        let line = ART.lines().nth(line - 1).unwrap();
        let words: Vec<&str> = line.split_whitespace().take(2).collect();
        words.join(" ")
    };
    let path = trace.at(x, y).iter();
    path.map(|o| words(o.position.line)).collect()
}

#[test]
fn pixels_lead_to_the_lines_that_drew_them() {
    let doc = traced(ART);
    assert_eq!(way(&doc, "ball", 4, 6), ["part low"]);
    assert_eq!(way(&doc, "ball", 4, 2), ["pixels eye"]);
    assert_eq!(way(&doc, "ball", 5, 2), ["part high"]);
    assert!(way(&doc, "ball", 0, 0).is_empty());
    assert_eq!(way(&doc, "hop.2", 4, 7), ["part low"]);
    assert_eq!(way(&doc, "man.still", 6, 8), ["piece head", "part low"]);
    // The ball stands on the middle of its bottom edge, at 12,8 of the stand.
    assert_eq!(way(&doc, "stand", 12, 5), ["sprite it", "part low"]);
    // An edge belongs to what it goes around, and night changes no one's place.
    let stand = doc.trace("stand").unwrap();
    let town = doc.trace("town").unwrap();
    let screen = doc.trace("s").unwrap();
    for y in 0..24 {
        for x in 0..24 {
            let inner = stand.at(x, y);
            let outer = town.at(x + 8, y + 8);
            assert_eq!(
                outer.len(),
                if inner.is_empty() { 0 } else { inner.len() + 1 }
            );
            assert!(outer.ends_with(inner));
            let shown = screen.at(5 + 39 - (x + 8), 5 + y + 8);
            assert!(shown.ends_with(outer));
            let drawn = doc.sprite("stand").unwrap().key(x, y).is_some();
            assert_eq!(drawn, !inner.is_empty(), "{x},{y}");
        }
    }
    assert_eq!(doc.definition("town").unwrap().position.line, 17);
}

#[test]
fn tracing_changes_no_drawing() {
    let (plain, traced) = (ART.parse::<Document>().unwrap(), traced(ART));
    assert_eq!(plain.sprites(), traced.sprites());
    let known = plain.trace("town").unwrap();
    assert!(known.pixels.iter().all(|&p| p == 0));
}

struct Page {
    child: Child,
    port: u16,
    dir: PathBuf,
    file: String,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Page {
    fn start(name: &str) -> Page {
        let dir = std::env::temp_dir().join(format!("spritebox-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("art.spritebox");
        std::fs::write(&file, ART).unwrap();
        let file = file.to_str().unwrap().to_owned();
        let mut child = Command::new(env!("CARGO_BIN_EXE_spritebox"))
            .args(["live", &file, "--port", "0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let port = line.split("127.0.0.1:").nth(1).unwrap();
        let port = port.split('/').next().unwrap().parse().unwrap();
        Page {
            child,
            port,
            dir,
            file,
        }
    }

    fn ask(&self, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn get(&self, path: &str) -> String {
        let port = self.port;
        self.ask(&format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        ))
    }

    fn post(&self, path: &str, origin: &str, body: &str) -> String {
        let (port, length) = (self.port, body.len());
        self.ask(&format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin}\
             Content-Length: {length}\r\n\r\n{body}"
        ))
    }

    fn until(&self, path: &str, text: &str) -> String {
        let start = Instant::now();
        loop {
            let answer = self.get(path);
            if answer.contains(text) {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{answer}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn notes(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_spritebox"))
            .args(["notes", &self.file])
            .args(args)
            .output()
            .unwrap()
    }
}

#[test]
fn the_page_follows_the_file() {
    let page = Page::start("live");
    assert!(page.get("/").contains("<title>spritebox live"));
    let state = page.get("/state");
    assert!(
        state.contains("\"name\":\"hop\",\"kind\":\"animation\""),
        "{state}"
    );
    assert!(
        state.contains("\"name\":\"s\",\"kind\":\"screen\""),
        "{state}"
    );
    assert!(page.get("/image?name=hop.2").contains("PNG"));
    assert!(page.get("/trace?name=ball").contains("part low ellipse"));
    assert!(page.get("/image?name=none").starts_with("HTTP/1.1 404"));

    // A mistake leaves the last drawing there, and says where it is.
    std::fs::write(&page.file, ART.replace("part low", "prt low")).unwrap();
    let state = page.until("/state", "\"line\":6");
    assert!(state.contains("\"name\":\"hop\""), "{state}");
    assert!(page.get("/trace?name=ball").contains("part low ellipse"));
    std::fs::write(&page.file, ART.replace("ball", "bowl")).unwrap();
    page.until("/state", "\"name\":\"bowl\"");
}

#[test]
fn notes_go_from_the_page_to_the_command() {
    let page = Page::start("notes");
    let own = format!("Origin: http://127.0.0.1:{}\r\n", page.port);
    let none = page.notes(&[]);
    assert_eq!(String::from_utf8_lossy(&none.stdout), "No open notes\n");

    let body = "view=man.still&frame=man.still&x=6&y=8&level=1&text=Rounder%2C+please";
    assert!(page.post("/note", &own, body).starts_with("HTTP/1.1 200"));
    let out = page.notes(&["--wait"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.starts_with("#1 on man.still, pixel 6,8\n"), "{text}");
    let at = text.find(":6  part low ellipse").unwrap();
    assert!(at < text.find(":12  piece head ball").unwrap(), "{text}");
    assert!(text.contains("  > Rounder, please\n"), "{text}");

    assert!(
        page.notes(&["--done", "1", "--reply", "Now 3 wide"])
            .status
            .success()
    );
    assert_eq!(page.notes(&["--done", "7"]).status.code(), Some(1));
    let poll = page.get("/poll");
    assert!(
        poll.contains("\"done\":true") && poll.contains("Now 3 wide"),
        "{poll}"
    );
    assert!(
        page.post("/remove", &own, "id=1")
            .starts_with("HTTP/1.1 200")
    );
    assert!(page.get("/poll").contains("\"notes\":[]"));
}

#[test]
fn other_sites_are_refused() {
    let page = Page::start("sites");
    let port = page.port;
    let note = "view=s&text=Do+something+else";
    for origin in ["", "Origin: https://example.com\r\n", "Origin: null\r\n"] {
        let answer = page.post("/note", origin, note);
        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    }
    // A name of another site that leads to this computer.
    let answer = page.ask(&format!(
        "GET /state HTTP/1.1\r\nHost: example.com:{port}\r\n\r\n"
    ));
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    let own = format!("Origin: http://127.0.0.1:{port}\r\n");
    let long = format!("view=s&text={}", "a".repeat(20_000));
    assert!(page.post("/note", &own, &long).starts_with("HTTP/1.1 413"));
    assert!(page.get("/poll").contains("\"notes\":[]"));
}
