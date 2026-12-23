//! Characters from bodies, items and actions, and what figures gained for them.

use spritebox::{Document, Error, ErrorCode, Limits, NoteCode, check, check_with_loader, library};

const PALETTE: &str = "import spritebox:people
palette p
  .  transparent
  k  #14101c
  w  #ffffff
  ramp red abcde base=#b13e53
  ramp blue fghij base=#3b5dc9
  ramp skin lmnop base=#e0a070
  ramp wood qrstu base=#8a5a3a
";
const COLORS: &str = "palette=p outline=k skin=skin hair=wood line=k glint=w iris=g \
legs=blue shoes=wood cloth=red trim=blue leather=wood tie=red";

fn person(name: &str, body: &str, more: &str) -> String {
    format!("character {name} {body} {COLORS}{more}\n")
}

fn doc(text: &str) -> Document {
    match format!("{PALETTE}{text}").parse() {
        Ok(doc) => doc,
        Err(e) => panic!("{e}"),
    }
}

fn errors(text: &str) -> Vec<Error> {
    check(&format!("{PALETTE}{text}"), &Limits::default())
}

fn rows(doc: &Document, name: &str) -> Vec<String> {
    let s = doc.sprite(name).unwrap_or_else(|| panic!("no {name}"));
    (0..s.height())
        .map(|y| (0..s.width()).map(|x| s.key(x, y).unwrap_or('.')).collect())
        .collect()
}

/// Left, top, right and bottom of what is drawn.
fn bounds(rows: &[String]) -> (usize, usize, usize, usize) {
    let drawn = |r: &&String| r.chars().any(|c| c != '.');
    let top = rows.iter().position(|r| drawn(&r)).unwrap();
    let bottom = rows.iter().rposition(|r| drawn(&r)).unwrap();
    let left = rows.iter().filter_map(|r| r.find(|c| c != '.')).min();
    let right = rows.iter().filter_map(|r| r.rfind(|c| c != '.')).max();
    (left.unwrap(), top, right.unwrap(), bottom)
}

fn count(rows: &[String], keys: &str) -> usize {
    let all = rows.iter().flat_map(|r| r.chars());
    all.filter(|c| keys.contains(*c)).count()
}

const DRESSED: &str =
    "  wear trousers\n  wear shirt\n  wear shoes\n  wear face\n  wear hair_short\n";

#[test]
fn a_character_has_four_sides_and_its_actions() {
    let made = doc(&person(
        "ada",
        "adult",
        "\n  wear trousers\n  wear shirt\n  wear face",
    ));
    for side in ["se", "sw", "nw", "ne"] {
        assert!(made.sprite(&format!("ada.{side}")).is_some());
        for action in ["walk", "idle"] {
            let name = format!("ada.{action}.{side}");
            assert!(made.animation(&name).unwrap().frames().len() > 1, "{name}");
        }
        assert!(made.animation(&format!("ada.run.{side}")).is_none());
    }
    // The face is seen from the front only.
    assert!(count(&rows(&made, "ada.se"), "w") > 0);
    assert_eq!(count(&rows(&made, "ada.ne"), "w"), 0);
    // The other way round is the same shape, lit from the same side.
    let (se, sw) = (rows(&made, "ada.se"), rows(&made, "ada.sw"));
    let drawn = |r: &String| -> Vec<bool> { r.chars().map(|c| c != '.').collect() };
    let turned = |r: &String| -> Vec<bool> { drawn(r).into_iter().rev().collect() };
    assert!(se.iter().map(drawn).eq(sw.iter().map(turned)));
    let flipped: Vec<String> = sw.iter().map(|r| r.chars().rev().collect()).collect();
    assert_ne!(se, flipped);
}

#[test]
fn actions_are_chosen() {
    let made = doc(&person("ada", "adult", " actions=wave,run"));
    assert_eq!(made.animations().len(), 8);
    assert!(made.animation("ada.wave.se").is_some());
    let still = doc(&person("ada", "adult", " actions=none"));
    assert_eq!((still.animations().len(), still.sprites().len()), (0, 4));
}

#[test]
fn bodies_differ_in_their_shape() {
    let size = |body: &str| {
        let made = doc(&person("a", body, " actions=none"));
        let b = bounds(&rows(&made, "a.se"));
        (b.2 - b.0 + 1, b.3 - b.1 + 1)
    };
    let adult = size("adult");
    assert!(size("child").1 + 8 < adult.1);
    assert!(size("tall").1 > adult.1);
    assert!(size("strong").0 > adult.0);
    assert!(size("round").0 > adult.0);
    // A body from another one changes only what it says.
    let own = "body big 40x62 from=adult\n  torso wide=1.5\n";
    let made = doc(&format!("{own}{}", person("a", "big", " actions=none")));
    let b = bounds(&rows(&made, "a.se"));
    assert!(b.2 - b.0 + 1 > adult.0);
    assert_eq!(b.3 - b.1 + 1, adult.1);
}

