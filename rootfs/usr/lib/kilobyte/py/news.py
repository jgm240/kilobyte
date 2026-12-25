#!/usr/bin/python3
"""News for Megabyte's News window: the sites, blogs and channels of
News Feeds (~/.config/newsboat/urls), and whole articles.

    news.py feeds            ADDRESS<TAB>NAME of each
    news.py add ADDRESS      follow a site, feed or YouTube channel
    news.py remove ADDRESS   do not any more
    news.py items [new]      what they have, newest first:
                             LINK<TAB>SECONDS<TAB>SOURCE<TAB>TITLE<TAB>PICTURE<TAB>FEED<TAB>SUMMARY
                             (kept for 15 minutes; "new" fetches again)
    news.py article LINK     the article, a piece a line: T title, B who and when,
                             I picture, H heading, P paragraph, Q quotation,
                             L point of a list, N a note about it

An article is read from the page itself: the part with the most running text.
If a feed brings more than the page shows, that is taken.
"""
import concurrent.futures
import email.utils
import hashlib
import html
import html.parser
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import feeds  # noqa: E402

URLS = os.path.join(os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config")), "newsboat", "urls")
CONF = os.path.join(os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config")), "kilobyte")
CACHE = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "kilobyte", "news")
USUAL = [("https://feeds.bbci.co.uk/news/world/rss.xml", "World news (BBC)"),
         ("https://github.com/jgm240/kilobyte/releases.atom", "Kilobyte releases")]
ATOM, MEDIA = "{http://www.w3.org/2005/Atom}", "{http://search.yahoo.com/mrss/}"
RSS1, DC = "{http://purl.org/rss/1.0/}", "{http://purl.org/dc/elements/1.1/}"
FULL = "{http://purl.org/rss/1.0/modules/content/}encoded"
FRESH = 15 * 60


def plain(text):
    """One line of text from a piece of HTML."""
    text = re.sub(r"(?is)<(script|style).*?</\1>", " ", text or "")
    text = html.unescape(re.sub(r"(?s)<[^>]*>", " ", text))
    return re.sub(r"\s+", " ", text.replace("\xad", "").replace("\u200b", "")).strip()


def get(url, seconds=20, most=6_000_000):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) Kilobyte News", "Accept-Language": "en,*;q=0.5"})
    with feeds.patient(req, seconds) as r:
        return r.geturl(), r.read(most), r.headers.get_content_charset()


