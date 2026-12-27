#!/usr/bin/python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Dictation for Megabyte (the microphone key). Speech becomes text on this
computer, with no Internet: whisper.cpp and a language model that is fetched
once. The desktop (megabyte/src/toprow.rs) calls:

  dictate.py have            exit 0 if the model and whisper are here
  dictate.py get             fetch the model, printing a percentage per line
  dictate.py write FILE LANG write down the 16 kHz WAV; the text goes to stdout
"""
import os, sys, subprocess, tempfile, urllib.request

# The small multilingual model, quantised: good words, about 190 MB.
MODEL = "ggml-small-q5_1.bin"
URL = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/" + MODEL
# openssl of Debian trusts the usual authorities; huggingface redirects to a CDN.

def home():
    return os.path.expanduser("~")

def model_path():
    d = os.path.join(os.environ.get("XDG_DATA_HOME", os.path.join(home(), ".local", "share")), "megabyte", "whisper")
    return os.path.join(d, MODEL)

def whisper():
    """The whisper.cpp program, whatever this version calls it."""
    for name in ("whisper-cli", "whisper", "whisper.cpp", "main"):
        p = subprocess.run(["sh", "-c", "command -v " + name], stdout=subprocess.PIPE, text=True)
        if p.returncode == 0 and p.stdout.strip():
            return p.stdout.strip()
    return None

def ready():
    """The whisper program is here (the model may still need fetching)."""
    return 0 if whisper() else 1

def have():
    return 0 if (whisper() and os.path.exists(model_path()) and os.path.getsize(model_path()) > 10_000_000) else 1

def get():
    if whisper() is None:
        sys.stderr.write("The speech program (whisper.cpp) is not installed.\n")
        return 1
    path = model_path()
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".part"
    try:
        req = urllib.request.Request(URL, headers={"User-Agent": "Megabyte"})
        with urllib.request.urlopen(req, timeout=60) as r, open(tmp, "wb") as f:
            total = int(r.headers.get("Content-Length") or 0)
            done = last = 0
            while True:
                b = r.read(262144)
                if not b:
                    break
                f.write(b)
                done += len(b)
                pct = done * 100 // total if total else 0
                if pct != last:
                    print(pct, flush=True)
                    last = pct
        os.replace(tmp, path)
    except Exception as e:
        try:
            os.remove(tmp)
        except OSError:
            pass
        sys.stderr.write("The download did not work (%s). Please try again when the Internet is back.\n" % e)
        return 1
    return 0

def write(wav, lang):
    w = whisper()
    if w is None:
        sys.stderr.write("The speech program (whisper.cpp) is not installed.\n")
        return 1
    if have() != 0:
        sys.stderr.write("What dictation needs has not been fetched yet.\n")
        return 1
    args = [w, "-m", model_path(), "-f", wav, "-nt", "-np"]
    if lang and lang != "auto":
        args += ["-l", lang]
    else:
        args += ["-l", "auto"]
    p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    if p.returncode != 0:
        sys.stderr.write("The words could not be made out.\n")
        return 1
    # -nt -np still prints the segments; join them into one line.
    text = " ".join(l.strip() for l in p.stdout.splitlines() if l.strip())
    # whisper says this when it hears nothing worth words.
    for noise in ("[BLANK_AUDIO]", "(silence)", "[ Silence ]"):
        text = text.replace(noise, "")
    print(text.strip())
    return 0

def main(argv):
    if not argv:
        return 2
    if argv[0] == "have":
        return have()
    if argv[0] == "ready":
        return ready()
    if argv[0] == "get":
        return get()
    if argv[0] == "write" and len(argv) >= 2:
        return write(argv[1], argv[2] if len(argv) > 2 else "auto")
    return 2

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
