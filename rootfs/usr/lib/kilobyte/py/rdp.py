#!/usr/bin/python3
"""Remote desktops (RDP: Windows, or Linux with xrdp) for Megabyte's window
"Remote Computer". FreeRDP shows them.

    rdp.py probe ADDRESS    does a remote desktop answer there, and who is it?
                            HOW<TAB>FINGERPRINT<TAB>NAME; HOW is "tls" or "old"
                            (no certificate: the connection is poorly protected)
    rdp.py read FILE.rdp    what such a file says: KEY<TAB>VALUE lines (address,
                            user, domain, gateway)
    rdp.py run FILE         connect. FILE has FreeRDP's arguments, one a line, the
                            password among them; it is deleted at once, and they
                            go through a pipe, so that no list of processes shows them

What went wrong is said in the last line, in words for everybody.
"""
import hashlib
import os
import re
import socket
import ssl
import struct
import subprocess
import sys
import time
import warnings

PORT = 3389
PROGRAMS = ("xfreerdp3", "xfreerdp")
# what FreeRDP writes when it ends, and what it means
WHY = [
    ("LOGON_FAILURE|WRONG_PASSWORD|AUTHENTICATION_FAILED|STATUS_LOGON_FAILURE|0x00020014", "The user name or the password is not right."),
    ("ACCOUNT_LOCKED_OUT", "This account is locked: too many wrong passwords. Ask whoever looks after the computer."),
    ("ACCOUNT_DISABLED", "This account is switched off."),
    ("ACCOUNT_EXPIRED", "This account has expired."),
    ("PASSWORD_(CERTAINLY_)?EXPIRED|PASSWORD_MUST_CHANGE", "The password has expired. Change it at that computer first."),
    ("ACCOUNT_RESTRICTION|LOGON_TYPE_NOT_GRANTED|SERVER_INSUFFICIENT_PRIVILEGES|SERVER_DENIED_CONNECTION", "This user may not log in from far away. It has to be allowed at that computer; accounts without a password never may."),
    ("fingerprint.*mismatch|certificate.*(denied|not trusted)|VERIFY.*FAILED|TLS_CONNECT_FAILED", "The computer could not prove who it is."),
    ("SECURITY_NEGO_CONNECT_FAILED|HYBRID_REQUIRED", "That computer wants another way to log in than this program has."),
    ("DISCONNECTED_BY_OTHER_?CONNECTION", "Somebody else logged in there with the same name, so this connection ended."),
    ("IDLE_TIMEOUT|LOGON_TIMEOUT", "The computer ended the connection because nothing happened for a while."),
    ("DNS_NAME_NOT_FOUND|DNS_ERROR", "There is no computer of that name."),
    ("CONNECT_TRANSPORT_FAILED|CONNECT_FAILED|TRANSPORT", "The connection was lost."),
]


def split(address):
    """("host", port) of host, host:port, 1::2 or [1::2]:port"""
    address = address.strip()
    m = re.fullmatch(r"\[([0-9a-fA-F:.%\w]+)\](?::(\d+))?", address) or re.fullmatch(r"([^:\[\]/\s]+)(?::(\d+))?", address)
    if m:
        host, port = m.group(1), int(m.group(2) or PORT)
    elif re.fullmatch(r"[0-9a-fA-F:]+(%\w+)?", address):
        host, port = address, PORT
    else:
        host, port = "", 0
    if not host or host.startswith("-") or not 0 < port < 65536:
        sys.exit("That is not the name or address of a computer.")
    return host, port


def exactly(s, n):
    out = b""
    while len(out) < n:
        more = s.recv(n - len(out))
        if not more:
            raise ConnectionError
        out += more
    return out


