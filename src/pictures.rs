//! The commands that read pictures: `import` and `compare`; and `library`, which prints
//! the files that come with spritebox.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use spritebox::{
    Comparison, Document, Error, ErrorCode, Image, ImportOptions, Imported, Limits, Reference,
    import_image_with, png,
};

use crate::{EXIT_INVALID, EXIT_IO, base_dir, import_path, quote};

/// The words after a command: its file, and the value of each option.
struct Words {
    files: Vec<String>,
    values: Vec<(String, String)>,
    flags: Vec<String>,
}

fn words(args: &[String], values: &[&str], flags: &[&str]) -> Result<Words, String> {
    let mut found = Words {
        files: Vec::new(),
        values: Vec::new(),
        flags: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if values.contains(&arg.as_str()) {
            let value = args.next().ok_or(format!("{arg} needs a value"))?;
            if arg != "--sprite" && found.value(arg).is_some() {
                return Err(format!("{arg} may appear only once"));
            }
            found.values.push((arg.clone(), value.clone()));
        } else if flags.contains(&arg.as_str()) {
            found.flags.push(arg.clone());
        } else if arg.starts_with("--") {
            return Err(format!("unknown option `{arg}`"));
        } else {
            found.files.push(arg.clone());
        }
    }
    Ok(found)
}

impl Words {
    fn value(&self, key: &str) -> Option<&str> {
        let found = self.values.iter().find(|(k, _)| k == key);
        found.map(|(_, v)| v.as_str())
    }
    fn number(&self, key: &str, least: u32, most: u32) -> Result<Option<u32>, String> {
        let Some(text) = self.value(key) else {
            return Ok(None);
        };
        let n = text.parse().ok().filter(|n| (least..=most).contains(n));
        n.map(Some)
            .ok_or(format!("{key} must be {least}..={most}, not `{text}`"))
    }
    fn area(&self) -> Result<Option<[u32; 4]>, String> {
        let Some(text) = self.value("--area") else {
            return Ok(None);
        };
        let numbers: Option<Vec<u32>> = text.split(',').map(|n| n.parse().ok()).collect();
        let area = numbers.and_then(|n| n.try_into().ok());
        area.map(Some)
            .ok_or(format!("--area needs X,Y,W,H, not `{text}`"))
    }
    fn json(&self) -> bool {
        self.flags.iter().any(|f| f == "--json")
    }
}

/// Prints an error, and returns the status that goes with it.
fn fail(file: &str, error: &Error, json: bool) -> ExitCode {
    let at = error.file.as_deref().unwrap_or(file);
    let place = error
        .position
        .map_or(String::new(), |p| format!(":{}:{}", p.line, p.column));
    if json {
        println!(
            "{{\"version\":1,\"file\":{},\"ok\":false,\"diagnostics\":[{{\"code\":{},\"severity\":\"error\",\"message\":{}}}]}}",
            quote(file),
            quote(error.code.as_str()),
            quote(&error.message)
        );
    } else {
        eprintln!("{at}{place}: error[{}]: {}", error.code, error.message);
    }
    ExitCode::from(if error.code == ErrorCode::Io {
        EXIT_IO
    } else {
        EXIT_INVALID
    })
}

/// Reads a PNG, saying what to do with other pictures.
pub fn picture(path: &str) -> Result<Image, Error> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::new(ErrorCode::Io, format!("Cannot read {path}: {e}")))?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err(Error::new(
            ErrorCode::InvalidArgument,
            format!("{path} is not a PNG; save it as one first"),
        ));
    }
    png::decode(&bytes)
}

