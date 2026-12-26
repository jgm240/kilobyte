#!/bin/bash
# Start an image in an emulator and take pictures of its screen, to see
# whether it really starts (GitHub does this for Megabyte, see
# .github/workflows/images.yml):
#
# (KB_NAME: another name for the pictures. KB_KEEP=1, arm-disk: what the system
# writes stays on the disk, and it is asked to turn itself off at the end.)
#
#   tools/boot-pictures.sh IMAGE.iso OUT-DIR [bios|uefi|arm|arm-disk|card]
#
# card: with another graphics card, KB_CARD (one of QEMU's: std,
# virtio, cirrus, or a device such as ati-vga, bochs-display) and KB_OPTIONS for the kernel;
# the kernel is started without the boot menu, and its messages are kept.
#
# Needs qemu-system-x86_64 (and OVMF for uefi); quick only with /dev/kvm.
set -euo pipefail
iso=$1 out=$2 how=${3:-bios}
mkdir -p "$out"
sock=$(mktemp -u)
args=(-m 3072 -smp 2 -cdrom "$iso" -boot d -vga std -display none -monitor "unix:$sock,server,nowait" -nic user,model=virtio-net-pci -usb -device usb-tablet)
[ ! -w /dev/kvm ] || args+=(-enable-kvm -cpu host)
if [ "$how" = uefi ]; then
    args+=(-drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd)
fi
label=${KB_NAME:-$how}
if [ "$how" = card ]; then
    label="card-$KB_CARD${KB_OPTIONS:+-forced}" boot=$(mktemp -d) times="20 35 55"
    xorriso -osirrox on -indev "$iso" -extract /live/vmlinuz "$boot/k" -extract /live/initrd.img "$boot/i" 2> /dev/null
    args=(-m 2500 -smp 2 -cdrom "$iso" -display none -monitor "unix:$sock,server,nowait" -nic user,model=virtio-net-pci
          -usb -device usb-tablet -serial "file:$out/$label-serial.txt" -kernel "$boot/k" -initrd "$boot/i"
          -append "boot=live consoleblank=0 console=ttyS0 console=tty0 ${KB_OPTIONS:-}")
    case $KB_CARD in *-*) args+=(-vga none -device "$KB_CARD") ;; *) args+=(-vga "$KB_CARD") ;; esac
    [ ! -w /dev/kvm ] || args+=(-enable-kvm -cpu host)
    # (KB_RUN: a script that is run there, from a disk of its own)
    if [ -n "${KB_RUN:-}" ]; then
        run_disk=$(mktemp); truncate -s 4M "$run_disk"; mkfs.vfat -n KBRUN "$run_disk" > /dev/null; mcopy -i "$run_disk" "$KB_RUN" ::run.sh
        args+=(-drive "file=$run_disk,format=raw,if=virtio")
    fi
fi
# (something to plug in while it runs)
stick="" disc=""
if [ "$how" = bios ] || [ "$how" = uefi ]; then
    if command -v mcopy genisoimage mkfs.vfat >/dev/null; then
        stick=$(mktemp) disc=$(mktemp) some=$(mktemp -d)
        echo "Hello from the stick" > "$some/Letter.txt"; mkdir "$some/Photos"
        printf ',,c\n' > "$some/parts"; truncate -s 40M "$stick"
        /sbin/sfdisk -q --label dos "$stick" < "$some/parts"
        mkfs.vfat -n HOLIDAY --offset 2048 "$stick" 38000 > /dev/null
        mcopy -i "$stick@@1M" -s "$some/Letter.txt" "$some/Photos" ::
        rm "$some/parts"; genisoimage -quiet -V OLD_FILES -r -o "$disc" "$some"
    fi
    args+=(-drive if=ide,index=3,media=cdrom,id=cd2)
