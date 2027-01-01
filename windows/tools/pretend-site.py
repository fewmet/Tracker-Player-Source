#!/usr/bin/env python3
"""A pretend site for trying the native app without the real one: python3 tools/pretend-site.py [port].
Lists and lyrics come from fixtures/site.json.gz, the covers are made up, every song is the same quiet tone (needs ffmpeg and Pillow)."""
import gzip, hashlib, io, json, os, re, subprocess, sys, tempfile, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, urlparse
from PIL import Image, ImageDraw

data = json.load(gzip.open(os.path.join(os.path.dirname(__file__), "../fixtures/site.json.gz")))
lyrics = {x["name"]: x for x in data["lyrics"]}
song = os.environ.get("PRETEND_SONG") or os.path.join(tempfile.gettempdir(), "pretend-song.ogg")
if not os.path.exists(song):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=220:d=171,volume=0.2", "-ar", "48000", "-ac", "2", "-c:a", "libopus", "-b:a", "32k", song], check=True)
music = open(song, "rb").read()
tabs = lambda *names: [{"key": n.lower().replace(" ", ""), "name": n} for n in names]
artists = [dict(key="yeat", name="Yeat", theme="green", credits="Somebody & Friends", sections=tabs("Unreleased", "Released", "Recent", "Best Of", "Special")), dict(key="ken", name="Ken Carson", theme="crimson", sections=tabs("Unreleased", "Released")),
    dict(key="uzi", name="Lil Uzi Vert", accent="#b46cff", sections=tabs("Unreleased"))] + [dict(key=f"more{n}", name=f"Artist {n}", theme=t, sections=tabs("Unreleased", "Released")) for n, t in enumerate(["ice", "amber", "rose", "sand", "aqua", "copper", "indigo", "mono"])]
people, kept, shared, plays = {"Test": "password1"}, {}, {}, []

def year():
    # a made-up Wrapped with every card in it
    eras = [dict(artist="yeat", artistName="Yeat", era=e, n=412 - 55 * i) for i, e in enumerate(list(data["covers"]["yeat"]["found"])[:8])]
    songs = [dict(artist="yeat", artistName="Yeat", era=s["era"], name=s["name"], n=88 - 9 * i) for i, s in enumerate([s for s in data["lists"]["yeat"] if str(s.get("link", "")).startswith("/")][:5])]
    return dict(year=2027, over=True, username="Test", total=2417, enough=True, today=1829900000000, since=None, artistCount=9, eraCount=41, eras=[dict(eras[0], rank=3, of=812)] + eras[1:],
        artists=[dict(artist=a, name=n, n=k, era=eras[0]["era"] if a == "yeat" else "", **(dict(rank=17, of=2204) if a == "yeat" else {})) for a, n, k in (("yeat", "Yeat", 1702), ("ken", "Ken Carson", 390), ("uzi", "Lil Uzi Vert", 201), ("more1", "Artist 1", 80), ("more2", "Artist 2", 44))],
        type=dict(name="Late listener", why="51% of your plays were between 10 PM and 4 AM"), closest=dict(username="mira", eras=[dict(artist="yeat", era=e["era"]) for e in eras[:5]], of=8), songCount=512, songs=songs, minutes=6120, finished=71,
        months=[120, 180, 90, 210, 260, 301, 240, 199, 250, 287, 170, 110], hours=[190, 160, 120, 90, 40, 10, 5, 8, 20, 40, 60, 80, 90, 100, 110, 120, 130, 120, 110, 140, 160, 170, 180, 164], days=231, streak=19,
        busiest=dict(day="2027-06-11", n=61), first=dict(songs[1], at=1798765800000), newArtists=["Ken Carson", "Artist 1", "Artist 2"], made=dict(year=2021, share=0.44))

def picture(name):
    h = hashlib.sha256(name.encode()).digest()
    a, b, c = (tuple(h[i:i + 3]) for i in (0, 3, 6))
    im = Image.new("RGB", (480, 480), a); d = ImageDraw.Draw(im)
    d.ellipse((h[9], h[10], h[9] + 260, h[10] + 260), fill=b); d.rectangle((h[11], 300, h[11] + 200, 440), fill=c)
    out = io.BytesIO(); im.save(out, "JPEG", quality=88); return out.getvalue()