/// The part of a picture that `--area X,Y,W,H` says, or all of it.
fn area(image: Image, area: Option<[u32; 4]>) -> Result<Image, Error> {
    let Some([x, y, w, h]) = area else {
        return Ok(image);
    };
    let fits = |at: u32, size: u32, most: u32| size > 0 && at < most && size <= most - at;
    if !fits(x, w, image.width()) || !fits(y, h, image.height()) {
        return Err(Error::new(
            ErrorCode::InvalidArgument,
            format!(
                "The area reaches out of the picture, which is {}x{}",
                image.width(),
                image.height()
            ),
        ));
    }
    let mut part = Image::new(w, h)?;
    for py in 0..h {
        for px in 0..w {
            if let Some(c) = image.pixel(x + px, y + py) {
                part.set_pixel(px, py, c);
            }
        }
    }
    Ok(part)
}

fn hundredths(n: u32) -> String {
    let text = format!("{}.{:02}", n / 100, n % 100);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `spritebox import <art.png> --out <file.spritebox>`.
pub fn import(args: &[String]) -> Result<ExitCode, String> {
    let words = words(
        args,
        &[
            "--out", "--name", "--scale", "--cell", "--rows", "--colors", "--area",
        ],
        &["--keep-background", "--json"],
    )?;
    let [file] = &words.files[..] else {
        return Err("import needs one <art.png>".into());
    };
    let out = words.value("--out").ok_or("import needs --out <file>")?;
    let mut options = ImportOptions {
        scale: words.number("--scale", 1, 256)?,
        keep_background: words.flags.iter().any(|f| f == "--keep-background"),
        ..ImportOptions::default()
    };
    if let Some(n) = words.number("--colors", 2, 128)? {
        options.colors = n as usize;
    }
    if let Some(name) = words.value("--name") {
        options.name = name.to_owned();
    } else {
        // The file's, as far as a name can be.
        let stem = Path::new(file).file_stem().unwrap_or_default();
        let stem: String = stem
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let stem = stem.trim_matches('_').to_ascii_lowercase();
        if !stem.is_empty() {
            options.name = stem;
        }
    }
    if let Some(cell) = words.value("--cell") {
        let size = cell.split_once('x');
        let size = size.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
        options.cell = Some(size.ok_or(format!("--cell needs WxH, not `{cell}`"))?);
    }
    if let Some(rows) = words.value("--rows") {
        if options.cell.is_none() {
            return Err("--rows names the rows of a sheet; it needs --cell".into());
        }
        options.rows = rows.split(',').map(str::to_owned).collect();
    }
    let part = words.area()?;
    let done = || -> Result<Imported, Error> {
        let made = import_image_with(&area(picture(file)?, part)?, &options, &Limits::default())?;
        let path = PathBuf::from(out);
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        // Text may have been worked on since it was made: it is never written over.
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        let mut file = file.map_err(|e| {
            let why = if e.kind() == std::io::ErrorKind::AlreadyExists {
                "it exists already; give another name, or remove it".to_owned()
            } else {
                e.to_string()
            };
            Error::new(ErrorCode::Io, format!("Cannot write {out}: {why}"))
        })?;
        std::io::Write::write_all(&mut file, made.text.as_bytes())?;
        Ok(made)
    };
    let made = match done() {
        Ok(made) => made,
        Err(e) => return Ok(fail(file, &e, words.json())),
    };
    let (w, h) = (made.image.width(), made.image.height());
    if words.json() {
        let sprites: Vec<String> = made
            .sprites
            .iter()
            .map(|(n, [x, y, w, h])| {
                format!("{{\"name\":{},\"rect\":[{x},{y},{w},{h}]}}", quote(n))
            })
            .collect();
        let animations: Vec<String> = made.animations.iter().map(|n| quote(n)).collect();
        println!(
            "{{\"version\":1,\"file\":{},\"ok\":true,\"width\":{w},\"height\":{h},\"scale\":{},\"exact\":{},\"background\":{},\"sprites\":[{}],\"animations\":[{}],\"written\":[{}]}}",
            quote(file),
            hundredths(made.scale),
            made.exact,
            made.background
                .map_or("null".to_owned(), |c| quote(&c.to_string())),
            sprites.join(","),
            animations.join(","),
            quote(out)
        );
    } else {
        println!(
            "{file}: {w}x{h} pixels{}, {} sprites, {} animations{}",
            match made.scale {
                100 => String::new(),
                n => format!(", enlarged {} times", hundredths(n)),
            },
            made.sprites.len(),
            made.animations.len(),
            if made.exact {
                "; every pixel kept"
            } else {
                "; colors joined or pixels found again, so look at it beside the picture"
            }
        );
        if let Some(c) = made.background {
            println!("{file}: the {c} around the art is transparent now");
        }
        println!("wrote {out}");
    }
    Ok(ExitCode::SUCCESS)
}

/// Reads a file of text, and those it imports.
pub fn document(file: &str) -> Result<Document, Error> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| Error::new(ErrorCode::Io, format!("Cannot read {file}: {e}")))?;
    let base = base_dir(file);
    let mut loader = |name: &str| -> Result<String, Error> {
        let path = import_path(&base, name);
        std::fs::read_to_string(&path)
            .map_err(|e| Error::new(ErrorCode::Io, format!("{}: {e}", path.display())))
    };
    Document::parse_with_loader(&text, &Limits::default(), &mut loader)
}

