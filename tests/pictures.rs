//! Pictures read back as text, and art measured against them.

use spritebox::{
    Color, Document, ErrorCode, Image, ImportOptions, Limits, NoteCode, Reference, import_image,
    import_image_with,
};

fn options(set: impl FnOnce(&mut ImportOptions)) -> ImportOptions {
    let mut options = ImportOptions::default();
    set(&mut options);
    options
}

/// Numbers that look random and are the same each time.
fn noise(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed >> 16
}

/// Art where every pixel is one of a few colors, far from each other.
fn art(w: u32, h: u32) -> Image {
    let colors = [0x2b1a2e, 0xb13e53, 0xf5ead9, 0x3b5dc9, 0x38b764, 0xffcd75];
    let mut seed = 7;
    let mut image = Image::new(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            let c = colors[noise(&mut seed) as usize % colors.len()];
            let [_, r, g, b] = u32::to_be_bytes(c);
            image.set_pixel(x, y, Color::rgb(r, g, b));
        }
    }
    image
}

fn same(a: &Image, b: &Image) -> bool {
    (a.width(), a.height()) == (b.width(), b.height())
        && (0..a.height()).all(|y| (0..a.width()).all(|x| a.pixel(x, y) == b.pixel(x, y)))
}

/// The art enlarged by a fraction, each channel off by up to `off`.
fn damaged(image: &Image, by: f64, off: u32) -> Image {
    let size = |n: u32| (n as f64 * by).round() as u32;
    let mut out = Image::new(size(image.width()), size(image.height())).unwrap();
    let mut seed = 3;
    for y in 0..out.height() {
        for x in 0..out.width() {
            let from = |n: u32, most: u32| (((n as f64 + 0.5) / by) as u32).min(most - 1);
            let c = image.pixel(from(x, image.width()), from(y, image.height()));
            let mut c = c.unwrap();
            for v in [&mut c.r, &mut c.g, &mut c.b] {
                let by = (noise(&mut seed) % (2 * off + 1)) as i32 - off as i32;
                *v = (*v as i32 + by).clamp(0, 255) as u8;
            }
            out.set_pixel(x, y, c);
        }
    }
    out
}

#[test]
fn enlarged_art_comes_back_whole() {
    let own = art(40, 32);
    for by in [1, 2, 5] {
        let picture = own.scaled_with(by, &Limits::default()).unwrap();
        let made = import_image(&picture, &ImportOptions::default()).unwrap();
        assert_eq!((made.scale, made.exact), (by * 100, true));
        let document: Document = made.text.parse().unwrap();
        let sprite = document
            .sprite("art")
            .or(document.sprites().first())
            .unwrap();
        assert!(same(&sprite.render(), &own), "{by}");
    }
}

#[test]
fn fractions_and_losses_are_undone() {
    let own = art(48, 40);
    for by in [2.5, 3.4, 5.3] {
        let made = import_image(&damaged(&own, by, 3), &ImportOptions::default()).unwrap();
        assert!(!made.exact);
        assert!(
            made.scale.abs_diff((by * 100.0) as u32) <= 3,
            "{}",
            made.scale
        );
        assert_eq!((made.image.width(), made.image.height()), (48, 40));
        let near = |a: u8, b: u8| a.abs_diff(b) < 8;
        for y in 0..40 {
            for x in 0..48 {
                let (a, b) = (own.pixel(x, y).unwrap(), made.image.pixel(x, y).unwrap());
                assert!(
                    near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b),
                    "{x},{y}"
                );
            }
        }
        // Colors that only the loss made different are one again.
        let document: Document = made.text.parse().unwrap();
        assert!(colors(&document) <= 7);
    }
}

fn colors(document: &Document) -> usize {
    document.palettes()[0].colors().len()
}

fn fill(image: &mut Image, [x, y, w, h]: [u32; 4], c: Color) {
    for (px, py) in (y..y + h).flat_map(|py| (x..x + w).map(move |px| (px, py))) {
        image.set_pixel(px, py, c);
    }
}

/// Two dots, and a spark beside the second, on a plain page.
fn page(ground: Color) -> Image {
    let mut image = Image::new(40, 20).unwrap();
    fill(&mut image, [0, 0, 40, 20], ground);
    fill(&mut image, [3, 4, 6, 6], Color::rgb(200, 40, 40));
    fill(&mut image, [24, 4, 8, 8], Color::rgb(40, 40, 200));
    image.set_pixel(33, 3, Color::rgb(240, 240, 80));
    image
}

#[test]
fn drawings_are_told_apart_from_a_plain_ground() {
    let ground = Color::rgb(250, 250, 250);
    let made = import_image(&page(ground), &options(|o| o.name = "dots".into())).unwrap();
    assert_eq!(made.background, Some(ground));
    let names: Vec<&str> = made.sprites.iter().map(|s| s.0.as_str()).collect();
    // The spark goes with the dot it is near to.
    assert_eq!(names, ["dots_1", "dots_2"]);
    assert_eq!(made.sprites[1].1, [24, 3, 10, 9]);
    let kept = import_image(&page(ground), &options(|o| o.keep_background = true)).unwrap();
    assert_eq!((kept.background, kept.sprites.len()), (None, 1));
}

