#!/bin/bash
# The update, inside Megabyte's own partition, in the little machine that
# kbupdate-mac starts in macOS. Megabyte's own updater installs it; this only
# does what it cannot do from there: network, and a download without a time
# limit (lines can be slow).
#
# Nothing is written to the partition before the step "Installing": the
# download and the checks are in memory (/tmp). KBVM_MODE=check stops before it.
# What it says for kbupdate-mac starts with "KBVM ":
#   KBVM step N TEXT      a new step (of 6)
#   KBVM progress BYTES   so much of the download is here
#   KBVM version OLD NEW  installed, and the newest
#   KBVM uptodate         nothing to do
#   KBVM error TEXT       it stopped
set -u
export LC_ALL=C.UTF-8 DEBIAN_FRONTEND=noninteractive
step() { echo "KBVM step $*"; }
fail() { echo "KBVM error $*"; exit 1; }
MODE=${KBVM_MODE:-check}

step 1 "Starting the network"
modprobe virtio_net 2>/dev/null || fail "The network driver did not load."
IF=""
for _ in $(seq 50); do
    IF=$(ls /sys/class/net | grep -vx lo | head -n 1)
    [ -n "$IF" ] && break
    sleep 0.1
done
[ -n "$IF" ] || fail "The machine has no network."
ip link set lo up; ip link set "$IF" up
cat > /run/kbvm-dhcp <<'D'
#!/bin/sh
case $1 in
    bound | renew)
        ip addr flush dev "$interface"
        ip addr add "$ip/${mask:-24}" dev "$interface"
        for r in $router; do ip route replace default via "$r" dev "$interface"; break; done
        : > /run/kbvm-resolv.conf
        for d in $dns; do echo "nameserver $d" >> /run/kbvm-resolv.conf; done ;;
esac
D
chmod 755 /run/kbvm-dhcp
busybox udhcpc -i "$IF" -s /run/kbvm-dhcp -q -n -t 15 -T 2 >/dev/null 2>&1 || fail "The network gave the machine no address."
# Megabyte asks systemd-resolved, which does not run here: the answer for this run
mkdir -p /run/systemd/resolve
cp /run/kbvm-resolv.conf /run/systemd/resolve/stub-resolv.conf
cp /run/kbvm-resolv.conf /run/systemd/resolve/resolv.conf
[ -L /etc/resolv.conf ] || mount --bind /run/kbvm-resolv.conf /etc/resolv.conf

step 2 "Asking GitHub for the newest Megabyte"
[ "$(cat /etc/kilobyte/variant 2>/dev/null)" = megabyte ] || fail "This partition has no Megabyte on it."
got=""
for try in $(seq 10); do
    got=$(/usr/lib/kilobyte/kb-update check 2>/dev/null) && break
    sleep $((try * 2))
done
[ -n "$got" ] || fail "GitHub cannot be reached. Is this Mac online?"
read -r old new <<< "$got"
echo "KBVM version $old $new"
. /usr/share/kilobyte/update.conf 2>/dev/null
REPO=${REPO:-jgm240/kilobyte}
if [ "$old" = "$new" ] && [ "${KBVM_FORCE:-}" != 1 ]; then
    echo "KBVM uptodate"
    exit 0
fi

step 3 "Downloading Megabyte ${new:0:7}"
T=/tmp/kbvm; rm -rf "$T"; mkdir -p "$T/x"
ok=""
for try in $(seq 8); do
    rm -f "$T/mb.tar.gz"
    # (no time limit; only a download that stands still for 2 minutes is tried again)
    curl -fsSL --connect-timeout 30 --speed-limit 1 --speed-time 120 -o "$T/mb.tar.gz" "https://codeload.github.com/$REPO/tar.gz/$new" &
    pid=$!
    while kill -0 "$pid" 2>/dev/null; do
        echo "KBVM progress $(stat -c %s "$T/mb.tar.gz" 2>/dev/null || echo 0)"
        sleep 2
    done
    wait "$pid" && { ok=1; break; }
    echo "KBVM note The download broke off; trying again ($try of 8)."
    sleep $((try * 3))
done
[ -n "$ok" ] || fail "The download did not succeed."
echo "KBVM progress $(stat -c %s "$T/mb.tar.gz")"

step 4 "Checking the download"
tar -xzf "$T/mb.tar.gz" -C "$T/x" || fail "The download is damaged."
src=$(find "$T/x" -mindepth 1 -maxdepth 1 -type d | head -n 1)/rootfs
[ -f "$src/usr/bin/kilobyte" ] && [ -f "$src/usr/lib/kilobyte/kb-update" ] || fail "The download is not Megabyte."
# (as Megabyte's own updater checks it: every program in its own language)
for f in "$src/usr/bin/kilobyte" "$src"/usr/sbin/kilobyte-* "$src"/usr/lib/kilobyte/*.sh \
         "$src"/usr/lib/kilobyte/apps/* "$src"/usr/lib/kilobyte/kb-* "$src"/usr/lib/kilobyte/py/*.py; do
    [ -f "$f" ] || continue
    case "$f $(head -n 1 "$f")" in
        *.py\ * | *python*) python3 -c 'import ast, sys; ast.parse(open(sys.argv[1], "rb").read())' "$f" ;;
        *perl*) perl -c "$f" >/dev/null 2>&1 ;;
        *) bash -n "$f" ;;
    esac || fail "In the download, $(basename "$f") is broken. Nothing was installed."
done
visudo -cqf "$src/etc/sudoers.d/kilobyte" || fail "In the download, the sudo rules are broken. Nothing was installed."
arch=$(dpkg --print-architecture)
[ -f "$src/../megabyte/bin/megabyte-$arch" ] || fail "The download has no desktop for $arch yet. Try again in a few minutes."
if [ "$MODE" != update ]; then
    echo "KBVM checked ${new:0:7} could be installed. Nothing was changed."
    exit 0
fi

step 5 "Installing"
# Megabyte's own updater, the new one, from the download
KB_UPDATE_TMP=$T bash "$src/usr/lib/kilobyte/kb-update" apply-from "$src" "$new" 2>&1 | sed -u 's/^/KBVM log /'
rc=${PIPESTATUS[0]}
[ "$rc" = 0 ] || fail "Megabyte's updater stopped (code $rc). Start Megabyte and update there, or try again."

step 6 "Finishing"
sync
[ "$(cat /usr/share/kilobyte/commit 2>/dev/null)" = "$new" ] || fail "The update did not finish."
echo "KBVM done ${new:0:7}"
exit 0
