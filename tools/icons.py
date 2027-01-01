"""Takes the site's own icon drawings out of its page and writes them for every app: icons/icons.json (Windows), an asset catalog (Apple), vector drawables (Android).
Usage: icons.py path/to/index.html. An icon is found by the first letters of its drawing."""
import json, os, re, sys, xml.etree.ElementTree as ET

NAMES = {'<path d="M2 4.5L6 8.5': "pick", '<circle cx="12" cy="12" r="3.1"': "settings", '<circle cx="5.5" cy="12"': "more", '<circle cx="12" cy="12" r="8.6"': "info", '<path d="M3 6.5h11M3 12h11': "add_to_playlist",
    '<rect x="3.2" y="8.8"': "eras", '<path d="M4 5.5h9': "lyrics", '<path d="M10.2 13.8': "link", '<path d="M3 12h3l2.5-6': "scrobble", '<path d="M12 3.6v11': "save", '<path d="M14 4.6h5.4': "open_out", '<rect x="3.5" y="4"': "tracker",
    '<path d="M11.2 6.4v11.2': "back_song", '<path d="M6.6 4.6c0-1': "play", '<rect x="5.8" y="4"': "pause", '<path d="M2.8 6.4v11.2L11.2': "next_song", '<path d="M12 5.1v13.8': "volume", '<path d="M3 7h3.2': "shuffle", '<path d="M4 11.2V10a3.4': "loop", '<path d="M6 4v16': "sound", '<path d="M9.5 6h11M9.5 12h11M9.5 18h11': "queue",
    '<circle cx="11" cy="11"': "search", '<circle cx="12" cy="12" r="8.4"': "recent", '<path d="M8 4h8v5': "trophy", '<path d="M12 5v14M5 12h14': "plus", '<path d="M12 20s-7.4': "heart", '<path d="M12 4v11M7.5': "get_app", '<path d="M3 6h9M3 12h9': "library",
    '<circle cx="12" cy="12" r="9.2"': "notice", '<path d="M4.5 12.5l5 5': "check", '<path d="M6.5 6.5l11 11': "close", '<path d="M12 2.5a9.5': "clear", '<path d="M15 4.5L7.5': "back", '<path d="M9 5l7 7': "forward", '<path d="M4 6h10M4 11h10': "play_next",
    '<path d="M9.5 6h11M9.5 12h11M9.5 18h6': "to_queue", '<path d="M4.5 7h15': "delete", '<path d="M5 15l7-7': "up", '<path d="M5 9l7 7': "down", '<path d="M4 20h4L19 9': "edit", '<path d="M20 3.4v11.2': "note", '<rect x="4" y="7" width="16"': "drag", '<path d="M7 7l10 10': "remove"}
page = open(sys.argv[1], encoding="utf-8").read()
found = {}
for attributes, inner in re.findall(r"<svg\b([^>]*)>(.*?)</svg>", page, re.S):
    inner = re.sub(r"\s+", " ", inner).strip()
    name = next((n for start, n in NAMES.items() if inner.startswith(start)), None)
    if name and name not in found and "${" not in attributes + inner:
        look = dict(re.findall(r'([\w-]+)="([^"]*)"', attributes))
        found[name] = ({k: look[k] for k in ("viewBox", "fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin") if k in look}, inner)
missing = set(NAMES.values()) - set(found)
assert not missing, f"the site's page no longer has: {missing}"

def number(x): return f"{x:.4f}".rstrip("0").rstrip(".")
def path(e):
    """Every shape as path data, the one thing all three systems understand."""
    get = lambda k, d=0.0: float(e.get(k, d))
    if e.tag == "path": return e.get("d")
    if e.tag == "circle":
        x, y, r = get("cx"), get("cy"), get("r")
        return f"M{number(x - r)} {number(y)}a{number(r)} {number(r)} 0 1 0 {number(2 * r)} 0a{number(r)} {number(r)} 0 1 0 {number(-2 * r)} 0z"
    assert e.tag == "rect", e.tag
    x, y, w, h = get("x"), get("y"), get("width"), get("height"); r = min(get("rx"), w / 2, h / 2); n = number
    corner = lambda dx, dy: f"a{n(r)} {n(r)} 0 0 1 {n(dx)} {n(dy)}"
    return f"M{n(x + r)} {n(y)}h{n(w - 2 * r)}{corner(r, r)}v{n(h - 2 * r)}{corner(-r, r)}h{n(-(w - 2 * r))}{corner(-r, -r)}v{n(-(h - 2 * r))}{corner(r, -r)}z"

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
catalog, drawable = f"{root}/apple/App/Icons.xcassets", f"{root}/android/app/src/main/res/drawable"
for folder in (catalog, drawable, f"{root}/icons"): os.makedirs(folder, exist_ok=True)
def write(name, text):
    with open(name, "w", encoding="utf-8", newline="\n") as file: file.write(text)
note = {"info": {"author": "xcode", "version": 1}}
write(f"{catalog}/Contents.json", json.dumps(note))
everything = {}
for name, (look, inner) in sorted(found.items()):
    shapes = []
    for e in ET.fromstring(f"<g>{inner}</g>"):
        have = lambda k, d: e.get(k, look.get(k, d))
        shapes.append({"d": path(e), "fill": have("fill", "currentColor") != "none", "stroke": float(have("stroke-width", 1)) if have("stroke", "none") != "none" else 0, "round": have("stroke-linecap", "butt") == "round", "joined": have("stroke-linejoin", "miter") == "round"})
    size = float(look["viewBox"].split()[2]); everything[name] = {"size": size, "shapes": shapes}
    body = "".join(f'<path d="{s["d"]}" fill="{"#000" if s["fill"] else "none"}"' + (f' stroke="#000" stroke-width="{number(s["stroke"])}" stroke-linecap="{"round" if s["round"] else "butt"}" stroke-linejoin="{"round" if s["joined"] else "miter"}"' if s["stroke"] else "") + "/>" for s in shapes)
    folder = f"{catalog}/{name}.imageset"; os.makedirs(folder, exist_ok=True)
    write(f"{folder}/{name}.svg", f'<svg xmlns="http://www.w3.org/2000/svg" width="{number(size)}" height="{number(size)}" viewBox="{look["viewBox"]}">{body}</svg>\n')
    write(f"{folder}/Contents.json", json.dumps({"images": [{"filename": f"{name}.svg", "idiom": "universal"}], **note, "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template"}}, indent=1))
    lines = "".join(f'\n    <path android:pathData="{s["d"]}"' + (' android:fillColor="#FFF"' if s["fill"] else "") + (f' android:strokeColor="#FFF" android:strokeWidth="{number(s["stroke"])}"' + (' android:strokeLineCap="round"' if s["round"] else "") + (' android:strokeLineJoin="round"' if s["joined"] else "") if s["stroke"] else "") + "/>" for s in shapes)
    write(f"{drawable}/i_{name}.xml", f'<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="{number(size)}dp" android:height="{number(size)}dp" android:viewportWidth="{number(size)}" android:viewportHeight="{number(size)}">{lines}\n</vector>\n')
write(f"{root}/icons/icons.json", json.dumps(everything, indent=1))
print(len(everything), "icons")