#[test]
fn clothes_take_colors_from_the_character_or_their_own() {
    let shown = |wear: &str| {
        let text = person("a", "adult", &format!(" actions=none\n  wear {wear}"));
        let made = rows(&doc(&text), "a.se");
        (count(&made, "abcde"), count(&made, "fghij"))
    };
    let ((red, _), (none, blue)) = (shown("shirt"), shown("shirt main=blue"));
    assert!(
        red > 40 && blue > 40 && none < red / 2,
        "{red} {none} {blue}"
    );
}

#[test]
fn canvases_grow_to_what_is_worn() {
    let height = |more: &str| {
        let made = doc(&person("a", "adult", &format!(" actions=none{more}")));
        let shown = rows(&made, "a.se");
        // Nothing touches the edge.
        let b = bounds(&shown);
        assert!(
            b.0 > 0 && b.1 > 0 && b.2 + 1 < shown[0].len(),
            "{more} {b:?}\n{}",
            shown.join("\n")
        );
        shown.len()
    };
    assert!(height("\n  wear pointed_hat") > height(""));
}

#[test]
fn a_character_draws_layers_of_its_own() {
    let own = " actions=none\n  over front\n    part badge ellipse at=20,34 r=2 ramp=blue";
    let made = doc(&person("a", "adult", own));
    assert!(count(&rows(&made, "a.se"), "fghij") > 4);
    assert_eq!(count(&rows(&made, "a.ne"), "fghij"), 0);
}