# --- the list of feeds -------------------------------------------------------
def followed():
    try:
        with open(URLS, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        return list(USUAL)
    out = []
    for line in lines:
        m = re.match(r'\s*(https?://\S+)(.*)$', line)
        if m:
            name = re.search(r'"~([^"]*)"', m.group(2))
            out.append((m.group(1), name.group(1) if name else urllib.parse.urlsplit(m.group(1)).hostname or m.group(1)))
    return out


def start_list():
    if not os.path.exists(URLS):
        os.makedirs(os.path.dirname(URLS), exist_ok=True)
        with open(URLS, "w", encoding="utf-8") as f:
            f.write("# One feed per line: its address, then a name after ~ (News)\n")
            f.writelines('%s "~%s"\n' % u for u in USUAL)


def add(address):
    address = address.strip()
    if re.fullmatch(r"@[\w.-]+", address):
        address = "www.youtube.com/" + address
    feed, title = feeds.find(address)
    if not feed:
        sys.exit("There is no news feed at that address.")
    title = " ".join((title or feed).split()).replace('"', "'")[:60]
    start_list()
    if any(u == feed for u, _ in followed()):
        sys.exit('"%s" is in your news already.' % title)
    with open(URLS, "a", encoding="utf-8") as f:
        f.write('%s "~%s"\n' % (feed, title))
    print(feed + "\t" + title)


def remove(address):
    start_list()
    with open(URLS, encoding="utf-8") as f:
        lines = f.readlines()
    with open(URLS + ".new", "w", encoding="utf-8") as f:
        f.writelines(x for x in lines if x.split()[:1] != [address])
    os.replace(URLS + ".new", URLS)


# --- what they have --------------------------------------------------------------
def seconds(text):
    text = (text or "").strip()
    try:
        return int(email.utils.parsedate_to_datetime(text).timestamp())
    except (TypeError, ValueError, OverflowError):
        pass
    m = re.match(r"(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d):(\d\d)(?::(\d\d))?)?(?:\.\d+)?\s*(Z|[+-]\d\d:?\d\d)?", text)
    if not m:
        return 0
    v = [int(x or 0) for x in m.groups()[:6]]
    zone = m.group(7) or "Z"
    off = 0 if zone == "Z" else (1 if zone[0] == "+" else -1) * (int(zone[1:3]) * 3600 + int(zone[-2:]) * 60)
    import calendar
    return calendar.timegm((*v, 0, 0, 0)) - off


def picture(item, text, base):
    best, wide = "", -1
    for m in item.iter():
        if m.tag in (MEDIA + "content", MEDIA + "thumbnail") or m.tag == "enclosure":
            kind = (m.get("type") or "") + (m.get("medium") or "")
            url = m.get("url") or ""
            if url and (m.tag.endswith("thumbnail") or "image" in kind or re.search(r"\.(jpe?g|png|webp)(\?|$)", url, re.I)):
                w = int(re.sub(r"\D", "", m.get("width") or "") or 0)
                if w > wide:
                    best, wide = url, w
    if not best:
        m = re.search(r'<img[^>]+src=["\']([^"\']+)', html.unescape(text or ""))
        best = m.group(1) if m else ""
    return urllib.parse.urljoin(base, html.unescape(best)) if best else ""


def entries(data, url):
    """(link, seconds, title, picture, text of the feed)"""
    root = ET.fromstring(data)
    out = []
    for it in list(root.iter("item")) + list(root.iter(RSS1 + "item")):
        t = lambda *names: next((it.findtext(n) for n in names if it.findtext(n)), "")
        link = t("link", RSS1 + "link") or (it.findtext("guid") or "")
        body = max(t(FULL), t("description", RSS1 + "description"), key=len)
        out.append((urllib.parse.urljoin(url, link.strip()), seconds(t("pubDate", DC + "date")), plain(t("title", RSS1 + "title")), picture(it, body, url), body))
    for it in root.iter(ATOM + "entry"):
        links = it.findall(ATOM + "link")
        link = next((x.get("href") for x in links if x.get("rel", "alternate") == "alternate"), links[0].get("href") if links else "")
        body = max((it.findtext(ATOM + "content") or "", it.findtext(ATOM + "summary") or "", it.findtext(MEDIA + "group/" + MEDIA + "description") or ""), key=len)
        when = it.findtext(ATOM + "published") or it.findtext(ATOM + "updated")
        out.append((urllib.parse.urljoin(url, link or ""), seconds(when), plain(it.findtext(ATOM + "title")), picture(it, body, url), body))
    return [e for e in out if e[0].startswith("http") and e[0] != url and e[2]]


def cached(url):
    return os.path.join(CACHE, hashlib.sha1(url.encode()).hexdigest() + ".xml")


def load(url, again):
    path = cached(url)
    fresh = os.path.exists(path) and time.time() - os.path.getmtime(path) < (60 if again else FRESH)
    if not fresh:
        try:
            data = get(url)[1]
            ET.fromstring(data)
            new = "%s.%d" % (path, os.getpid())
            with open(new, "wb") as f:
                f.write(data)
            os.replace(new, path)
        except (OSError, ValueError, ET.ParseError):
            pass                                    # (what is there from before is better than nothing)
    with open(path, "rb") as f:
        return entries(f.read(), url)


def items(again):
    os.makedirs(CACHE, exist_ok=True)
    out, failed, seen = [], [], set()
    follow = followed()
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        for (url, name), job in [(f, pool.submit(load, f[0], again)) for f in follow]:
            try:
                for link, when, title, pic, body in job.result()[:80]:
                    if link not in seen:
                        seen.add(link)
                        out.append((link, when, name, title, pic, url, plain(body)[:400]))
            except (OSError, ValueError, ET.ParseError):
                failed.append(name)
    out.sort(key=lambda e: -min(e[1], time.time() + 3600))
    for e in out[:400]:
        print("\t".join(str(v).replace("\t", " ") for v in e))
    if failed:
        print("Not reached: " + ", ".join(failed), file=sys.stderr)
        if len(failed) == len(follow):
            sys.exit(1)


# --- a whole article -----------------------------------------------------------------
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
AWAY = {"script", "style", "noscript", "nav", "aside", "footer", "form", "button", "svg", "iframe", "select", "template", "dialog", "figcaption", "label"}
BLOCKS = {"p": "P", "h2": "H", "h3": "H", "h4": "H", "li": "L", "blockquote": "Q", "pre": "P"}
CHAFF = re.compile(r"(^|[-_ ])(comments?|share|sharing|social|related|recommend\w*|promo|newsletter|sidebar|cookie\w*|consent|advert\w*|ads?|sponsor\w*|breadcrumb\w*|tags|toolbar|menu|popup|modal|paywall|subscribe|outbrain|taboola|topic-list|most-read|read-more)([-_ ]|$)", re.I)


class Node:
    __slots__ = ("tag", "attrs", "parent", "children")

    def __init__(self, tag, attrs, parent):
        self.tag, self.attrs, self.parent, self.children = tag, attrs, parent, []


class Tree(html.parser.HTMLParser):
    """A page as a tree; forgiving."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = self.at = Node("root", {}, None)
        self.deep = 0

    def handle_starttag(self, tag, attrs):
        # (a new paragraph ends the last one)
        if tag in ("p", "li", "h2", "h3") and self.at.tag == tag:
            self.handle_endtag(tag)
        n = Node(tag, dict(attrs), self.at)
        self.at.children.append(n)
        if tag not in VOID and self.deep < 400:
            self.at, self.deep = n, self.deep + 1

    def handle_startendtag(self, tag, attrs):
        self.at.children.append(Node(tag, dict(attrs), self.at))

    def handle_endtag(self, tag):
        n = self.at
        while n and n.tag != tag:
            n = n.parent
        if n and n.parent:
            while self.at is not n.parent:
                self.at, self.deep = self.at.parent, self.deep - 1

    def handle_data(self, data):
        self.at.children.append(data)


def away(n):
    if n.tag in AWAY or "hidden" in n.attrs or n.attrs.get("aria-hidden") == "true":
        return True
    who = " ".join(filter(None, (n.attrs.get("class"), n.attrs.get("id"), n.attrs.get("role"), n.attrs.get("data-component"))))
    return bool(n.tag not in ("html", "body", "article", "main") and who and CHAFF.search(who))


def text_of(n, links=None):
    """The words in a node; links[0] gets how many letters of them are links."""
    out = []

    def go(k, link):
        for c in k.children:
            if isinstance(c, str):
                out.append(c)
                if link and links is not None:
                    links[0] += len(c.strip())
            elif c.tag == "br":
                out.append(" ")
            elif not away(c):
                go(c, link or c.tag == "a")
    go(n, False)
    return re.sub(r"\s+", " ", "".join(out)).strip()


def best_part(root):
    """The node with the most running text: paragraphs count for the ones they
    are in, a little less for every step up."""
    score = {}

    def go(n):
        if away(n):
            return
        for c in n.children:
            if isinstance(c, str):
                continue
            if c.tag in ("p", "pre", "blockquote"):
                links = [0]
                t = text_of(c, links)
                if len(t) > 40 and links[0] < len(t) * 0.5:
                    k, worth, worth_of = n, len(t) + 60 * t.count(","), 1.0
                    for _ in range(4):
                        if k is None:
                            break
                        score[k] = score.get(k, 0) + worth * worth_of
                        k, worth_of = k.parent, worth_of * 0.82
            go(c)
    go(root)
    for n in score:
        if n.tag in ("article", "main") or n.attrs.get("itemprop") == "articleBody":
            score[n] *= 1.25
    return max(score, key=score.get) if score else None


def pieces(n, base):
    """[(kind, text)] of a part of a page, in order."""
    out = []

    def go(k):
        loose = []

        def flush():
            t = re.sub(r"\s+", " ", " ".join(loose)).strip()
            loose.clear()
            if len(t) > 60 and k.tag in ("div", "section", "article", "td"):
                out.append(("P", t))
        for c in k.children:
            if isinstance(c, str):
                loose.append(c)
                continue
            if away(c):
                continue
            if c.tag == "img":
                src = c.attrs.get("src") or ""
                wide = re.sub(r"\D", "", c.attrs.get("width") or "")
                many = (c.attrs.get("srcset") or c.attrs.get("data-srcset") or "").split(",")
                if many and many[0].strip():
                    # (one that is about as wide as a page)
                    size = lambda s: int((re.search(r"\s(\d+)w", s) or [0, "0"])[1])
                    src = min(many, key=lambda s: abs(size(s) - 800)).split()[0]
                src = src or c.attrs.get("data-src") or ""
                if src and not src.startswith("data:") and not (wide and int(wide) < 120) and not re.search(r"(icon|logo|avatar|pixel|spacer|\.svg)", src, re.I):
                    out.append(("I", urllib.parse.urljoin(base, src)))
            elif c.tag in BLOCKS:
                if c.tag == "blockquote" or (c.tag == "li" and any(not isinstance(x, str) and x.tag in ("p", "ul", "ol") for x in c.children)):
                    inner = pieces(c, base)
                    out.extend((("Q" if c.tag == "blockquote" else "L") if a == "P" else a, b) for a, b in inner)
                    if inner:
                        continue
                for x in c.children:                    # (a picture in a paragraph)
                    if not isinstance(x, str) and x.tag in ("img", "picture", "figure"):
                        out.extend(pieces(_wrap(x), base))
                links = [0]
                t = text_of(c, links)
                if t and not (c.tag == "li" and links[0] > len(t) * 0.8) and not (len(t) < 200 and links[0] > len(t) * 0.9):
                    out.append((BLOCKS[c.tag], t))
            elif c.tag in ("a", "span", "b", "i", "em", "strong", "time", "small"):
                if any(not isinstance(x, str) and x.tag in ("img", "picture", "p", "div") for x in c.children):
                    go(c)
                else:
                    loose.append(text_of(c))
            else:
                flush()
                go(c)
        flush()
    go(n)
    return out


def _wrap(n):
    w = Node("x", {}, None)
    w.children = [n]
    return w


def meta(root):
    """What the page says about itself, and what its data for machines says."""
    m, data = {}, {}

    def go(n):
        for c in n.children:
            if isinstance(c, str):
                continue
            if c.tag == "meta":
                k = c.attrs.get("property") or c.attrs.get("name")
                if k and c.attrs.get("content"):
                    m.setdefault(k.lower(), c.attrs["content"])
            elif c.tag == "title":
                m.setdefault("title", text_of(c))
            elif c.tag == "script" and "ld+json" in (c.attrs.get("type") or ""):
                try:
                    look(json.loads("".join(x for x in c.children if isinstance(x, str)), strict=False))
                except ValueError:
                    pass
            go(c)

    def look(d):
        if isinstance(d, list):
            for x in d:
                look(x)
        elif isinstance(d, dict):
            look(d.get("@graph") or [])
            if "Article" in str(d.get("@type")) or "Posting" in str(d.get("@type")):
                for k in ("headline", "articleBody", "datePublished", "author", "isAccessibleForFree"):
                    if d.get(k) not in (None, ""):
                        data.setdefault(k, d[k])
    go(root)
    return m, data


def names(a):
    if isinstance(a, dict):
        a = a.get("name") or ""
    if isinstance(a, list):
        return ", ".join(filter(None, (names(x) for x in a)))[:120]
    a = str(a)
    return "" if a.startswith("http") else a


def from_feed(link):
    """What a feed itself brings of it."""
    for url, _ in followed():
        try:
            with open(cached(url), "rb") as f:
                for e in entries(f.read(), url):
                    if e[0] == link:
                        return e
        except (OSError, ET.ParseError):
            continue
    return None


def tree(text):
    t = Tree()
    try:
        t.feed(text)
        t.close()
    except (AssertionError, ValueError, RecursionError):
        pass
    return t.root


def video(link, known):
    out = [("T", known[2] if known else "A video"), ("B", when(known[1]) if known else "")]
    v = re.search(r"(?:v=|youtu\.be/|/shorts/)([\w-]{11})", link)
    if v:
        out.append(("I", "https://i.ytimg.com/vi/%s/hqdefault.jpg" % v.group(1)))
    if known and known[4]:
        out += [("P", x.strip()) for x in html.unescape(known[4]).split("\n") if x.strip()]
    return out


def when(s):
    return time.strftime("%-d %B %Y, %H:%M", time.localtime(s)) if s else ""


def article(link):
    known = from_feed(link)
    if urllib.parse.urlsplit(link).hostname in ("www.youtube.com", "youtube.com", "youtu.be", "m.youtube.com"):
        return video(link, known)
    note, body, m, data, base = "", [], {}, {}, link
    try:
        base, raw, charset = get(link)
        charset = charset or (re.search(rb'charset=["\']?([\w-]+)', raw[:3000]) or [0, b"utf-8"])[1].decode()
        try:
            page = raw.decode(charset, "replace")
        except LookupError:
            page = raw.decode("utf-8", "replace")
        root = tree(page)
        m, data = meta(root)
        part = best_part(root)
        body = pieces(part, base) if part else []
    except (OSError, ValueError) as e:
        note = "The whole article could not be fetched. " + feeds.trouble(e)
    size = lambda b: sum(len(t) for k, t in b if k in "PQL")
    if isinstance(data.get("articleBody"), str) and len(data["articleBody"]) > size(body) * 1.25:
        t = html.unescape(data["articleBody"])
        parts = [plain(x) for x in re.split(r"\n+|</p>", t) if plain(x)]
        if len(parts) == 1:                           # (all in one: a paragraph every few sentences)
            s = re.split(r"(?<=[.!?…][\"”’]?)\s+(?=[\"“A-ZÄÖÜÉ])", parts[0]) if len(parts[0]) > 500 else parts
            parts = [" ".join(s[i:i + 3]) for i in range(0, len(s), 3)]
        body = [("P", p) for p in parts]
    if known and known[4]:
        mine = pieces(tree(known[4]), link) or [("P", plain(known[4]))]
        if size(mine) > size(body) * 1.1:
            body = mine
    title = plain(str(data.get("headline") or m.get("og:title") or (known[2] if known else "") or m.get("title") or link))
    who = names(data.get("author") or m.get("author") or "")
    date = when(seconds(str(data.get("datePublished") or m.get("article:published_time") or "")) or (known[1] if known else 0))
    out = [("T", title), ("B", "   ".join(x for x in (who, date) if x))]
    top = m.get("og:image") or (known[3] if known else "")
    if top and not any(k == "I" for k, _ in body[:4]) and not re.search(r"fallback|placeholder|default[-_]", top):
        out.append(("I", urllib.parse.urljoin(base, top)))
    # the same twice, the title once more, and tiny pictures of the same thing go
    seen = {title}
    for k, t in body:
        # (the same picture in another size: photo-768x415.jpg, /1200/.../photo.jpg)
        name = re.sub(r"[-_]\d+x\d+(?=\.\w+$)", "", re.sub(r"[?#].*", "", t)).rsplit("/", 1)[-1] if k == "I" else t
        if name in seen:
            continue
        seen.add(name)
        out.append((k, t))
    if data.get("isAccessibleForFree") in (False, "False", "false"):
        note = "This site keeps a part of its articles for people who pay. The rest is on its page, after you log in there."
    elif not note and size(body) < 500:
        note = "There is not more text on the page than this. Its own page may show the rest."
    return out + ([("N", note)] if note else [])


def main(args):
    if args == ["feeds"]:
        for f in followed():
            print("\t".join(f))
    elif args[:1] == ["add"] and len(args) == 2:
        add(args[1])
    elif args[:1] == ["remove"] and len(args) == 2:
        remove(args[1])
    elif args[:1] == ["items"] and args[1:] in ([], ["new"]):
        items(bool(args[1:]))
    elif args[:1] == ["article"] and len(args) == 2:
        for k, t in article(args[1]):
            print(k + " " + re.sub(r"\s+", " ", t))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    sys.setrecursionlimit(5000)
    try:
        main(sys.argv[1:])
    except OSError as e:
        sys.exit(feeds.trouble(e))
