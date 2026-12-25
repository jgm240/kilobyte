#!/usr/bin/python3
"""The helpers of News, Podcasts and Weather, without the Internet."""
import os
import socket
import sys
import urllib.error
import urllib.request

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../rootfs/usr/lib/kilobyte/py"))
import feeds  # noqa: E402
import news  # noqa: E402
import podcasts  # noqa: E402

tries = []


def flaky(req, timeout=0):
    tries.append(req)
    if len(tries) < 3:
        raise urllib.error.URLError(socket.gaierror(-5, "no"))
    return "ok"


def gone(req, timeout=0):
    tries.append(req)
    raise urllib.error.HTTPError("u", 404, "gone", {}, None)


# a name that is not found is looked up again, a missing page is not
urllib.request.urlopen = flaky
assert feeds.patient("x") == "ok" and len(tries) == 3
urllib.request.urlopen = gone
tries.clear()
try:
    feeds.patient("x")
    sys.exit("no error?")
except OSError as e:
    assert len(tries) == 1 and "any more" in feeds.trouble(e)

# an article: its words, headings and pictures, no menus or advertisements
PAGE = """<html><head><meta property="og:title" content="Title"><script type="application/ld+json">{"@type":
"NewsArticle","headline":"The headline","author":{"name":"Ann"},"datePublished":"2026-12-25T10:00:00Z"}</script></head>
<body><nav><p>%s</p></nav><article><p>First words, which are long enough to count as running text here.</p>
<img src="/a-768x415.jpg"><p>Second paragraph, <a href="x">with a link</a>, and more words to read in it.</p>
<img src="/b/a-1152x768.jpg"><h2>More</h2><ul><li>One point</li></ul><blockquote><p>Somebody said this, and it was
quite a long thing to say.</p></blockquote><div class="related-stories"><p>Not this one, whatever it says, it is only
an advertisement for more.</p></div></article></body></html>""" % ("Menu words, many of them, " * 20)
news.get = lambda u, *a: (u, PAGE.encode(), "utf-8")
news.from_feed = lambda link: None
art = news.article("https://x/y")
assert [k for k, _ in art] == list("TBPIPHLQN"), art
assert art[0][1] == "The headline" and not any("Menu" in t or "advert" in t for _, t in art)

RSS = b"""<rss version="2.0"><channel><title>Local</title><description>Words</description><item>
<title>A &amp;amp; B</title><link>/rel</link><pubDate>Fri, 25 Dec 2026 10:00:00 GMT</pubDate>
<description>&lt;b&gt;Hi&lt;/b&gt;</description><enclosure url="https://h/a.mp3" type="audio/mpeg"/></item>
<item><title>no link</title></item></channel></rss>"""
e = news.entries(RSS, "https://h/feed")
assert len(e) == 1 and e[0][:3] == ("https://h/rel", 1798192800, "A & B")
assert news.seconds("2026-12-25T11:00:00+01:00") == 1798192800 and news.seconds("soon") == 0
assert podcasts.about(RSS) == ("Local", "", "", "Words")
assert [x[0] for x in podcasts.episodes(RSS)] == ["https://h/a.mp3"]
print("News, Podcasts: fine")