class Site(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def out(self, body, kind="application/json", status=200, **more):
        if not isinstance(body, bytes): body = json.dumps(body).encode()
        self.send_response(status); self.send_header("Content-Type", kind); self.send_header("Content-Length", str(len(body)))
        for k, v in more.items(): self.send_header(k.replace("_", "-"), v)
        self.end_headers(); self.wfile.write(body)
    def who(self): m = re.search("tp_session=(\\w+)", self.headers.get("Cookie") or ""); return m and m[1] in people and m[1] or None
    def do_GET(self):
        u = urlparse(self.path); q = {k: v[0] for k, v in parse_qs(u.query).items()}; p = u.path
        # with SITE=folder of the real site's files, the browser version can be opened beside the app
        file = os.path.join(os.environ.get("SITE", ""), "index.html" if p == "/" else p[1:])
        if os.environ.get("SITE") and re.fullmatch(r"/|/[\w-]+\.(js|css|png)", p) and os.path.isfile(file):
            return self.out(open(file, "rb").read(), {"js": "text/javascript", "css": "text/css", "png": "image/png"}.get(file.rsplit(".")[-1], "text/html; charset=utf-8"))
        if p == "/artists": return self.out({"defaultArtist": "yeat", "artists": artists})
        if p == "/artist-pics": return self.out({"photos": {a["key"]: "/pic?of=" + a["key"] for a in artists}})
        if p == "/pic" or p == "/sheet-image": return self.out(picture(u.query), "image/jpeg")
        if p == "/songs":
            a, s = q.get("artist"), q.get("section", "unreleased")
            lists = data["lists"]
            if a == "yeat": found = lists["yeat"] + lists["yeat-released"] if s == "all" else lists["yeat-released"] if s == "released" else lists["yeat"]
            else: found = [dict(x, artist=a, artistName=next((y["name"] for y in artists if y["key"] == a), "")) for x in lists["ken"]]
            return self.out(found)
        if p == "/animated-covers": return self.out({"covers": {era: "/animated-cover?era=" + str(n) for n, era in enumerate(data["covers"].get(q.get("artist"), {}).get("found", {})) if n % 2 == 0} if os.environ.get("PRETEND_FILM") else {}})
        if p == "/animated-cover": return self.out(open(os.environ["PRETEND_FILM"], "rb").read(), "video/mp4")
        if p == "/covers": c = data["covers"].get(q.get("artist"), {}); return self.out({"covers": c.get("found", {}), "pending": False})
        if p.startswith("/cover-links"): c = data["covers"].get("yeat" if p == "/cover-links.json" else p[13:-5], {}); return self.out({k: "/pic?of=" + quote(k) for k in c.get("hand", {})})
        if p.startswith("/song-length/"): return self.out({"seconds": 170.4})
        if p == "/lyrics": x = lyrics.get(q.get("title")) or next(iter(lyrics.values())); return self.out(x["lyrics"])
        if p.startswith("/lyric-times/"): x = next(iter(lyrics.values())); t = x.get("times") or x.get("ears"); return self.out(t or {}, status=200 if t else 404)
        if p.startswith("/lyric-ears/"): return self.out({"state": "none"})
        if re.match("/(stream|imgur|pixeldrain|exoshare)/", p):
            m = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "")
            if not m: return self.out(music, "audio/ogg", Accept_Ranges="bytes")
            a, b = int(m[1]), min(int(m[2] or len(music)), len(music) - 1)
            if a > b: return self.out(b"", status=416, Content_Range=f"bytes */{len(music)}")
            return self.out(music[a:b + 1], "audio/ogg", 206, Accept_Ranges="bytes", Content_Range=f"bytes {a}-{b}/{len(music)}")
        if p == "/donate-config": return self.out({"url": "https://example.com/give", "monthlyCost": 12})
        if p == "/api/me": w = self.who(); return self.out({"id": 7, "username": w})
        if p == "/api/me/wrapped/status": return self.out({"year": 2027, "show": bool(self.who())})
        if p == "/api/me/wrapped": return self.out(year())
        if p == "/api/me/data": w = self.who(); return self.out(kept.get(w, {"data": {}, "updated": 0}) if w else {"error": "Log in first."}, status=200 if w else 401)
        if p.startswith("/api/share/"): c = shared.get(p[11:]); return self.out({"playlist": c} if c else {"error": "gone"}, status=200 if c else 404)
        if p == "/api/leaderboard":
            top = [{"username": n, "n": k} for n, k in (("zuk", 1412), ("mira", 902), ("hallie", 377), ("oto", 25), ("pim", 1))]
            return self.out({"top": top, "listeners": 61, "me": {"rank": 12, "n": 3} if self.who() else None, "eras": [] if "era" in q else [{"era": e, "username": "zuk", "n": 88} for e in ("2 Alivë", "Up 2 Më", "Lyfë")], "myEras": {"Up 2 Më": 2}})
        self.out({"error": "not here"}, status=404)
    def do_PUT(self): self.do_POST()
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or "{}"); p = urlparse(self.path).path; w = self.who()
        if p in ("/api/auth/register", "/api/auth/login"):
            n = body["username"]
            if p.endswith("login") and people.get(n) != body["password"]: return self.out({"error": "Wrong username or password."}, status=401)
            people[n] = body["password"]; return self.out({"id": 7, "username": n}, Set_Cookie=f"tp_session={n}; Path=/")
        if p == "/api/auth/logout": return self.out({}, Set_Cookie="tp_session=; Path=/")
        if p == "/api/me/data": kept[w] = {"data": body["data"], "updated": 1}; return self.out({})
        if p == "/api/share": shared["ABC234"] = body["playlist"]; return self.out({"code": "ABC234"})
        if p == "/api/plays": plays.append(body); return self.out({"play": len(plays)})
        print(p, json.dumps(body)[:300], flush=True); self.out({})

if __name__ == "__main__": ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 4099), Site).serve_forever()
