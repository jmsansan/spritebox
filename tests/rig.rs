//! Rigs, isometric solids and maps, sheets and GIFs, on the example game.

use spritebox::{Document, Error, ErrorCode, Limits, check};

const PALETTE: &str = "palette p
  .  transparent
  k  #14101c
  w  #ffffff
  ramp red abcde base=#b13e53
";

fn rows(doc: &Document, name: &str) -> Vec<String> {
    let s = doc.sprite(name).unwrap();
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

fn errors(body: &str) -> Vec<(usize, usize, ErrorCode)> {
    check(&format!("{PALETTE}{body}"), &Limits::default())
        .iter()
        .map(|e| (e.position.unwrap().line, e.position.unwrap().column, e.code))
        .collect()
}

const RIG: &str = "sprite arm 2x4
  ab
  ab
  ab
  cc
sprite hand 1x1
  w
rig r 9x9
  piece arm arm pivot=1,0 at=4,4
  piece hand hand pivot=0.5,0.5 at=4.5,8.5 on=arm
  pose rest
  pose out
    arm turn=-90
  pose half from=rest to=out at=50
  pose bare from=rest
    hand hide=yes
    all move=1,0
animation wave
  r.rest 6
  r.out:flip_x 9
";

#[test]
fn pieces_turn_around_their_pivots_and_carry_others() {
    let doc: Document = format!("{PALETTE}{RIG}").parse().unwrap();
    assert_eq!(
        rows(&doc, "r.rest")[4..],
        [
            "...ab....",
            "...ab....",
            "...ab....",
            "...cc....",
            "....w...."
        ]
    );
    // A quarter turn is exact, and the hand goes with the arm.
    let out = rows(&doc, "r.out");
    assert_eq!(out[3], "....bbbcw");
    assert_eq!(out[4], "....aaac.");
    assert_eq!(rows(&doc, "r.bare")[4], "....ab...");
    assert!(!rows(&doc, "r.bare").concat().contains('w'));
    // In between, the arm points down to the right, in the same keys.
    let half = rows(&doc, "r.half").concat();
    assert!(half.contains('c') && half.chars().all(|c| "abcw.".contains(c)));
}

#[test]
fn rig_errors() {
    let found = errors(
        "sprite a 1x1
  w
rig r 4x4
  piece x a pivot=0,0 at=1,1 on=y
  piece y a pivot=0,0 at=1,1 on=x
  pose p
rig s 4x4
  piece x a pivot=0,0 at=1,1
  pose p
    z turn=5
",
    );
    assert_eq!(
        found,
        [(9, 9, ErrorCode::Cycle), (15, 5, ErrorCode::UnknownName)]
    );
}

#[test]
fn iso_tiles_meet_without_gaps() {
    let doc: Document = format!(
        "{PALETTE}iso b 16x12 origin=8,0
  box b at=0,0,-4 size=8x8x4 ramp=red
isomap m tile=16x8
  legend
    b b@0,4
  map
    bbb
    bbb
    bbb
"
    )
    .parse()
    .unwrap();
    let b = rows(&doc, "b");
    assert_eq!(b[0].matches('.').count(), 14);
    assert_eq!(b[3].matches('.').count(), 2);
    // Inside every row, once drawn, the map has no holes.
    for row in rows(&doc, "m") {
        assert!(!row.trim_matches('.').contains('.'), "{row}");
    }
}

#[test]
fn iso_errors() {
    let found = errors(
        "iso b 8x8 origin=4,0
  box b at=0,0 size=4x4x4 ramp=red
  cone c at=0,0,0
  box d at=0,0,0 size=4x4x4
isomap m tile=16x8
  legend
    b nope
  map
    b
",
    );
    assert_eq!(
        found.iter().map(|e| (e.0, e.2)).collect::<Vec<_>>(),
        [
            (7, ErrorCode::Syntax),
            (8, ErrorCode::Syntax),
            (9, ErrorCode::Syntax),
            (12, ErrorCode::UnknownName)
        ]
    );
}

#[test]
fn sheets_have_equal_cells_and_aseprite_json() {
    let doc: Document = format!("{PALETTE}{RIG}").parse().unwrap();
    let sheet = doc.sheet(&[], &Limits::default()).unwrap();
    assert_eq!(sheet.cell, (9, 9));
    assert_eq!((sheet.image.width(), sheet.image.height()), (18, 9));
    // The second frame is stored flipped.
    let flipped = doc.sprite("r.out").unwrap().flip_x().render();
    for y in 0..9 {
        for x in 0..9 {
            assert_eq!(sheet.image.pixel(9 + x, y), flipped.pixel(x, y));
        }
    }
    let json = sheet.to_json("r.png");
    assert!(json.contains("\"duration\":100") && json.contains("\"duration\":150"));
    assert!(json.contains("{\"name\":\"wave\",\"from\":0,\"to\":1,"));
    let missing = doc.sheet(&["nope".into()], &Limits::default());
    assert_eq!(missing.unwrap_err().code, ErrorCode::UnknownName);
}

/// Decodes the frames of a GIF made by the crate: the color indices of each.
fn gif_frames(gif: &[u8]) -> Vec<Vec<u8>> {
    let word = |i: usize| gif[i] as usize | (gif[i + 1] as usize) << 8;
    let mut i = 13 + 3 * (2usize << (gif[10] & 7));
    let mut frames = Vec::new();
    loop {
        match gif[i] {
            0x21 => {
                i += 2;
                while gif[i] != 0 {
                    i += gif[i] as usize + 1;
                }
                i += 1;
            }
            0x2c => {
                let size = word(i + 5) * word(i + 7);
                let least = gif[i + 10] as u32;
                i += 11;
                let mut data: Vec<u8> = Vec::new();
                while gif[i] != 0 {
                    data.extend(&gif[i + 1..=i + gif[i] as usize]);
                    i += gif[i] as usize + 1;
                }
                i += 1;
                let (clear, end) = (1usize << least, (1usize << least) + 1);
                let fresh = || -> Vec<Vec<u8>> {
                    (0..end + 1)
                        .map(|c| if c < clear { vec![c as u8] } else { Vec::new() })
                        .collect()
                };
                let (mut table, mut width, mut bit) = (fresh(), least + 1, 0usize);
                let (mut out, mut last): (Vec<u8>, Option<usize>) = (Vec::new(), None);
                loop {
                    let code = (0..width as usize).fold(0usize, |c, b| {
                        c | ((data[(bit + b) / 8] >> ((bit + b) % 8)) as usize & 1) << b
                    });
                    bit += width as usize;
                    if code == clear {
                        (table, width, last) = (fresh(), least + 1, None);
                        continue;
                    }
                    if code == end {
                        break;
                    }
                    let entry = match last {
                        Some(l) if code == table.len() => {
                            let mut e = table[l].clone();
                            e.push(table[l][0]);
                            e
                        }
                        _ => table[code].clone(),
                    };
                    if let Some(l) = last {
                        if table.len() < 4096 {
                            let mut e = table[l].clone();
                            e.push(entry[0]);
                            table.push(e);
                            if table.len() == 1 << width && width < 12 {
                                width += 1;
                            }
                        }
                    }
                    out.extend(&entry);
                    last = Some(code);
                }
                assert_eq!(out.len(), size);
                frames.push(out);
            }
            0x3b => return frames,
            other => panic!("unexpected block {other:#x}"),
        }
    }
}

fn load(name: &str) -> spritebox::Result<Document> {
    let read = |name: &str| {
        std::fs::read_to_string(format!(
            "{}/examples/quest/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .map_err(|e| Error::new(ErrorCode::Io, format!("{name}: {e}")))
    };
    Document::parse_with_loader(&read(name)?, &Limits::default(), &mut |n| read(n))
}

#[test]
fn gifs_decode_to_the_same_pixels() {
    let doc = load("knight.spritebox").unwrap();
    // Large enough to fill the code table and start it again.
    let gif = doc.gif("knight_attack", 5, &Limits::default()).unwrap();
    let frames = gif_frames(&gif);
    let animation = doc.animation("knight_attack").unwrap();
    assert_eq!(frames.len(), animation.frames().len());
    for (pixels, frame) in frames.iter().zip(animation.frames()) {
        let image = doc.sprite(frame.sprite()).unwrap().render();
        let width = image.width() as usize * 5;
        for (i, &c) in pixels.iter().enumerate() {
            let (x, y) = (i % width / 5, i / width / 5);
            let want = image.pixel(x as u32, y as u32).unwrap();
            if c == 0 {
                assert_eq!(want.a, 0);
            } else {
                let at = 13 + c as usize * 3;
                assert_eq!(gif[at..at + 3], [want.r, want.g, want.b]);
            }
        }
    }
}

#[test]
fn the_example_game_builds() {
    let doc = load("ui.spritebox").unwrap();
    for screen in ["hud", "inventory", "title"] {
        assert!(doc.screen(screen).is_some(), "{screen}");
    }
    for animation in ["knight_walk", "slime_hop", "bat_fly", "walk_ne"] {
        assert!(doc.animation(animation).is_some(), "{animation}");
    }
}

#[test]
fn a_gif_of_wide_and_tall_frames_is_within_the_limits() {
    let text = "palette p\n  . transparent\n  a #ffffff\n\
                sprite wide 4x1 palette=p\n  aaaa\n\
                sprite tall 1x4 palette=p\n  a\n  a\n  a\n  a\n\
                animation both\n  wide 6\n  tall 6\n";
    let doc = Document::parse(text).unwrap();
    let limits = |max_image_pixels| Limits {
        max_image_pixels,
        ..Limits::default()
    };
    // Each frame has 16 pixels at this scale, and what holds both has 64.
    assert!(doc.gif("both", 2, &limits(64)).is_ok());
    let error = doc.gif("both", 2, &limits(63)).unwrap_err();
    assert_eq!(error.code, ErrorCode::LimitExceeded);
}
