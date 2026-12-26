#!/usr/bin/python3
"""Wireless screens (Miracast): show this screen on a television or projector,
or the screen of a phone or another computer here. For Megabyte's window
"Wireless Screen".

    cast.py find [SECONDS]            screens nearby: HOW<TAB>ADDRESS<TAB>NAME, HOW is
                                      "wifi" (Wi-Fi Direct) or "lan" (the network
                                      this computer is in); "!<TAB>wifi<TAB>why not"
    cast.py send HOW ADDRESS NAME [quality=auto|720|1080] [sound=0|1] [pin=NUMBER]
    cast.py receive                   wait for somebody who wants to show something
    cast.py answer yes|no             whether that one may
    cast.py status                    STATE<TAB>words, see below
    cast.py stop                      the end of either

send and receive go on in the background. STATE is one of
    off         nothing (the words say why it ended, or nothing at all)
    busy        connecting
    on          this screen is shown there
    waiting     for somebody
    ask         the words are the name of who asks; "answer" it
    show        FILE<TAB>NAME: a picture comes, play FILE

How it goes: the two find each other with Wi-Fi Direct (wpa_supplicant does
that), or on the network with DNS-SD and a message on port 7250. Then the one
that receives connects to the one that sends (RTSP, port 7236), they agree on
a size, and the picture travels as an MPEG transport stream in RTP packets.
systemd-networkd looks after the addresses of the Wi-Fi Direct connection
(/etc/systemd/network/15-kilobyte-screen-*.network).
"""
import glob
import os
import re
import select
import signal
import socket
import struct
import subprocess
import sys
import threading
import time

RTSP_PORT = int(os.environ.get("KB_CAST_RTSP", "7236"))
MICE_PORT = int(os.environ.get("KB_CAST_PORT", "7250"))
MDNS = ("224.0.0.251", 5353)
SERVICE = "_display._tcp.local"
WPA = os.environ.get("KB_CAST_WPA", "/run/wpa_supplicant")
RUN = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or os.path.expanduser("~/.cache"), "kb-cast")
LOG = os.path.expanduser("~/.cache/kb-cast.log")
ALSA = os.path.join(RUN, "asound.conf")      # /etc/alsa/conf.d/60-kilobyte-screen.conf looks for it
TS = 188
ROOT = ["sudo", "-n", "/usr/lib/kilobyte/kb-root"]

# Bit of the CEA table (Wi-Fi Display, table 34): width, height, pictures a
# second. The ones we send, best first; every receiver has 640x480.
SIZES = {"1080": [(7, 1920, 1080, 30), (12, 1920, 1080, 25)], "720": [(5, 1280, 720, 30), (10, 1280, 720, 25)], "480": [(0, 640, 480, 60)]}
LEVELS = {0x01: "3.1", 0x02: "3.2", 0x04: "4.0", 0x08: "4.1", 0x10: "4.2"}


class Stop(Exception):
    """The end, with words for whoever uses it."""


def clean(name, most=60):
    """A name from somebody else, for a line of text."""
    return "".join(c if c.isprintable() else " " for c in name).strip()[:most].strip()


def log(*what):
    print(time.strftime("%H:%M:%S"), *what, file=sys.stderr, flush=True)


# --- what others see of it ---------------------------------------------------
def tell(state, words=""):
    os.makedirs(RUN, mode=0o700, exist_ok=True)
    with open(RUN + "/status.new", "w") as f:
        f.write("%s\t%s\n" % (state, words))
    os.rename(RUN + "/status.new", RUN + "/status")
    log(state, words)


def running():
    """The number of the process in the background, or 0."""
    try:
        with open(RUN + "/pid") as f:
            pid = int(f.read())
        with open("/proc/%d/cmdline" % pid, "rb") as f:
            return pid if b"cast.py" in f.read() else 0
    except (OSError, ValueError):
        return 0


def status():
    try:
        with open(RUN + "/status") as f:
            line = f.read().rstrip("\n")
    except OSError:
        return "off\t"
    if not line.startswith("off") and not running():
        return "off\tIt ended unexpectedly."
    return line


def end_other():
    pid = running()
    if not pid:
        return
    os.kill(pid, signal.SIGTERM)
    for _ in range(80):
        if not running():
            return
        time.sleep(0.1)
    os.kill(pid, signal.SIGKILL)


# --- wpa_supplicant ----------------------------------------------------------
class Wpa:
    """A Wi-Fi adapter's Wi-Fi Direct, through wpa_supplicant's sockets."""

    def __init__(self):
        names = [os.path.basename(p) for p in glob.glob(WPA + "/*")]
        own = [n for n in names if not n.startswith("p2p-")]
        if not own:
            raise Stop("Wi-Fi is off, or this computer has none.")
        self.socks, self.n = [], 0
        name = sorted(own)[0]
        # (many adapters have a part of their own for Wi-Fi Direct)
        self.main = self.open("p2p-dev-" + name) if "p2p-dev-" + name in names else self.open(name)
        self.events = []
        self.lines = []
        for n in {name, "p2p-dev-" + name} & set(names):
            s = self.open(n)
            if self.ask("ATTACH", s) == "OK":
                self.events.append(s)

    def open(self, name):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.n += 1
        mine = "%s/wpa-%d-%d" % (RUN, os.getpid(), self.n)
        os.makedirs(RUN, mode=0o700, exist_ok=True)
        if os.path.exists(mine):
            os.unlink(mine)
        s.bind(mine)
        self.socks.append((s, mine))
        s.settimeout(5)
        try:
            s.connect(WPA + "/" + name)
        except PermissionError:
            raise Stop("You may not use the Wi-Fi of this computer.")
        except OSError:
            raise Stop("The Wi-Fi of this computer does not answer.")
        return s

    def ask(self, what, s=None):
        s = s or self.main
        try:
            s.send(what.encode())
            while True:
                r = s.recv(65536).decode("utf-8", "replace").strip()
                if not r.startswith("<"):
                    break
        except OSError:
            r = "FAIL"
        if what.split()[0] not in ("ATTACH", "P2P_PEER"):
            log("wpa", what, "->", r[:80].replace("\n", " "))
        return r

    def wait(self, seconds):
        """The events of that time, one by one."""
        end = time.monotonic() + seconds
        while True:
            left = end - time.monotonic()
            if left <= 0:
                return
            for s in select.select(self.events, [], [], min(left, 0.5))[0]:
                t = re.sub(r"^<\d+>", "", s.recv(65536).decode("utf-8", "replace")).strip()
                # (both sockets may say it)
                now = time.monotonic()
                self.lines = [x for x in self.lines if now - x[0] < 0.3]
                if t.startswith("P2P") and not any(x[1] == t for x in self.lines):
                    self.lines.append((now, t))
                    log("event", t[:400])
                    yield t
            yield ""

    def ready(self, kind, port=RTSP_PORT):
        """Say what we are: 0 sends, 1 receives (and is free for it)."""
        self.ask("SET device_name " + our_name())
        self.ask("SET device_type " + ("1-0050F204-1" if kind == 0 else "7-0050F204-1"))
        if self.ask("SET wifi_display 1") != "OK":
            raise Stop("The Wi-Fi of this computer cannot connect to screens.")
        self.ask("WFD_SUBELEM_SET 0 0006%04x%04x%04x" % (0x0010 | kind, port, 50))

    def peer(self, address):
        r = self.ask("P2P_PEER " + address)
        return dict(l.split("=", 1) for l in r.splitlines() if "=" in l)

    def close(self):
        for s, mine in self.socks:
            s.close()
            try:
                os.unlink(mine)
            except OSError:
                pass