fi
monitor() { echo "$1" | socat - "UNIX-CONNECT:$sock" > /dev/null || true; }
run=qemu-system-x86_64 times=${times:-3 8 10 12 14 17 20 24 28 33 40 50 65 90}
if [ "$how" = arm ] || [ "$how" = arm-disk ]; then
    # A 64-bit ARM computer with UEFI, from a stick or from the disk of
    # tests/install-apple.sh. Without an accelerator it is slow.
    run=qemu-system-aarch64 times="10 30 60 90 120 160 200 250 300 360 420 500 600"
    fw=/usr/share/AAVMF/AAVMF_CODE.fd
    args=(-M virt -cpu max -m 3072 -smp 4 -bios "$fw"
          -device virtio-gpu-pci -display none -serial "file:$out/$label-serial.txt" -monitor "unix:$sock,server,nowait" -nic user,model=virtio-net-pci -device qemu-xhci -device usb-kbd -device usb-tablet)
    if [ "$how" = arm ]; then
        args+=(-drive "if=none,id=cd,file=$iso,format=raw,readonly=on" -device virtio-scsi-pci -device scsi-cd,drive=cd)
    else
        args+=(-drive "if=none,id=hd,file=$iso,format=raw,snapshot=$([ -n "${KB_KEEP:-}" ] && echo off || echo on)" -device virtio-blk-pci,drive=hd,logical_block_size=4096,physical_block_size=4096)
    fi
    [ ! -w /dev/kvm ] || args+=(-enable-kvm -cpu host)
fi
$run "${args[@]}" &
vm=$!
trap 'kill $vm 2>/dev/null || true' EXIT
start=$(date +%s)
shot() { # shot SECONDS: the screen that long after the start
    local wait=$(($1 - ($(date +%s) - start)))
    [ $wait -le 0 ] || sleep $wait
    echo "screendump $out/$label-$(printf %03d "$1").ppm" | socat - "UNIX-CONNECT:$sock" > /dev/null || true
}
for t in ${KB_TIMES:-$times}; do shot $t; done
# Then somebody types: is the desktop on its X server, and does a program get a
# window there? (US keyboard; ARM without an accelerator is too slow for it.)
keys() { # keys NAME...: press keys, as QEMU calls them
    local k
    for k in "$@"; do
        echo "sendkey $k" | socat - "UNIX-CONNECT:$sock" > /dev/null || true
        sleep 0.12
    done
}
words() { # words TEXT: type it (small and capital letters, digits, and /.- )
    local i c
    for ((i = 0; i < ${#1}; i++)); do
        c=${1:i:1}
        case $c in
            [A-Z]) keys "shift-${c,,}" ;;
            " ")   keys spc ;;
            /)     keys slash ;;
            .)     keys dot ;;
            -)     keys minus ;;
            _)     keys shift-minus ;;
            \$)    keys shift-4 ;;
            =)     keys equal ;;
            :)     keys shift-semicolon ;;
            ">")   keys shift-dot ;;
            ";")   keys semicolon ;;
            *)     keys "$c" ;;
        esac
    done
}
now() { echo $(($(date +%s) - start)); }
# KB_ANSWERS=NAME (arm-disk): the questions of the first start are answered, for
# somebody of that name who is logged in by itself; then the Terminal writes
# down how it was started. (Slow: there is no accelerator.)
if [ -n "${KB_ANSWERS:-}" ]; then
    word=$(python3 -c 'import random, string; print("".join(random.choices(string.ascii_lowercase, k=12)))')
    keys ret; sleep 6; keys ret; sleep 6           # welcome, keyboard
    keys u; sleep 1; keys ret; sleep 6; keys ret; sleep 6      # UTC, the computer's name
    words "$KB_ANSWERS"; keys ret; sleep 6
    words "$word"; keys ret; sleep 6; words "$word"; keys ret; sleep 6
    shot "$(now)"; keys left; sleep 1; keys ret; sleep 25; shot "$(now)"; keys ret
    sleep 100; shot "$(now)"; sleep 60; shot "$(now)"
    keys meta_l; sleep 12; words terminal; sleep 10; keys ret; sleep 25
    words "cat /proc/cmdline > here"; keys ret; sleep 8; shot "$(now)"; words "sync"; keys ret; sleep 6
