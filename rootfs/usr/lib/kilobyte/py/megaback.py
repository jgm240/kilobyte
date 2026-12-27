#!/usr/bin/python3
"""The network side of Megabyte's own programs: they draw, this talks. Lines
of JSON go both ways, one a line.

    megaback.py messenger             the people on this network (messenger.py)
    megaback.py irc HOST PORT NICK ROOM [plain]
    megaback.py mail                  the account in ~/.pinerc (IMAP and SMTP)
"""
import json
import os
import queue
import re
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
out_lock = threading.Lock()


def say(what, **more):
    line = json.dumps({"is": what, **more})
    with out_lock:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


def orders():
    """What the program wants, until it is closed."""
    for line in sys.stdin:
        try:
            yield json.loads(line)
        except ValueError:
            pass


def clean(t):
    return re.sub(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]", "", str(t))


# --- messenger ----------------------------------------------------------------
def messenger():
    import messenger as m
    events = queue.Queue()
    try:
        net = m.Net(events)
    except OSError as e:
        return say("error", text="Messenger cannot use the network: %s" % e)
    chat = m.Chat(None, net, events)
    offers = {}
    say("me", name=net.name, received=m.RECEIVED)

    def people():
        say("people", list=[{"id": i, "name": p["name"], "host": p["host"]} for i, p in chat.people()])

    def listen():
        n = 0
        while True:
            ev = events.get()
            if ev[0] == "msg":
                who = chat.name_of(ev[1])
                pid = m.EVERYONE if ev[3] else ev[1]
                chat.chosen = None
                chat.add(pid, who, ev[2])
                m.kbui.play_sound("message.wav")
                say("msg", to=pid, who=who, text=ev[2], time=time.strftime("%H:%M"))
            elif ev[0] == "offer":
                n += 1
                offers[n] = ev[4]
                say("offer", n=n, who=chat.name_of(ev[1]), name=ev[2], size=ev[3])
            elif ev[0] == "received":
                say("msg", to=ev[1], who=chat.name_of(ev[1]), text="[sent you %s: it is in Documents/Received]" % ev[2], time=time.strftime("%H:%M"))
            elif ev[0] in ("note", "sent"):
                say("note", text=ev[1])
            people()

    threading.Thread(target=listen, daemon=True).start()
    people()
    for o in orders():
        do = o.get("do")
        if do == "history":
            say("history", to=o["to"], list=[list(x) for x in chat.history(o["to"])])
        elif do == "text":
            chat.chosen, chat.status = o["to"], ""
            chat.send(clean(o["text"]))
            if chat.status:
                say("note", text=chat.status)
            else:
                say("msg", to=o["to"], who=net.name, text=o["text"], time=time.strftime("%H:%M"), mine=True)
        elif do == "file":
            chat.chosen = o["to"]
            chat.send_file(o["path"])
            say("note", text=chat.status)
        elif do == "answer" and o.get("n") in offers:
            offers.pop(o["n"]).put(bool(o.get("yes")))
        elif do == "name":
            net.rename(o["name"])
            say("me", name=net.name, received=m.RECEIVED)
    net.close()


