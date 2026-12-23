//! Notes left on the live page for whoever draws: `spritebox notes`. They are kept
//! beside the art, in `FILE.notes`, one a line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// Notes kept in a file at most.
const MOST: usize = 500;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub done: bool,
    /// The sprite, animation or screen it is on.
    pub view: String,
    /// The frame and the pixel, when it is on one.
    pub spot: String,
    /// The lines that drew it: the one meant, then the rest of the way there.
    pub lines: String,
    pub text: String,
    pub reply: String,
}

/// Where the notes on `file` are kept.
pub fn path(file: &str) -> PathBuf {
    PathBuf::from(format!("{file}.notes"))
}

fn escape(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('\t', "\\t");
    text.replace('\r', "").replace('\n', "\\n")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            },
            _ => out.push(c),
        }
    }
    out
}

/// The notes in a file, or none when there is no such file.
pub fn read(path: &Path) -> std::io::Result<Vec<Note>> {
    let text = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let note = |line: &str| {
        let fields: Vec<String> = line.split('\t').map(unescape).collect();
        let [id, state, view, spot, lines, text, reply] = fields.try_into().ok()?;
        Some(Note {
            id: id.parse().ok()?,
            done: state == "done",
            view,
            spot,
            lines,
            text,
            reply,
        })
    };
    Ok(text.lines().filter_map(note).collect())
}

/// Changes the notes of a file, one program at a time.
pub fn change<T>(path: &Path, f: impl FnOnce(&mut Vec<Note>) -> T) -> std::io::Result<T> {
    let beside = |end: &str| PathBuf::from(format!("{}.{end}", path.display()));
    let lock = beside("lock");
    let mut tries = 0;
    while let Err(e) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)
    {
        if e.kind() != std::io::ErrorKind::AlreadyExists || tries >= 100 {
            return Err(e);
        }
        // Left by a program that stopped halfway.
        let age = std::fs::metadata(&lock).and_then(|m| m.modified());
        if age.is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(10))) {
            let _ = std::fs::remove_file(&lock);
        }
        tries += 1;
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = (|| {
        let mut notes = read(path)?;
        let value = f(&mut notes);
        let mut text = String::new();
        for n in &notes {
            let state = if n.done { "done" } else { "open" };
            let fields = [&n.view, &n.spot, &n.lines, &n.text, &n.reply].map(|t| escape(t));
            text += &format!("{}\t{state}\t{}\n", n.id, fields.join("\t"));
        }
        let new = beside("new");
        std::fs::write(&new, text)?;
        std::fs::rename(&new, path)?;
        Ok(value)
    })();
    let _ = std::fs::remove_file(&lock);
    result
}

/// Adds a note, and returns its number.
pub fn add(path: &Path, mut note: Note) -> std::io::Result<Option<u32>> {
    change(path, |notes| {
        if notes.len() >= MOST {
            return None;
        }
        note.id = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        notes.push(note.clone());
        Some(note.id)
    })
}

fn print(note: &Note) {
    let spot = if note.spot.is_empty() {
        String::new()
    } else {
        format!(", {}", note.spot)
    };
    println!("#{} on {}{spot}", note.id, note.view);
    for (i, line) in note.lines.lines().enumerate() {
        println!("  {} {line}", if i == 0 { "at" } else { "within" });
    }
    for line in note.text.lines() {
        println!("  > {line}");
    }
}

/// `spritebox notes`: its arguments after the command. The error is bad usage.
pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let (mut file, mut wait, mut done, mut reply) = (None, false, Vec::new(), None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--wait" => wait = true,
            "--done" => {
                let value = iter.next().ok_or("--done needs a note's number")?;
                let id = value.trim_start_matches('#').parse::<u32>();
                done.push(id.map_err(|_| format!("--done needs a number, not `{value}`"))?);
            }
            "--reply" => reply = Some(iter.next().ok_or("--reply needs a text")?.clone()),
            _ if arg.starts_with("--") => return Err(format!("unknown option `{arg}`")),
            _ if file.is_none() => file = Some(arg.clone()),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    let file = file.ok_or("missing <file>")?;
    if reply.is_some() && done.is_empty() {
        return Err("--reply goes with --done <n>".into());
    }
    if wait && !done.is_empty() {
        return Err("--wait and --done do not go together".into());
    }
    let path = path(&file);
    let fail = |e: std::io::Error| {
        eprintln!("spritebox: {}: {e}", path.display());
        Ok(ExitCode::from(super::EXIT_IO))
    };
    if !Path::new(&file).is_file() {
        eprintln!("spritebox: no file {file}");
        return Ok(ExitCode::from(super::EXIT_IO));
    }
    if !done.is_empty() {
        let missing = match read(&path) {
            Ok(notes) => done
                .iter()
                .find(|id| !notes.iter().any(|n| n.id == **id))
                .copied(),
            Err(e) => return fail(e),
        };
        if let Some(id) = missing {
            eprintln!("spritebox: there is no note #{id}");
            return Ok(ExitCode::from(super::EXIT_INVALID));
        }
        let changed = change(&path, |notes| {
            for note in notes.iter_mut().filter(|n| done.contains(&n.id)) {
                note.done = true;
                note.reply = reply.clone().unwrap_or_default();
            }
        });
        if let Err(e) = changed {
            return fail(e);
        }
        return Ok(ExitCode::SUCCESS);
    }
    loop {
        let notes = match read(&path) {
            Ok(notes) => notes,
            Err(e) => return fail(e),
        };
        let open: Vec<&Note> = notes.iter().filter(|n| !n.done).collect();
        if !open.is_empty() {
            open.into_iter().for_each(print);
            return Ok(ExitCode::SUCCESS);
        }
        if !wait {
            println!("No open notes");
            return Ok(ExitCode::SUCCESS);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_come_back_as_written() {
        let dir = std::env::temp_dir().join(format!("spritebox-notes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.notes");
        let note = Note {
            view: "town".into(),
            lines: "a:1  x\nb:2  y".into(),
            text: "tab\there, \\n is not a line\nbut this is".into(),
            ..Note::default()
        };
        assert_eq!(add(&path, note.clone()).unwrap(), Some(1));
        assert_eq!(add(&path, note.clone()).unwrap(), Some(2));
        let read = read(&path).unwrap();
        assert_eq!(read[1], Note { id: 2, ..note });
        std::fs::remove_dir_all(dir).unwrap();
    }
}
