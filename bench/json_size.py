"""Writes the figures as JSON, turns the JSON back into text, checks that both draw
the same pixels, and compares the sizes. Bytes, not tokens."""
import json, pathlib, subprocess, tempfile

root = pathlib.Path(__file__).resolve().parent.parent
art = root / "bench/art"
text = (art / "figure.spritebox").read_text()
figures, rows = [], None
for line in text.splitlines():
    words = line.split()
    if not words or words[0] == "import":
        continue
    if line.startswith("    "):
        rows.append(words[0])
        continue
    head = [w for w in words[1:] if "=" not in w]
    options = dict(w.split("=", 1) for w in words[1:] if "=" in w)
    if words[0] == "figure":
        figures.append({"name": head[0], "size": head[1], **options, "items": []})
    else:
        item = {"kind": words[0], "name": head[0]}
        if words[0] == "part":
            item["shape"] = head[1]
            if head[2:]:
                item["points"] = head[2:]
        else:
            rows = item["rows"] = []
        figures[-1]["items"].append({**item, **options})

compact = json.dumps({"figures": figures}, separators=(",", ":"))
pretty = json.dumps({"figures": figures}, indent=2)
lines = ["import palette.spritebox"]
opts = lambda d, skip: "".join(f" {k}={v}" for k, v in d.items() if k not in skip)
for f in json.loads(compact)["figures"]:
    lines.append(f"figure {f['name']} {f['size']}" + opts(f, ("name", "size", "items")))
    for i in f["items"]:
        lines.append(f"  {i['kind']} {i['name']}" + (f" {i['shape']}" if "shape" in i else "")
                     + "".join(f" {p}" for p in i.get("points", []))
                     + opts(i, ("kind", "name", "shape", "points", "rows")))
        lines += [f"    {r}" for r in i.get("rows", [])]


def look(path, out):
    subprocess.run([root / "target/release/spritebox", "look", path, "--out", out],
                   check=True, capture_output=True)
    return pathlib.Path(out).read_bytes()


with tempfile.TemporaryDirectory() as d:
    d = pathlib.Path(d)
    (d / "palette.spritebox").write_text((art / "palette.spritebox").read_text())
    (d / "back.spritebox").write_text("\n".join(lines) + "\n")
    same = look(art / "figure.spritebox", d / "a.png") == look(d / "back.spritebox", d / "b.png")
print("same pixels after the round trip:", same)
for name, t in (("text", text), ("json, compact", compact), ("json, indented", pretty)):
    print(f"{name}: {len(t.encode())} bytes, {len(t.encode()) / len(text.encode()):.2f}x")
grid = (art / "grid.spritebox").read_bytes()
print(f"grid text: {len(grid)} bytes, {len(grid) / len(text.encode()):.2f}x")
