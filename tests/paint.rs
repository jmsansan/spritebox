//! Paintings: strokes on a picture, seen and changed one by one.

use std::path::PathBuf;
use std::process::{Command, Output};

use spritebox::{Color, ErrorCode, Image, Painting, ViewOptions, png};

const INK: &str = "canvas 12x10\nramp a #101010 #505050 #909090 #d0d0d0\nramp b #400000 #ff0000\n";

fn painted(strokes: &str) -> spritebox::Painted {
    let art: Painting = format!("{INK}{strokes}").parse().unwrap();
    art.paint().unwrap()
}

fn error(text: &str) -> (ErrorCode, usize) {
    let e = match text.parse::<Painting>() {
        Ok(art) => art.paint().unwrap_err(),
        Err(e) => e,
    };
    (e.code, e.position.unwrap().line)
}

/// The picture as rows: `.` for nothing, the place in ramp `a`, or `r` and `R` of `b`.
fn rows(image: &Image) -> Vec<String> {
    let letter = |c: Option<Color>| match c.filter(|c| c.a > 0).map(|c| (c.r, c.g)) {
        None => '.',
        Some((0x10, _)) => '0',
        Some((0x50, _)) => '1',
        Some((0x90, _)) => '2',
        Some((0xd0, _)) => '3',
        Some((0x40, _)) => 'r',
        Some((0xff, 0)) => 'R',
        Some(_) => '?',
    };
    (0..image.height())
        .map(|y| {
            (0..image.width())
                .map(|x| letter(image.pixel(x, y)))
                .collect()
        })
        .collect()
}

#[test]
fn strokes_paint_what_they_say() {
    let art = painted(
        "shape a@1 1,1 4,1 4,3 1,3\ndot b 2,2\nline a@3 6,1 9,1\nrows 6,4 k=a@0 w=b@0 kw/.k",
    );
    let seen = rows(&art.image);
    assert_eq!(
        &seen[..6],
        [
            "............",
            ".1111.3333..",
            ".1R11.......",
            ".1111.......",
            "......0r....",
            ".......0....",
        ]
    );
    let marks: Vec<_> = art
        .marks
        .iter()
        .map(|m| (m.line, m.pixels, m.area.unwrap()))
        .collect();
    assert_eq!(marks[0], (4, 12, [1, 1, 4, 3]));
    assert_eq!(marks[3], (7, 3, [6, 4, 2, 2]));
}

#[test]
fn strokes_keep_to_a_ramp_a_layer_or_a_side() {
    let art = painted(
        "shape a@1 0,0 3,0 3,1 0,1\ndot b@1 1,0\ntone 1 0,0 3,0 3,1 0,1 on=a\ndot a@0 0,3 mirror=6\nshape b@0 0,0 5,0 5,1 0,1 on=none",
    );
    let seen = rows(&art.image);
    assert_eq!(seen[0], "2R22rr......");
    assert_eq!(seen[3], "0..........0");
    let art = painted(
        "layer top\nshape a@1 2,2 4,2 4,4 2,4\nlayer low under=top\nshape b 0,3 11,3 11,3 in=top\nshape a@3 0,2 6,2 6,2\nlayer top\nrim b@0",
    );
    let seen = rows(&art.image);
    assert_eq!(seen[2], "3r111r3.....");
    assert_eq!(seen[1], "..rrr.......");
}

#[test]
fn parts_are_moved_copied_turned_filled_and_erased() {
    let art = painted(
        "rows 0,0 a=a@0 b=a@1 ab\ncopy 0,0,2,1 3,0\nflip 3,0,2,1\nmove 0,0,2,1 0,2\nshape a@3 7,0 10,0 10,3 7,3\nfill b 8,1\ndot none 8,1\nswap b@1 a@2",
    );
    let seen = rows(&art.image);
    assert_eq!(seen[0], "...10..2222.");
    assert_eq!(seen[1], ".......2.22.");
    assert_eq!(seen[2], "01.....2222.");
    // What does nothing says so.
    assert_eq!(painted("dot none 1,1").marks[0].area, None);
}

