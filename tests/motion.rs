//! Motion with intent: poses from key to key, loose ends that come late, trails and
//! effects.

use spritebox::{Document, Error, ErrorCode, Limits, LintCode, LintOptions, check};

const PALETTE: &str = "import spritebox:people
palette p
  .  transparent
  k  #14101c
  w  #ffffff
  ramp red abcd base=#b13e53
  ramp sea efgh base=#3b7dd8
  ramp skin lmnop base=#e0a070
  ramp wood qrstu base=#8a5a3a
";
/// A stick held at its bottom, on a block.
const POST: &str = "figure post 40x40 outline=none
  part block rect at=16,34 size=8x6 key=k
  part stick rect at=19,10 size=2x24 key=w
";
const HERO: &str = "palette=p outline=k skin=skin hair=wood line=k glint=w iris=g legs=sea \
shoes=wood cloth=red trim=sea leather=wood tie=red metal=sea";

fn doc(text: &str) -> Document {
    match format!("{PALETTE}{text}").parse() {
        Ok(doc) => doc,
        Err(e) => panic!("{e}"),
    }
}

fn motion(header: &str, lines: &str) -> Document {
    doc(&format!("{POST}motion m post {header}\n{lines}"))
}

#[track_caller]
fn fails(text: &str, code: ErrorCode, says: &str) {
    let errors = check(&format!("{PALETTE}{text}"), &Limits::default());
    let found = errors
        .iter()
        .any(|e| e.code == code && e.to_string().contains(says));
    assert!(found, "no {code:?} with {says:?} in {errors:?}");
}

