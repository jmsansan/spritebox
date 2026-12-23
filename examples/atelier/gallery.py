"""Builds out/atelier/index.html, a page with everything in this folder, moving.
Run `cargo build --release` first."""
import base64, pathlib, subprocess
from concurrent.futures import ThreadPoolExecutor

root = pathlib.Path(__file__).resolve().parents[2]
here, out = root / "examples/atelier", root / "out/atelier"
out.mkdir(parents=True, exist_ok=True)
tool = root / "target/release/spritebox"
moving = [("koi_swim", "Koi"), ("serpent_swim", "Bay serpent"), ("octopus_drift", "Octopus"),
          ("angler_lurk", "Anglerfish"), ("jelly_float", "Jellyfish"), ("turtle_walk", "Turtle"),
          ("crab_wave", "Crab"), ("fox_idle", "Fox")]
fish = ["clown", "tang", "puffer", "betta", "seahorse", "angel"]
things = ["bed", "bookcase", "rug", "fireplace", "aquarium"]
land = ["tree", "pine", "bush", "rock", "hut"]
jobs = [("gif", "creatures", n + ".gif", "--sprite", n, "--scale", "4") for n, _ in moving]
jobs += [("gif", "fish", n + ".gif", "--sprite", n, "--scale", "4") for n in fish]
jobs += [("gif", "room", n + ".gif", "--sprite", n, "--scale", "3") for n in things + ["fox_sleep"]]
jobs += [("gif", "room", "room.gif", "--sprite", "room", "--scale", "4")]
jobs += [("gif", "tiles", n + ".gif", "--sprite", n, "--scale", "3") for n in land]
jobs += [("render", "ui", n + ".png", "--screen", n, "--scale", "3") for n in ("decorate", "catch")]
jobs += [("render", "tiles", "isle_view.png", "--screen", "isle_view", "--scale", "4")]
walks = [(f"{p}_{d}", f"{p.capitalize()}, {w}") for p in ("bruno", "iris", "nilo", "zoe")
         for d, w in (("se", "right, near"), ("sw", "left, near"), ("ne", "right, far"), ("nw", "left, far"))]
jobs += [("gif", "folk", n + ".gif", "--sprite", n, "--scale", "3") for n, _ in walks]
jobs += [("gif", "street", "town.gif", "--sprite", "town", "--scale", "3")]
jobs += [("gif", "street", n + ".gif", "--sprite", n, "--scale", "3") for n in ("van", "cat_idle", "street_lamp", "postbox", "table_set")]
jobs += [("gif", "home", "home.gif", "--sprite", "home", "--scale", "3")]
jobs += [("gif", "duel", "ring.gif", "--sprite", "ring", "--scale", "3")]
jobs += [("gif", "village", "square.gif", "--sprite", "square", "--scale", "4")]
cast = ["pip", "lila", "astrid", "otis", "boris", "vera", "marga", "tobias", "eloy", "rosa", "kai", "ines"]
parade = [(f"{p}.walk.{d}", p.capitalize()) for p in cast for d in ("se", "nw")]
jobs += [("gif", "cast", n + ".gif", "--sprite", n, "--scale", "3") for n, _ in parade]
odd = [("isle_whale_swim", "Isle whale"), ("leaf_frog_wait", "Leaf frog"), ("axolotl_swim", "Axolotl"),
       ("kite_ray_fly", "Kite ray"), ("teapot_hermit_wave", "Teapot hermit"), ("puffer_scarf_float", "Puffer in a scarf"),
       ("narwhal_swim", "Narwhal"), ("lionfish_drift", "Lionfish"), ("duck_captain_salute", "Duck captain"), ("otter_float", "Otter")]
jobs += [("gif", "menagerie", n + ".gif", "--sprite", n, "--scale", "4") for n, _ in odd]
still = ["sofa", "armchair", "chair", "table", "shelf_case", "drawers_case", "wardrobe", "counter", "desk", "double_bed"]
turned = [f"{n}.{d}" for n in still for d in ("se", "sw", "nw", "ne")]
jobs += [("look", "furniture", "furniture.png", *[a for n in turned for a in ("--sprite", n)], "--scale", "2")]
jobs += [("sheet", "creatures", "creatures.png")]


def make(job):
    command, source, name, *rest = job
    subprocess.run([tool, command, here / f"{source}.spritebox", *rest, "--out", out / name],
                   check=True, capture_output=True)


with ThreadPoolExecutor(4) as pool:
    list(pool.map(make, jobs))


def img(name, alt):
    kind = name.rsplit(".", 1)[1]
    data = base64.b64encode((out / name).read_bytes()).decode()
    return f'<img src="data:image/{kind};base64,{data}" alt="{alt}">'


def cards(names):
    return '<div class="row">' + "".join(
        f"<figure>{img(n + '.gif', l)}<figcaption>{l}</figcaption></figure>" for n, l in names) + "</div>"


same = lambda names: [(n, n.replace("_", " ").capitalize()) for n in names]
page = f"""<!doctype html><html lang="en"><meta charset="utf-8"><title>spritebox atelier</title>
<meta name="viewport" content="width=device-width"><style>
body{{background:#f5ead9;color:#2b1a2e;font:16px/1.5 system-ui;margin:0 auto;max-width:1460px;padding:2rem 1rem}}
img{{image-rendering:pixelated;max-width:100%;height:auto;vertical-align:bottom}}h2{{margin-top:3rem}}
.row{{display:flex;flex-wrap:wrap;gap:1rem 2rem;align-items:flex-end}}figure{{margin:0}}
figcaption{{text-align:center;padding-top:.25rem}}.night{{background:#1c2350;padding:1rem;text-align:center}}
.sheet{{overflow:auto;background:#fffaf0;padding:1rem}}.sheet img{{max-width:none}}</style>
<h1>spritebox atelier</h1>
<h2>Villagers on their square</h2><div class="night">{img("square.gif", "Two villagers talk, one eats and a child walks by")}</div>
<h2>A corner of the town at night</h2><div class="night">{img("town.gif", "A cafe at night, with people passing by")}</div>
<h2>A flat, put together from the catalogue</h2><div class="night">{img("home.gif", "A flat with its neighbours")}</div>
<h2>Practice at the mushroom ring</h2><div class="night">{img("ring.gif", "A swordswoman strikes a large mushroom")}</div>
<h2>Walking in four directions</h2>{cards(walks)}
<h2>Twelve more, from templates</h2>{cards(parade)}
<h2>On the street</h2>{cards(same(["van", "cat_idle", "street_lamp", "postbox", "table_set"]))}
<h2>Catches with a story</h2>{cards(odd)}
<h2>Creatures</h2>{cards(moving)}
<h2>Isometric room</h2><div class="night">{img("room.gif", "An isometric room at night")}</div>
<h2>Interface</h2><p>{img("decorate.png", "Decorating the room")}</p><p>{img("catch.png", "A new catch")}</p>
<h2>Tileset</h2><p>{img("isle_view.png", "An island from above")}</p>{cards(same(land))}
<h2>Small fish</h2>{cards(same(fish))}
<h2>Furniture and characters</h2>{cards(same(things + ["fox_sleep"]))}
<h2>Furniture from its four sides</h2><div class="sheet">{img("furniture.png", "Each piece of furniture turned four ways")}</div>
<h2>Sprite sheet</h2><div class="sheet">{img("creatures.png", "Every creature's frames")}</div></html>"""
(out / "index.html").write_text(page)
print(out / "index.html")