fi
if [ "$how" = card ]; then
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "/usr/lib/kilobyte/kb-graphics cards; /usr/lib/kilobyte/kb-graphics trouble"; keys ret; sleep 1
    words "tail -n 5 .cache/megabyte-x.log; glxinfo -B"; keys ret; sleep 4; shot "$(now)"
    if [ -n "${KB_RUN:-}" ]; then
        words "clear; sudo mount /dev/vda /mnt; bash /mnt/run.sh"; keys ret; sleep 45; shot "$(now)"
    fi
    words "clear; sudo cp /var/log/Xorg.0.log /dev/ttyS0; systemctl --failed; systemctl status kilobyte-graphics --no-pager"; keys ret; sleep 4; shot "$(now)"
fi
if [ "$how" = bios ] || [ "$how" = uefi ]; then
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "ls /tmp/.X11-unix"; keys ret; sleep 0.5
    words "tail -n 8 .cache/megabyte-x.log .cache/megabyte.log"; keys ret; sleep 1.5
    shot "$(now)"
    keys meta_l; sleep 1.5; words browser; sleep 1; keys ret; sleep 14
    shot "$(now)"; sleep 8; shot "$(now)"
    # Weather, a whole article, and podcasts that are found.
    keys meta_l; sleep 1.5; words weather; sleep 1; keys ret; sleep 9; shot "$(now)"
    keys meta_l; sleep 1.5; words news; sleep 1; keys ret; sleep 8; keys down; sleep 8; shot "$(now)"
    keys meta_l; sleep 1.5; words podcasts; sleep 1; keys ret; sleep 3; words history; keys ret; sleep 6; shot "$(now)"
    keys meta_l; sleep 1.5; words "remote computer"; sleep 1; keys ret; sleep 3; words "192.168.1.20"; shot "$(now)"
    # Another desktop from APT, once; after a while somebody chooses "Back to Megabyte".
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "sudo apt-get -qq update; sudo apt-get -qq -y install icewm"; keys ret; sleep 50
    words "clear; /usr/lib/kilobyte/kb-session list"; keys ret; sleep 2; shot "$(now)"
    words "/usr/lib/kilobyte/kb-session next x11:icewm-session"; keys ret; sleep 1
    words "systemd-run --user --on-active=30 --timer-property=AccuracySec=1s /usr/lib/kilobyte/kb-session back"; keys ret; sleep 2
    words "megabyte --start Logout"; keys ret; sleep 14; shot "$(now)"; sleep 28; shot "$(now)"
    # The end of the session: the X server ends as well, the live system logs in
    # again and there is a new desktop.
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "kill \$KB_DESK_PID"; keys ret; sleep 14; shot "$(now)"
    # A stick is plugged in, and pulled out again after it was let go; a disc.
    if [ -n "$stick" ]; then
        monitor "drive_add 0 if=none,id=stick,file=$stick,format=raw"
        monitor "device_add usb-storage,drive=stick,id=stick1,removable=on"
        sleep 9; shot "$(now)"
        monitor "change cd2 $disc"
        sleep 9; shot "$(now)"
        keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
        words "python3 /usr/lib/kilobyte/py/drives.py list"; keys ret; sleep 3
        words "grep media /proc/mounts"; keys ret; sleep 1.5; shot "$(now)"
        words "megabyte --start Drive"; keys shift-semicolon; words eject; keys shift-semicolon; words "/dev/sda1"; keys ret
        sleep 5; shot "$(now)"
    fi
    # The desktop is killed: it comes back, and without the X server.
    words "pkill -KILL megabyte"; keys ret; sleep 14; shot "$(now)"
fi
if [ -n "${KB_KEEP:-}" ]; then
    monitor system_powerdown
    for _ in $(seq 120); do kill -0 $vm 2> /dev/null || break; sleep 1; done
fi
sleep 1
for f in "$out/$label"-*.ppm; do
    ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm "$f"
done
ls "$out"
