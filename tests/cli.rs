//! The command-line tool: exit statuses, diagnostics and written files.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn spritebox(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spritebox"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A fresh directory for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("spritebox-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.display().to_string()
}

const COIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/coin.spritebox");
const BAD: &str = "palette p\n  k #000\nsprite s 2x1 palette=p\n  kx\n";

#[test]
fn background_selection_camera_modes_and_no_partial_writes() {
    let dir = temp_dir("backgrounds");
    let input = write(
        &dir,
        "scene.spritebox",
        include_str!("fixtures/backgrounds/scene.spritebox"),
    );
    for mode in ["both", "flat", "layers", "none"] {
        let out = dir.join(mode);
        let rendered = spritebox(&[
            "render",
            &input,
            "--out",
            out.to_str().unwrap(),
            "--background",
            "scene",
            "--camera",
            "-3,1",
            "--background-mode",
            mode,
            "--theme",
            "all",
        ]);
        assert_eq!(rendered.status.code(), Some(0), "{}", stderr(&rendered));
        assert_eq!(
            out.join("background-0000.png").exists(),
            matches!(mode, "both" | "flat")
        );
        assert_eq!(
            out.join("background-0000-layer-0000.png").exists(),
            matches!(mode, "both" | "layers")
        );
        assert!(out.join("atlas.png").exists());
        assert!(out.join("preview.png").exists());
        let json = std::fs::read_to_string(out.join("spritebox.json")).unwrap();
        if mode != "none" {
            assert!(json.contains("\"camera\": [-3, 1]") || mode == "layers");
        }
    }
    let bad = dir.join("not-created");
    for arguments in [
        vec!["--background", "missing"],
        vec!["--background", "scene", "--background", "scene"],
        vec!["--camera", "x,0"],
        vec!["--background-mode", "bad"],
    ] {
        let mut args = vec!["render", &input, "--out", bad.to_str().unwrap()];
        args.extend(arguments);
        let failed = spritebox(&args);
        assert!(!failed.status.success());
        assert!(!bad.exists());
    }
    assert_eq!(
        spritebox(&["check", &input, "--camera", "0,0"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        spritebox(&["lint", &input, "--background-mode", "both"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn check_valid_file() {
    let out = spritebox(&["check", COIN]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).ends_with(": ok\n"), "{}", stdout(&out));
    let out = spritebox(&["check", COIN, "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let json = stdout(&out);
    assert!(json.starts_with("{\"version\":1,\"file\":"), "{json}");
    assert!(
        json.contains("\"ok\":true,\"diagnostics\":[],\"written\":[]}"),
        "{json}"
    );
}

#[test]
fn check_invalid_file() {
    let dir = temp_dir("invalid");
    let file = write(&dir, "bad.spritebox", BAD);
    let out = spritebox(&["check", &file]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        text.contains(&format!(
            "{file}:2:5: error[invalid_argument]: Color `#000`"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("{file}:4:4: error[unknown_name]: Key `x`")),
        "{text}"
    );
    assert!(text.ends_with(": 2 errors\n"), "{text}");

    let out = spritebox(&["check", "--json", &file]);
    assert_eq!(out.status.code(), Some(1));
    let json = stdout(&out);
    assert!(json.contains("\"ok\":false"), "{json}");
    assert!(json.contains(
        "{\"code\":\"invalid_argument\",\"severity\":\"error\",\"line\":2,\"column\":5,\"message\":\"Color `#000` must be `#rrggbb`, `#rrggbbaa` or `transparent`\"}"
    ), "{json}");
    assert!(
        json.contains("{\"code\":\"unknown_name\",\"severity\":\"error\",\"line\":4,\"column\":4,"),
        "{json}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_reads_standard_input_and_rejects_bad_utf8() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_spritebox"))
        .args(["check", "-", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"palette p\n  k #000000\n  \xff #000000\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let json = stdout(&out);
    assert!(json.contains("\"file\":\"<stdin>\""), "{json}");
    assert!(json.contains("{\"code\":\"syntax\",\"severity\":\"error\",\"line\":3,\"column\":3,\"message\":\"The text is not valid UTF-8\"}"), "{json}");
}

#[test]
fn render_writes_files() {
    let dir = temp_dir("render");
    let out = spritebox(&[
        "render",
        COIN,
        "--out",
        dir.to_str().unwrap(),
        "--scale",
        "2",
        "--padding",
        "2",
        "--no-extrude",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let json = stdout(&out);
    for name in ["atlas.png", "spritebox.json", "preview.png"] {
        assert!(
            json.contains(&format!("{:?}", dir.join(name).display().to_string())),
            "{json}"
        );
    }
    let doc = spritebox::Document::parse(&std::fs::read_to_string(COIN).unwrap()).unwrap();
    let options = spritebox::ExportOptions {
        backgrounds: Default::default(),
        atlas: spritebox::AtlasOptions {
            padding: 2,
            extrude: false,
            ..Default::default()
        },
    };
    let export = doc.export(&options).unwrap();
    assert_eq!(
        spritebox::png::read_file(dir.join("atlas.png")).unwrap(),
        export.atlas.image
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("spritebox.json")).unwrap(),
        export.to_json()
    );
    let preview = doc
        .preview(&spritebox::PreviewOptions {
            scale: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        spritebox::png::read_file(dir.join("preview.png")).unwrap(),
        preview
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn render_writes_tilesets() {
    let dir = temp_dir("render-tiles");
    let tiles = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/tiles.spritebox");
    let out = spritebox(&["render", tiles, "--out", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = spritebox::Document::parse(&std::fs::read_to_string(tiles).unwrap()).unwrap();
    let export = doc.export(&spritebox::ExportOptions::default()).unwrap();
    assert_eq!(
        spritebox::png::read_file(dir.join("tileset-ground.png")).unwrap(),
        export.tilesets[0].image
    );
    let text = stdout(&out);
    let written: Vec<&str> = text
        .lines()
        .map(|l| l.rsplit(['/', '\\']).next().unwrap())
        .collect();
    assert_eq!(
        written,
        [
            "atlas.png",
            "tileset-ground.png",
            "spritebox.json",
            "preview.png"
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn font_writes_truetype() {
    let dir = temp_dir("font");
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/font.spritebox");
    let path = dir.join("nested/hud.ttf");
    let out = spritebox(&[
        "font",
        font,
        "--out",
        path.to_str().unwrap(),
        "--family",
        "HUD Pixel",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let doc = spritebox::Document::parse(&std::fs::read_to_string(font).unwrap()).unwrap();
    let expected = doc
        .font("hud")
        .unwrap()
        .to_ttf(&spritebox::TtfOptions {
            family: Some("HUD Pixel".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert!(stdout(&out).contains("hud.ttf"));

    // Several fonts need --font; an unknown font is bad usage too.
    let two = write(&dir, "two.spritebox", "font a height=1\nfont b height=1\n");
    let ttf = dir.join("x.ttf");
    let out = spritebox(&["font", &two, "--out", ttf.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stdout(&out).contains("choose one with --font"),
        "{}",
        stdout(&out)
    );
    let out = spritebox(&["font", &two, "--out", ttf.to_str().unwrap(), "--font", "c"]);
    assert_eq!(out.status.code(), Some(2));
    let out = spritebox(&["font", &two, "--out", ttf.to_str().unwrap(), "--font", "b"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(ttf.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn imports_are_read_from_disk_relative_to_the_file() {
    let dir = temp_dir("imports");
    std::fs::create_dir_all(dir.join("art/shared")).unwrap();
    write(
        &dir,
        "art/shared/palettes.spritebox",
        "palette p\n  k #000000\n  x #00\n",
    );
    let main = write(
        &dir,
        "art/main.spritebox",
        "import shared/palettes.spritebox\nsprite s 1x1\n  k\n",
    );
    let out = spritebox(&["check", &main]);
    assert_eq!(out.status.code(), Some(1));
    let expected = dir.join("art").join("shared").join("palettes.spritebox");
    let text = stderr(&out);
    assert!(
        text.contains(&format!(
            "{}:3:5: error[invalid_argument]",
            expected.display()
        )),
        "{text}"
    );
    let out = spritebox(&["check", &main, "--json"]);
    assert!(
        stdout(&out).contains(&format!("\"file\":{:?}", expected.display().to_string())),
        "{}",
        stdout(&out)
    );
    write(
        &dir,
        "art/shared/palettes.spritebox",
        "palette p\n  k #000000\n",
    );
    let out = spritebox(&["render", &main, "--out", dir.join("out").to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn render_does_not_write_invalid_files() {
    let dir = temp_dir("render-invalid");
    let file = write(&dir, "bad.spritebox", BAD);
    let out_dir = dir.join("out");
    let out = spritebox(&["render", &file, "--out", out_dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!out_dir.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn usage_and_io_errors() {
    for args in [
        &[][..],
        &["draw", COIN],
        &["check"],
        &["check", COIN, "--frobnicate"],
        &["check", COIN, COIN],
        &["render", COIN],
        &["render", COIN, "--out"],
        &["render", COIN, "--out", "x", "--scale", "0"],
        &["check", COIN, "--out", "x"],
        &["check", COIN, "--no-extrude"],
        &["render", COIN, "--out", "x", "--max-side", "0"],
        &["font", COIN],
        &["render", COIN, "--out", "x", "--font", "hud"],
        &["render", COIN, "--out", "x", "--padding", "65"],
        &["lint", COIN, "--allow", "nope"],
        &["lint", COIN, "--deny"],
        &["lint", COIN, "--out", "x"],
        &["check", COIN, "--strict"],
        &["check", COIN, "--lint"],
        &["lint", COIN, "--lint"],
        &["render", COIN, "--out", "x", "--allow", "unused_key"],
    ] {
        let out = spritebox(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains("Usage:"), "{args:?}");
    }
    let out = spritebox(&["check", "/no/such/file.spritebox", "--json"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(stdout(&out).contains("\"code\":\"io\""), "{}", stdout(&out));

    let out = spritebox(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("spritebox check <file>"));
    let out = spritebox(&["--version"]);
    assert_eq!(
        stdout(&out),
        format!("spritebox {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn lint_reports_warnings() {
    let dir = temp_dir("lint");
    let file = dir.join("noisy.spritebox");
    std::fs::write(
        &file,
        "palette p\n  g #3a7d44\n  h #468a50\n  k #000000\n\
         sprite leaf 3x3 palette=p\n  ggg\n  ghg\n  ggg\n",
    )
    .unwrap();
    let file = file.to_str().unwrap();

    // Warnings alone succeed.
    let out = spritebox(&["lint", file]);
    assert_eq!(out.status.code(), Some(0));
    let text = stderr(&out);
    assert!(
        text.contains(&format!(
            "{file}:4:3: warning[unused_key]: Nothing uses key `k` of palette `p`"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("{file}:7:4: warning[orphan_pixel]: A lone pixel")),
        "{text}"
    );
    assert!(text.ends_with(": 2 warnings\n"), "{text}");

    // --strict fails on any warning, --deny on its codes; --allow drops a code.
    assert_eq!(
        spritebox(&["lint", file, "--strict"]).status.code(),
        Some(1)
    );
    assert_eq!(
        spritebox(&["lint", file, "--deny", "orphan_pixel"])
            .status
            .code(),
        Some(1)
    );
    let out = spritebox(&[
        "lint",
        file,
        "--allow",
        "orphan_pixel",
        "--deny",
        "orphan_pixel",
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stderr(&out).ends_with(": 1 warning\n"), "{}", stderr(&out));

    let out = spritebox(&["lint", file, "--json", "--strict"]);
    assert_eq!(out.status.code(), Some(1));
    let json = stdout(&out);
    assert!(json.contains("\"ok\":false"), "{json}");
    assert!(
        json.contains("{\"code\":\"unused_key\",\"severity\":\"warning\",\"line\":4,\"column\":3,"),
        "{json}"
    );

    // A clean file, and a file with errors, which are not linted.
    let out = spritebox(&["lint", COIN, "--strict"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).ends_with(": ok\n"), "{}", stdout(&out));
    let bad = dir.join("bad.spritebox");
    std::fs::write(&bad, "palette p\n  g #3a7d4\n").unwrap();
    let out = spritebox(&["lint", bad.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("error[invalid_argument]"),
        "{}",
        stderr(&out)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lint_fails_on_warnings_past_the_limit() {
    // 1250 unused keys, then noise that comes after the first 1000 warnings.
    let dir = temp_dir("lint-limit");
    let mut text = String::new();
    let mut key = 0x100u32;
    for p in 0..5 {
        text.push_str(&format!("palette p{p}\n"));
        for _ in 0..250 {
            let k = char::from_u32(key).unwrap();
            text.push_str(&format!("  {k} #000000\n"));
            key += 1;
        }
    }
    text.push_str(
        "palette q\n  g #3a7d44\n  h #468a50\nsprite leaf 3x3 palette=q\n  ggg\n  ghg\n  ggg\n",
    );
    let file = dir.join("many.spritebox");
    std::fs::write(&file, text).unwrap();
    let file = file.to_str().unwrap();

    let out = spritebox(&["lint", file, "--deny", "orphan_pixel"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        !text.contains("orphan_pixel"),
        "the noise is past the limit"
    );
    assert!(
        text.ends_with(": 1251 warnings, of which the first 1000 are shown\n"),
        "{}",
        text.lines().last().unwrap_or_default()
    );
    let out = spritebox(&["lint", file, "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("],\"omitted\":251,\"written\":[]}"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn render_marks_lint_on_the_preview() {
    let dir = temp_dir("render-lint");
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/lint.spritebox");
    let (plain, marked) = (dir.join("plain"), dir.join("marked"));
    let out = spritebox(&["render", example, "--out", plain.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = spritebox(&[
        "render",
        example,
        "--out",
        marked.to_str().unwrap(),
        "--lint",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let plain = spritebox::png::read_file(plain.join("preview.png")).unwrap();
    let marked = spritebox::png::read_file(marked.join("preview.png")).unwrap();
    assert!(marked.height() > plain.height());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ui_themes_and_screen_rendering() {
    let dir = temp_dir("ui");
    let file = write(
        &dir,
        "ui.spritebox",
        "palette p\n  w #ffffff\nsprite dot 1x1\n  w\ntheme dark of p\n  w #000000\nscreen view 1x1\n  dot at 0,0\n",
    );
    let directory = dir.join("all");
    let output = spritebox(&[
        "render",
        &file,
        "--out",
        directory.to_str().unwrap(),
        "--theme",
        "all",
        "--preview",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(directory.join("atlas-dark.png").is_file());
    assert!(
        std::fs::read_to_string(directory.join("spritebox.json"))
            .unwrap()
            .contains("atlas-dark.png")
    );
    let target = dir.join("view.png");
    let output = spritebox(&[
        "render",
        &file,
        "--screen",
        "view",
        "--theme",
        "dark",
        "--scale",
        "3",
        "--out",
        target.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let image = spritebox::png::read_file(&target).unwrap();
    assert_eq!((image.width(), image.height()), (3, 3));
    assert_eq!(image.pixel(0, 0), Some(spritebox::Color::BLACK));
    let output = spritebox(&[
        "render",
        &file,
        "--screen",
        "view",
        "--out",
        target.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(spritebox::png::read_file(&target).unwrap().width(), 1);
    let missing = dir.join("missing.png");
    let output = spritebox(&[
        "render",
        &file,
        "--screen",
        "absent",
        "--out",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!missing.exists());
    let output = spritebox(&[
        "render",
        &file,
        "--theme",
        "absent",
        "--out",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!missing.exists());
    let output = spritebox(&[
        "render",
        &file,
        "--screen",
        "view",
        "--theme",
        "all",
        "--out",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn background_scale_writes_enlarged_copies_and_keeps_native_files() {
    let dir = temp_dir("background-scale");
    let input = write(
        &dir,
        "scene.spritebox",
        include_str!("fixtures/backgrounds/scene.spritebox"),
    );
    let render = |name: &str, extra: &[&str]| {
        let out = dir.join(name);
        let mut args = vec!["render", &input, "--out", out.to_str().unwrap()];
        args.extend(["--theme", "all", "--camera", "2,0"]);
        args.extend(extra);
        let rendered = spritebox(&args);
        assert_eq!(rendered.status.code(), Some(0), "{}", stderr(&rendered));
        out
    };
    let native = render("native", &[]);
    let scaled = render("scaled", &["--background-scale", "3"]);
    let natives: Vec<String> = std::fs::read_dir(&native)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let mut enlarged = 0;
    for name in &natives {
        // Native files, and the metadata, are byte-identical with and without the flag.
        assert_eq!(
            std::fs::read(native.join(name)).unwrap(),
            std::fs::read(scaled.join(name)).unwrap(),
            "{name}"
        );
        let Some(stem) = name
            .strip_suffix(".png")
            .filter(|s| s.starts_with("background-"))
        else {
            continue;
        };
        let small = spritebox::png::decode(&std::fs::read(native.join(name)).unwrap()).unwrap();
        let big_name = format!("{stem}@3x.png");
        let big = spritebox::png::decode(&std::fs::read(scaled.join(&big_name)).unwrap())
            .unwrap_or_else(|e| panic!("{big_name}: {e}"));
        assert_eq!(
            (big.width(), big.height()),
            (small.width() * 3, small.height() * 3)
        );
        // Every enlarged block equals its native pixel.
        for y in 0..big.height() {
            for x in 0..big.width() {
                assert_eq!(
                    big.pixel(x, y),
                    small.pixel(x / 3, y / 3),
                    "{big_name} {x},{y}"
                );
            }
        }
        enlarged += 1;
    }
    // A flat image and two layers, for the base colors and one theme.
    assert_eq!(enlarged, 6, "{natives:?}");
    let count = std::fs::read_dir(&scaled).unwrap().count();
    assert_eq!(count, natives.len() + enlarged);
    let json = std::fs::read_to_string(scaled.join("spritebox.json")).unwrap();
    assert!(!json.contains("@3x"), "{json}");

    let bad = dir.join("not-created");
    for arguments in [
        vec!["--background-scale", "1"],
        vec!["--background-scale", "9"],
        vec!["--background-scale", "x"],
        vec!["--background-scale", "2", "--background-scale", "2"],
    ] {
        let mut args = vec!["render", &input, "--out", bad.to_str().unwrap()];
        args.extend(arguments.iter().copied());
        let failed = spritebox(&args);
        assert_eq!(failed.status.code(), Some(2), "{arguments:?}");
        assert!(!bad.exists());
    }
    let screen_out = dir.join("hud.png");
    let screen = spritebox(&[
        "render",
        &input,
        "--screen",
        "hud",
        "--out",
        screen_out.to_str().unwrap(),
        "--background-scale",
        "2",
    ]);
    assert_eq!(screen.status.code(), Some(2));
    // Image limits are checked before anything is written.
    let huge = write(
        &dir,
        "huge.spritebox",
        "palette p\n  a #000000\nsurface s 4000x8\n  rect r at=0,0 size=4000x8 key=a\n\
         background b 4000x8\n  layer l 4000x8\n    place surface s at=0,0\n",
    );
    let huge_out = dir.join("huge");
    let failed = spritebox(&[
        "render",
        &huge,
        "--out",
        huge_out.to_str().unwrap(),
        "--background-scale",
        "3",
    ]);
    assert_eq!(failed.status.code(), Some(1), "{}", stderr(&failed));
    assert!(
        stderr(&failed).contains("enlarged 3 times"),
        "{}",
        stderr(&failed)
    );
    assert!(!huge_out.exists());
}

#[test]
fn a_file_with_much_art_is_exported_with_a_smaller_preview() {
    let dir = temp_dir("much-art");
    let sprites: String = (0..24)
        .map(|i| {
            format!("figure f{i} 500x500 palette=p outline=none\n  part a rect at=0,0 size={}x500 key=k shadow=no\n", 400 + i)
        })
        .collect();
    let text = format!("palette p\n  k #000000\n{sprites}");
    let input = write(&dir, "much.spritebox", &text);
    let out = dir.join("out");
    let out = out.to_str().unwrap();
    let args = ["render", &input, "--out", out, "--max-side", "4096"];
    let rendered = spritebox(&args);
    assert!(rendered.status.success(), "{}", stderr(&rendered));
    assert!(dir.join("out/atlas.png").exists());
    // Asked for at a scale that no sheet holds, it is still an error.
    let mut args = args.to_vec();
    args.extend(["--scale", "8"]);
    let rendered = spritebox(&args);
    assert!(!rendered.status.success());
    assert!(stderr(&rendered).contains("limit_exceeded"));
}

#[test]
fn pictures_are_imported_and_compared() {
    let dir = temp_dir("pictures");
    let at = |name: &str| dir.join(name).display().to_string();
    let look = spritebox(&["render", COIN, "--out", &at("coin")]);
    assert!(look.status.success(), "{}", stderr(&look));
    let (atlas, made) = (at("coin/atlas.png"), at("new/coin.spritebox"));
    let done = spritebox(&["import", &atlas, "--out", &made, "--json"]);
    assert!(done.status.success(), "{}", stderr(&done));
    assert!(
        stdout(&done).contains("\"exact\":true"),
        "{}",
        stdout(&done)
    );
    assert!(spritebox(&["check", &made]).status.success());
    // Work on the text is not lost.
    std::fs::write(&made, "; mine\n").unwrap();
    let again = spritebox(&["import", &atlas, "--out", &made]);
    assert_eq!(again.status.code(), Some(3));
    assert!(stderr(&again).contains("exists already"));
    assert_eq!(std::fs::read_to_string(&made).unwrap(), "; mine\n");

    let board = at("board.png");
    let done = spritebox(&["compare", COIN, &atlas, "--out", &board, "--json"]);
    assert!(done.status.success(), "{}", stderr(&done));
    assert!(stdout(&done).contains("\"closeness\":"));
    assert!(spritebox::png::decode(&std::fs::read(&board).unwrap()).is_ok());
    let like = spritebox(&["critique", COIN, "--reference", &atlas]);
    assert!(like.status.success(), "{}", stderr(&like));

    let code = |args: &[&str]| spritebox(args).status.code();
    let out = at("x.spritebox");
    assert_eq!(code(&["import", &atlas]), Some(2));
    assert_eq!(code(&["import", COIN, "--out", &out]), Some(1));
    assert_eq!(code(&["import", &at("none.png"), "--out", &out]), Some(3));
    assert_eq!(
        code(&["import", &atlas, "--out", &out, "--rows", "a"]),
        Some(2)
    );
    assert_eq!(
        code(&["import", &atlas, "--out", &out, "--area", "0,0,9999,1"]),
        Some(1)
    );
    assert_eq!(
        code(&["import", &atlas, "--out", &out, "--cell", "x"]),
        Some(2)
    );
    assert!(!Path::new(&out).exists());
    assert_eq!(code(&["compare", COIN]), Some(2));
    assert_eq!(code(&["check", COIN, "--reference", &atlas]), Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_library_is_printed() {
    let people = spritebox(&["library", "people"]);
    assert!(people.status.success() && stdout(&people).contains("\nbody adult"));
    assert!(spritebox(&["library"]).status.success());
    assert!(!spritebox(&["library", "aliens"]).status.success());
}