# --- chat rooms (IRC) -------------------------------------------------------------
def irc(host, port, nick, room, plain=False):
    import socket
    import ssl
    try:
        s = socket.create_connection((host, int(port)), timeout=20)
        if not plain:
            s = ssl.create_default_context().wrap_socket(s, server_hostname=host)
    except (OSError, ValueError) as e:
        return say("error", text="%s does not answer: %s" % (host, e))
    s.settimeout(None)
    lock = threading.Lock()
    me = [nick]
    names = {}

    def send(line):
        with lock:
            s.sendall(re.sub(r"[\r\n]+", " ", line).encode("utf-8")[:500] + b"\r\n")

    def listen():
        try:
            for raw in s.makefile("rb"):
                handle(raw.decode("utf-8", "replace").rstrip("\r\n"))
        except (OSError, ValueError):
            pass
        say("error", text="The connection has ended.")

    def handle(line):
        who = ""
        if line.startswith("@"):
            line = line.partition(" ")[2]
        if line.startswith(":"):
            who, _, line = line[1:].partition(" ")
        head, colon, last = line.partition(" :")
        p = head.split()
        if colon:
            p.append(last)
        if not p:
            return
        cmd, a = p[0].upper(), p[1:]
        name = who.partition("!")[0]
        # colours and bold of other programs
        text = clean(re.sub(r"\x03\d{0,2}(,\d{1,2})?|[\x02\x0f\x16\x1d\x1f]", "", a[-1])) if a else ""
        t = time.strftime("%H:%M")
        if cmd == "PING":
            send("PONG :" + (a[-1] if a else ""))
        elif cmd == "001":
            me[0] = a[0]
            say("on", nick=me[0])
            send("JOIN " + room)
        elif cmd == "433":                                  # the name is taken
            me[0] += "_"
            send("NICK " + me[0])
        elif cmd in ("PRIVMSG", "NOTICE") and len(a) > 1:
            act = a[-1].startswith("\x01ACTION ")
            if a[-1].startswith("\x01") and not act:
                return
            if act:
                text = clean(a[-1][8:].strip("\x01"))
            where = a[0] if a[0][:1] in "#&" else (name if cmd == "PRIVMSG" else "")
            say("msg", room=where, who=name, text=text, act=act, time=t, me=me[0].lower() in text.lower())
        elif cmd == "JOIN" and a:
            r = a[0]
            names.setdefault(r, set()).add(name)
            if name == me[0]:
                names[r] = {name}
                say("joined", room=r)
            say("names", room=r, list=sorted(names[r], key=str.lower))
        elif cmd in ("PART", "KICK") and a:
            gone = a[1] if cmd == "KICK" and len(a) > 1 else name
            names.setdefault(a[0], set()).discard(gone)
            if gone == me[0]:
                say("left", room=a[0], text=text if cmd == "KICK" else "")
            say("names", room=a[0], list=sorted(names[a[0]], key=str.lower))
        elif cmd == "QUIT":
            for r, n in names.items():
                if name in n:
                    n.discard(name)
                    say("names", room=r, list=sorted(n, key=str.lower))
        elif cmd == "NICK":
            if name == me[0]:
                me[0] = a[-1]
                say("on", nick=me[0])
            for r, n in names.items():
                if name in n:
                    n.discard(name)
                    n.add(a[-1])
                    say("names", room=r, list=sorted(n, key=str.lower))
        elif cmd == "353" and len(a) > 2:
            names.setdefault(a[2], set()).update(x.lstrip("@+%&~!") for x in a[-1].split())
        elif cmd == "366" and len(a) > 1:
            say("names", room=a[1], list=sorted(names.get(a[1], ()), key=str.lower))
        elif cmd in ("332", "TOPIC"):
            say("topic", room=a[1] if cmd == "332" else a[0], text=text)
        elif cmd in ("372", "375", "376", "002", "003", "004", "005", "333", "265", "266", "250", "251", "252", "253", "254", "255", "MODE", "PONG", "CAP"):
            pass
        elif cmd == "ERROR" or cmd.isdigit():
            say("msg", room="", who="", text=" ".join(clean(x) for x in a[1:] or a), act=False, time=t, me=False)

    send("NICK " + nick)
    send("USER kilobyte 0 * :Kilobyte")
    threading.Thread(target=listen, daemon=True).start()
    for o in orders():
        try:
            if o.get("do") == "text":
                t, to = o["text"], o["to"]
                if t.startswith("/") and not t.startswith("//"):
                    cmd, _, rest = t[1:].partition(" ")
                    cmd = cmd.lower()
                    if cmd in ("join", "j"):
                        send("JOIN " + (rest if rest[:1] in "#&" else "#" + rest))
                    elif cmd in ("part", "leave"):
                        send("PART " + (rest or to))
                    elif cmd == "nick":
                        send("NICK " + rest)
                    elif cmd == "me":
                        send("PRIVMSG %s :\x01ACTION %s\x01" % (to, rest))
                        say("msg", room=to, who=me[0], text=rest, act=True, time=time.strftime("%H:%M"), mine=True)
                    elif cmd == "msg":
                        who, _, rest = rest.partition(" ")
                        send("PRIVMSG %s :%s" % (who, rest))
                        say("msg", room=who, who=me[0], text=rest, act=False, time=time.strftime("%H:%M"), mine=True)
                    else:
                        send(t[1:])
                elif to:
                    for part in re.findall(r".{1,400}", t):
                        send("PRIVMSG %s :%s" % (to, part))
                        say("msg", room=to, who=me[0], text=part, act=False, time=time.strftime("%H:%M"), mine=True)
        except OSError as e:
            say("error", text=str(e))
    try:
        send("QUIT :Bye")
        s.close()
    except OSError:
        pass


