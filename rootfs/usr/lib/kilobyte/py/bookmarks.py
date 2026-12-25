#!/usr/bin/python3
"""Take the bookmarks of a Firefox profile over into a new one of Chromium.

    bookmarks.py FIREFOX-PROFILE CHROMIUM-PROFILE

For Megabyte's Browser, which was Firefox and is Chromium now. Firefox's own
file is only read; Chromium's is only written when it has none yet.
"""
import json
import os
import shutil
import sqlite3
import sys
import tempfile

MENU, TOOLBAR, UNFILED, MOBILE = "menu________", "toolbar_____", "unfiled_____", "mobile______"


def read(profile):
    """{parent: [(id, type, title, address, guid, when), ...]} and the four roots."""
    with tempfile.TemporaryDirectory() as d:
        # (a copy: Firefox may be running, and what it wrote last is beside it)
        for f in ("places.sqlite", "places.sqlite-wal"):
            if os.path.exists(os.path.join(profile, f)):
                shutil.copy(os.path.join(profile, f), d)
        db = sqlite3.connect(os.path.join(d, "places.sqlite"))
        rows = db.execute("SELECT b.id, b.type, b.parent, b.title, p.url, b.guid, b.dateAdded FROM moz_bookmarks b "
                          "LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.parent, b.position").fetchall()
        db.close()
    tree, roots = {}, {}
    for i, kind, parent, title, url, guid, when in rows:
        tree.setdefault(parent, []).append((i, kind, title or "", url or "", when or 0))
        if guid in (MENU, TOOLBAR, UNFILED, MOBILE):
            roots[guid] = i
    return tree, roots


def main(old, new):
    out = os.path.join(new, "Default", "Bookmarks")
    if os.path.exists(out) or not os.path.exists(os.path.join(old, "places.sqlite")):
        return
    tree, roots = read(old)
    count = [3]

    def stamp(when):                       # both count microseconds, from 1970 and from 1601
        return str(when + 11644473600000000)

    def inside(parent, deep=0):
        for i, kind, title, url, when in tree.get(parent, []):
            count[0] += 1
            me = {"id": str(count[0]), "name": title or url, "date_added": stamp(when)}
            if kind == 2 and deep < 30:
                children = list(inside(i, deep + 1))
                if children:
                    yield dict(me, type="folder", children=children)
            elif kind == 1 and url.startswith(("http:", "https:", "ftp:", "file:")):
                yield dict(me, type="url", url=url)

    def root(n, name, *guids):
        return {"id": str(n), "name": name, "type": "folder", "date_added": "0",
                "children": [b for g in guids if g in roots for b in inside(roots[g])]}

    bar, other = root(1, "Bookmarks bar", TOOLBAR), root(2, "Other bookmarks", MENU, UNFILED, MOBILE)
    if not bar["children"] and not other["children"]:
        return
    os.makedirs(os.path.dirname(out), mode=0o700, exist_ok=True)
    with open(out + ".new", "w") as f:
        json.dump({"checksum": "", "version": 1, "roots": {"bookmark_bar": bar, "other": other, "synced": root(3, "Mobile bookmarks")}}, f)
    os.replace(out + ".new", out)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