#[test]
fn faces_lie_where_things_with_depth_are() {
    let art: Painting = "canvas 40x40\nramp a #101010 #505050 #909090 #d0d0d0\norigin 20,16\nbox 0,0,0 10,10,8 plain a"
        .parse()
        .unwrap();
    let image = art.paint().unwrap().image;
    let at = |x, y| image.pixel(x, y).unwrap().r;
    // The top is the lightest, the right side the darkest.
    assert_eq!((at(20, 12), at(14, 20), at(25, 20)), (0xd0, 0x90, 0x50));
    assert_eq!(image.pixel(9, 26).unwrap().a, 0);
}

#[test]
fn every_material_is_the_same_each_time_and_not_with_another_seed() {
    let names = "planks bricks tiles plaster cobble grass folds fringe books";
    for name in names.split(' ') {
        let paint = |seed: u32| {
            let text = format!(
                "canvas 120x90\nramp a #101010 #303030 #505050 #707070 #909090 #b0b0b0\nramp b #400000 #ff0000\norigin 60,40\nface left 0,40,0 40,30 {name} a,b seed={seed}\nface right 40,0,0 40,30 {name} a seed={seed} size=5 run=up"
            );
            text.parse::<Painting>().unwrap().paint().unwrap()
        };
        assert_eq!(paint(1).image, paint(1).image, "{name}");
        assert_ne!(paint(1).image, paint(2).image, "{name}");
        assert!(paint(1).marks.iter().all(|m| m.pixels > 100), "{name}");
    }
    let stripes = painted("face flat 0,0 8,4 stripes a,b size=2");
    assert_eq!(rows(&stripes.image)[0], "21Rr21Rr....");
}

#[test]
fn light_falls_on_all_but_what_glows() {
    let text = |more: &str| {
        let text = format!(
            "canvas 60x20\nramp a #808080\nshape a 0,0 59,0 59,9 0,9\nlayer lamp glows=yes\nshape a 0,12 59,12 59,19 0,19\n{more}"
        );
        text.parse::<Painting>().unwrap().paint().unwrap().image
    };
    let dark = text("ambient #808080");
    assert_eq!(dark.pixel(5, 5), Some(Color::rgb(0x40, 0x40, 0x40)));
    assert_eq!(dark.pixel(5, 15), Some(Color::rgb(0x80, 0x80, 0x80)));
    let lit = text("ambient #808080\nlight #ffb060 10,5 20 100");
    let at = |x: u32| lit.pixel(x, 5).unwrap();
    assert!(at(10).r > at(20).r && at(20).r > at(50).r && at(10).r > at(10).b);
    assert_eq!(at(50), Color::rgb(0x40, 0x40, 0x40));
}

#[test]
fn what_is_wrong_is_told_with_its_line() {
    use ErrorCode::{DuplicateName, LimitExceeded, Syntax, UnknownName};
    for (text, code, line) in [
        ("", Syntax, 1),
        ("dot #fff 1,1", Syntax, 1),
        ("canvas 0x4", Syntax, 1),
        ("canvas 513x4", Syntax, 1),
        ("canvas 4x4\ncanvas 4x4", Syntax, 2),
        (
            "canvas 4x4\nramp a #111111\nramp a #222222",
            DuplicateName,
            3,
        ),
        ("canvas 4x4\ndot a 1,1", UnknownName, 2),
        ("canvas 4x4\nramp a #111111\ndot a@1 1,1", Syntax, 3),
        ("canvas 4x4\ndot #111111", Syntax, 2),
        ("canvas 4x4\ndot #111111 1,nan", Syntax, 2),
        ("canvas 4x4\ndot #111111 1,1 w=2", Syntax, 2),
        ("canvas 4x4\nline #111111 1,1 2,2 w=2 w=3", Syntax, 2),
        ("canvas 4x4\nscribble 1,1", Syntax, 2),
        ("canvas 4x4\nrows 0,0 k=#111111 kx", Syntax, 2),
        ("canvas 4x4\nlayer a under=b", UnknownName, 2),
        ("canvas 4x4\ndot #111111 1,1 in=b", UnknownName, 2),
        (
            "canvas 4x4\nramp a #111111\nface left 0,0,0 4,4 fur a",
            Syntax,
            3,
        ),
        (
            "canvas 4x4\nramp a #111111\nface left 0,0,0 0,4 plain a",
            Syntax,
            3,
        ),
        (
            "canvas 4x4\nramp a #111111\nface left 0,0,0 4,4 plain a,b",
            UnknownName,
            3,
        ),
        (
            "canvas 4x4\nramp a #111111\nface left 0,0,0 4,4 plain a seed=x",
            Syntax,
            3,
        ),
        ("canvas 4x4\nlight -1 1,1 4", Syntax, 2),
        ("canvas 4x4\nfill #111111 1,1 2,2", Syntax, 2),
    ] {
        assert_eq!(error(text), (code, line), "{text}");
    }
    let many = format!("canvas 4x4\n{}", "dot #111111 1,1\n".repeat(4001));
    assert_eq!(error(&many), (LimitExceeded, 4002));
    let slow = "leaves a 0,0 256,256\n".repeat(4000);
    assert_eq!(
        error(&format!("canvas 1x1\nramp a #111111\n{slow}")).0,
        LimitExceeded
    );
}

