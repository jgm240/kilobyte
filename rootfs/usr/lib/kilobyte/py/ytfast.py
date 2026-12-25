#!/usr/bin/python3
"""Where a YouTube video's picture and sound come from, found quickly.

    ytfast.py sound URL           the address of its sound
    ytfast.py watch URL HEIGHT    TITLE, the picture's address and the sound's
                                  (empty: the picture has it), one per line
    ytfast.py ahead sound|watch URL [HEIGHT]
                                  look already, in the background: the answer
                                  is there when somebody presses Play
    ytfast.py title URL           the title alone

yt-dlp does the work. On its own it downloads YouTube's player program again
for every video and takes it apart, which is most of the time it needs; here
both are kept (~/.cache/kilobyte/youtube, ~/.cache/yt-dlp). Addresses are used again as long as they are valid
(some hours), and whoever asks while another looks waits for that answer.
"""
import contextlib
import fcntl
import hashlib
import json
import os
import re
import subprocess
import sys
import time
import urllib.parse
import urllib.request

CACHE = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "kilobyte", "youtube")
HOSTS = ("www.youtube.com", "youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be")
MAKERS = "/usr/local/bin/yt-dlp"
CONF = "/etc/yt-dlp.conf"


def is_youtube(url):
    return urllib.parse.urlsplit(url).hostname in HOSTS


def wanted(kind, height):
    if kind == "sound":
        return "ba[ext=m4a]/ba/b"
    return f"bv*[height<={height}]+ba/b[height<={height}]/b"


def tidy():
    """Old players and answers go."""
    with contextlib.suppress(OSError):
        for f in os.scandir(CACHE):
            if time.time() - f.stat().st_mtime > (30 if f.name.startswith("player-") else 1) * 86400:
                os.unlink(f.path)


def keep_players():
    """Have yt-dlp keep YouTube's player program on the disk."""
    from yt_dlp.extractor.youtube import YoutubeIE
    usual = YoutubeIE._load_player

    def load(self, video_id, player_url, *args, **more):
        path = os.path.join(CACHE, "player-" + hashlib.sha1(player_url.encode()).hexdigest())
        with contextlib.suppress(OSError):
            with open(path, encoding="utf-8") as f:
                code = f.read()
            if len(code) > 100_000:
                os.utime(path)
                return code
        code = usual(self, video_id, player_url, *args, **more)
        if code:
            with contextlib.suppress(OSError):
                with open(f"{path}.{os.getpid()}", "w", encoding="utf-8") as f:
                    f.write(code)
                os.replace(f"{path}.{os.getpid()}", path)
        return code

    YoutubeIE._load_player = load
    # (the same for what is made of it: with the small JavaScript engine that
    # takes longer than everything else)
    from yt_dlp.extractor.youtube.jsc._builtin.ejs import EJSBaseJCP
    EJSBaseJCP._ENABLE_PREPROCESSED_PLAYER_CACHE = True


def look(url, kind, height):
    """yt-dlp's answer, inside this program."""
    if os.path.isfile(MAKERS):
        sys.path.insert(0, MAKERS)                 # (one file that Python can import from)
    import yt_dlp
    with contextlib.suppress(Exception):
        keep_players()
    args = []
    with contextlib.suppress(OSError):
        with open(CONF) as f:
            for line in f:
                args += line.split("#")[0].split()
    args += ["--quiet", "--no-warnings", "--no-playlist", "--extractor-args", "youtube:skip=hls,dash,translated_subs"]
    with yt_dlp.YoutubeDL({**yt_dlp.parse_options(args).ydl_opts, "format": wanted(kind, height)}) as y:
        return y.extract_info(url, download=False)


def look_outside(url, kind, height):
    """The same from the program yt-dlp, in its usual way (slower)."""
    out = subprocess.run(["yt-dlp", "-J", "--no-warnings", "--no-playlist", "-f", wanted(kind, height), "--", url],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if out.returncode:
        raise OSError((out.stderr.strip().splitlines() or ["yt-dlp found nothing"])[-1])
    return json.loads(out.stdout)


def valid(answer):
    """Do its addresses work for at least twenty minutes more?"""
    ends = [int(m) for m in re.findall(r"[?&/]expire[=/](\d+)", " ".join(answer["urls"]))]
    return bool(answer["urls"]) and min(ends, default=0) > time.time() + 1200


def find(url, kind, height="720", again=False):
    """{"title": ..., "urls": [picture, sound] or [both]}"""
    os.makedirs(CACHE, exist_ok=True)
    name = hashlib.sha1(f"{kind} {height if kind == 'watch' else ''} {url}".encode()).hexdigest()
    path = os.path.join(CACHE, "answer-" + name)
    with open(path + ".lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not again:
            with contextlib.suppress(OSError, ValueError, KeyError):
                with open(path) as f:
                    answer = json.load(f)
                if valid(answer):
                    return answer
        tidy()
        try:
            info = look(url, kind, height)
        except Exception:
            info = look_outside(url, kind, height)
        parts = info.get("requested_formats") or [info]
        answer = {"title": info.get("title") or "", "urls": [p["url"] for p in parts if p.get("url")]}
        if not answer["urls"]:
            raise OSError("YouTube does not give this video.")
        with open(path + ".new", "w") as f:
            os.fchmod(f.fileno(), 0o600)
            json.dump(answer, f)
        os.replace(path + ".new", path)
        return answer


def title(url):
    """YouTube tells the title without any of that."""
    ask = "https://www.youtube.com/oembed?" + urllib.parse.urlencode({"url": url, "format": "json"})
    with urllib.request.urlopen(ask, timeout=15) as r:
        return json.load(r)["title"]


def main(args):
    if args[:1] == ["title"] and len(args) == 2 and is_youtube(args[1]):
        print(" ".join(title(args[1]).split()))
    elif args[:1] == ["sound"] and len(args) == 2:
        print(find(args[1], "sound")["urls"][-1])
    elif args[:1] == ["watch"] and len(args) == 3:
        a = find(args[1], "watch", args[2])
        print(" ".join(a["title"].split()))
        print(a["urls"][0])
        print(a["urls"][1] if len(a["urls"]) > 1 else "")
    elif args[:1] == ["ahead"] and len(args) in (3, 4) and args[1] in ("sound", "watch"):
        if is_youtube(args[2]) and os.fork() == 0:
            os.setsid()
            null = os.open(os.devnull, os.O_RDWR)
            for fd in (0, 1, 2):
                os.dup2(null, fd)
            os.nice(5)
            find(args[2], args[1], *args[3:])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (OSError, ValueError, KeyError) as e:
        sys.exit(str(e) or "YouTube does not answer.")
