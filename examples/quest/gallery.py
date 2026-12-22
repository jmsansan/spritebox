"""Builds out/quest/index.html: the example game's animations, sheets, isometric art
and interface. Run `cargo build --release` first."""
import base64, pathlib, subprocess
from concurrent.futures import ThreadPoolExecutor

root = pathlib.Path(__file__).resolve().parents[2]
here, out = root / "examples/quest", root / "out/quest"
out.mkdir(parents=True, exist_ok=True)
tool = root / "target/release/spritebox"


def make(command, source, name, *rest):
    subprocess.run([tool, command, here / f"{source}.spritebox", *rest, "--out", out / name],
                   check=True, capture_output=True)


gifs = [("knight", "knight_idle", "En reposo"), ("knight", "knight_walk", "Caminar"),
        ("knight", "knight_attack", "Atacar"), ("monsters", "slime_hop", "Slime"),
        ("monsters", "bat_fly", "Murciélago"), ("monsters", "coin_spin", "Moneda"),
        ("iso", "walk_se", "Aldeano SE"), ("iso", "walk_sw", "Aldeano SO"),
        ("iso", "walk_ne", "Aldeano NE"), ("iso", "walk_nw", "Aldeano NO")]
iso = ["cottage", "tower", "well", "tree", "pine", "crate", "rock"]
states = ["normal", "hover", "pressed", "disabled"]
jobs = [("gif", s, f"{n}.gif", "--sprite", n, "--scale", "4") for s, n, _ in gifs]
jobs += [("gif", "iso", f"{n}.gif", "--sprite", n, "--scale", "4") for n in iso]
jobs += [("gif", "iso", "village.gif", "--sprite", "village", "--scale", "4")]
jobs += [("gif", "ui", f"button_{s}.gif", "--sprite", f"button.{s}", "--scale", "3") for s in states]
jobs += [("gif", "ui", "t_play.gif", "--sprite", "t_play", "--scale", "3")]
jobs += [("sheet", s, f"{s}_sheet.png") for s in ("knight", "monsters", "iso")]
jobs += [("render", "ui", f"{s}.png", "--screen", s, "--scale", "4") for s in ("hud", "inventory", "title")]
with ThreadPoolExecutor(4) as pool:
    list(pool.map(lambda j: make(*j), jobs))


def img(name, alt, extra=""):
    kind = "gif" if name.endswith("gif") else "png"
    data = base64.b64encode((out / name).read_bytes()).decode()
    return f'<img src="data:image/{kind};base64,{data}" alt="{alt}" {extra}>'


def card(name, label):
    return f"<figure>{img(name, label)}<figcaption>{label}</figcaption></figure>"


button = "".join(f'<span class="{s}">{img(f"button_{s}.gif", "")}</span>' for s in states[:3])
page = f"""<!doctype html><html lang="es"><meta charset="utf-8"><title>spritebox: el valle</title>
<meta name="viewport" content="width=device-width"><style>
body{{background:#221a44;color:#f6f2e4;font:16px/1.5 system-ui;margin:0 auto;max-width:1300px;padding:2rem 1rem}}
img{{image-rendering:pixelated;max-width:100%;height:auto;vertical-align:bottom}}h2{{color:#fff0a0;margin-top:3rem}}
.row{{display:flex;flex-wrap:wrap;gap:1rem;align-items:flex-end}}figure{{margin:0;background:#2a2f4a;padding:1rem}}
figcaption{{text-align:center;padding-top:.5rem}}.sheet{{background:#4a5675;padding:1rem;overflow:auto}}.sheet img{{max-width:none;zoom:2}}
button{{all:unset;position:relative;cursor:pointer;width:288px;height:60px;display:inline-block}}button>*{{position:absolute;inset:0}}
button .hover,button .pressed{{visibility:hidden}}button:hover .hover,button:focus-visible .hover{{visibility:visible}}
button:active .hover{{visibility:hidden}}button:active .pressed{{visibility:visible}}button .word{{top:14px}}button:active .word{{top:17px}}
</style><h1>El valle</h1>
<h2>Animaciones</h2><div class="row">{"".join(card(f"{n}.gif", l) for _, n, l in gifs)}</div>
<h2>Isométrico</h2>{img("village.gif", "Un pueblo isométrico")}
<div class="row">{"".join(card(f"{n}.gif", n) for n in iso)}</div>
<h2>Interfaz</h2><p>Un botón con sus estados: pasa por encima y púlsalo.</p>
<button aria-label="Continuar">{button}<span class="word">{img("t_play.gif", "")}</span></button>
<div class="row" style="margin-top:1rem">{"".join(card(f"{s}.png", s) for s in ("hud", "inventory", "title"))}</div>
<h2>Hojas de sprites</h2>
{"".join(f'<p>{s}_sheet.png</p><div class="sheet">{img(f"{s}_sheet.png", s)}</div>' for s in ("knight", "monsters", "iso"))}
</html>"""
(out / "index.html").write_text(page)
print(out / "index.html")