/// `spritebox compare <file> <reference.png>`.
pub fn compare(args: &[String]) -> Result<ExitCode, String> {
    let words = words(
        args,
        &["--out", "--sprite", "--scale", "--area"],
        &["--json"],
    )?;
    let [file, reference] = &words.files[..] else {
        return Err("compare needs a <file> and a <reference.png>".into());
    };
    let scale = words.number("--scale", 1, 256)?;
    let names: Vec<String> = words
        .values
        .iter()
        .filter(|(k, _)| k == "--sprite")
        .map(|(_, v)| v.clone())
        .collect();
    let limits = Limits::default();
    let part = words.area()?;
    let done = || -> Result<(Reference, Comparison), Error> {
        let reference = Reference::new_with(&area(picture(reference)?, part)?, scale, &limits)?;
        let document = document(file)?;
        let found = document.compare(&names, &reference)?;
        if let Some(out) = words.value("--out") {
            let path = Path::new(out);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            png::write_file(path, &found.board)?;
        }
        Ok((reference, found))
    };
    let (read, found) = match done() {
        Ok(found) => found,
        Err(e) => return Ok(fail(file, &e, words.json())),
    };
    if words.json() {
        let all: Vec<String> = found
            .differences
            .iter()
            .map(|d| {
                format!(
                    "{{\"code\":{},\"art\":{},\"reference\":{},\"message\":{}}}",
                    quote(d.code),
                    d.art,
                    d.reference,
                    quote(&d.message)
                )
            })
            .collect();
        let written = words.value("--out").map_or(String::new(), quote);
        println!(
            "{{\"version\":1,\"file\":{},\"ok\":true,\"reference\":{},\"scale\":{},\"closeness\":{},\"differences\":[{}],\"written\":[{written}]}}",
            quote(file),
            quote(reference),
            hundredths(read.scale()),
            found.closeness,
            all.join(",")
        );
    } else {
        for d in &found.differences {
            println!("{file}: {}: {}", d.code, d.message);
        }
        println!(
            "{file}: {} of 100 near {reference} (read as {}x{} pixels), {} differences",
            found.closeness,
            read.image().width(),
            read.image().height(),
            found.differences.len()
        );
        if let Some(out) = words.value("--out") {
            println!("wrote {out}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `spritebox library [name]`.
pub fn library(args: &[String]) -> Result<ExitCode, String> {
    match args {
        [] => println!(
            "people     bodies, clothes and actions for `character`; `import spritebox:people`\n\
             villagers  people drawn pixel by pixel, from eight sides; `import spritebox:villagers`"
        ),
        [name] => {
            let text = spritebox::library(name).ok_or(format!("spritebox has no `{name}`"))?;
            print!("{text}");
        }
        _ => return Err("library takes one name".into()),
    }
    Ok(ExitCode::SUCCESS)
}