def wfd_info(text):
    """(kind, free, port) of "0x000600111c440032", "00000600111c440032" (with
    the number of the element, 0, before its length, 6) or "0x00111c440032"."""
    m = re.match(r"(?:0x)?(?:(?:00)?0006)?([0-9a-fA-F]{4})([0-9a-fA-F]{4})[0-9a-fA-F]{4}(?:$|[0-9a-fA-F]{6})", text or "")
    if not m:
        return None
    bits = int(m.group(1), 16)
    return bits & 3, bits >> 4 & 3 != 0, int(m.group(2), 16)


def our_name():
    n = clean(re.sub(r"[^\w .-]", "", socket.gethostname()), 30) or "megabyte"
    return n[0].upper() + n[1:]


# --- DNS-SD: receivers on the network ------------------------------------------
def dns_name(n):
    return b"".join(bytes([len(p)]) + p for p in (x.encode()[:63] for x in n.split("."))) + b"\0"


def dns_read(data, at):
    """(name as its parts, where it ends); follows the pointers, but not in circles."""
    parts, end, hops = [], None, 0
    while True:
        n = data[at]
        if n == 0:
            return parts, end or at + 1
        if n & 0xC0 == 0xC0:
            end = end or at + 2
            at, hops = (n & 0x3F) << 8 | data[at + 1], hops + 1
            if hops > 20:
                raise ValueError("a circle")
            continue
        parts.append(data[at + 1:at + 1 + n].decode("utf-8", "replace"))
        at += 1 + n


def dns_records(data):
    """The records of an answer: (name, type, where its data is, length)."""
    count = struct.unpack(">6H", data[:12])
    at, out = 12, []
    for _ in range(count[2]):
        at = dns_read(data, at)[1] + 4
    for _ in range(sum(count[3:])):
        name, at = dns_read(data, at)
        kind, _, _, size = struct.unpack(">HHIH", data[at:at + 10])
        out.append((".".join(name), kind, at + 10, size))
        at += 10 + size
    return count, out


def addresses():
    """Our addresses: [(interface, address)]"""
    out = subprocess.run(["ip", "-4", "-o", "addr", "show", "up"], capture_output=True, text=True).stdout
    return [(m.group(1), m.group(2)) for m in re.finditer(r"^\d+: (\S+)\s+inet ([\d.]+)", out, re.M) if not m.group(2).startswith("127.")]


def ask_network(seconds, found):
    """Ask for receivers; found gets {address: name}."""
    question = struct.pack(">6H", 0, 0, 1, 0, 0, 0) + dns_name(SERVICE) + struct.pack(">HH", 12, 0x8001)
    socks = []
    for _, a in addresses():
        try:
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton(a))
            s.bind((a, 0))
            socks.append(s)
        except OSError:
            continue
    ours = {a for _, a in addresses()}
    end, again = time.monotonic() + seconds, 0
    while time.monotonic() < end and socks:
        if time.monotonic() >= again:
            again = time.monotonic() + 2
            for s in socks:
                try:
                    s.sendto(question, MDNS)
                except OSError:
                    pass
        for s in select.select(socks, [], [], 0.3)[0]:
            try:
                data, sender = s.recvfrom(9000)
                _, records = dns_records(data)
                host = sender[0]
                for name, kind, at, _ in records:
                    if kind == 1 and data[at:at + 4]:
                        host = socket.inet_ntoa(data[at:at + 4])
                for name, kind, at, _ in records:
                    if kind == 12 and name.lower() == SERVICE:
                        who = clean(dns_read(data, at)[0][0])
                        if host not in ours or os.environ.get("KB_CAST_SELF"):
                            found[host] = who or host
            except (OSError, ValueError, IndexError, struct.error):
                continue