# --- email -------------------------------------------------------------------------
def account(path=os.path.expanduser("~/.pinerc")):
    """The account Alpine uses (written by the email setup)."""
    keys = {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            k, eq, v = line.partition("=")
            if eq and not line.startswith(("#", "\t", " ")):
                keys[k.strip()] = v.strip()
    m = re.match(r"\{([^:/}]+)(?::(\d+))?([^}]*)\}", keys.get("inbox-path", ""))
    s = re.match(r"([^:/]+)(?::(\d+))?(.*)", keys.get("smtp-server", ""))
    if not m or not s:
        raise ValueError("There is no email account yet.")
    user = re.search(r"/user=([^/}]+)", m.group(3))
    fcc = re.sub(r"^\{[^}]*\}", "", keys.get("default-fcc", ""))
    return {"host": m.group(1), "port": int(m.group(2) or 143), "ssl": "/ssl" in m.group(3), "plain": "/notls" in m.group(3),
            "user": user.group(1) if user else os.environ.get("USER", ""), "name": keys.get("personal-name", ""),
            "smtp": s.group(1), "smtp_port": int(s.group(2) or 25), "smtp_ssl": "/ssl" in s.group(3), "smtp_tls": "/tls" in s.group(3),
            "sent": fcc}


def utf7(name):
    """A folder's name as IMAP writes it (modified UTF-7), made readable."""
    import base64

    def part(m):
        b = m.group(1).replace(",", "/")
        return "&" if not b else base64.b64decode(b + "=" * (-len(b) % 4)).decode("utf-16-be", "replace")
    return re.sub(r"&([^-]*)-", part, name)


def to_utf7(name):
    import base64

    def part(m):
        return "&" + base64.b64encode(m.group(0).encode("utf-16-be")).decode().rstrip("=").replace("/", ",") + "-"
    return re.sub(r"[^\x20-\x7e]+", part, name.replace("&", "&-"))


def header(v):
    import email.header
    try:
        return clean(str(email.header.make_header(email.header.decode_header(str(v or "")))))
    except (ValueError, LookupError, UnicodeError):
        return clean(v or "")


def html_text(t):
    import html
    t = re.sub(r"(?is)<(style|script|head)\b.*?</\1>|<!--.*?-->", "", t)
    t = re.sub(r"(?is)<a\b[^>]*href=[\"']?(https?://[^\"' >]+)[^>]*>(.*?)</a>",
               lambda m: m.group(2) if m.group(1) in m.group(2) else "%s (%s)" % (m.group(2), m.group(1)), t)
    t = re.sub(r"\s+", " ", t)
    t = re.sub(r"(?i)<(br|/p|/div|/tr|/h\d|/li)\b[^>]*>", "\n", t)
    t = re.sub(r"(?i)<li\b[^>]*>", "- ", t)
    t = html.unescape(re.sub(r"<[^>]+>", "", t)).replace("\xa0", " ")
    return re.sub(r"\n\s*\n\s*\n+", "\n\n", "\n".join(x.strip() for x in t.split("\n"))).strip()


def message_text(msg):
    """(the text, names of the files with it, the HTML if it was written in HTML)"""
    plain, rich, files = [], [], []
    for p in msg.walk():
        if p.is_multipart():
            continue
        name = p.get_filename()
        kind = p.get_content_type()
        if name or p.get_content_disposition() == "attachment" or not kind.startswith("text/"):
            if name or p.get_content_disposition() == "attachment":
                files.append(header(name or "file"))
            continue
        data = p.get_payload(decode=True) or b""
        try:
            t = data.decode(p.get_content_charset() or "utf-8", "replace")
        except LookupError:
            t = data.decode("utf-8", "replace")
        (rich if kind == "text/html" else plain).append(t)
    t = "\n".join(plain).strip()
    if not t and rich:
        t = html_text("\n".join(rich))
    # (shown with its links and looks; a very long one only as text)
    html = "\n".join(rich)
    if len(html) > 3_000_000:
        html = ""
    return "\n".join(clean(x) for x in t.replace("\r\n", "\n").split("\n")), files, html


def mail():
    import email
    import email.policy
    import email.utils
    import imaplib
    import smtplib
    import ssl
    from email.message import EmailMessage
    try:
        acc = account()
    except (OSError, ValueError) as e:
        return say("error", text=str(e))
    keep = os.path.join(os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config")), "kilobyte", "mail-password")
    box, password, folder = [None], [""], [""]
    held = {}
    say("account", user=acc["user"], name=acc["name"])

    def connect():
        if box[0] is not None:
            try:
                box[0].noop()
                return box[0]
            except (OSError, imaplib.IMAP4.error):
                box[0] = None
        context = ssl.create_default_context()
        if acc["ssl"]:
            b = imaplib.IMAP4_SSL(acc["host"], acc["port"], ssl_context=context)
        else:
            b = imaplib.IMAP4(acc["host"], acc["port"])
            if not acc["plain"]:
                b.starttls(context)
        b.login(acc["user"], password[0])
        box[0] = b
        if folder[0]:
            b.select('"%s"' % folder[0])
        return b

    def ok(r):
        if r[0] != "OK":
            raise OSError(" ".join(x.decode("utf-8", "replace") for x in r[1] if isinstance(x, bytes)) or "it did not work")
        return r[1]

    def folders():
        v = []
        for line in ok(connect().list()):
            m = re.match(rb'\(([^)]*)\) (?:"(?:[^"\\]|\\.)*"|NIL) (.+)', line if isinstance(line, bytes) else b"")
            if m and b"\\Noselect" not in m.group(1):
                n = m.group(2).decode("ascii", "replace").strip('"')
                v.append({"id": n, "name": utf7(n)})
        v.sort(key=lambda f: (f["id"].upper() != "INBOX", f["name"].lower()))
        say("folders", list=v)

    def listing(more=0):
        b = connect()
        total = int(ok(b.select('"%s"' % folder[0]))[0] or 0)
        top = max(1, total - 59 - more)
        v = []
        if total:
            got = ok(b.fetch("%d:%d" % (top, total), "(UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM TO SUBJECT DATE)])"))
            for part in got:
                if not isinstance(part, tuple):
                    continue
                uid = re.search(rb"UID (\d+)", part[0])
                h = email.message_from_bytes(part[1])
                who, addr = email.utils.parseaddr(header(h["From"]))
                try:
                    d = email.utils.parsedate_to_datetime(h["Date"]).astimezone()
                    when = d.strftime("%H:%M") if d.date().isoformat() == time.strftime("%Y-%m-%d") else d.strftime("%d.%m.%y")
                except (TypeError, ValueError):
                    when = ""
                v.append({"uid": int(uid.group(1)) if uid else 0, "from": who or addr, "to": header(h["To"]), "subject": header(h["Subject"]) or "(no subject)",
                          "date": when, "seen": b"\\Seen" in part[0], "answered": b"\\Answered" in part[0]})
        say("list", folder=folder[0], total=total, list=v[::-1])

    def read(uid):
        got = ok(connect().uid("fetch", str(uid), "(BODY[])"))
        raw = next((p[1] for p in got if isinstance(p, tuple)), b"")
        msg = email.message_from_bytes(raw)
        text, files, html = message_text(msg)
        held.clear()
        held[uid] = msg
        say("message", uid=uid, **{"from": header(msg["From"])}, to=header(msg["To"]), cc=header(msg["Cc"]), subject=header(msg["Subject"]),
            date=header(msg["Date"]), text=text, html=html, files=files, reply=header(msg["Reply-To"] or msg["From"]))

    def save_files(uid):
        d = os.path.expanduser("~/Downloads")
        os.makedirs(d, exist_ok=True)
        n = 0
        for p in held[uid].walk():
            name = p.get_filename()
            if not name:
                continue
            name = re.sub(r"[/\\\x00-\x1f]", "_", header(name)).lstrip(".") or "file"
            path, k = os.path.join(d, name), 1
            while os.path.exists(path):
                k += 1
                base, ext = os.path.splitext(name)
                path = os.path.join(d, "%s (%d)%s" % (base, k, ext))
            with open(path, "xb") as f:
                f.write(p.get_payload(decode=True) or b"")
            n += 1
        say("note", text="%d file%s saved in Downloads" % (n, "" if n == 1 else "s"))

    def send(o):
        m = EmailMessage(policy=email.policy.SMTP)
        m["From"] = email.utils.formataddr((acc["name"], acc["user"]))
        m["To"] = o["to"]
        if o.get("cc"):
            m["Cc"] = o["cc"]
        m["Subject"] = o["subject"]
        m["Date"] = email.utils.formatdate(localtime=True)
        m["Message-ID"] = email.utils.make_msgid(domain=acc["user"].partition("@")[2] or None)
        old = held.get(o.get("re"))
        if old is not None and old["Message-ID"]:
            m["In-Reply-To"] = str(old["Message-ID"]).strip()
            m["References"] = (str(old["References"] or "") + " " + str(old["Message-ID"])).strip()
        m.set_content(o["text"])
        for path in o.get("files", []):
            import mimetypes
            kind = (mimetypes.guess_type(path)[0] or "application/octet-stream").split("/")
            with open(path, "rb") as f:
                m.add_attachment(f.read(), maintype=kind[0], subtype=kind[1], filename=os.path.basename(path))
        context = ssl.create_default_context()
        s = smtplib.SMTP_SSL(acc["smtp"], acc["smtp_port"], timeout=40, context=context) if acc["smtp_ssl"] else smtplib.SMTP(acc["smtp"], acc["smtp_port"], timeout=40)
        with s:
            if acc["smtp_tls"]:
                s.starttls(context=context)
            if not acc["plain"]:
                s.login(acc["user"], password[0])
            s.send_message(m)
        say("sent")
        if acc["sent"]:
            try:
                connect().append('"%s"' % to_utf7(acc["sent"]), "\\Seen", None, m.as_bytes())
            except (OSError, imaplib.IMAP4.error):
                pass
        if old is not None:
            connect().uid("store", str(o["re"]), "+FLAGS", "(\\Answered)")

    def delete(uid):
        b = connect()
        # into the trash where there is one; from there for good
        trash = None
        for line in ok(b.list()):
            m = re.match(rb'\(([^)]*)\) (?:"(?:[^"\\]|\\.)*"|NIL) (.+)', line if isinstance(line, bytes) else b"")
            if m and b"\\Trash" in m.group(1):
                trash = m.group(2).decode("ascii", "replace").strip('"')
        if trash and trash != folder[0]:
            ok(b.uid("copy", str(uid), '"%s"' % trash))
        ok(b.uid("store", str(uid), "+FLAGS", "(\\Deleted)"))
        # (only this one, not what others marked)
        if "UIDPLUS" in b.capabilities:
            b.uid("expunge", str(uid))
        listing()

    def login(pw, remember):
        password[0] = pw
        connect()
        if remember:
            os.makedirs(os.path.dirname(keep), exist_ok=True)
            fd = os.open(keep, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            os.fchmod(fd, 0o600)
            with os.fdopen(fd, "w") as f:
                f.write(pw + "\n")
        say("in")
        folders()
        folder[0] = "INBOX"
        listing()

    try:
        with open(keep) as f:
            stored = f.readline().rstrip("\n")
    except OSError:
        stored = ""
    if stored:
        todo = [{"do": "login", "password": stored}]
    else:
        todo = []
        say("password")
    more = 0

    def run(o):
        nonlocal more
        do = o.get("do")
        try:
            if do == "login":
                login(o["password"], o.get("remember"))
            elif do == "folder":
                folder[0], more = o["id"], 0
                listing()
            elif do == "refresh":
                listing(more)
            elif do == "more":
                more += 60
                listing(more)
            elif do == "read":
                read(o["uid"])
            elif do == "files":
                save_files(o["uid"])
            elif do == "send":
                send(o)
            elif do == "delete":
                delete(o["uid"])
            elif do == "unseen":
                ok(connect().uid("store", str(o["uid"]), "-FLAGS", "(\\Seen)"))
                listing(more)
            say("ready")
        except imaplib.IMAP4.error as e:
            t = str(e).strip("b'\"")
            if do == "login":
                if stored:
                    try:
                        os.remove(keep)
                    except OSError:
                        pass
                say("password", text="That did not work: " + clean(t))
            else:
                say("error", text=clean(t), of=do)
        except (OSError, ValueError, smtplib.SMTPException) as e:
            box[0] = None
            say("error", text=clean(e), of=do)

    for o in todo:
        run(o)
    for o in orders():
        run(o)
    try:
        if box[0] is not None:
            box[0].logout()
    except (OSError, imaplib.IMAP4.error):
        pass


if __name__ == "__main__":
    what = sys.argv[1:]
    if what[:1] == ["messenger"]:
        messenger()
    elif what[:1] == ["irc"] and len(what) >= 5:
        irc(*what[1:5], plain=what[5:] == ["plain"])
    elif what == ["mail"]:
        mail()
    else:
        sys.exit(__doc__)
