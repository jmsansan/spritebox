//! Figures: parts, materials, one light, and pixels placed by hand.

use spritebox::{Document, ErrorCode, Limits, LintCode, LintOptions, LookOptions, check};

const PALETTE: &str = "palette p
  .  transparent
  k  #14101c
  w  #ffffff
  ramp red abcde base=#b13e53
  ramp blue fghi base=#3b5dc9
";

fn doc(figure: &str) -> Document {
    format!("{PALETTE}{figure}").parse().unwrap()
}

fn rows(doc: &Document, name: &str) -> Vec<String> {
    let s = doc.sprite(name).unwrap();
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

#[test]
fn a_ball_is_lit_from_the_light() {
    let ball = |light: &str| {
        rows(
            &doc(&format!(
                "figure s 12x12 light={light}\n  part ball ellipse at=6,6 r=5 ramp=red\n"
            )),
            "s",
        )
    };
    // Pinned: the same pixels on every platform.
    assert_eq!(
        ball("top-left"),
        [
            "....aaaa....",
            "..aaeeddaa..",
            ".aeeeeddcba.",
            ".aeeedddcba.",
            "adeedddccbaa",
            "adddddccbbaa",
            "addddccbbaaa",
            "acccccbbaaaa",
            ".accbbbaaaa.",
            ".abbbaaaaaa.",
            "..aaaaaaaa..",
            "....aaaa....",
        ]
    );
    // Mirrored light gives mirrored shading, and turned light turned shading.
    let mirrored: Vec<String> = ball("top-right")
        .iter()
        .map(|r| r.chars().rev().collect())
        .collect();
    assert_eq!(ball("top-left"), mirrored);
}

#[test]
fn rects_cover_whole_pixels() {
    let d = doc("figure s 5x4 outline=none\n  part box rect at=1,1 size=3x2 key=w\n");
    assert_eq!(rows(&d, "s"), [".....", ".www.", ".www.", "....."]);
}

#[test]
fn lines_are_one_pixel_thick_either_way() {
    let line = |from: &str, to: &str| {
        rows(
            &doc(&format!(
                "figure s 6x4 outline=none\n  part l line from={from} to={to} key=k\n"
            )),
            "s",
        )
    };
    assert_eq!(line("0,0", "5,2"), ["kk....", "..kk..", "....kk", "......"]);
    for (from, to) in [
        ("0,0", "5,2"),
        ("5,3", "0,0"),
        ("2,3", "3,0"),
        ("4,1", "4,1"),
    ] {
        let count: usize = line(from, to).iter().map(|r| r.matches('k').count()).sum();
        let parse = |p: &str| -> (i32, i32) {
            let (x, y) = p.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        };
        let (a, b) = (parse(from), parse(to));
        let steps = (a.0 - b.0).abs().max((a.1 - b.1).abs()) + 1;
        assert_eq!(count, steps as usize, "{from} {to}");
    }
}

#[test]
fn mirror_cut_and_in() {
    let d = doc("figure s 8x3 outline=none
  part arm rect at=0,0 size=2x3 key=w mirror=4
  part stripe rect at=0,1 size=8x1 key=k in=arm
  part hole rect at=0,2 size=1x1 key=.
");
    assert_eq!(rows(&d, "s"), ["ww....ww", "kk....kk", ".w....ww"]);
}

#[test]
fn outlines() {
    let d = |o: &str| {
        rows(
            &doc(&format!(
                "figure s 4x3 {o}\n  part a rect at=1,1 size=2x1 ramp=red\n"
            )),
            "s",
        )
        .concat()
    };
    assert!(d("").starts_with(".aa.a"));
    assert!(d("outline=k").starts_with(".kk.k"));
    assert!(d("outline=none").starts_with("....."));
}

#[test]
fn nearer_parts_cast_a_contact_shadow() {
    let d = |shadow: &str| {
        rows(
            &doc(&format!(
                "figure s 9x9 outline=none
  part back rect at=0,0 size=9x9 ramp=red bevel=0
  part near rect at=2,1 size=5x3 key=w{shadow}
"
            )),
            "s",
        )
    };
    let (with, without) = (d(""), d(" shadow=no"));
    assert_eq!(&without[4][2..7], "ccccc");
    assert_eq!(&with[4][2..7], "aaaaa");
    // Nothing on the side of the light.
    assert_eq!(with[0], without[0]);
}

#[test]
fn hand_placed_pixels_go_on_top() {
    let d = doc("figure s 4x3 outline=none
  part a rect at=0,0 size=4x3 key=w
  pixels eyes at=0,1
    k..k
");
    assert_eq!(rows(&d, "s"), ["wwww", "kwwk", "wwww"]);
}

#[test]
fn a_figure_is_a_sprite() {
    let d = doc("figure s 12x12
  part ball ellipse at=6,6 r=5 ramp=red
sprite left = s:flip_x
sprite big = s:scale(2)
animation spin
  s 6
  left 6
");
    // Only the keys no part names are unused: a ramp counts whole.
    let lint = d.lint(&LintOptions::default());
    assert_eq!(lint.total(), lint.count(LintCode::UnusedKey), "{lint:?}");
    assert!(lint.warnings.iter().all(|w| !w.message.contains("`a`")));
    assert_eq!(d.sprite("big").unwrap().width(), 24);
    let options = |names: &[&str], scale| LookOptions {
        names: names.iter().map(|n| n.to_string()).collect(),
        scale,
    };
    let look = d.look(&options(&["s"], 4)).unwrap();
    // 1x, then four views at 4x, with 8 pixels around each.
    assert_eq!(look.width(), 8 + 12 + 8 + 4 * (48 + 8));
    assert!(d.look(&options(&["spin"], 4)).is_ok());
    assert!(d.look(&LookOptions::default()).is_ok());
    assert_eq!(
        d.look(&options(&["nope"], 4)).unwrap_err().code,
        ErrorCode::UnknownName
    );
    assert!(d.look(&options(&["s"], 65)).is_err());
}

#[test]
fn errors_have_positions_and_all_are_reported() {
    let text = format!(
        "{PALETTE}figure s 12x12
  part a blob at=1,1
  part b ellipse at=6,6 r=0 ramp=red
  part c ellipse at=6;6
  part d rect at=1,1 size=4x4
figure t 12x12
  part a ellipse at=6,6 r=5 ramp=green
  part b ellipse at=6,6 r=5 key=z
  part c ellipse at=6,6 r=5 ramp=red in=d
"
    );
    let found: Vec<_> = check(&text, &Limits::default())
        .iter()
        .map(|e| (e.position.unwrap().line, e.position.unwrap().column, e.code))
        .collect();
    assert_eq!(
        found,
        [
            (8, 10, ErrorCode::Syntax),
            (9, 27, ErrorCode::InvalidArgument),
            (10, 21, ErrorCode::Syntax),
            (11, 10, ErrorCode::Syntax),
            (13, 34, ErrorCode::UnknownName),
            (14, 33, ErrorCode::UnknownName),
            (15, 41, ErrorCode::UnknownName),
        ]
    );
}

#[test]
fn work_is_bounded() {
    let mut text = format!("{PALETTE}figure s 1024x1024\n");
    for i in 0..100 {
        text += &format!("  part p{i} ellipse at=6,6 r=5 ramp=red\n");
    }
    let errors = check(&text, &Limits::default());
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, ErrorCode::LimitExceeded);
}
