//! The critique: bad art is noted, and the example game's art is not.

use spritebox::{Critique, Document, Error, ErrorCode, Limits, NoteCode, check};

const PALETTE: &str = "palette p
  .  transparent
  k  #14101c
  w  #ffffff
  a  #4a1530
  b  #8e2a43
  c  #d0564f
  d  #f7b07a
  ramp red abcd
";

fn critique(body: &str) -> Critique {
    let doc: Document = format!("{PALETTE}{body}").parse().unwrap();
    doc.critique()
}

fn codes(body: &str) -> Vec<NoteCode> {
    critique(body).notes.iter().map(|n| n.code).collect()
}

/// A 16x16 sprite inside an empty border, its keys chosen by place.
fn sprite(name: &str, key: impl Fn(i32, i32) -> char) -> String {
    let mut text = format!("sprite {name} 16x16\n");
    for y in 0..16 {
        text += "  ";
        for x in 0..16 {
            let edge = x == 0 || y == 0 || x == 15 || y == 15;
            text.push(if edge { '.' } else { key(x, y) });
        }
        text.push('\n');
    }
    text
}

fn from_left(x: i32, y: i32) -> char {
    ['d', 'c', 'b', 'a'][((x + y - 5).max(0) / 5).min(3) as usize]
}

#[test]
fn art_with_form_has_no_notes() {
    assert_eq!(codes(&sprite("s", from_left)), []);
}

#[test]
fn flat_noisy_and_tiny_art_is_noted() {
    assert!(codes(&sprite("s", |_, _| 'b')).contains(&NoteCode::Flat));
    let noise =
        |x: i32, y: i32| ['a', 'd', 'w', 'k', 'b', 'c'][((x * 7 + y * 11 + x * y) % 6) as usize];
    assert!(codes(&sprite("s", noise)).contains(&NoteCode::Noise));
    let dot = |x, y| if x == 7 && y == 7 { 'b' } else { '.' };
    assert!(codes(&sprite("s", dot)).contains(&NoteCode::Tiny));
}

#[test]
fn light_is_read_from_the_ramps() {
    let pillow = |x: i32, y: i32| {
        let far = (2 * x - 15).abs().max((2 * y - 15).abs());
        ['d', 'c', 'b', 'a'][(far / 4).min(3) as usize]
    };
    assert_eq!(codes(&sprite("s", pillow)), [NoteCode::Unlit]);
    let both = sprite("one", from_left) + &sprite("two", |x, y| from_left(15 - x, y));
    let found = critique(&both);
    assert_eq!(found.notes.len(), 1);
    assert_eq!(found.notes[0].code, NoteCode::LightAcross);
    assert_eq!(found.notes[0].subject, "two");
    assert_eq!(found.notes[0].position.unwrap().line, 27);
}

#[test]
fn two_lights_in_one_sprite_are_noted() {
    let halves = sprite("s", |x, y| {
        if x < 8 {
            from_left(2 * x, y)
        } else {
            from_left(2 * (15 - x), y)
        }
    });
    // The same ramp all along is one form; a gap makes two.
    let two = sprite("s", |x, y| match x {
        1..=6 => from_left(2 * x, y),
        9..=14 => from_left(2 * (15 - x), y),
        _ => '.',
    });
    assert!(!codes(&halves).contains(&NoteCode::LightWithin));
    // Bright at both outer edges: lit from the left, and from the right.
    assert_eq!(codes(&two), [NoteCode::LightWithin]);
}

#[test]
fn motion_is_judged_by_its_frames() {
    let s = sprite("s", from_left);
    let slide = codes(&format!("{s}animation a\n  s 8\n  s:offset(1,0) 8\n"));
    assert_eq!(slide, [NoteCode::Slides]);
    let still = codes(&format!("{s}animation a\n  s 8\n  s 8\n"));
    assert_eq!(still, [NoteCode::Still]);
    let low = sprite("t", |x, y| if y > 12 { '.' } else { from_left(x, y) });
    let ground = codes(&format!("{s}{low}animation a\n  s 8\n  t 8\n"));
    assert_eq!(ground, [NoteCode::Ground]);
}

fn load(name: &str) -> Document {
    let read = |name: &str| {
        std::fs::read_to_string(format!(
            "{}/examples/quest/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .map_err(|e| Error::new(ErrorCode::Io, format!("{name}: {e}")))
    };
    Document::parse_with_loader(&read(name).unwrap(), &Limits::default(), &mut |n| read(n)).unwrap()
}

#[test]
fn the_example_game_has_no_notes() {
    for file in ["knight", "monsters", "iso", "ui"] {
        let found = load(&format!("{file}.spritebox")).critique();
        assert_eq!(found.notes, [], "{file}");
    }
}

#[test]
fn feet_stay_on_the_ground() {
    let doc = load("knight.spritebox");
    let bottoms: Vec<u32> = doc
        .animation("knight_walk")
        .unwrap()
        .frames()
        .iter()
        .map(|f| {
            let image = doc.sprite(f.sprite()).unwrap().render();
            (0..image.height())
                .rev()
                .find(|&y| (0..image.width()).any(|x| image.pixel(x, y).unwrap().a > 0))
                .unwrap()
        })
        .collect();
    assert_eq!(bottoms.len(), 8);
    assert!(bottoms.iter().all(|&b| b == bottoms[0]), "{bottoms:?}");

    let rig = |options: &str| {
        let text = format!(
            "{PALETTE}sprite a 1x1\n  w\nrig r 4x4 {options}\n  piece x a pivot=0,0 at=1,1\n  pose p\n"
        );
        check(&text, &Limits::default())
            .iter()
            .map(|e| e.code)
            .collect::<Vec<_>>()
    };
    assert_eq!(rig("feet=x ground=4"), []);
    assert_eq!(rig("feet=x"), [ErrorCode::Syntax]);
    assert_eq!(rig("feet=y ground=4"), [ErrorCode::UnknownName]);
    assert_eq!(rig("feet=x ground=3.5"), [ErrorCode::InvalidArgument]);
}

#[test]
fn the_command_line_reports_notes() {
    let dir = std::env::temp_dir().join(format!("spritebox-critique-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("flat.spritebox");
    std::fs::write(&file, format!("{PALETTE}{}", sprite("s", |_, _| 'b'))).unwrap();
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_spritebox"))
            .args(args)
            .output()
            .unwrap()
    };
    let path = file.to_str().unwrap();
    let plain = run(&["critique", path]);
    assert!(plain.status.success());
    assert!(String::from_utf8_lossy(&plain.stdout).contains("fix[flat]"));
    let strict = run(&["critique", path, "--strict", "--json"]);
    assert_eq!(strict.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&strict.stdout).contains("\"code\":\"flat\""));
    assert!(!run(&["critique", path, "--allow", "flat"]).status.success());
    let guide = run(&["guide"]);
    assert!(String::from_utf8_lossy(&guide.stdout).contains("# Drawing with spritebox"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pieces_cut_by_the_canvas_are_noted() {
    let rig = |at: &str| {
        codes(&format!(
            "sprite a 2x6\n{}rig r 16x16\n  piece x a pivot=1,5 at={at}\n  pose p\n    x turn=20\n",
            "  ab\n".repeat(6)
        ))
    };
    assert!(rig("8,2").contains(&NoteCode::Cut));
    assert!(!rig("8,10").contains(&NoteCode::Cut));
}
