"""Builds a page to vote each brief drawn two ways, in random order, without knowing
which is which. The key is shown after the last vote.

    python3 bench/blind.py                     # bench/art: grid and figure
    python3 bench/blind.py bench/trial plain guided    # any folder and two files
"""
import base64, json, pathlib, random, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "out" / "bench"
out.mkdir(parents=True, exist_ok=True)
folder, *methods = sys.argv[1:] or ["bench/art", "grid", "figure"]
folder = root / folder
page_name = "blind.html" if folder.name == "art" else f"{folder.name}.html"
briefs = [
    [c.strip() for c in line.strip("|\n ").split("|")]
    for line in (root / "bench/BRIEFS.md").read_text().splitlines()
    if line.startswith("| ") and not line.startswith(("| Name", "| ---"))
]


walk = folder.name != "art"
if walk:
    briefs.append(["goblin_walk", "32x32", "A looping animation: a goblin with a club walking to the right"])


def picture(method, name):
    animated = name.endswith("_walk")
    path = out / f"{folder.name}-{method}-{name}.{'gif' if animated else 'png'}"
    subprocess.run(
        [root / "target/release/spritebox", "gif" if animated else "look",
         folder / f"{method}.spritebox", "--sprite", name, "--scale", "6", "--out", path],
        check=True, capture_output=True)
    kind = "gif" if animated else "png"
    return f"data:image/{kind};base64," + base64.b64encode(path.read_bytes()).decode()


items = []
for name, size, brief in briefs:
    order = list(methods)
    random.SystemRandom().shuffle(order)
    items.append({"name": name, "brief": brief, "images": [picture(m, name) for m in order],
                  "key": base64.b64encode(",".join(order).encode()).decode()})
page = """<!doctype html><html lang="es"><meta charset="utf-8"><title>Comparación a ciegas</title>
<meta name="viewport" content="width=device-width">
<style>body{background:#16171c;color:#eee;font:16px/1.5 system-ui;max-width:1100px;margin:2rem auto;padding:0 1rem}
img{image-rendering:pixelated;max-width:100%;display:block;margin:.3rem 0 1rem}
section{border-top:1px solid #444;padding:1rem 0}button{font:inherit;padding:.4rem 1rem;margin-right:.5rem;cursor:pointer}
button[aria-pressed=true]{background:#f0b541;color:#111}pre{background:#222;padding:1rem;white-space:pre-wrap}</style>
<h1>Comparación a ciegas</h1><p>Elige en cada encargo el dibujo que usarías en un juego.</p>
<main></main><pre id="result" aria-live="polite">Faltan votos.</pre><script>
const items=DATA,votes={},main=document.querySelector('main');
items.forEach((it,i)=>{const s=document.createElement('section');
s.innerHTML=`<h2>${i+1}. ${it.name}</h2><p>${it.brief}</p>A<img alt="Opción A" src="${it.images[0]}">B<img alt="Opción B" src="${it.images[1]}">`;
['A','Empate','B'].forEach(v=>{const b=document.createElement('button');b.textContent=v;b.setAttribute('aria-pressed',false);
b.onclick=()=>{votes[i]=v;s.querySelectorAll('button').forEach(o=>o.setAttribute('aria-pressed',o===b));show()};s.append(b)});main.append(s)});
function show(){const n=Object.keys(votes).length;if(n<items.length){result.textContent=`Faltan ${items.length-n} votos.`;return}
const t={empate:0};const lines=items.map((it,i)=>{const k=atob(it.key).split(',');
const w=votes[i]==='Empate'?'empate':k[votes[i]==='A'?0:1];t[w]=(t[w]||0)+1;return `${it.name}: ${w}`});
result.textContent=lines.join('\\n')+'\\n\\nTotal: '+Object.entries(t).map(([k,n])=>`${k} ${n}`).join(', ')}
</script></html>"""
(out / page_name).write_text(page.replace("DATA", json.dumps(items)))
print(out / page_name)