#[test]
fn errors_say_what_there_is() {
    let one = |text: &str, code: ErrorCode, says: &str| {
        let found = errors(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        assert_eq!(found[0].code, code, "{text}: {}", found[0].message);
        assert!(found[0].message.contains(says), "{}", found[0].message);
        assert!(found[0].file.is_none() && found[0].position.is_some());
    };
    let lines = PALETTE.lines().count();
    one(&person("a", "giant", ""), ErrorCode::UnknownName, "adult");
    one(
        &person("a", "adult", " actions=fly"),
        ErrorCode::UnknownName,
        "walk",
    );
    one(
        &person("a", "adult", " actions=run,run"),
        ErrorCode::DuplicateName,
        "twice",
    );
    one(
        &person("a", "adult", "\n  wear crown"),
        ErrorCode::UnknownName,
        "cape",
    );
    one(
        &person("a", "adult", "\n  wear cape\n  wear cape"),
        ErrorCode::DuplicateName,
        "twice",
    );
    one(
        &person("a", "adult", "\n  wear shirt sole=red"),
        ErrorCode::UnknownName,
        "main",
    );
    one(
        &person("a", "adult", "\n  carry cape"),
        ErrorCode::Syntax,
        "wear",
    );
    let found = errors(&person("a", "adult", "\n  wear shirt\n  wear crown"));
    let at = found[0].position.unwrap();
    assert_eq!((at.line, at.column), (lines + 3, 8));
    one(
        "body b 40x62 from=nobody\n",
        ErrorCode::UnknownName,
        "nobody",
    );
    one(
        "body b 40x62 from=adult\n  legs tall=9\n",
        ErrorCode::InvalidArgument,
        "0.3",
    );
    one(
        "body b 40x62 from=adult\n  legs long=1\n",
        ErrorCode::Syntax,
        "tall=",
    );
    one(
        "item i main=trim\n  knee\n    part a ellipse at=1,1 r=1 ramp=main\n",
        ErrorCode::Syntax,
        "torso",
    );
    one("item i\n", ErrorCode::Syntax, "layers");
    one(
        "item cape\n  head\n    part a ellipse at=1,1 r=1 ramp=main\n",
        ErrorCode::DuplicateName,
        "cape",
    );
    // An action is read when someone does it.
    let act = |line: &str| {
        format!(
            "action hop frames=4 ticks=4\n  {line}\n{}",
            person("a", "adult", " actions=hop")
        )
    };
    one(&act("swing knee 10"), ErrorCode::UnknownName, "near_shin");
    one(&act("jump head 10"), ErrorCode::Syntax, "swing");
}

#[test]
fn without_the_library_a_character_says_where_bodies_are() {
    let found = check(
        "palette p\n  k #000000\ncharacter a adult palette=p\n",
        &Limits::default(),
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("spritebox:people"));
}

#[test]
fn a_missing_color_is_said_where_it_is_worn() {
    let start = PALETTE.lines().count();
    let base = "character a adult palette=p outline=k skin=skin hair=wood cloth=red";
    let one = |text: &str, line: usize, column: usize, says: &str| {
        let found = errors(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        assert!(found[0].message.contains(says), "{}", found[0].message);
        let at = found[0].position.unwrap();
        assert_eq!(
            (found[0].file.as_deref(), at.line, at.column),
            (None, start + line, column)
        );
    };
    one(
        &format!("{base}\n  wear shirt\n  wear hair_bun\n"),
        3,
        8,
        "add `tie=`",
    );
    one(&format!("{base}\n  wear face\n"), 2, 8, "add `");
    one(&format!("{base} tie=pink\n"), 1, 73, "blue, red");
    one(
        &format!("{base}\n  wear shirt main=pink\n"),
        2,
        19,
        "blue, red",
    );
}

#[test]
fn the_library_comes_with_the_crate() {
    let people = library("people").unwrap();
    assert!(people.contains("\nbody adult") && library("aliens").is_none());
    let mut asked = Vec::new();
    let text = format!("{PALETTE}{}", person("a", "adult", " actions=none"));
    let found = check_with_loader(&text, &Limits::default(), &mut |n| {
        asked.push(n.to_owned());
        Ok(String::new())
    });
    // No loader is asked for it.
    assert!(found.is_empty() && asked.is_empty());
    let found = check("import spritebox:aliens\n", &Limits::default());
    assert_eq!(found.len(), 1);
}

#[test]
fn many_characters_meet_a_limit() {
    let some: String = (0..12)
        .map(|i| person(&format!("a{i}"), "adult", &format!("\n{DRESSED}")))
        .collect();
    let text = format!("{PALETTE}{some}");
    // Each makes 4 sprites, and 8 animations of 8 frames.
    let few = Limits {
        max_definitions: 300,
        ..Limits::default()
    };
    // The lines of the figures, though they are never written.
    let short = Limits {
        max_text_bytes: 48 << 10,
        ..Limits::default()
    };
    assert!(check(&text, &Limits::default()).is_empty());
    for limits in [few, short] {
        let found = check(&text, &limits);
        assert!(
            found.iter().any(|e| e.code == ErrorCode::LimitExceeded),
            "{found:?}"
        );
    }
}

#[test]
fn the_cast_is_told_apart() {
    let text = std::fs::read_to_string("examples/atelier/cast.spritebox").unwrap();
    let mut load = |n: &str| {
        std::fs::read_to_string(format!("examples/atelier/{n}"))
            .map_err(|e| Error::new(ErrorCode::Io, e.to_string()))
    };
    let cast = Document::parse_with_loader(&text, &Limits::default(), &mut load).unwrap();
    assert_eq!(cast.animations().len(), 12 * 8);
    assert!(
        cast.critique()
            .notes
            .iter()
            .all(|n| n.code != NoteCode::Alike)
    );
    // The same person in other colors is not another character.
    let two = person(
        "a",
        "adult",
        " actions=none\n  wear shirt\n  wear hair_short",
    ) + &person(
        "b",
        "adult",
        " actions=none\n  wear shirt main=blue\n  wear hair_short main=red",
    );
    let notes = doc(&two).critique().notes;
    assert!(notes.iter().any(|n| n.code == NoteCode::Alike));
}

#[test]
fn figures_mirror_turn_and_change_keys() {
    let base = "  part arm rect at=2,2 size=8x2 ramp=red\n  pixels dot at=2,6\n    kw\n";
    let made = doc(&format!(
        "figure f 16x12 palette=p outline=none light=front\n{base}\
         figure m 16x12 palette=p outline=none light=front mirror=yes\n{base}\
         figure n 16x12 palette=p outline=none\n  pixels dot at=2,6 keys=k:red@0,w:blue@-1\n    kw\n\
         motion t f frames=4 ticks=4\n  turn arm 90 at=2,3\n"
    ));
    let (f, m) = (rows(&made, "f"), rows(&made, "m"));
    assert_eq!(f[6].find("kw"), Some(2), "{f:#?}");
    assert_eq!(m[6].find("wk"), Some(12));
    assert_eq!(rows(&made, "n")[6].find("aj"), Some(2));
    // Past the end of a ramp is its end, as ramps have as many shades as they like.
    let far = "figure f 8x8 palette=p outline=none\n  pixels a at=1,1 keys=k:red@9\n    k\n";
    assert_eq!(rows(&doc(far), "f")[1].find('e'), Some(1));
    // Turned and kept so: tall now, in every frame.
    for frame in made.animation("t").unwrap().frames() {
        let b = bounds(&rows(&made, frame.sprite()));
        assert!(b.3 >= 9, "{b:?}");
    }
    let bad = |line: &str| {
        let found = errors(&format!(
            "figure f 8x8 palette=p\n  pixels a at=1,1 {line}\n    k\n"
        ));
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        found[0].code
    };
    assert_eq!(bad("keys=k:red@x"), ErrorCode::InvalidArgument);
    assert_eq!(bad("keys=k:nothing@1"), ErrorCode::UnknownName);
    bad("keys=k");
}

#[test]
fn the_bodies_and_clothes_of_the_guide_are_read() {
    let guide = include_str!("../docs/figures.md").replace("\r\n", "\n");
    let own = guide
        .split("```text\n")
        .find(|b| b.starts_with("body giant"))
        .unwrap();
    let own = own.split("```").next().unwrap();
    let worn = "\n  wear trousers\n  wear crown gem=blue";
    let made = doc(&format!(
        "{own}{}",
        person("g", "giant", &format!(" actions=nod{worn}"))
    ));
    // The jewel is a shade of the color given to it, and the crown is over the head.
    let shown = rows(&made, "g.se");
    assert!(
        shown[..30].iter().any(|r| r.contains('i')),
        "{}",
        shown.join("\n")
    );
    assert_eq!(made.animations().len(), 4);
}

const VILLAGE: &str = include_str!("../examples/atelier/village.spritebox");

#[test]
fn villagers_keep_their_heads_from_every_side() {
    let made: Document = VILLAGE
        .replace("\r\n", "\n")
        .parse()
        .unwrap_or_else(|e| panic!("{e}"));
    for who in ["mara", "ibo", "sena", "pip"] {
        for side in ["s", "se", "e", "ne", "n", "nw", "w", "sw"] {
            let still = rows(&made, &format!("{who}.{side}"));
            let (_, top, _, _) = bounds(&still);
            // The top of the head, that nothing covers.
            let hair = |rows: &[String], top: usize| -> Vec<String> {
                let cut = |r: &String| r.trim_matches('.').to_owned();
                rows[top..top + 9].iter().map(cut).collect()
            };
            let walk = made.animation(&format!("{who}.walk.{side}")).unwrap();
            for frame in walk.frames() {
                let drawn = rows(&made, frame.sprite());
                assert_eq!(hair(&drawn, bounds(&drawn).1), hair(&still, top));
            }
        }
    }
    let notes = made.critique().notes;
    assert!(notes.iter().all(|n| n.code != NoteCode::Boil));
}

#[test]
fn sides_may_be_eight_or_those_of_a_view_from_above() {
    let sides = |more: &str| {
        let made = doc(&person(
            "a",
            "adult",
            &format!(" actions=walk{more}\n{DRESSED}"),
        ));
        let names = made.animations().iter().map(|a| a.name().to_owned());
        names.collect::<Vec<_>>()
    };
    assert_eq!(sides("").len(), 4);
    assert_eq!(sides(" sides=all").len(), 8);
    let above = sides(" sides=s,e,n,w");
    assert_eq!(above.len(), 4);
    assert!(above.contains(&"a.walk.n".to_owned()));
    let found = errors(&person("a", "adult", " sides=up\n  wear shirt"));
    assert!(found[0].message.contains("ne, n, nw"), "{found:?}");
}

#[test]
fn every_action_is_done_by_the_villagers_and_the_people() {
    let everyday = "chat,bow,cheer,surprise,sigh,stretch,sleep,drink,eat";
    let made = doc(&person(
        "a",
        "adult",
        &format!(" sides=se,s actions={everyday}\n{DRESSED}"),
    ));
    assert_eq!(made.animations().len(), 18);
    // What is drunk is seen only then.
    let village: Document = VILLAGE.replace("\r\n", "\n").parse().unwrap();
    let colors = village
        .palettes()
        .iter()
        .find(|p| p.name() == "village")
        .unwrap();
    let red = colors.ramp("red").unwrap().keys().to_vec();
    let mug = |name: &str| {
        let keys: String = red.iter().collect();
        count(&rows(&village, name), &keys)
    };
    assert_eq!(mug("mara.walk.se.1"), 0);
    assert!(mug("mara.drink.se.1") > 10 && mug("mara.drink.s.8") > 10);
    // From behind, the hands that talk are in front of the body, out of sight.
    let skin = colors.ramp("fair").unwrap().keys().to_vec();
    let skin: String = skin.iter().collect();
    let hands = |name: &str| {
        let drawn = rows(&village, name);
        count(&drawn[bounds(&drawn).1 + 28..], &skin)
    };
    assert!(hands("mara.chat.sw.4") > 0);
    assert_eq!(hands("mara.chat.ne.4"), 0);
    assert!(library("villagers").unwrap().contains("\nbody villager"));
}
