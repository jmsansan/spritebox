//! Isometric things for games: footprints, four sides, order by depth and metadata.

use spritebox::{Document, ErrorCode, ExportOptions, Facing, Limits, Sprite, check};

const PALETTE: &str = "palette p
  .  transparent
  k  #14101c
  w  #ffffff
  ramp red abcd base=#b13e53
  ramp sea efgh base=#3b7dd8
";

fn parse(body: &str) -> Document {
    format!("{PALETTE}{body}").parse().unwrap()
}

fn errors(body: &str) -> Vec<ErrorCode> {
    let text = format!("{PALETTE}{body}");
    let errors = check(&text, &Limits::default());
    errors.iter().map(|e| e.code).collect()
}

fn rows(s: &Sprite) -> Vec<String> {
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

fn same(doc: &Document, a: &str, b: &str) {
    let [a, b] = [a, b].map(|n| rows(doc.sprite(n).unwrap()));
    assert_eq!(a, b);
}

#[test]
fn turns_draw_four_sides_and_say_where_they_stand() {
    let doc = parse(
        "iso seat footprint=2x1 height=20 turns=sw
  box a at=0,0,0 size=32x16x8 ramp=red
  box back at=0,0,8 size=32x4x12 ramp=sea
",
    );
    let names: Vec<_> = doc.sprites().iter().map(|s| s.name()).collect();
    assert_eq!(names, ["seat.sw", "seat.nw", "seat.ne", "seat.se"]);
    for s in doc.sprites() {
        // Three tiles across and their height, with 4 pixels around.
        assert_eq!((s.width(), s.height()), (56, 52));
    }
    let of = |n: &str| {
        let p = doc.placement(n).unwrap();
        (p.origin, p.footprint, p.tile, p.facing)
    };
    assert_eq!(
        of("seat.sw"),
        ((20, 24), (2, 1), 16, Some(Facing::SouthWest))
    );
    assert_eq!(
        of("seat.nw"),
        ((36, 24), (1, 2), 16, Some(Facing::NorthWest))
    );
    let json = doc.export(&ExportOptions::default()).unwrap().to_json();
    let line =
        r#""seat.nw": {"origin": [36, 24], "footprint": [1, 2], "tile": 16, "facing": "nw"}"#;
    assert!(json.contains(line), "{json}");
}

#[test]
fn a_turned_thing_is_the_thing_drawn_turned() {
    // Turning (x, y) of a ground 32 deep gives (32 - y - depth, x).
    let doc = parse(
        "iso a footprint=1x2 height=24 turns=se
  box low at=2,4,0 size=12x20x6 ramp=red
  box high at=2,4,6 size=5x8x14 ramp=sea
  ball ball at=10,28,0 r=3 ramp=red
  roof roof at=2,12,6 size=12x12x6 ridge=y ramp=sea
iso b footprint=2x1 height=24 order=depth
  box high at=20,2,6 size=8x5x14 ramp=sea
  ball ball at=4,10,0 r=3 ramp=red
  box low at=8,2,0 size=20x12x6 ramp=red
  roof roof at=8,2,6 size=12x12x6 ridge=x ramp=sea
",
    );
    same(&doc, "a.sw", "b");
}

#[test]
fn the_sides_of_a_box_go_around_with_it() {
    let doc = parse(
        "sprite front 2x2 palette=p
  ww
  ww
sprite rear 2x2 palette=p
  kk
  kk
iso a footprint=1x1 height=16 turns=sw
  box b at=0,0,0 size=16x16x16 ramp=red left=front left_back=rear
",
    );
    let has = |n: &str| {
        let all = rows(doc.sprite(n).unwrap()).concat();
        (all.contains('w'), all.contains('k'))
    };
    assert_eq!(has("a.sw"), (true, false));
    assert_eq!(has("a.nw"), (false, true));
    assert_eq!(has("a.ne"), (false, true));
    assert_eq!(has("a.se"), (true, false));
}

#[test]
fn a_top_turns_its_texture() {
    let doc = parse(
        "sprite top 16x16 palette=p
  kkkkkkkkkkkkkkkk
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
  wwwwwwwwwwwwwwww
iso a footprint=1x1 height=2 turns=se
  box b at=0,0,0 size=16x16x2 ramp=red top=top
",
    );
    // The black edge at y=0 goes to the near right side, then the near left one.
    let middle = |n: &str| {
        let rows = rows(doc.sprite(n).unwrap());
        let (mut x, mut y, mut count) = (0, 0, 0);
        for (j, row) in rows.iter().enumerate() {
            for (i, _) in row.chars().enumerate().filter(|c| c.1 == 'k') {
                (x, y, count) = (x + i, y + j, count + 1);
            }
        }
        assert!(count > 10);
        (x / count > 20, y / count > 13)
    };
    let sides = ["a.se", "a.sw", "a.nw", "a.ne"].map(middle);
    assert_eq!(
        sides,
        [(true, false), (true, true), (false, true), (false, false)]
    );
}

#[test]
fn depth_does_not_mind_the_order_of_the_lines() {
    // None of these touch: what does goes by the order written.
    let items = [
        "  box floor at=0,0,-2 size=40x40x2 ramp=sea\n",
        "  box near at=20,20,0 size=8x8x10 ramp=red\n",
        "  box far at=6,6,0 size=8x8x24 ramp=red\n",
        "  put seat seat.sw at=4,22,0\n",
        "  sprite man man at=26,34,0\n",
    ];
    let seat = "sprite man 4x12 palette=p\n".to_owned()
        + &"  kwwk\n".repeat(12)
        + "iso seat footprint=1x1 height=14 turns=sw
  box a at=2,2,0 size=12x12x6 ramp=red
  box b at=2,2,6 size=12x3x8 ramp=sea
";
    let forward = items.concat();
    let backward: String = items.iter().rev().copied().collect();
    let doc = parse(&format!(
        "{seat}iso a 90x80 origin=44,28 order=depth\n{forward}iso b 90x80 origin=44,28 order=depth\n{backward}"
    ));
    same(&doc, "a", "b");
    // As painters do, it is what is written last that shows.
    let doc = parse(&format!(
        "{seat}iso a 90x80 origin=44,28\n{forward}iso b 90x80 origin=44,28\n{backward}"
    ));
    assert_ne!(
        rows(doc.sprite("a").unwrap()),
        rows(doc.sprite("b").unwrap())
    );
}

#[test]
fn what_is_put_turns_with_it() {
    let doc = parse(
        "iso seat footprint=1x2 height=14 turns=se
  box a at=0,0,0 size=14x32x6 ramp=red
  box b at=0,0,6 size=3x32x8 ramp=sea
iso set footprint=3x2 height=14 turns=se
  put seat seat.se at=16,0,0
iso by_hand footprint=2x3 height=14 order=depth
  put seat seat.sw at=0,16,0
iso lamp 8x8 origin=4,4
  ball b at=0,0,0 r=2 ramp=red
",
    );
    same(&doc, "set.sw", "by_hand");
    assert_eq!(
        errors(
            "iso lamp 8x8 origin=4,4
  ball b at=0,0,0 r=2 ramp=red
iso set footprint=1x1 height=9 turns=se
  put lamp lamp at=0,0,0
"
        ),
        [ErrorCode::InvalidArgument]
    );
}

#[test]
fn sides_have_frames_and_lines_of_their_own() {
    let doc = parse(
        "sprite dot 2x2 palette=p
  kk
  kk
iso a footprint=1x1 height=9 turns=se frames=3 ticks=5
  box b at=0,0,0 size=8x8x4 ramp=red
  sprite d dot at=4,4,4 only=se,nw
  ball c at=12,12,0 r=2 ramp=sea during=2
iso room 60x60 origin=30,20 order=depth frames=3
  put a a.sw.* at=0,0,0
",
    );
    let animation = doc.animation("a.nw").unwrap();
    let frames: Vec<_> = animation.frames().iter().map(|f| f.sprite()).collect();
    assert_eq!(frames, ["a.nw.1", "a.nw.2", "a.nw.3"]);
    let has = |n: &str, k: &[char]| rows(doc.sprite(n).unwrap()).concat().contains(k);
    let sides = ["se", "sw", "nw", "ne"];
    let dots = sides.map(|s| has(&format!("a.{s}.1"), &['k']));
    assert_eq!(dots, [true, false, true, false]);
    let sea = ['e', 'f', 'g', 'h'];
    assert_eq!(
        [1, 2, 3].map(|i| has(&format!("room.{i}"), &sea)),
        [false, true, false]
    );
    assert_eq!(doc.placements().len(), 4);
}

#[test]
fn shadows_lie_on_the_ground() {
    let doc = parse(
        "iso a 70x60 origin=34,24 order=depth
  box floor at=0,0,-2 size=32x32x2 ramp=red
  box table at=8,8,0 size=8x8x12 ramp=sea
  shadow s at=0,0,0 size=32x32
iso b 70x60 origin=34,24 order=depth
  box floor at=0,0,-2 size=32x32x2 ramp=red
  shadow s at=0,0,0 size=32x32
  box table at=8,8,0 size=8x8x12 ramp=sea
iso c 70x60 origin=34,24 order=depth
  box floor at=0,0,-2 size=32x32x2 ramp=red
  box table at=8,8,0 size=8x8x12 ramp=sea
",
    );
    let [a, b, c] = ["a", "b", "c"].map(|n| rows(doc.sprite(n).unwrap()).concat());
    let count = |s: &str, k: &str| s.chars().filter(|&c| k.contains(c)).count();
    // Whatever is written first, the table's top and sides keep their light.
    for k in ["e", "f", "g", "h"] {
        assert!(count(&a, k).abs_diff(count(&c, k)) <= 12, "{k}");
    }
    assert_eq!(count(&b, "efgh"), count(&c, "efgh"));
    assert!(count(&b, "d") < count(&c, "d") / 2 + 1);
}

#[test]
fn things_know_which_is_behind() {
    let doc = parse(
        "iso big footprint=3x2 height=9
  box b at=0,0,0 size=48x32x9 ramp=red
iso small footprint=1x1 height=9
  box b at=0,0,0 size=16x16x9 ramp=red
",
    );
    let (big, small) = (
        doc.placement("big").unwrap(),
        doc.placement("small").unwrap(),
    );
    assert!(big.behind((0, 0), small, (1, 2)) && !small.behind((1, 2), big, (0, 0)));
    assert!(small.behind((1, 0), big, (0, 1)) && !big.behind((0, 1), small, (1, 0)));
    // On its tiles, and side by side.
    assert!(!big.behind((0, 0), small, (1, 1)) && !small.behind((1, 1), big, (0, 0)));
    assert!(!small.behind((5, 0), small, (0, 5)) && !small.behind((0, 5), small, (5, 0)));
    assert_eq!(big.facing, None);
}

#[test]
fn footprint_errors() {
    let iso = |header: &str| {
        errors(&format!(
            "iso a {header}\n  box b at=0,0,0 size=4x4x4 ramp=red\n"
        ))
    };
    for header in [
        "",
        "20x20",
        "footprint=1x1",
        "height=9",
        "20x20 origin=9,9 turns=se",
        "footprint=1x1 height=9 turns=up",
        "footprint=1x1 height=9 order=back",
        "footprint=1x1 height=9 turns=se order=written",
        "20x20 footprint=1x1 height=9",
    ] {
        assert_eq!(iso(header), [ErrorCode::Syntax], "{header}");
    }
    assert_eq!(
        iso("20x20 origin=9.5,9 footprint=1x1"),
        [ErrorCode::InvalidArgument]
    );
    assert_eq!(
        iso("footprint=64x64 tile=128 height=9"),
        [ErrorCode::LimitExceeded]
    );
    assert_eq!(
        errors("iso a 20x20 origin=9,9\n  box b at=0,0,0 size=4x4x4 ramp=red only=se\n"),
        [ErrorCode::InvalidArgument]
    );
}