def answer_network(name, stop):
    """Tell those who ask that there is a receiver here (until stop is set)."""
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
    try:
        s.bind(("", MDNS[1]))
    except OSError as e:
        return log("nobody can find us on the network:", e)
    joined = set()
    s.settimeout(1)
    who = name.replace(".", " ").encode()[:60]
    while not stop.is_set():
        for _, a in addresses():
            if a not in joined:
                joined.add(a)
                try:
                    s.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP, socket.inet_aton(MDNS[0]) + socket.inet_aton(a))
                except OSError:
                    pass
        try:
            data, sender = s.recvfrom(9000)
            head = struct.unpack(">6H", data[:12])
            if head[1] & 0x8000 or not 0 < head[2] < 20:
                continue
            at, asked = 12, False
            for _ in range(head[2]):
                parts, at = dns_read(data, at)
                asked = asked or ".".join(parts).lower() == SERVICE
                at += 4
            if not asked:
                continue
            # (our address as this one sees it)
            t = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            t.connect(sender)
            ip = t.getsockname()[0]
            t.close()
            full = bytes([len(who)]) + who + dns_name(SERVICE)
            host = dns_name(re.sub(r"[^A-Za-z0-9-]", "", name) + "-screen.local")

            def record(n, kind, body):
                return n + struct.pack(">HHIH", kind, 1, 120, len(body)) + body
            body = (record(dns_name(SERVICE), 12, full) + record(full, 33, struct.pack(">HHH", 0, 0, MICE_PORT) + host)
                    + record(full, 16, b"\x0ccontainer_id") + record(host, 1, socket.inet_aton(ip)))
            legacy = sender[1] != MDNS[1]
            q = dns_name(SERVICE) + struct.pack(">HH", 12, 1) if legacy else b""
            out = struct.pack(">6H", head[0] if legacy else 0, 0x8400, 1 if legacy else 0, 1, 0, 3) + q + body
            s.sendto(out, sender if legacy else MDNS)
        except socket.timeout:
            continue
        except (OSError, ValueError, IndexError, struct.error):
            continue
    s.close()


def ready_message(port):
    """"I am going to show something, connect to me" (MS-MICE, SOURCE_READY)."""
    name = b"\xff\xfe" + our_name().encode("utf-16-le")
    who = (b"Kilobyte" + os.uname().nodename.encode() + b"\0" * 16)[:16]
    body = b"\x00" + struct.pack(">H", len(name)) + name + b"\x02\x00\x02" + struct.pack(">H", port) + b"\x03\x00\x10" + who
    return struct.pack(">HBB", len(body) + 4, 1, 1) + body


def read_message(data):
    """(command, {type: value}) of such a message, or None if it is not all there."""
    if len(data) < 4:
        return None
    size, _, command = struct.unpack(">HBB", data[:4])
    if not 4 <= size <= 4096:
        raise ValueError("no such message")
    if len(data) < size:
        return None
    at, out = 4, {}
    while at + 3 <= size:
        kind, n = struct.unpack(">BH", data[at:at + 3])
        out[kind] = data[at + 3:at + 3 + n]
        at += 3 + n
    return command, out


# --- RTSP, both sides ------------------------------------------------------------
class Rtsp:
    def __init__(self, sock, agent):
        self.s, self.agent, self.data, self.seq = sock, agent, b"", 0
        self.lock = threading.Lock()

    def send(self, first, heads=(), body=""):
        t = first + "\r\n" + "".join("%s: %s\r\n" % h for h in heads)
        if body:
            t += "Content-Type: text/parameters\r\nContent-Length: %d\r\n" % len(body.encode())
        log(self.agent, ">", first, "|", body.replace("\r\n", "; "))
        with self.lock:
            self.s.sendall((t + "\r\n" + body).encode())

    def read(self, seconds):
        """(first line, heads, body) of the next message, None if none comes."""
        end = time.monotonic() + seconds
        while True:
            # (some end with empty lines)
            self.data = self.data.lstrip(b"\r\n")
            head, there, rest = self.data.partition(b"\r\n\r\n")
            if there:
                lines = head.decode("utf-8", "replace").split("\r\n")
                heads = {k.strip().lower(): v.strip() for k, _, v in (l.partition(":") for l in lines[1:])}
                size = int(heads.get("content-length", "0") or 0)
                if not 0 <= size < 100000:
                    raise Stop("The other side said something that makes no sense.")
                if len(rest) >= size:
                    self.data = rest[size:]
                    body = rest[:size].decode("utf-8", "replace")
                    log(self.agent, "<", lines[0], "|", "; ".join(body.split("\r\n")))
                    return lines[0], heads, body
            if len(self.data) > 200000:
                raise Stop("The other side said something that makes no sense.")
            left = end - time.monotonic()
            if left <= 0 or not select.select([self.s], [], [], left)[0]:
                return None
            try:
                new = self.s.recv(65536)
            except OSError:
                new = b""
            if not new:
                raise Stop("The other side ended the connection.")
            self.data += new

    def request(self, what, heads=(), body=""):
        self.seq += 1
        self.send(what + " RTSP/1.0", [("CSeq", self.seq)] + list(heads), body)
        return self.seq

    def reply(self, heads, more=(), body="", code="200 OK"):
        self.send("RTSP/1.0 " + code, [("CSeq", heads.get("cseq", "0"))] + list(more), body)


def lines_of(body):
    """The "name: value" lines of a body."""
    return {k.strip().lower(): v.strip() for k, there, v in (l.partition(":") for l in body.splitlines()) if there}


def choose_size(formats, quality):
    """The size to send for what a receiver can show (its wfd_video_formats):
    (what we answer, width, height, pictures a second, H.264 level)."""
    best = []
    m = re.match(r"\s*[0-9a-fA-F]{2}\s+[0-9a-fA-F]{2}\s+(.*)", formats or "")
    for codec in (m.group(1).split(",") if m else []):
        f = codec.split()
        if len(f) < 3:
            continue
        try:
            profile, level, cea = int(f[0], 16), int(f[1], 16), int(f[2], 16)
        except ValueError:
            continue
        # (what is called baseline, 1, everybody can show; also with "high")
        best.append((profile, level, cea))
    order = {"1080": ["1080", "720", "480"], "720": ["720", "480"], "480": ["480"]}[quality]
    for name in order:
        for bit, w, h, fps in SIZES[name]:
            for profile, level, cea in best:
                if cea >> bit & 1 and (name != "1080" or level >= 4):
                    use = 4 if name == "1080" else 1
                    return "00 00 01 %02x %08x 00000000 00000000 00 0000 0000 00 none none" % (use, 1 << bit), w, h, fps, LEVELS[use]
    return "00 00 01 01 00000001 00000000 00000000 00 0000 0000 00 none none", 640, 480, 60, "3.1"