#[test]
fn a_view_shows_a_part_and_what_it_was() {
    let art: Painting = format!("{INK}dot b 3,3").parse().unwrap();
    let small = art
        .view(&ViewOptions {
            zoom: Some(4),
            ..Default::default()
        })
        .unwrap();
    let both = ViewOptions {
        zoom: Some(4),
        before: Some(Image::new(12, 10).unwrap()),
        beside: Some(Image::new(5, 5).unwrap()),
        ..Default::default()
    };
    assert!(art.view(&both).unwrap().width() > small.width() + 12 * 4);
    for area in [
        [0, 0, 13, 1],
        [12, 0, 1, 1],
        [0, 0, 0, 1],
        [1, 1, u32::MAX, 1],
    ] {
        let options = ViewOptions {
            area: Some(area),
            ..Default::default()
        };
        assert_eq!(
            art.view(&options).unwrap_err().code,
            ErrorCode::InvalidArgument
        );
    }
    assert!(art.over(Image::new(3, 3).unwrap()).is_err());
}

// ---- The tool ----

struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Desk {
        let dir =
            std::env::temp_dir().join(format!("spritebox-paint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Desk(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        let command = env!("CARGO_BIN_EXE_spritebox");
        let mut command = Command::new(command);
        command
            .current_dir(&self.0)
            .args(["paint", "a.png", "--out", "v.png"]);
        command.args(args).output().unwrap()
    }
    fn paint(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(!out.status.success());
        String::from_utf8(out.stderr).unwrap()
    }
    fn picture(&self, name: &str) -> Image {
        png::decode(&std::fs::read(self.0.join(name)).unwrap()).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_painting_keeps_its_strokes_and_they_are_changed_in_place() {
    let d = Desk::new("strokes");
    let said = d.paint(&[
        "--new",
        "8x6",
        "--do",
        "ramp a #101010 #505050\nramp ab #400000 #ff0000",
        "--do",
        "dot a@1 1,1",
        "--do",
        "dot a@0 9,9",
    ]);
    assert!(
        said.contains("4: dot a@1 1,1  -> 1 pixels, 1x1 at 1,1"),
        "{said}"
    );
    assert!(
        said.contains("5: dot a@0 9,9  -> changed nothing"),
        "{said}"
    );
    // By its line, or by how it begins; and it says what went out.
    let said = d.paint(&[
        "--set",
        "5",
        "dot a@0 2,2",
        "--set",
        "ramp a",
        "ramp a #202020 #606060",
        "--insert",
        "dot a@1",
        "layer top",
    ]);
    assert!(
        said.contains("2 was: ramp a #101010") && said.contains("5 was: dot a@0 9,9"),
        "{said}"
    );
    assert_eq!(
        d.picture("a.png").pixel(1, 1),
        Some(Color::rgb(0x60, 0x60, 0x60))
    );
    assert_eq!(
        d.picture("a.png").pixel(2, 2),
        Some(Color::rgb(0x20, 0x20, 0x20))
    );
    let all = d.paint(&[]);
    assert_eq!(all.lines().count(), 6, "{all}");
    assert!(all.contains("4: layer top"), "{all}");
    d.paint(&["--undo"]);
    assert_eq!(d.picture("a.png").pixel(2, 2).unwrap().a, 0);
    d.paint(&["--cut", "dot a@1"]);
    assert_eq!(d.paint(&[]).lines().count(), 4);
}

#[test]
fn a_mistake_changes_nothing() {
    let d = Desk::new("mistake");
    d.paint(&["--new", "8x6", "--do", "dot #ffffff 1,1\ndot #ffffff 2,1"]);
    let before = std::fs::read(d.0.join("a.png")).unwrap();
    let said = d.fails(&["--do", "dot #ffffff 3,3", "--do", "dot red 1,1"]);
    assert!(
        said.contains("dot red 1,1") && said.contains("Nothing was changed"),
        "{said}"
    );
    assert!(
        d.fails(&["--set", "9", "dot #ffffff 3,3"])
            .contains("no line 9")
    );
    assert!(d.fails(&["--cut", "dot"]).contains("lines 2, 3"));
    assert!(d.fails(&["--cut", "blob"]).contains("No stroke begins"));
    assert!(d.fails(&["--new", "4x4"]).contains("exists already"));
    let onto = Command::new(env!("CARGO_BIN_EXE_spritebox"))
        .current_dir(&d.0)
        .args(["paint", "a.png", "--out", "./a.png"])
        .output();
    assert_eq!(onto.unwrap().status.code(), Some(2));
    assert_eq!(std::fs::read(d.0.join("a.png")).unwrap(), before);
}

#[test]
fn a_picture_changed_elsewhere_is_painted_over_as_it_is() {
    let d = Desk::new("elsewhere");
    d.paint(&[
        "--new",
        "8x6",
        "--do",
        "ramp a #101010 #505050",
        "--do",
        "dot a@1 1,1",
    ]);
    let mut image = d.picture("a.png");
    image.set_pixel(5, 5, Color::rgb(9, 8, 7));
    std::fs::write(d.0.join("a.png"), image.to_png()).unwrap();
    assert!(
        d.paint(&["--do", "dot #ffffff 2,2"])
            .contains("paints over it")
    );
    let now = d.picture("a.png");
    assert_eq!(now.pixel(5, 5), Some(Color::rgb(9, 8, 7)));
    assert_eq!(now.pixel(1, 1), Some(Color::rgb(0x50, 0x50, 0x50)));
    // And from then on it is known.
    assert!(!d.paint(&["--undo"]).contains("paints over it"));
    assert_eq!(d.picture("a.png"), image);
}

#[test]
fn a_painting_goes_into_another() {
    let d = Desk::new("paste");
    let mut other = Image::new(3, 2).unwrap();
    other.set_pixel(0, 0, Color::rgb(1, 2, 3));
    other.set_pixel(2, 1, Color::rgba(4, 5, 6, 128));
    std::fs::write(d.0.join("b.png"), other.to_png()).unwrap();
    d.paint(&["--new", "8x6", "--paste", "b.png", "4,3"]);
    let now = d.picture("a.png");
    assert_eq!(now.pixel(4, 3), Some(Color::rgb(1, 2, 3)));
    assert_eq!(now.pixel(6, 4), Some(Color::rgba(4, 5, 6, 128)));
    std::fs::write(d.0.join("b.png"), Image::new(3, 2).unwrap().to_png()).unwrap();
    assert!(d.fails(&["--paste", "b.png", "4,3"]).contains("empty"));
}

/// The brushes must go on painting what they painted: art made with them is kept.
#[test]
fn the_paintings_of_the_examples_are_painted_the_same() {
    for name in ["bookshop", "nadia"] {
        let d = Desk::new(name);
        let from = format!("{}/examples/atelier/{name}.png", env!("CARGO_MANIFEST_DIR"));
        std::fs::copy(&from, d.0.join("a.png")).unwrap();
        let before = d.picture("a.png");
        assert!(!d.paint(&["--do", "; again"]).contains("paints over it"));
        assert!(d.picture("a.png") == before, "{name}");
    }
}