#[test]
fn sheets_are_cut_into_animations() {
    let mut sheet = Image::new(32, 16).unwrap();
    for (x, y) in [(2, 2), (10, 3), (18, 2), (2, 10), (11, 10)] {
        fill(&mut sheet, [x, y, 4, 4], Color::rgb(200, 40, 40));
    }
    let cut = options(|o| {
        o.cell = Some((8, 8));
        o.rows = vec!["walk".into()];
        o.name = "hero".into();
    });
    let made = import_image(&sheet, &cut).unwrap();
    assert_eq!(made.animations, ["walk", "hero_2"]);
    let document: Document = made.text.parse().unwrap();
    assert_eq!(document.animation("walk").unwrap().frames().len(), 3);
    assert_eq!(document.sprite("walk.2").unwrap().width(), 8);
}

#[test]
fn every_key_and_name_it_writes_is_read() {
    // As many colors as there may be, so that every key is used.
    let mut image = Image::new(16, 8).unwrap();
    for i in 0..128u32 {
        let c = Color::rgb(
            (i % 8 * 36) as u8,
            (i / 8 % 4 * 80) as u8,
            (i / 32 * 80) as u8,
        );
        image.set_pixel(i % 16, i / 16, c);
    }
    for name in ["art", "1up", "-", "_a", "layer", "palette"] {
        let all = options(|o| {
            o.colors = 128;
            o.keep_background = true;
            o.name = name.into();
        });
        let made = import_image(&image, &all).unwrap();
        assert!(made.exact);
        let document: Document = made.text.parse().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(same(&document.sprite(name).unwrap().render(), &image));
    }
    let few = options(|o| o.colors = 8);
    let made = import_image(&image, &few).unwrap();
    assert!(!made.exact);
    let document: Document = made.text.parse().unwrap();
    assert!(colors(&document) <= 9);
}

#[test]
fn what_cannot_be_imported_says_why() {
    let sheet = page(Color::TRANSPARENT);
    let code = |image: &Image, o: ImportOptions| import_image(image, &o).unwrap_err().code;
    let bad = ErrorCode::InvalidArgument;
    assert_eq!(code(&Image::new(8, 8).unwrap(), options(|_| ())), bad);
    assert_eq!(code(&sheet, options(|o| o.name = "a b".into())), bad);
    assert_eq!(code(&sheet, options(|o| o.name = String::new())), bad);
    assert_eq!(code(&sheet, options(|o| o.colors = 1)), bad);
    assert_eq!(code(&sheet, options(|o| o.scale = Some(0))), bad);
    assert_eq!(code(&sheet, options(|o| o.cell = Some((0, 8)))), bad);
    assert_eq!(code(&sheet, options(|o| o.cell = Some((80, 8)))), bad);
    let twice = options(|o| {
        o.cell = Some((40, 10));
        o.rows = vec!["a".into(), "a".into()];
    });
    assert_eq!(code(&sheet, twice), bad);
    let limit = |limits: Limits| {
        let made = import_image_with(&sheet, &ImportOptions::default(), &limits);
        made.unwrap_err().code
    };
    let plain = Limits::default;
    let few = Limits {
        max_definitions: 2,
        ..plain()
    };
    let short = Limits {
        max_text_bytes: 60,
        ..plain()
    };
    let small = Limits {
        max_sprite_side: 4,
        ..plain()
    };
    for limits in [few, short, small] {
        assert_eq!(limit(limits), ErrorCode::LimitExceeded);
    }
}

const BALL: &str = "palette p
  .  transparent
  k  #14101c
  ramp red abcde base=#b13e53
  ramp blue fghij base=#3b5dc9
figure ball 24x24 palette=p outline=k
  part ball ellipse at=12,12 r=9 ramp=red
figure other 24x24 palette=p outline=k
  part ball ellipse at=12,12 r=9 ramp=blue
";

#[test]
fn art_is_close_to_itself() {
    let document: Document = BALL.parse().unwrap();
    let ball = document.sprite("ball").unwrap().render();
    let picture = ball.scaled_with(4, &Limits::default()).unwrap();
    let reference = Reference::new(&picture).unwrap();
    assert_eq!(reference.scale(), 400);
    let own = document.compare(&["ball".into()], &reference).unwrap();
    assert_eq!((own.closeness, own.differences.len()), (100, 0));
    assert!(own.board.width() > 48);
    let other = document.compare(&["other".into()], &reference).unwrap();
    assert!(other.closeness < own.closeness);
    let codes: Vec<&str> = other.differences.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"missing_color") && codes.contains(&"strange_color"));
    let missing = document
        .compare(&["nobody".into()], &reference)
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::UnknownName);
    assert!(Reference::new(&Image::new(9, 9).unwrap()).is_err());
}

#[test]
fn a_critique_lets_pass_what_the_reference_does() {
    let flat = "palette p\n  .  transparent\n  k  #14101c\n  a  #b13e53\n  b  #d86070\n\
                figure s 32x32 palette=p outline=k\n  part s rect at=2,2 size=28x28 key=a\n  \
                part t rect at=2,2 size=28x3 key=b\n";
    let document: Document = flat.parse().unwrap();
    let is_flat = |c: spritebox::Critique| c.notes.iter().any(|n| n.code == NoteCode::Flat);
    assert!(is_flat(document.critique()));
    let picture = document.sprite("s").unwrap().render();
    let reference = Reference::new(&picture).unwrap();
    assert!(!is_flat(document.critique_like(&reference)));
}