# --- sending -----------------------------------------------------------------------
class Picture:
    """ffmpeg looks at the screen, we send what it makes."""

    def __init__(self, to, size, sound):
        self.to, (_, self.w, self.h, self.fps, self.level), self.sound = to, size, sound
        self.p = self.thread = None
        self.sent, self.over = 0, False
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 1 << 20)
        # (video before other things, in Wi-Fi's order)
        self.sock.setsockopt(socket.IPPROTO_IP, socket.IP_TOS, 0xA0)
        self.sock.bind(("", 0))
        self.port = self.sock.getsockname()[1]
        self.seq = int.from_bytes(os.urandom(2), "big")
        self.who = os.urandom(4)

    def command(self):
        if os.environ.get("DISPLAY"):
            look = ["-f", "x11grab", "-framerate", str(self.fps), "-i", os.environ["DISPLAY"]]
        else:
            look = ["-f", "fbdev", "-framerate", str(self.fps), "-i", os.environ.get("KB_CAST_FB", "/dev/fb0")]
        rate = {1080: 9000, 720: 5000}.get(self.h, 2000)
        c = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-nostdin", "-thread_queue_size", "32"] + look
        if self.sound:
            c += ["-f", "alsa", "-thread_queue_size", "512", "-ar", "48000", "-ac", "2", "-i", "hw:Screen,1,0"]
        c += ["-map", "0:v", "-vf", "scale=%d:%d:force_original_aspect_ratio=decrease:flags=bilinear,pad=%d:%d:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p" % (self.w, self.h, self.w, self.h),
              "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-profile:v", "baseline", "-level:v", self.level,
              "-r", str(self.fps), "-g", str(self.fps), "-b:v", "%dk" % rate, "-maxrate", "%dk" % rate, "-bufsize", "%dk" % (rate // 2),
              "-x264-params", "aud=1:repeat-headers=1"]
        if self.sound:
            c += ["-map", "1:a", "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2", "-af", "aresample=async=1000"]
        # (the numbers in the stream are those that receivers expect)
        return c + ["-streamid", "0:4113", "-streamid", "1:4352", "-mpegts_pmt_start_pid", "256", "-muxdelay", "0", "-muxpreload", "0",
                    "-flush_packets", "1", "-pat_period", "0.2", "-f", "mpegts", "pipe:1"]

    def start(self):
        if self.p:
            return
        self.over = False
        self.p = subprocess.Popen(self.command(), stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
        self.thread = threading.Thread(target=self.go, args=(self.p,), daemon=True)
        self.thread.start()

    def go(self, p):
        # At once, whatever there is; seven packets of the stream at a time,
        # which is what fits into one of the network's.
        rest = b""
        while True:
            new = os.read(p.stdout.fileno(), 1 << 16)
            if not new:
                break
            rest += new
            clock = int(time.monotonic() * 90000) & 0xFFFFFFFF
            while len(rest) >= TS:
                n = min(7, len(rest) // TS) * TS
                data, rest = rest[:n], rest[n:]
                self.seq = self.seq + 1 & 0xFFFF
                try:
                    self.sock.sendto(struct.pack(">BBHI", 0x80, 33, self.seq, clock) + self.who + data, self.to)
                    self.sent += 1
                except OSError:
                    time.sleep(0.005)      # (the queue is full, or it is gone: RTSP will tell)
        if self.p is p:
            self.over = True

    def pause(self):
        p, self.p = self.p, None
        if p:
            p.kill()
            p.wait()


def sound_there():
    """From now on, programs play for the other screen. False if not."""
    if os.path.exists(os.path.expanduser("~/.asoundrc")):
        log("sound: it goes to a Bluetooth speaker, and stays there")
        return False
    subprocess.run(ROOT + ["screen", "sound"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=sys.stderr)
    if not os.path.isdir("/proc/asound/Screen"):
        return False
    with open(ALSA, "w") as f:
        f.write('pcm.!default { type plug slave.pcm "kbscreen" }\n'
                'ctl.!default { type hw card Screen }\n'
                'pcm.kbscreen { type dmix ipc_key 5678293 slave { pcm "hw:Screen,0,0" format S16_LE rate 48000 channels 2 period_size 1024 buffer_size 8192 } }\n')
    return True


def sound_here():
    if os.path.exists(ALSA):
        os.unlink(ALSA)


def source(sock, peer, options):
    """The one that sends, from the moment the other has connected."""
    r = Rtsp(sock, "source")
    picture = None
    quality = options.get("quality", "auto")
    if quality not in ("720", "1080"):
        quality = "1080" if (os.cpu_count() or 1) >= 4 else "720"

    def answered(seq, seconds=8):
        """Its answer; what it asks in the meantime is answered, too."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            m = r.read(end - time.monotonic())
            if m is None:
                break
            if m[0].startswith("RTSP/"):
                if m[1].get("cseq") == str(seq):
                    if " 200" not in m[0]:
                        raise Stop("The screen does not want this (%s)." % clean(m[0][9:], 40))
                    return m
            else:
                handle(m)
        raise Stop("The screen does not answer.")

    playing = [False]
    ours = sock.getsockname()[0]

    def handle(m):
        what, heads, body = m
        kind = what.split()[0].upper()
        if kind == "OPTIONS":
            r.reply(heads, [("Public", "org.wfa.wfd1.0, SETUP, TEARDOWN, PLAY, PAUSE, GET_PARAMETER, SET_PARAMETER")])
        elif kind == "SETUP" and picture:
            t = re.search(r"client_port=(\d+)", heads.get("transport", ""))
            if t:
                picture.to = (peer, int(t.group(1)))
            r.reply(heads, [("Session", "%s;timeout=60" % session), ("Transport", "RTP/AVP/UDP;unicast;client_port=%d;server_port=%d" % (picture.to[1], picture.port))])
        elif kind == "PLAY" and picture:
            r.reply(heads, [("Session", "%s;timeout=60" % session), ("Range", "npt=now-")])
            picture.start()
            playing[0] = True
        elif kind == "PAUSE" and picture:
            r.reply(heads, [("Session", session)])
            picture.pause()
        elif kind == "TEARDOWN":
            r.reply(heads, [("Session", session)])
            raise Stop("The screen ended it.")
        elif kind in ("GET_PARAMETER", "SET_PARAMETER"):
            # (a new whole picture, "wfd_idr_request", comes every second anyway)
            r.reply(heads)
        else:
            r.reply(heads, code="501 Not Implemented")

    session = "%08d" % (int.from_bytes(os.urandom(4), "big") % 10 ** 8)
    try:
        answered(r.request("OPTIONS *", [("Require", "org.wfa.wfd1.0")]))
        # (it asks us the same now)
        ask = "wfd_video_formats\r\nwfd_audio_codecs\r\nwfd_client_rtp_ports\r\nwfd_content_protection\r\n"
        can = lines_of(answered(r.request("GET_PARAMETER rtsp://localhost/wfd1.0", body=ask), 12)[2])
        size = choose_size(can.get("wfd_video_formats"), quality)
        port = re.search(r"unicast\s+(\d+)", can.get("wfd_client_rtp_ports", ""))
        if not port or not 0 < int(port.group(1)) < 65536:
            raise Stop("The screen did not say where the picture shall go.")
        port = int(port.group(1))
        aac = re.search(r"AAC\s+([0-9a-fA-F]{8})", can.get("wfd_audio_codecs", ""))
        note = ""
        sound = options.get("sound", "1") == "1"
        if sound and not (aac and int(aac.group(1), 16) & 1):
            sound, note = False, "This screen cannot play our sound."
        elif sound and not sound_there():
            sound, note = False, "The sound stays here."
        picture = Picture((peer, port), size, sound)
        body = "wfd_video_formats: %s\r\n" % size[0]
        if sound:
            body += "wfd_audio_codecs: AAC 00000001 00\r\n"
        body += "wfd_presentation_URL: rtsp://%s/wfd1.0/streamid=0 none\r\nwfd_client_rtp_ports: RTP/AVP/UDP;unicast %d 0 mode=play\r\n" % (ours, port)
        answered(r.request("SET_PARAMETER rtsp://localhost/wfd1.0", body=body))
        answered(r.request("SET_PARAMETER rtsp://localhost/wfd1.0", body="wfd_trigger_method: SETUP\r\n"))
        end = time.monotonic() + 15
        while not playing[0]:
            m = r.read(max(0, end - time.monotonic()))
            if m is None:
                raise Stop("The screen does not start.")
            if not m[0].startswith("RTSP/"):
                handle(m)
        said = "%s\t%d × %d%s" % (options["name"], size[1], size[2], ". " + note if note else "")
        tell("on", said)
        alive = time.monotonic()
        while True:
            m = r.read(1)
            if m and not m[0].startswith("RTSP/"):
                handle(m)
            if picture.over:
                raise Stop("" if picture.sent > 200 else "This screen could not be read.")
            if time.monotonic() - alive > 25:
                alive = time.monotonic()
                answered(r.request("GET_PARAMETER rtsp://localhost/wfd1.0", [("Session", session)]))
    except KeyboardInterrupt:
        try:
            seq = r.request("SET_PARAMETER rtsp://localhost/wfd1.0", [("Session", session)], "wfd_trigger_method: TEARDOWN\r\n")
            answered(seq, 2)
            r.read(1)
        except (Stop, OSError):
            pass
        raise
    finally:
        if picture:
            picture.pause()
        sound_here()


def listen(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        s.bind(("", port))
    except OSError:
        s.bind(("", 0))
    s.listen(4)
    return s


def accept(server, seconds, fits):
    """Whoever connects first and is the right one: (socket, address)."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if not select.select([server], [], [], 0.5)[0]:
            continue
        s, (peer, _) = server.accept()
        if fits(s.getsockname()[0], peer):
            s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            s.settimeout(10)
            return s, peer
        log("not the one we wait for:", peer)
        s.close()
    raise Stop("The screen did not connect. Is it switched to wireless pictures?")


def group(wpa, address, pin, intent, seconds=60):
    """Make the Wi-Fi Direct connection: (its interface, whether we lead it)."""
    how = "%s keypad" % pin if pin else "pbc"
    if wpa.ask("P2P_CONNECT %s %s go_intent=%d" % (address, how, intent)) != "OK":
        # (it was forgotten in the meantime: look again)
        wpa.ask("P2P_FIND 12")
        for e in wpa.wait(12):
            if e.startswith("P2P-DEVICE-FOUND") and address in e:
                break
        if wpa.ask("P2P_CONNECT %s %s go_intent=%d" % (address, how, intent)) != "OK":
            raise Stop("It cannot be reached any more. Is it still on?")
    for e in wpa.wait(seconds):
        m = re.match(r"P2P-GROUP-STARTED (\S+) (GO|client)", e)
        if m:
            return m.group(1), m.group(2) == "GO"
        if e.startswith("P2P-GO-NEG-FAILURE") or e.startswith("P2P-GROUP-FORMATION-FAILURE"):
            code = re.search(r"status=(\d+)", e)
            why = {"1": "It is not ready. Try again.", "8": "It shows a number: type it in here, then connect again.", "11": "The other side said no.", "9": "Both want to lead the connection. Try again."}
            raise Stop(why.get(code.group(1) if code else "", "The Wi-Fi connection did not work. " + ("Is the number right?" if pin else "Try again.")))
        if e.startswith("P2P-PROV-DISC-SHOW-PIN") or e.startswith("P2P-PROV-DISC-ENTER-PIN"):
            raise Stop("It shows a number: type it in here, then connect again.")
    raise Stop("Nobody answered there.")


def address_on(interface, seconds=30):
    """Our address on it, as soon as there is one."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        for i, a in addresses():
            if i == interface and not a.startswith("169.254."):
                return a
        time.sleep(0.2)
    raise Stop("The connection got no address.")


def send(how, address, options):
    tell("busy", options["name"])
    server = listen(RTSP_PORT)
    port = server.getsockname()[1]
    wpa = led = signal_sock = None
    try:
        if how == "wifi":
            if not re.fullmatch(r"[0-9a-fA-F]{2}(:[0-9a-fA-F]{2}){5}", address):
                raise Stop("That is not the address of a screen.")
            pin = options.get("pin", "")
            if pin and not re.fullmatch(r"\d{4}|\d{8}", pin):
                raise Stop("The number has 4 or 8 digits.")
            wpa = Wpa()
            wpa.ready(0, port)
            try:
                led, _ = group(wpa, address, pin, 0)
            except Stop as e:
                if "lead" not in str(e):
                    raise
                led, _ = group(wpa, address, pin, 15)
            wpa.ask("P2P_STOP_FIND")
            ours = address_on(led)
            sock, peer = accept(server, 45, lambda mine, _: mine == ours)
        else:
            try:
                host = socket.gethostbyname(address)
                signal_sock = socket.create_connection((host, MICE_PORT), 8)
                signal_sock.sendall(ready_message(port))
            except OSError:
                raise Stop("Nothing there takes wireless pictures. Its program for that has to be open.")
            # (somebody has to say yes there first)
            sock, peer = accept(server, 90, lambda _, it: it == host)
        source(sock, peer, options)
    finally:
        server.close()
        if signal_sock:
            try:
                signal_sock.sendall(struct.pack(">HBB", 4, 1, 2))      # STOP_PROJECTION
            except OSError:
                pass
            signal_sock.close()
        if wpa:
            if led:
                wpa.ask("P2P_GROUP_REMOVE " + led)
            wpa.ask("P2P_CANCEL")
            wpa.ask("SET wifi_display 0")
            wpa.close()


def whole(chunks, patience=2.5):
    """A transport stream from its first whole picture on, with the tables that
    say what is in it before that. Whoever comes in the middle would otherwise
    see grey blocks for a while. After `patience` seconds it begins anyway."""
    tables, table, video, begun, since = {}, None, set(), False, None
    for data in chunks:
        if begun:
            yield data
            continue
        since = since or time.monotonic()
        for at in range(0, len(data) - TS + 1, TS):
            p = data[at:at + TS]
            if p[0] != 0x47:
                continue
            pid, extra = (p[1] & 31) << 8 | p[2], p[3] >> 4 & 3
            start = 4 + (1 + p[4] if extra & 2 else 0)
            if pid in video and extra & 2 and p[4] and p[5] & 0x40:
                begun = True
                yield b"".join(tables[k] for k in sorted(tables)) + data[at:]
                break
            if not p[1] & 0x40 or start > 160:
                continue
            s = p[start + 1 + p[start]:]                  # (a table)
            if pid == 0 and len(s) > 12 and s[0] == 0:
                tables[0], table = p, (s[10] & 31) << 8 | s[11]
            elif pid == table and len(s) > 12 and s[0] == 2:
                tables[1] = p
                end = min(3 + ((s[1] & 15) << 8 | s[2]) - 4, len(s) - 4)
                i = 12 + ((s[10] & 15) << 8 | s[11])
                while i < end:
                    if s[i] in (0x1B, 0x24, 2):           # H.264, H.265, MPEG-2
                        video.add((s[i + 1] & 31) << 8 | s[i + 2])
                    i += 5 + ((s[i + 3] & 15) << 8 | s[i + 4])
        if not begun and time.monotonic() - since > patience:
            begun = True
            yield data


# --- receiving ---------------------------------------------------------------------
class Viewer:
    """Takes the packets, puts them in order and hands the stream to a player,
    which opens the pipe."""

    def __init__(self):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
        for p in (1028, 0):
            try:
                self.sock.bind(("", p))
                break
            except OSError:
                continue
        self.port = self.sock.getsockname()[1]
        self.sock.settimeout(0.5)
        self.pipe = RUN + "/picture.ts"
        if os.path.exists(self.pipe):
            os.unlink(self.pipe)
        os.mkfifo(self.pipe, 0o600)
        self.came = self.lost = 0
        self.last = time.monotonic()
        self.over = self.closed = False
        self.peer = None

    def start(self, peer):
        self.peer = peer
        threading.Thread(target=self.go, daemon=True).start()

    def order(self, packets):
        """Generator of payloads in their order: late ones are waited for a little."""
        want, early = None, {}
        for p in packets:
            if len(p) < 12 or p[0] >> 6 != 2:
                continue
            seq = struct.unpack(">H", p[2:4])[0]
            at = 12 + 4 * (p[0] & 15)
            if p[0] & 16 and len(p) >= at + 4:
                at += 4 + 4 * struct.unpack(">H", p[at + 2:at + 4])[0]
            data = p[at:len(p) - p[-1]] if p[0] & 32 else p[at:]
            if want is None:
                want = seq
            ahead = seq - want & 0xFFFF
            if ahead >= 0x8000:
                continue                                  # (too late)
            early[seq] = data
            if want not in early and (len(early) > 12 or ahead > 600):
                self.lost += 1
                want = min(early, key=lambda s: s - want & 0xFFFF)
            while want in early:
                yield early.pop(want)
                want = want + 1 & 0xFFFF

    def packets(self, player):
        # (a pipe without a reader has an error)
        there = select.poll()
        there.register(player, 0)
        while not self.closed:
            try:
                data, (who, _) = self.sock.recvfrom(4096)
            except socket.timeout:
                if there.poll(0):
                    return
                continue
            except OSError:
                return
            if who == self.peer:
                self.last = time.monotonic()
                self.came += 1
                yield data

    def go(self):
        # (opening waits for the player; what comes until then is old)
        try:
            fd = os.open(self.pipe, os.O_WRONLY)
            for _ in range(20000):
                if not select.select([self.sock], [], [], 0)[0]:
                    break
                self.sock.recv(4096)
            self.lost += 1                                # (so a whole picture is asked for)
            with os.fdopen(fd, "wb", buffering=0) as f:
                for data in whole(self.order(self.packets(f))):
                    f.write(data)
        except OSError:
            pass                                          # (its window was closed)
        self.over = True

    def close(self):
        self.closed = True
        # (if no player ever came, the thread waits in open)
        try:
            os.close(os.open(self.pipe, os.O_RDONLY | os.O_NONBLOCK))
        except OSError:
            pass
        time.sleep(0.1)
        self.sock.close()
        if os.path.exists(self.pipe):
            os.unlink(self.pipe)


def sink(host, port, name, seconds=20):
    """The one that receives, from the moment both may talk."""
    end = time.monotonic() + seconds
    while True:
        try:
            s = socket.create_connection((host, port), 4)
            break
        except OSError:
            if time.monotonic() > end:
                raise Stop("%s did not start to send." % name)
            time.sleep(0.4)
    s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    s.settimeout(10)
    r, view = Rtsp(s, "sink"), Viewer()
    url, session = "rtsp://%s/wfd1.0/streamid=0" % host, ""
    wait = {}                      # what our questions were, by their number
    heard = time.monotonic()
    can = {
        # (H.264 baseline and high, up to 1920 x 1080, 60 whole pictures a second)
        "wfd_video_formats": "00 00 01 10 0001bdeb 00000000 00000000 00 0000 0000 00 none none, 02 10 0001bdeb 00000000 00000000 00 0000 0000 00 none none",
        "wfd_audio_codecs": "AAC 00000001 00",
        "wfd_client_rtp_ports": "RTP/AVP/UDP;unicast %d 0 mode=play" % view.port,
        "wfd_content_protection": "none", "wfd_3d_video_formats": "none", "wfd_display_edid": "none", "wfd_coupled_sink": "none",
        "wfd_uibc_capability": "none", "wfd_standby_resume_capability": "none", "wfd_connector_type": "05",
    }
    lost, renewed = 0, 0.0
    try:
        while True:
            m = r.read(0.5)
            now = time.monotonic()
            if view.over:
                raise KeyboardInterrupt
            if view.lost != lost and now - renewed > 1:
                # (packets were lost: ask for a whole picture)
                lost, renewed = view.lost, now
                wait[r.request("SET_PARAMETER " + "rtsp://localhost/wfd1.0", [("Session", session)], "wfd_idr_request\r\n")] = "IDR"
            if m is None:
                if now - max(heard, view.last if view.came else 0) > 75:
                    raise Stop("%s is gone." % name)
                continue
            heard = now
            what, heads, body = m
            if what.startswith("RTSP/"):
                was = wait.pop(int(heads.get("cseq", "0") or 0), "")
                if was in ("SETUP", "PLAY") and " 200" not in what:
                    raise Stop("%s does not send its picture." % name)
                if was == "SETUP":
                    session = heads.get("session", "").split(";")[0]
                    wait[r.request("PLAY " + url, [("Session", session)])] = "PLAY"
                elif was == "PLAY":
                    view.start(host)
                    tell("show", view.pipe + "\t" + name)
                continue
            kind = what.split()[0].upper()
            if kind == "OPTIONS":
                r.reply(heads, [("Public", "org.wfa.wfd1.0, SET_PARAMETER, GET_PARAMETER")])
                wait[r.request("OPTIONS *", [("Require", "org.wfa.wfd1.0")])] = "OPTIONS"
            elif kind == "GET_PARAMETER":
                asked = [l.strip().lower() for l in body.splitlines() if l.strip()]
                r.reply(heads, body="".join("%s: %s\r\n" % (a, can[a]) for a in asked if a in can))
            elif kind == "SET_PARAMETER":
                r.reply(heads)
                said = lines_of(body)
                there = said.get("wfd_presentation_url", "none").split()
                if there and re.match(r"rtsp://", there[0]):
                    url = there[0]
                trigger = said.get("wfd_trigger_method", "").upper()
                if trigger == "SETUP":
                    wait[r.request("SETUP " + url, [("Transport", "RTP/AVP/UDP;unicast;client_port=%d" % view.port)])] = "SETUP"
                elif trigger == "PLAY":
                    wait[r.request("PLAY " + url, [("Session", session)])] = ""
                elif trigger == "PAUSE":
                    wait[r.request("PAUSE " + url, [("Session", session)])] = ""
                elif trigger == "TEARDOWN":
                    r.request("TEARDOWN " + url, [("Session", session)])
                    raise Stop("%s ended it." % name)
            else:
                r.reply(heads, code="501 Not Implemented")
    except KeyboardInterrupt:
        try:
            r.request("TEARDOWN " + url, [("Session", session)])
            r.read(1)
        except (Stop, OSError):
            pass
        if view.over:
            raise Stop("")             # (whoever looked closed the window)
        raise
    finally:
        view.close()
        s.close()


def gave_up(s):
    """Has the other side of a connection gone?"""
    try:
        if not select.select([s], [], [], 0)[0]:
            return False
        data = s.recv(4096)
        return data == b"" or data[3:4] == b"\x02"          # STOP_PROJECTION
    except OSError:
        return True


def may(name, gone=lambda: False):
    """Ask whoever sits here."""
    if os.path.exists(RUN + "/answer"):
        os.unlink(RUN + "/answer")
    tell("ask", name)
    end = time.monotonic() + 60
    while time.monotonic() < end:
        try:
            with open(RUN + "/answer") as f:
                said = f.read().strip()
            os.unlink(RUN + "/answer")
            return said == "yes"
        except OSError:
            if gone():
                return False
            time.sleep(0.15)
    return False


def led_by(interface, ours, lead):
    """The address of the one at the other end of a Wi-Fi Direct connection."""
    end = time.monotonic() + 30
    while time.monotonic() < end:
        if lead:
            # (we gave it its address)
            t = subprocess.run(["networkctl", "--no-pager", "--full", "status", interface], capture_output=True, text=True).stdout
            found = re.findall(r"(\d+\.\d+\.\d+\.\d+) \(to ", t)
        else:
            index = socket.if_nametoindex(interface)
            try:
                with open("/run/systemd/netif/leases/%d" % index) as f:
                    found = re.findall(r"^SERVER_ADDRESS=([\d.]+)", f.read(), re.M)
            except OSError:
                found = []
        if not found:
            t = subprocess.run(["ip", "-4", "neigh", "show", "dev", interface], capture_output=True, text=True).stdout
            found = re.findall(r"^([\d.]+) .*(?:REACHABLE|STALE|DELAY)", t, re.M)
        found = [f for f in found if f != ours]
        if found:
            return found[-1]
        time.sleep(0.4)
    raise Stop("The connection got no address.")


def receive():
    """Wait, ask, show; and wait again, until it is stopped."""
    name = our_name()
    if os.path.exists(RUN + "/last"):
        os.unlink(RUN + "/last")
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    lan = True
    try:
        server.bind(("", MICE_PORT))
        server.listen(2)
    except OSError as e:
        lan = False
        log("no pictures from the network:", e)
    over = threading.Event()
    wpa, why = None, ""
    try:
        try:
            wpa = Wpa()
            wpa.ready(1)
            if wpa.ask("P2P_FIND") != "OK":
                raise Stop("The Wi-Fi of this computer cannot connect to screens.")
        except Stop as e:
            why = str(e)
            log(why)
            if wpa:
                wpa.close()
            wpa = None
        if not wpa and not lan:
            raise Stop(why)
        if lan:
            threading.Thread(target=answer_network, args=(name, over), daemon=True).start()
        after = ""
        while True:
            tell("waiting", "%s\t%s\t%s" % (name, "wifi" if wpa else "lan", after))
            after = ""
            asked = None
            while not asked:
                if lan and select.select([server], [], [], 0 if wpa else 0.5)[0]:
                    asked = ("lan",) + server.accept()
                elif wpa:
                    for e in wpa.wait(0.5):
                        m = re.match(r"P2P-(?:PROV-DISC-PBC-REQ|GO-NEG-REQUEST) ([0-9a-f:]{17})", e)
                        if m:
                            asked = ("wifi", m.group(1), None)
                            break
            try:
                if asked[0] == "lan":
                    from_network(asked[1], asked[2][0])
                else:
                    from_wifi(wpa, asked[1])
            except Stop as e:
                after = str(e)
                log("over:", after)
            # (the desktop's window for this was closed in the meantime)
            if os.path.exists(RUN + "/last"):
                break
            if wpa:
                wpa.ask("P2P_FIND")
    finally:
        over.set()
        server.close()
        if wpa:
            wpa.ask("P2P_STOP_FIND")
            wpa.ask("SET wifi_display 0")
            wpa.close()


def from_network(s, peer):
    try:
        s.settimeout(5)
        data, m = b"", None
        while m is None:
            new = s.recv(4096)
            if not new:
                raise Stop("")
            data += new
            m = read_message(data)
        command, parts = m
        if command != 1:
            raise Stop("")
        name = clean(parts.get(0, b"").decode("utf-16", "replace")) or peer
        port = struct.unpack(">H", parts[2])[0] if len(parts.get(2, b"")) == 2 else RTSP_PORT
        if not may(name, lambda: gave_up(s)):
            raise Stop("")
        tell("busy", name)
        sink(peer, port, name)
    except (OSError, ValueError):
        raise Stop("")
    finally:
        s.close()


def from_wifi(wpa, address):
    p = wpa.peer(address)
    name = clean(p.get("device_name", "")) or address
    info = wfd_info(p.get("wfd_subelems", ""))
    port = info[2] if info and info[2] else RTSP_PORT
    if not may(name):
        wpa.ask("P2P_REJECT " + address)
        raise Stop("")
    tell("busy", name)
    led, lead = group(wpa, address, "", int(os.environ.get("KB_CAST_INTENT", "7")))
    try:
        ours = address_on(led)
        sink(led_by(led, ours, lead), port, name)
    finally:
        wpa.ask("P2P_GROUP_REMOVE " + led)


# --- the commands --------------------------------------------------------------------
def find(seconds):
    found, wifi, why = {}, {}, ""
    t = threading.Thread(target=ask_network, args=(seconds, found), daemon=True)
    t.start()
    wpa = None
    try:
        wpa = Wpa()
        wpa.ready(0)
        if wpa.ask("P2P_FIND %d" % (seconds + 1)) != "OK":
            raise Stop("The Wi-Fi of this computer cannot connect to screens.")
        for e in wpa.wait(seconds):
            m = re.match(r"P2P-DEVICE-FOUND (\S+) ", e)
            if not m:
                continue
            info = wfd_info((re.search(r"wfd_dev_info=(\S+)", e) or ["", ""])[1])
            name = re.search(r" name='(.*?)' config_methods", e)
            if info and info[0] in (1, 3):
                wifi[m.group(1)] = clean(name.group(1) if name else "") or m.group(1)
        wpa.ask("P2P_STOP_FIND")
    except Stop as e:
        why = str(e)
    finally:
        if wpa:
            wpa.close()
    t.join(seconds + 1)
    for kind, v in (("wifi", wifi), ("lan", found)):
        for a, n in sorted(v.items(), key=lambda x: x[1].lower()):
            print(kind, a, n, sep="\t")
    if why:
        print("!", "wifi", why, sep="\t")


def background(work, *args):
    """Go on without whoever started us."""
    end_other()
    os.makedirs(RUN, mode=0o700, exist_ok=True)
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    tell("busy")
    if os.fork():
        return
    os.setsid()
    null = os.open("/dev/null", os.O_RDWR)
    out = os.open(LOG, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    for a, b in ((null, 0), (out, 1), (out, 2)):
        os.dup2(a, b)
    with open(RUN + "/pid", "w") as f:
        f.write(str(os.getpid()))

    def stop(*_):
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    signal.signal(signal.SIGHUP, stop)
    said = ""
    try:
        work(*args)
    except Stop as e:
        said = str(e)
    except KeyboardInterrupt:
        pass
    except Exception:
        import traceback
        traceback.print_exc()
        said = "It did not work. (~/.cache/kb-cast.log says more.)"
    try:
        sound_here()
        tell("off", said)
        os.unlink(RUN + "/pid")
    except OSError:
        pass
    os._exit(0)


def main(a):
    if a[:1] == ["find"]:
        os.makedirs(os.path.dirname(LOG), exist_ok=True)
        if running():
            sys.exit("Something is shown already.")
        find(max(2, min(30, int(a[1]))) if len(a) > 1 and a[1].isdigit() else 8)
    elif a[:1] == ["send"] and len(a) >= 4 and a[1] in ("wifi", "lan"):
        options = dict(x.split("=", 1) for x in a[4:] if "=" in x)
        options["name"] = clean(a[3]) or a[2]
        background(send, a[1], a[2], options)
    elif a == ["receive"]:
        background(receive)
    elif a[:1] == ["answer"] and a[1:] in (["yes"], ["no"]):
        with open(RUN + "/answer.new", "w") as f:
            f.write(a[1])
        os.rename(RUN + "/answer.new", RUN + "/answer")
    elif a == ["status"]:
        print(status())
    elif a == ["stop"]:
        end_other()
        sound_here()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
