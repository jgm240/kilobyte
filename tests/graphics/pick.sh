#!/bin/bash
# Which graphics driver do computers get (rootfs/usr/lib/kilobyte/kb-graphics)?
# With made-up cards and a pretended modprobe, as root in a container that may
# be thrown away:
#
#   docker run --rm -v "$PWD:/src:ro" debian:trixie bash /src/tests/graphics/pick.sh
set -u
G=/src/rootfs/usr/lib/kilobyte/kb-graphics
[ "$(id -u)" = 0 ] && [ ! -e /usr/share/nvidia ] && [ ! -e /etc/kilobyte ] || { echo "only in a new container" >&2; exit 2; }
t=$(mktemp -d) bad=0
export KB_GRAPHICS_SYS=$t/sys KB_GRAPHICS_CMDLINE=$t/cmdline
mkdir -p "$t/bin" /usr/share/nvidia /usr/lib/nvidia/current /usr/lib/mesa-diverted /etc/kilobyte
printf '10DE1C82\n10DE2684\n10DE1340\n' > /usr/share/nvidia/nvidia.ids
update-alternatives --quiet --install /usr/lib/glx-test glx /usr/lib/nvidia 100
update-alternatives --quiet --install /usr/lib/glx-test glx /usr/lib/mesa-diverted 5
# "modprobe": NVIDIA's takes the card, unless there is a file "broken".
cat > "$t/bin/modprobe" <<P
#!/bin/sh
echo "\$*" >> $t/loaded
[ "\$1" != -r ] || exit 0
[ ! -e $t/broken ] || { echo "modprobe: ERROR: could not insert 'nvidia_current': No such device" >&2; exit 1; }
[ ! -e $t/nobody ] || exit 0
mkdir -p $t/sys/bus/pci/drivers/nvidia/0000:01:00.0
P
chmod 755 "$t/bin/modprobe"; export PATH=$t/bin:$PATH

computer() { # computer "CLASS VENDOR DEVICE"...
    local c d n=0
    rm -rf "$t/sys" "$t/loaded" "$t/broken" "$t/nobody" /etc/kilobyte/graphics /run/modprobe.d /run/kilobyte; : > "$t/cmdline"
    mkdir -p "$t/sys/bus/pci/drivers/nvidia"
    for c in "$@"; do
        # shellcheck disable=SC2086
        set -- $c; d="$t/sys/bus/pci/devices/0000:0$((n++)):00.0"; mkdir -p "$d"
        echo "0x$1" > "$d/class"; echo "0x$2" > "$d/vendor"; echo "0x$3" > "$d/device"
    done
}
gets() { # gets nvidia|free WHAT: after a start, everything points to that one
    "$G" start > "$t/said" 2>&1
    local alt conf want=/usr/lib/mesa-diverted line="blacklist nvidia-current"
    [ "$1" = free ] || want=/usr/lib/nvidia line="options nvidia-current-drm modeset=1 fbdev=1"
    alt=$(readlink /etc/alternatives/glx) conf=$(cat /run/modprobe.d/kilobyte-graphics.conf)
    if [ "$alt" = "$want" ] && [ "$conf" = "$line" ]; then echo "ok      $2: $1"
    else bad=1; echo "WRONG   $2: wanted $1, got $alt, \"$conf\"; $(cat "$t/said")"; fi
}
is() { [ "$2" = "$3" ] && echo "ok      $1" || { bad=1; echo "WRONG   $1: \"$2\", not \"$3\""; }; }

computer "030000 10de 1c82";                      gets nvidia "GTX 1050 Ti"
is "no trouble" "$("$G" trouble)" ""
computer "030000 10de 2684";                      gets nvidia "RTX 4090"
computer "030000 8086 3e9b" "030200 10de 1c82";   gets nvidia "a laptop with Intel and NVIDIA"
computer "030000 10de 0640";                      gets free "GeForce 9500 (2008)"
is "nothing of NVIDIA's was loaded" "$(cat "$t/loaded" 2>/dev/null)" ""
computer "030000 10de 2c02";                      gets free "a card newer than the driver"
computer "030000 1002 73bf";                      gets free "Radeon"
computer "030000 1234 1111";                      gets free "an emulator"
computer "020000 10de 1c82";                      gets free "NVIDIA, but no graphics card"
computer;                                         gets free "no card at all"
computer "030000 10de 1c82"; : > "$t/broken";     gets free "the driver does not start"
is "it says why" "$("$G" trouble)" "modprobe: ERROR: could not insert 'nvidia_current': No such device"
computer "030000 10de 1c82"; : > "$t/nobody";     gets free "the driver starts and takes no card"
is "it says why" "$("$G" trouble)" "It did not take the card."
computer "030000 10de 1c82"; echo "ro quiet nomodeset" > "$t/cmdline";                gets free "safe graphics"
computer "030000 10de 1c82"; echo "ro kilobyte.graphics=free quiet" > "$t/cmdline";   gets free "free in the boot menu"
computer "030000 10de 0640"; echo "kilobyte.graphics=nvidia" > "$t/cmdline";          gets nvidia "nvidia in the boot menu"
computer "030000 10de 1c82"; "$G" set free;       gets free "free in Settings"
is "chosen" "$("$G" chosen)" free
"$G" set auto;                                    gets nvidia "and back to automatic"
echo "rubbish" > /etc/kilobyte/graphics;          gets nvidia "a spoiled setting"
"$G" set something 2> /dev/null;                  is "nothing else can be set" "$?" 2
computer "030000 10de 1c82" "020000 8086 100e";   is "cards" "$("$G" cards | cut -f 1)" "10de:1c82"
rm -rf /usr/lib/nvidia; "$G" start;               is "without NVIDIA's driver nothing happens" "$?" 0
[ $bad = 0 ] && echo "All right."
exit $bad
