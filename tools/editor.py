"""Puts the site's song editor (editor.js) in the apps, so that it opens without a connection. Run: python tools/editor.py [folder of the site]"""
import pathlib, sys
here = pathlib.Path(__file__).parent.parent
code = (pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else here.parent / "tracker-player-site") / "editor.js").read_text("utf8").replace("\r\n", "\n")
page = (here / "editor/app.html").read_text("utf8").replace("\r\n", "\n").replace("/* editor.js */", code)
assert code in page and "</script" not in code and '"""#' not in page and "\\#(" not in page
android = here / "android/app/src/main/assets/editor.html"
android.parent.mkdir(exist_ok=True)
android.write_text(page, "utf8", newline="\n")
(here / "apple/App/EditorPage.swift").write_text('/** The song editor, made by tools/editor.py from editor/app.html and the site\'s editor.js. Do not change it here. */\nlet editorPage = #"""\n' + page + '\n"""#\n', "utf8", newline="\n")
