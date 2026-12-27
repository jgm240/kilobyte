#!/bin/bash
# The Mac starts with Megabyte's logo only (rootfs/usr/lib/kilobyte/m1n1-logo):
# on a pretend m1n1 that carries Debian's logo, as Debian's package does, the
# logo is swapped and m1n1 itself stays as it was. Runs anywhere with Python.
set -u
here=$(cd "$(dirname "$0")/../.." && pwd)
bad=0
ok() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1  [$2]"; fi; }
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
python3 - "$t" <<'P'
import os, sys
t = sys.argv[1]
code = os.urandom(300000) + b"m1n1_logo_256128" + os.urandom(1000)     # (the words are in m1n1's code too)
debian = b"m1n1_logo_256128" + b"\x01\x02\x03\xff" * (256 * 256 + 128 * 128)
open(t + "/code", "wb").write(code)
open(t + "/m1n1.bin", "wb").write(code + debian)
open(t + "/plain.bin", "wb").write(code)
P
logo="$here/rootfs/usr/lib/kilobyte/m1n1-logo"
size() { stat -c %s "$1" 2>/dev/null || stat -f %z "$1"; }
ok "it makes Megabyte's m1n1"     '[ "$("$logo" "$t/m1n1.bin" "$t/out.bin")" = "$t/out.bin" ]'
ok "as large as Debian's"         '[ "$(size "$t/out.bin")" = "$(size "$t/m1n1.bin")" ]'
ok "m1n1 itself is unchanged"     'cmp -s -n "$(size "$t/code")" "$t/code" "$t/out.bin"'
ok "Debian's logo is gone"        '! grep -q -a $(printf "\\001\\002\\003\\377\\001\\002\\003") "$t/out.bin"'
ok "with Megabyte's sky in it"    'tail -c 300000 "$t/out.bin" | od -An -tx1 | tr -d " \n" | grep -q "1a1633ff"'
ok "once more: the same"          '"$logo" "$t/out.bin" "$t/again.bin" >/dev/null && cmp -s "$t/out.bin" "$t/again.bin"'
ok "an m1n1 without a logo gets one" '"$logo" "$t/plain.bin" "$t/p.bin" >/dev/null && cmp -s "$t/out.bin" "$t/p.bin"'
ok "something else is refused"    'head -c 500000 /dev/zero > "$t/zero" && ! "$logo" "$t/zero" "$t/z.bin" 2>/dev/null && [ ! -e "$t/z.bin" ]'
# what update-m1n1 reads (bash, set -e): Megabyte's m1n1, or Debian's if that fails
ok "update-m1n1 falls back to Debian's" '(set -e; PATH=/nonexistent; . "$here/image/apple/etc/default/update-m1n1"; [ "$M1N1" = /usr/lib/m1n1/m1n1.bin ])'
[ "$bad" = 0 ] && echo "ALL OK" || { echo "SOMETHING IS WRONG"; exit 1; }
