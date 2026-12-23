//! Curved bodies, webs, skins and motions; animated isos; maps in screens.

use spritebox::{Document, Error, ErrorCode, Limits, Sprite, check};

const PALETTE: &str = "palette p
  .  transparent
  k  #14101c
  ramp red abcd base=#b13e53
  ramp sea efgh base=#3b7dd8
";

fn parse(body: &str) -> Document {
    format!("{PALETTE}{body}").parse().unwrap()
}

fn rows(s: &Sprite) -> Vec<String> {
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

fn count(s: &Sprite, keys: &str) -> usize {
    rows(s)
        .concat()
        .chars()
        .filter(|&c| keys.contains(c))
        .count()
}

fn errors(body: &str) -> Vec<ErrorCode> {
    check(&format!("{PALETTE}{body}"), &Limits::default())
        .iter()
        .map(|e| e.code)
        .collect()
}

#[test]
fn a_straight_tube_is_a_capsule() {
    let doc = parse(
        "figure a 24x12 palette=p\n  part x tube 5,6,4 19,6,4 ramp=red
figure b 24x12 palette=p\n  part x capsule from=5,6 to=19,6 r=4 ramp=red\n",
    );
    assert_eq!(
        rows(doc.sprite("a").unwrap()),
        rows(doc.sprite("b").unwrap())
    );
}

#[test]
fn a_blob_is_round_and_lit() {
    let doc = parse("figure a 24x24 palette=p\n  part x blob 12,2 22,12 12,22 2,12 ramp=red\n");
    let a = doc.sprite("a").unwrap();
    // About the area of a circle of radius 10.
    let area = count(a, "abcd");
    assert!((290..=400).contains(&area), "{area}");
    assert_eq!(a.key(8, 8), Some('d'));
    assert!(matches!(a.key(18, 18), Some('a' | 'b')));
}

#[test]
fn a_fin_fills_its_web_and_has_rays() {
    let doc = parse(
        "figure a 20x20 palette=p outline=none
  part x fin 4,16 16,16 tips=2,3/18,3 rays=4 ramp=red\n",
    );
    let rows = rows(doc.sprite("a").unwrap());
    // No holes between its sides.
    for row in &rows[4..15] {
        assert!(!row.trim_matches('.').contains('.'), "{row}");
    }
    let middle: String = rows[8].trim_matches('.').into();
    assert!(middle.contains('b') && middle.contains('c'), "{middle}");
}

#[test]
fn skins_use_their_ramps() {
    let doc = parse(
        "figure a 40x16 palette=p
  part x tube 8,8,6 32,8,6 ramp=red belly=sea,0.3
figure b 40x16 palette=p
  part x tube 8,8,6 32,8,6 ramp=red stripes=sea,8,3
figure c 40x16 palette=p
  part x tube 8,8,6 32,8,6 ramp=red spots=sea,2,50
figure d 40x16 palette=p
  part x tube 8,8,6 32,8,6 ramp=red scales=5
figure plain 40x16 palette=p
  part x tube 8,8,6 32,8,6 ramp=red\n",
    );
    let a = rows(doc.sprite("a").unwrap());
    assert!(!a[..8].concat().contains(['e', 'f', 'g', 'h']));
    assert!(a[12].contains(['e', 'f', 'g', 'h']));
    for name in ["b", "c"] {
        let s = doc.sprite(name).unwrap();
        assert!(count(s, "efgh") > 20 && count(s, "abcd") > 100, "{name}");
    }
    assert_ne!(
        rows(doc.sprite("d").unwrap()),
        rows(doc.sprite("plain").unwrap())
    );
}

#[test]
fn a_motion_makes_an_animation_and_shows_parts_by_frame() {
    let doc = parse(
        "figure a 24x24 palette=p outline=none
  part x tube 4,12,3 20,12,3 ramp=red
  pixels shut at=12,12 hide=yes
    k
motion m a frames=4 ticks=5 bob=4
  show shut 3
",
    );
    assert_eq!(count(doc.sprite("a").unwrap(), "k"), 0);
    let m = doc.animation("m").unwrap();
    let names: Vec<_> = m.frames().iter().map(|f| f.sprite()).collect();
    assert_eq!(names, ["m.1", "m.2", "m.3", "m.4"]);
    assert_eq!(
        rows(doc.sprite("m.1").unwrap()),
        rows(doc.sprite("a").unwrap())
    );
    // A quarter of the way it is four pixels down, and later four up.
    let still = rows(doc.sprite("a").unwrap());
    assert_eq!(rows(doc.sprite("m.2").unwrap())[4..], still[..20]);
    assert_eq!(rows(doc.sprite("m.4").unwrap())[..20], still[4..]);
    assert_eq!(count(doc.sprite("m.3").unwrap(), "k"), 1);
}

#[test]
fn shape_errors() {
    let part = |line: &str| errors(&format!("figure a 9x9 palette=p\n  part x {line}\n"));
    assert_eq!(part("tube 1,1,1 ramp=red"), [ErrorCode::Syntax]);
    assert_eq!(
        part("tube 1,1,-1 4,4,1 ramp=red"),
        [ErrorCode::InvalidArgument]
    );
    assert_eq!(part("blob 1,1 4,4 ramp=red"), [ErrorCode::Syntax]);
    assert_eq!(part("fin 1,1 4,1 ramp=red"), [ErrorCode::Syntax]);
    assert_eq!(
        part("blob 1,1 8,1 4,8 ramp=red belly=no,0"),
        [ErrorCode::UnknownName]
    );
    assert_eq!(part("blob 1,1 8,1 4,8 key=k scales=4"), [ErrorCode::Syntax]);
    let motion = |line: &str| {
        errors(&format!(
            "figure a 9x9 palette=p\n  part x ellipse at=4,4 r=2 ramp=red\n{line}\n"
        ))
    };
    assert_eq!(motion("motion m b"), [ErrorCode::UnknownName]);
    assert_eq!(motion("motion m a frames=99"), [ErrorCode::InvalidArgument]);
    assert_eq!(motion("motion m a\n  swing y 5"), [ErrorCode::UnknownName]);
    assert_eq!(
        motion("motion m a frames=4\n  show x 5"),
        [ErrorCode::InvalidArgument]
    );
    // Points far away or very many cost no more than the limit.
    let far = "tube -99999,-99999,99999 99999,99999,99999 ".to_owned();
    let limits = Limits {
        max_scene_work: 1000,
        ..Limits::default()
    };
    let text = format!("{PALETTE}figure a 64x64 palette=p\n  part x {far} ramp=red\n");
    assert_eq!(check(&text, &limits)[0].code, ErrorCode::LimitExceeded);
}

#[test]
fn an_animated_iso_takes_the_frames_of_motions() {
    let doc = parse(
        "figure a 8x8 palette=p outline=none
  part x ellipse at=4,4 r=2 key=k
motion m a frames=2
  hide x 2
iso stool 20x20 origin=10,8 palette=p frames=4
  box b at=0,0,0 size=6x6x4 ramp=red
  sprite s m.* at=3,3,4
iso scene 40x40 origin=20,16 palette=p frames=4 ticks=3
  box floor at=0,0,-2 size=16x16x2 ramp=sea
  put s stool.* at=4,4,0
",
    );
    let scene = doc.animation("scene").unwrap();
    assert_eq!(scene.frames().len(), 4);
    let seen = |i: u32| count(doc.sprite(&format!("scene.{i}")).unwrap(), "k") > 0;
    assert_eq!(
        [seen(1), seen(2), seen(3), seen(4)],
        [true, false, true, false]
    );
    assert!(count(doc.sprite("scene.1").unwrap(), "abcd") > 20);
    let lost = "iso a 9x9 origin=4,4 palette=p\n  put x y at=0,0,0\n";
    assert_eq!(errors(lost), [ErrorCode::UnknownName]);
}

#[test]
fn things_in_an_iso_move_and_come_and_go() {
    let doc = parse(
        "sprite dot 2x2 palette=p
  kk
  kk
iso a 40x30 origin=20,10 palette=p frames=4
  sprite d dot at=0,0,0 to=8,0,0 during=1-4
iso b 40x30 origin=20,10 palette=p frames=4
  sprite d dot at=0,0,0 during=2-3
",
    );
    let left = |name: String| {
        let rows = rows(doc.sprite(&name).unwrap());
        rows.iter().filter_map(|r| r.find('k')).min()
    };
    let a = [1, 2, 3, 4].map(|i| left(format!("a.{i}")).unwrap());
    // It would be there on the frame after the last, for another to follow.
    assert_eq!(a.map(|x| x - a[0]), [0, 2, 4, 6]);
    let b = [1, 2, 3, 4].map(|i| left(format!("b.{i}")).is_some());
    assert_eq!(b, [false, true, true, false]);
}

#[test]
fn night_darkens_but_for_lights_and_glass() {
    let text = |night: &str| {
        format!(
            "sprite pane 4x4 palette=p\n  kkkk\n  kkkk\n  kkkk\n  kkkk
iso a 80x50 origin=40,4 palette=p
  box floor at=0,0,0 size=40x40x1 ramp=red
  sprite s pane at=20,20,2
{night}"
        )
    };
    let day = parse(&text(""));
    let dark = parse(&text("  night n steps=3\n"));
    let lit = parse(&text("  night n steps=3 lights=20,20,0,16\n"));
    let [day, dark, lit] = [&day, &dark, &lit].map(|d| rows(d.sprite("a").unwrap()));
    let count = |r: &[String], k: char| r.concat().matches(k).count();
    assert_eq!(count(&day, 'a'), 0);
    assert!(dark.concat().chars().all(|c| "ak.".contains(c)));
    // Keys outside ramps shine as they are, and light never passes that of day.
    assert_eq!(count(&day, 'k'), count(&dark, 'k'));
    let step = |c: char| "abcd".find(c);
    for (l, d) in lit.concat().chars().zip(day.concat().chars()) {
        assert!(step(l) <= step(d), "{l} {d}");
    }
    assert_eq!(lit[26].chars().nth(40), day[26].chars().nth(40));
    assert_eq!(lit[25].chars().nth(4), dark[25].chars().nth(4));
}

#[test]
fn a_slope_leans_out_of_its_wall() {
    let doc = parse(
        "iso a 40x40 origin=20,10 palette=p
  slope s at=0,0,0 size=10x10x10 side=left ramp=red
iso b 40x40 origin=20,10 palette=p
  slope s at=0,0,0 size=10x10x10 side=right ramp=red
",
    );
    let (a, b) = (doc.sprite("a").unwrap(), doc.sprite("b").unwrap());
    assert!(count(a, "abcd") > 60 && count(b, "abcd") > 60);
    for (l, r) in rows(a).iter().zip(rows(b)) {
        let shape = |s: String| s.replace(['a', 'b', 'c', 'd'], "#");
        // One is the other seen in a mirror, but for a pixel at the edges.
        let l: String = l.chars().rev().collect();
        let n = |s: &str| s.matches('#').count() as i32;
        assert!((n(&shape(l)) - n(&shape(r))).abs() <= 1);
    }
}

#[test]
fn a_walk_keeps_a_foot_on_the_ground_and_mirrors() {
    let figure = "figure a 24x30 palette=p outline=none
  part body ellipse at=12,8 r=5 ramp=sea
  part thigh_l tube 10,14,2 10,19,2 ramp=red
  part shin_l tube 10,19,2 10,25,2 ramp=red
  part thigh_r tube 14,14,2 14,19,2 ramp=red
  part shin_r tube 14,19,2 14,25,2 ramp=red
";
    let steps = "  swing thigh_l,shin_l 30
  swing thigh_r,shin_r 30 180
  bend shin_l 50 90
  bend shin_r 50 270
";
    let doc = parse(&format!(
        "{figure}motion w a frames=8 feet=shin_l,shin_r\n{steps}\
         motion m a frames=8 feet=shin_l,shin_r mirror=yes\n{steps}"
    ));
    let lowest = |s: &Sprite| {
        rows(s)
            .iter()
            .rposition(|r| r.contains(['a', 'b', 'c', 'd']))
    };
    let still = lowest(doc.sprite("a").unwrap()).unwrap();
    for i in 1..=8 {
        let w = doc.sprite(&format!("w.{i}")).unwrap();
        assert!(lowest(w).unwrap().abs_diff(still) <= 1, "{i}");
        let m = doc.sprite(&format!("m.{i}")).unwrap();
        let (w, m) = (count(w, "abcd") as i32, count(m, "abcd") as i32);
        assert!((w - m).abs() <= 8, "{i}: {w} {m}");
    }
    assert_ne!(
        rows(doc.sprite("w.3").unwrap()),
        rows(doc.sprite("w.7").unwrap())
    );
}

#[test]
fn street_errors() {
    let iso = |line: &str| {
        errors(&format!(
            "iso a 9x9 origin=4,4 palette=p frames=4\n  {line}\n"
        ))
    };
    let box_ = "box b at=0,0,0 size=2x2x2 ramp=red";
    assert_eq!(
        iso(&format!("{box_} during=3-9")),
        [ErrorCode::InvalidArgument]
    );
    assert_eq!(iso(&format!("{box_} to=1,2")), [ErrorCode::Syntax]);
    assert_eq!(iso("night n"), [ErrorCode::Syntax]);
    assert_eq!(iso("night n steps=2 lights=7"), [ErrorCode::Syntax]);
    assert_eq!(
        iso("slope s at=0,0,0 size=2x2x2 side=up ramp=red"),
        [ErrorCode::Syntax]
    );
    let many = vec!["0,0,0,1"; 65].join("/");
    assert_eq!(
        iso(&format!("night n steps=2 lights={many}")),
        [ErrorCode::LimitExceeded]
    );
    let motion = |line: &str| {
        errors(&format!(
            "figure a 9x9 palette=p\n  part x ellipse at=4,4 r=2 ramp=red\n{line}\n"
        ))
    };
    assert_eq!(motion("motion m a feet=no"), [ErrorCode::UnknownName]);
    assert_eq!(
        motion("motion m a\n  bend x,no 5"),
        [ErrorCode::UnknownName]
    );
}

#[test]
fn screens_place_tilemaps() {
    let doc = parse(
        "tileset t 2x2 palette=p
  tile x
    ab
    cd
tilemap m tileset=t
  legend
    x x
    . empty
  map
    x.
    .x
screen s 6x6 palette=p
  m at 1,1
",
    );
    let screen = doc.screen("s").unwrap();
    let palette = doc.palette("p").unwrap();
    let want = ["......", ".ab...", ".cd...", "...ab.", "...cd.", "......"];
    for (y, row) in want.iter().enumerate() {
        for (x, key) in row.chars().enumerate() {
            let color = palette.color(key).unwrap();
            assert_eq!(screen.pixel(x as u32, y as u32), Some(color), "{x},{y}");
        }
    }
}

#[test]
fn the_atelier_builds() {
    let read = |name: &str| {
        let name = name.trim_start_matches("../");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
        std::fs::read_to_string(format!("{root}/atelier/{name}"))
            .or_else(|_| std::fs::read_to_string(format!("{root}/{name}")))
            .map_err(|e| Error::new(ErrorCode::Io, format!("{name}: {e}")))
    };
    let text = read("ui.spritebox").unwrap();
    let doc = Document::parse_with_loader(&text, &Limits::default(), &mut |n| read(n)).unwrap();
    assert!(doc.screen("decorate").is_some() && doc.screen("catch").is_some());
    assert_eq!(doc.animation("room").unwrap().frames().len(), 8);
    let text = read("street.spritebox").unwrap();
    let doc = Document::parse_with_loader(&text, &Limits::default(), &mut |n| read(n)).unwrap();
    assert_eq!(doc.animation("town").unwrap().frames().len(), 32);
    let text = read("home.spritebox").unwrap();
    let doc = Document::parse_with_loader(&text, &Limits::default(), &mut |n| read(n)).unwrap();
    assert_eq!(doc.animation("home").unwrap().frames().len(), 8);
    assert_eq!(doc.placement("sofa.sw").unwrap().footprint, (3, 2));
    let text = read("menagerie.spritebox").unwrap();
    let doc = Document::parse_with_loader(&text, &Limits::default(), &mut |n| read(n)).unwrap();
    assert_eq!(doc.animations().len(), 10);
    let text = read("cast.spritebox").unwrap();
    let doc = Document::parse_with_loader(&text, &Limits::default(), &mut |n| read(n)).unwrap();
    assert_eq!(doc.animation("pip.walk.se").unwrap().frames().len(), 8);
}