def probe(address):
    """(how, fingerprint, name) of the remote desktop there."""
    host, port = split(address)
    try:
        s = socket.create_connection((host, port), timeout=8)
    except socket.gaierror:
        sys.exit("There is no computer of that name. Its address (such as 192.168.1.20) may work instead.")
    except ConnectionRefusedError:
        sys.exit("The computer is there, but its remote desktop is not switched on.")
    except OSError:
        sys.exit("The computer does not answer. Is it on, and in the same network (or connected by VPN)?")
    with s:
        try:
            # X.224: may I connect, protected by TLS, with or without logging in first?
            s.sendall(struct.pack(">BBH", 3, 0, 19) + bytes([14, 0xE0, 0, 0, 0, 0, 0]) + struct.pack("<BBHI", 1, 0, 8, 3))
            version, _, length = struct.unpack(">BBH", exactly(s, 4))
            if version != 3 or not 7 <= length <= 512:
                raise ConnectionError
            answer = exactly(s, length - 4)
            if answer[1] != 0xD0:
                raise ConnectionError
            kind, _, _, value = struct.unpack("<BBHI", answer[7:15]) if len(answer) >= 15 else (0, 0, 0, 0)
            if kind != 2 or not value & 3:
                return "old", "", ""
            how = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            # (it is only asked who it is here; the fingerprint is compared later,
            # and FreeRDP makes a connection of its own)
            how.check_hostname, how.verify_mode = False, ssl.CERT_NONE
            with warnings.catch_warnings():        # (old computers know nothing newer)
                warnings.simplefilter("ignore")
                how.minimum_version = ssl.TLSVersion.TLSv1
            how.set_ciphers("ALL:@SECLEVEL=0")
            with how.wrap_socket(s, server_hostname=None if re.fullmatch(r"[\d.]+|.*:.*", host) else host) as t:
                cert = t.getpeercert(True)
        except (OSError, struct.error, IndexError):
            sys.exit("Something answers there, but it is no remote desktop.")
    return "tls", hashlib.sha256(cert).hexdigest(), common_name(cert)


def common_name(cert):
    """The last CN in a certificate (that of its owner comes after its issuer's)."""
    out, at = "", 0
    while (at := cert.find(b"\x06\x03\x55\x04\x03", at)) >= 0:
        at += 5
        n = cert[at + 1] if at + 1 < len(cert) else 0
        if n < 128:
            raw = cert[at + 2:at + 2 + n]
            out = raw.decode("utf-16-be" if cert[at] == 0x1E else "utf-8", "replace")
    return re.sub(r"[^\w .@*-]", "", out)[:60]


def read(path):
    with open(path, "rb") as f:
        raw = f.read(200_000)
    text = raw.decode("utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig", "replace")
    v = {}
    for line in text.splitlines():
        p = line.split(":", 2)
        if len(p) == 3:
            v[p[0].strip().lower()] = p[2].strip()
    address = v.get("full address") or v.get("alternate full address") or ""
    port = v.get("server port", "")
    if port.isdigit() and int(port) != PORT and address and ":" not in address:
        address += ":" + port
    user, domain = v.get("username", ""), v.get("domain", "")
    if "\\" in user and not domain:
        domain, user = user.split("\\", 1)
    gateway = v.get("gatewayhostname", "") if v.get("gatewayusagemethod", "0") in ("1", "2") else ""
    if not address:
        sys.exit("This file does not say which computer to connect to.")
    for k, x in (("address", address), ("user", user), ("domain", domain), ("gateway", gateway)):
        print(k + "\t" + re.sub(r"\s+", " ", x))


def why(log):
    for words, text in WHY:
        if re.search(words, log, re.I):
            return text
    return ""


def notify(title, text):
    lib = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    subprocess.run(["python3", os.path.join(lib, "py/deskrun.py"), "notify", title, text], check=False,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def run(path):
    with open(path, encoding="utf-8") as f:
        args = f.read()
    os.unlink(path)
    program = next((p for p in PROGRAMS if any(os.access(os.path.join(d, p), os.X_OK) for d in os.environ.get("PATH", "").split(":"))), None)
    if not program:
        sys.exit("The program for it is missing. In the Terminal: sudo apt install freerdp3-x11")
    scale = os.environ.get("GDK_SCALE", "1")
    if scale in ("2", "3"):
        args += "/scale-desktop:%s00\n" % scale
    began = time.time()
    p = subprocess.Popen([program, "/args-from:stdin"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    p.stdin.write(args)
    p.stdin.close()
    log = []
    for line in p.stdout:
        log = log[-60:] + [line]
        sys.stderr.write(line)
    code = p.wait()
    text = why("".join(log))
    # (0 to 12: it was ended there or here, as it should be)
    if code <= 12 and not text:
        return 0
    text = text or "The connection ended (%d)." % code
    print(text, file=sys.stderr, flush=True)
    if time.time() - began > 20:
        notify("Remote Computer", text)
        return 0
    return 1


def main(args):
    if args[:1] == ["probe"] and len(args) == 2:
        print("\t".join(probe(args[1])))
    elif args[:1] == ["read"] and len(args) == 2:
        read(args[1])
    elif args[:1] == ["run"] and len(args) == 2:
        sys.exit(run(args[1]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except OSError as e:
        sys.exit("It did not work: %s" % (e.strerror or e))
