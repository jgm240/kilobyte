#!/usr/bin/python3
"""Sticks, memory cards and discs, for Megabyte's desktop.

    drives.py list          what is plugged in and which discs are in, a line each:
                            KIND<TAB>DEVICE<TAB>NAME<TAB>BYTES<TAB>FOLDER
                            KIND: stick, data, audio, blank, locked (encrypted)
                            FOLDER: where it is open, or empty
    drives.py open DEVICE   open it (as the user's, sticks also for writing):
                            KIND<TAB>FOLDER; a DVD film is KIND "film"
    drives.py eject DEVICE  write what is still to be written, close it and let
                            it go; else says which programs still use it

Nothing on them is ever started. Root's part of it is done by kb-root.
"""
import json
import os
import re
import subprocess
import sys

ROOT = ["sudo", "-n", "/usr/lib/kilobyte/kb-root"]
FIELDS = "NAME,TYPE,TRAN,RM,SIZE,MODEL,LABEL,FSTYPE,MOUNTPOINT,PARTTYPENAME"
SYSTEM = {"/", "/boot", "/boot/efi", "/run/live/medium", "/usr", "/home", "[SWAP]"}


def lsblk(*more):
    out = subprocess.run(["lsblk", "-Jpb", "-o", FIELDS, *more], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    try:
        return json.loads(out).get("blockdevices") or []
    except ValueError:
        return []


def all_of(disk):
    yield disk
    for c in disk.get("children") or []:
        yield from all_of(c)


def props(dev):
    out = subprocess.run(["udevadm", "info", "-q", "property", "-n", dev], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    return dict(line.split("=", 1) for line in out.splitlines() if "=" in line)


def plain(text, usual):
    """A name that can be shown."""
    text = re.sub(r"\\x([0-9a-fA-F]{2})", lambda m: chr(int(m.group(1), 16)), text or "").replace("_", " ")
    text = "".join(c for c in text if c.isprintable()).strip()
    return text[:40] or usual


def size(n):
    for unit in ("bytes", "KB", "MB", "GB"):
        if n < 1000:
            return f"{n:.0f} {unit}"
        n /= 1000
    return f"{n:.1f} TB" if n < 10 else f"{n:.0f} TB"


def disc(d):
    """What kind of disc is in a drive, or None."""
    p = props(d["name"])
    if p.get("ID_CDROM_MEDIA") != "1":
        return None
    if p.get("ID_CDROM_MEDIA_STATE") == "blank":
        return "blank", "Empty disc"
    if int(p.get("ID_CDROM_MEDIA_TRACK_COUNT_AUDIO") or 0) > 0:
        return "audio", "Audio CD"
    return "data", plain(p.get("ID_FS_LABEL") or d.get("label"), "Disc")


def found():
    """(kind, device, name, bytes, folder) of everything."""
    out = []
    for d in lsblk():
        parts = list(all_of(d))
        if any(p.get("mountpoint") in SYSTEM for p in parts):
            continue                                       # the running system is on it
        base = os.path.basename(d["name"])
        if d.get("type") == "rom":
            k = disc(d)
            if k:
                out.append((k[0], d["name"], k[1], int(d.get("size") or 0), d.get("mountpoint") or ""))
            continue
        if d.get("type") != "disk" or base.startswith(("loop", "zram", "ram")):
            continue
        if not (d.get("rm") in (True, "1", 1) or d.get("tran") == "usb"):
            continue
        inside = [p for p in parts[1:] if p.get("fstype")] or [p for p in parts[:1] if p.get("fstype")]
        # (a start-up partition is nothing to look at, unless there is nothing else)
        inside = [p for p in inside if p.get("parttypename") != "EFI System"] or inside
        for p in inside:
            if p["fstype"] in ("swap", "LVM2_member", "linux_raid_member"):
                continue
            n = int(p.get("size") or 0)
            usual = (size(int(d.get("size") or 0)) + " stick") if len(inside) == 1 else size(n) + " part"
            kind = "locked" if p["fstype"] == "crypto_LUKS" else "stick"
            out.append((kind, p["name"], plain(p.get("label"), usual), n, p.get("mountpoint") or ""))
    return out


def root(*args):
    r = subprocess.run([*ROOT, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    return r.returncode, r.stdout.strip(), (r.stderr.strip().splitlines() or [""])[-1]


def open_drive(dev):
    kind, _, _, _, folder = next((f for f in found() if f[1] == dev), (None,) * 5)
    if kind is None:
        sys.exit("It is not there any more.")
    if kind in ("audio", "blank", "locked"):
        return kind, ""
    if not folder:
        rc, folder, why = root("usb" if kind == "stick" else "disc", "mount", dev)
        if rc or not os.path.isdir(folder):
            sys.exit(why or "It could not be opened.")
    if kind == "data" and any(n.upper() == "VIDEO_TS" for n in os.listdir(folder)):
        kind = "film"
    return kind, folder


def users(folder):
    """The user's programs that have something open there."""
    names = []
    for pid in filter(str.isdigit, os.listdir("/proc")):
        if int(pid) == os.getpid():
            continue
        try:
            links = [f"/proc/{pid}/cwd"] + [f"/proc/{pid}/fd/{n}" for n in os.listdir(f"/proc/{pid}/fd")]
            if any((os.readlink(x) + "/").startswith(folder + "/") for x in links):
                with open(f"/proc/{pid}/comm") as f:
                    names.append(f.read().strip())
        except OSError:
            continue
    return sorted(set(names))


def eject(dev):
    drive = next((f for f in found() if f[1] == dev), None)
    if drive is None:
        return                                             # gone already
    rc, _, why = root("usb" if drive[0] in ("stick", "locked") else "disc", "eject", dev)
    if rc:
        busy = users(drive[4]) if drive[4] else []
        sys.exit(("Still used by " + ", ".join(busy[:3]) + ".") if busy else why or "It is still in use.")


def main(args):
    if args == ["list"]:
        for f in found():
            print("\t".join(str(x) for x in f))
    elif len(args) == 2 and args[0] == "open":
        print("\t".join(open_drive(args[1])))
    elif len(args) == 2 and args[0] == "eject":
        eject(args[1])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