fn rows(doc: &Document, name: &str) -> Vec<String> {
    let s = doc.sprite(name).unwrap_or_else(|| panic!("no {name}"));
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

/// The first column of the topmost row with a key.
fn tip(doc: &Document, name: &str, key: char) -> (usize, usize) {
    let rows = rows(doc, name);
    let y = rows.iter().position(|r| r.contains(key)).unwrap();
    (rows[y].find(key).unwrap(), y)
}

fn count(doc: &Document, name: &str, keys: &str) -> usize {
    let rows = rows(doc, name);
    let all = rows.iter().flat_map(|r| r.chars());
    all.filter(|c| keys.contains(*c)).count()
}

fn tips(header: &str, lines: &str, frames: usize) -> Vec<usize> {
    let made = motion(header, lines);
    (1..=frames)
        .map(|i| tip(&made, &format!("m.{i}"), 'w').0)
        .collect()
}

#[test]
fn keys_say_where_a_part_is_and_how_it_gets_there() {
    let slide = |way: &str| {
        tips(
            "once frames=5",
            &format!("  move stick 1:0,0 5:16,0{way}\n"),
            5,
        )
    };
    assert_eq!(slide(":even"), [19, 23, 27, 31, 35]);
    assert_eq!(slide(":hold"), [19, 19, 19, 19, 35]);
    let (ease, hit, settle, over) = (slide(""), slide(":hit"), slide(":settle"), slide(":over"));
    for way in [&ease, &hit, &settle, &over] {
        assert_eq!((way[0], way[4]), (19, 35), "{way:?}");
    }
    assert_eq!(ease, slide(":ease"));
    // Slow at both ends; late and sudden; early and slow at the end; past it and back.
    assert!(ease[1] < 23 && ease[3] > 31, "{ease:?}");
    assert!(hit[2] < 27, "{hit:?}");
    assert!(settle[2] > 27, "{settle:?}");
    assert!(over.iter().any(|x| *x > 35), "{over:?}");
}

#[test]
fn the_first_and_the_last_key_hold() {
    let line = "  move stick 3:0,0 5:8,0:even\n";
    assert_eq!(
        tips("once frames=8", line, 8),
        [19, 19, 19, 23, 27, 27, 27, 27]
    );
    let made = motion("once frames=8", line);
    assert!(!made.animation("m").unwrap().looping());
    assert!(motion("frames=8", line).animation("m").unwrap().looping());
}

#[test]
fn a_pose_can_be_held() {
    let made = motion(
        "once frames=5 ticks=2",
        "  move stick 1:0,0 5:8,0\n  hold 2 9\n  hold 4-5 6\n",
    );
    let ticks: Vec<u32> = made
        .animation("m")
        .unwrap()
        .frames()
        .iter()
        .map(|f| f.ticks())
        .collect();
    assert_eq!(ticks, [2, 9, 2, 6, 6]);
}

#[test]
fn stretching_keeps_what_stands_on_the_ground() {
    let made = motion("once frames=3", "  stretch all 1:1,1 2:1.5,0.5 3:1,1\n");
    let height = |i: u32| tip(&made, &format!("m.{i}"), 'w').1;
    assert!(height(2) > height(1) + 8);
    assert_eq!(rows(&made, "m.1"), rows(&made, "post"));
    assert_eq!(rows(&made, "m.3"), rows(&made, "post"));
    assert!(rows(&made, "m.2")[39].contains('k'));
}

#[test]
fn another_sprite_takes_the_place_of_some_frames() {
    let other = "figure back 40x40 outline=none\n  part b rect at=4,4 size=9x9 key=a\n";
    let made = doc(&format!(
        "{POST}{other}motion m post once frames=4\n  use 2-3 back\n"
    ));
    for (frame, sprite) in [(1, "post"), (2, "back"), (3, "back"), (4, "post")] {
        let shown = made.animation("m").unwrap().frames()[frame - 1].sprite();
        assert_eq!(rows(&made, shown), rows(&made, sprite));
    }
}

#[test]
fn loose_parts_come_late() {
    let flag = |drag: &str| {
        doc(&format!(
            "figure f 60x40 outline=none
  part pole rect at=8,4 size=2x34 key=k
  part flag tube 10,8,2 10,16,2 10,24,2 key=w{drag}
motion m f once frames=8
  move all 1:0,0 4:20,0:even 8:20,0
"
        ))
    };
    let right = |d: &Document, i: u32| {
        // Of its loose end.
        rows(d, &format!("m.{i}"))
            .iter()
            .rev()
            .find_map(|r| r.rfind('w'))
            .unwrap()
    };
    let (stiff, loose) = (flag(""), flag(" drag=2,0"));
    // Behind while it moves, and there in the end.
    assert!(right(&loose, 4) + 3 < right(&stiff, 4));
    assert_eq!(right(&loose, 8), right(&stiff, 8));
    assert_eq!(rows(&loose, "m.1"), rows(&stiff, "m.1"));
    // Without a motion it is the same figure.
    assert_eq!(rows(&loose, "f"), rows(&stiff, "f"));
}

#[test]
fn a_blade_leaves_a_trail() {
    let made = motion(
        "once frames=6",
        "  turn stick 1:-60 4:60:even at=20,34\n  trail stick 2-4 ramp=red fade=2\n",
    );
    let red = |i: u32| count(&made, &format!("m.{i}"), "abcd");
    assert_eq!(red(1), 0);
    assert!(red(3) > 40 && red(4) > 40);
    assert!(red(5) < red(4));
    // Its own layer, below the figure.
    let layers: Vec<_> = made.sprite("m.4").unwrap().layer_names().collect();
    let place = |n: &str| layers.iter().position(|l| *l == Some(n)).unwrap();
    assert!(place("trail") < place("parts"), "{layers:?}");
}

#[test]
fn every_effect_is_born_and_gone() {
    for line in [
        "slash a r=20,8 from=150 to=400 ramp=red rim=w",
        "stab a turn=20 long=30 ramp=red",
        "burst a r=12 rays=6 long=18 ramp=red",
        "ring a r=20,8 ramp=red",
        "dust a r=14,4 ramp=red",
        "sparks a r=20 fall=10 ramp=red outline=none",
        "blast a r=14 ramp=red",
    ] {
        let made = doc(&format!("effect e 64x48 frames=8 outline=none\n  {line}\n"));
        let drawn: Vec<usize> = (1..=8)
            .map(|i| count(&made, &format!("e.{i}"), "abcd"))
            .collect();
        let most = *drawn.iter().max().unwrap();
        assert!(most > 12, "{line}: {drawn:?}");
        assert!(drawn[7] < most, "{line}: {drawn:?}");
        let animation = made.animation("e").unwrap();
        assert!(!animation.looping());
        assert!(animation.frames().iter().all(|f| f.ticks() == 3));
        // The same text, the same pixels.
        let again = doc(&format!("effect e 64x48 frames=8 outline=none\n  {line}\n"));
        assert_eq!(made, again);
    }
}

#[test]
fn effect_lines_have_their_frames_and_seeds() {
    let made = doc("effect e 40x40 loop frames=10 ticks=2
  blast a r=12 ramp=red during=4-8 seed=1
effect f 40x40 frames=10
  blast a r=12 ramp=red during=4-8 seed=2
");
    assert_eq!(count(&made, "e.3", "abcd"), 0);
    assert!(count(&made, "e.5", "abcd") > 0);
    assert_eq!(count(&made, "e.9", "abcd"), 0);
    assert!(made.animation("e").unwrap().looping());
    assert_ne!(rows(&made, "e.5"), rows(&made, "f.5"));
}

#[test]
fn mistakes_in_motions_and_effects_are_named() {
    let bad = |lines: &str, code, says: &str| {
        fails(
            &format!("{POST}motion m post once frames=6\n  {lines}\n"),
            code,
            says,
        );
    };
    bad("move stick 1:0,0 9:4,0", ErrorCode::InvalidArgument, "6");
    bad("move stick 4:0,0 2:4,0", ErrorCode::InvalidArgument, "2");
    bad("turn stick 1:0 4:9:bounce", ErrorCode::Syntax, "bounce");
    bad("turn nobody 1:0 4:9", ErrorCode::UnknownName, "nobody");
    bad(
        "stretch all 1:1,1 3:900,1",
        ErrorCode::InvalidArgument,
        "8 times",
    );
    bad("hold 1-9 4", ErrorCode::InvalidArgument, "9");
    bad("use 2 nobody", ErrorCode::UnknownName, "nobody");
    bad(
        "trail nobody 1-3 ramp=red",
        ErrorCode::UnknownName,
        "nobody",
    );
    bad(
        "trail stick 1-3 ramp=nobody",
        ErrorCode::UnknownName,
        "nobody",
    );
    let effect = |line: &str, code, says: &str| {
        fails(&format!("effect e 32x32\n  {line}\n"), code, says);
    };
    effect("boom a r=4 ramp=red", ErrorCode::Syntax, "boom");
    effect("ring a r=4", ErrorCode::Syntax, "ramp");
    effect("ring a r=4 ramp=nobody", ErrorCode::UnknownName, "nobody");
    effect("ring a r=4 ramp=red turn=3", ErrorCode::Syntax, "turn");
    effect("burst a r=4,2 ramp=red", ErrorCode::Syntax, "one radius");
    effect(
        "ring a r=4 wide=-1 ramp=red",
        ErrorCode::InvalidArgument,
        "wide",
    );
    effect(
        "ring a r=4 ramp=red during=3-20",
        ErrorCode::InvalidArgument,
        "8",
    );
    fails("effect e 32x32\n", ErrorCode::Syntax, "needs lines");
    fails(
        "effect e 32x32 frames=99\n  ring a r=4 ramp=red\n",
        ErrorCode::InvalidArgument,
        "32",
    );
}

#[test]
fn a_flash_and_a_fade() {
    let made = doc(&format!(
        "{POST}sprite white = post:fill(a)\nsprite half = post:fade(50)\nsprite gone = post:fade(100)\nsprite all = post:fade(0)\n"
    ));
    let whole = count(&made, "post", "kw");
    assert_eq!(count(&made, "white", "a"), whole);
    assert_eq!(count(&made, "white", "kw"), 0);
    let half = count(&made, "half", "kw");
    assert!(
        half > whole / 3 && half < whole * 2 / 3,
        "{half} of {whole}"
    );
    assert_eq!(count(&made, "gone", "kw"), 0);
    assert_eq!(rows(&made, "all"), rows(&made, "post"));
    fails(
        &format!("{POST}sprite s = post:fill(Z)\n"),
        ErrorCode::UnknownName,
        "Z",
    );
    assert!(
        !check(
            &format!("{PALETTE}{POST}sprite s = post:fade(101)\n"),
            &Limits::default()
        )
        .is_empty()
    );
}

#[test]
fn an_action_plays_once_from_its_own_start() {
    // Two frames of 6 ticks, from the third of an iso of 3 ticks a frame.
    let made = doc(&format!(
        "{POST}motion m post once frames=3 ticks=6
  move stick 1:0,0 2:6,0:hold 3:12,0:hold
iso scene 40x40 origin=20,38 frames=12 ticks=3
  sprite a m.* at=0,0,0 during=3-12
"
    ));
    let xs: Vec<usize> = (3..=12)
        .map(|i| tip(&made, &format!("scene.{i}"), 'w').0)
        .collect();
    let start = xs[0];
    let moved: Vec<usize> = xs.iter().map(|x| x - start).collect();
    assert_eq!(moved, [0, 0, 6, 6, 12, 12, 12, 12, 12, 12]);
    assert_eq!(count(&made, "scene.2", "w"), 0);
}

#[test]
fn an_iso_has_up_to_128_frames() {
    let iso = |n: u32| format!("iso s 8x8 origin=4,4 frames={n}\n  ball b at=0,0,0 r=2 ramp=red\n");
    assert_eq!(doc(&iso(128)).animation("s").unwrap().frames().len(), 128);
    fails(&iso(129), ErrorCode::InvalidArgument, "128");
}

#[test]
fn fighters_strike_from_the_sides_they_are_asked_for() {
    let hero = |more: &str, wear: &str| {
        doc(&format!(
            "character a adult {HERO} {more}\n  wear shirt\n  wear trousers\n  wear face\n{wear}"
        ))
    };
    let made = hero(
        "trail=red sides=se,nw actions=ready,slash",
        "  wear sword\n",
    );
    for (side, there) in [("se", true), ("nw", true), ("sw", false), ("ne", false)] {
        assert!(made.sprite(&format!("a.{side}")).is_some());
        assert_eq!(made.animation(&format!("a.slash.{side}")).is_some(), there);
    }
    assert!(made.animation("a.ready.se").unwrap().looping());
    let slash = made.animation("a.slash.se").unwrap();
    assert!(!slash.looping());
    let trails = |d: &Document| {
        let layers = |s: &spritebox::Sprite| s.layer_names().any(|l| l == Some("trail"));
        d.sprites()
            .iter()
            .filter(|s| s.name().starts_with("a.slash.se") && layers(s))
            .count()
    };
    assert!(trails(&made) >= 2);
    // Without a color for it there is none.
    assert_eq!(trails(&hero("sides=se actions=slash", "  wear sword\n")), 0);
    // Turning round, it is seen from behind.
    let whirl = hero("sides=se actions=whirl", "");
    let frames = whirl.animation("a.whirl.se").unwrap().frames().len();
    let faces: Vec<bool> = (1..=frames)
        .map(|i| {
            let shown = whirl.animation("a.whirl.se").unwrap().frames()[i - 1].sprite();
            count(&whirl, shown, "w") > 0
        })
        .collect();
    assert!(
        faces[0] && faces[frames - 1] && faces.contains(&false),
        "{faces:?}"
    );
}

#[test]
fn every_weapon_and_action_of_the_library_is_drawn() {
    let actions = "ready,slash,backslash,thrust,slam,whirl,cast,hurt,fall,jump";
    for arm in ["sword", "dagger", "axe", "spear", "shield", "staff"] {
        let gem = if arm == "staff" { " gem=red" } else { "" };
        let text = format!(
            "character a strong {HERO} trail=red sides=sw actions={actions}\n  wear long_scarf\n  wear sash\n  wear {arm}{gem}\n"
        );
        let made = doc(&text);
        for action in actions.split(',') {
            let name = format!("a.{action}.sw");
            assert!(
                made.animation(&name).unwrap().frames().len() >= 6,
                "{arm} {name}"
            );
        }
    }
}

#[test]
fn trails_and_effects_are_not_judged_as_shapes() {
    let made = doc(&format!(
        "character a adult {HERO} trail=red sides=se actions=slash\n  wear sword\n\
effect e 64x48\n  ring r r=20,8 ramp=red outline=none during=1-3\n  dust d r=12,4 ramp=sea\n"
    ));
    let odd = made
        .lint(&LintOptions::default())
        .count(LintCode::InconsistentOutline);
    assert_eq!(odd, 0);
}

#[test]
fn the_duel_is_drawn() {
    let read = |n: &str| std::fs::read_to_string(format!("examples/atelier/{n}"));
    let mut load = |n: &str| read(n).map_err(|e| Error::new(ErrorCode::Io, e.to_string()));
    let text = read("duel.spritebox").unwrap();
    let duel = Document::parse_with_loader(&text, &Limits::default(), &mut load).unwrap();
    assert_eq!(duel.animation("ring").unwrap().frames().len(), 96);
    // Its heads are shapes that turn, and are drawn anew in each frame.
    let notes = duel.critique().notes;
    let left = notes.iter().find(|n| n.code != spritebox::NoteCode::Boil);
    assert!(left.is_none(), "{left:?}");
}

#[test]
fn the_motions_and_effects_of_the_guide_are_read() {
    let guide = include_str!("../docs/figures.md").replace("\r\n", "\n");
    let block = |first: &str| {
        let found = guide.split("```text\n").find(|b| b.starts_with(first));
        found.unwrap().split("```").next().unwrap().to_owned()
    };
    let mut load = |n: &str| {
        std::fs::read_to_string(format!("examples/atelier/{n}"))
            .map_err(|e| Error::new(ErrorCode::Io, e.to_string()))
    };
    let text = format!(
        "import palette.spritebox\n{}{}",
        block("figure guard"),
        block("effect blow")
    );
    let made = Document::parse_with_loader(&text, &Limits::default(), &mut load).unwrap();
    assert_eq!(made.animations().len(), 2);
}
