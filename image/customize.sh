#!/bin/bash
# Runs inside the new root file system (chroot) after the packages are in.
#   customize.sh live   PC live medium: live user with automatic login
#   customize.sh pi     Raspberry Pi SD card: first-start wizard, grows the card
#   customize.sh macimage  what the installer in macOS puts on a Mac with Apple's chip
set -euo pipefail
VARIANT=${1:-live}

# Everything Kilobyte ships must be owned by root.
chown -R root:root /usr/bin/kilobyte /usr/bin/kbutils /usr/sbin/kilobyte-install /usr/sbin/kilobyte-firstboot \
    /usr/lib/kilobyte /usr/share/kilobyte /usr/share/consolefonts/Kilobyte-*
chmod 0440 /etc/sudoers.d/kilobyte
groupadd -f netdev
mkdir -p /etc/kilobyte
. /usr/lib/kilobyte/setup-questions.sh     # user_groups, write_autologin

# Where the source code of every package is (see /usr/share/doc/kilobyte/SOURCES).
mkdir -p /usr/share/doc/kilobyte
dpkg-query -W -f '${source:Package} ${source:Version}\n' | sort -u > /usr/share/doc/kilobyte/source-packages.txt

case $VARIANT in
kindle)
    # KilobytEink: started in a chroot by documents/KilobytEink.sh on a jailbroken
    # Kindle, as root (the Kindle's kterm is a root shell). No services, no
    # boot loader, no kernel: the Kindle runs those. Black on white, no
    # windows: an e-ink screen cannot keep up with moving windows.
    echo kindle > /etc/hostname
    printf '127.0.0.1\tlocalhost\n127.0.1.1\tkindle\n' > /etc/hosts
    cp -a /etc/skel/. /root/ 2>/dev/null || true
    rm -rf /root/Desktop /root/Documents
    mkdir -p /root/.config/kilobyte /mnt/us
    echo eink > /root/.config/kilobyte/theme
    : > /root/.config/kilobyte/windows-off
    : > /root/.config/kilobyte/windows-asked
    : > /root/.config/kilobyte/tiles-off
    # Videos as text blocks: the finer block modes need the PC text console.
    echo text > /root/.config/kilobyte/player-mode
    # Documents live next to the image, where a computer sees them over USB.
    ln -sfn /mnt/us/kilobyteink/Documents /root/Documents
    # The package lists come back with Settings > Add or remove programs.
    apt-get clean
    rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /tmp/* /root/.bash_history
    exit 0
    ;;
wsl)
    # Kilobyte for Windows: a WSL system, imported and started in Windows
    # Terminal by kb.exe (windows/), which also makes the user (named after
    # the Windows one, in the sudo group). Windows looks after the kernel,
    # network, screen, sound and clock: no services here.
    cat > /etc/wsl.conf <<'CONF'
# Kilobyte for Windows. kb.exe adds the [user] section when it sets the system up.
[boot]
systemd=false

[interop]
appendWindowsPath=false

[network]
generateResolvConf=true
CONF
    echo '%sudo ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/kilobyte-wsl
    chmod 0440 /etc/sudoers.d/kilobyte-wsl
    # Kilobyte's own sounds play through the console's sound card: none here.
    : > /etc/kilobyte/sounds-off
    : > /etc/kilobyte/post-off
    apt-get clean
    rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /tmp/* /root/.bash_history
    : > /etc/machine-id
    exit 0
    ;;
live)
    # The live user: logs in automatically on tty1, sudo without password.
    # kilobyte-install removes all of this from an installed system.
    useradd -m -s /bin/bash -c "$([ "$(cat /etc/kilobyte/variant 2>/dev/null)" = megabyte ] && echo Megabyte || echo Kilobyte) Live" -G "$(user_groups /etc/group)" user
    echo user:live | chpasswd
    echo 'user ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/live
    chmod 0440 /etc/sudoers.d/live
    write_autologin "" user
    ;;
macimage)
    # The same first start as on a Raspberry Pi; before it, mac-first settles in.
    mkdir -p /etc/systemd/system/getty@tty1.service.d /boot/efi
    cat > /etc/systemd/system/getty@tty1.service.d/firstboot.conf <<'UNIT'
[Service]
ExecStart=
ExecStart=-/usr/sbin/kilobyte-firstboot
Environment=TERM=linux
UNIT
    : > /etc/kilobyte/resize-root
    : > /etc/kilobyte/mac-image
    systemctl enable kilobyte-resize
    echo 'LABEL=MB-FIRST  /  ext4  errors=remount-ro  0  1' > /etc/fstab
    dpkg --purge live-boot live-boot-initramfs-tools || true
    # The second part of the Mac's start: m1n1, what it knows about each Mac,
    # and U-Boot, which starts GRUB.
    mkdir -p /run /boot/first/m1n1
    update-m1n1 /boot/first/m1n1/boot.bin
    [ "$(stat -c %s /boot/first/m1n1/boot.bin)" -gt 1000000 ] || { echo "m1n1's boot.bin is too small" >&2; exit 1; }
    ;;
pi)
    # The first start asks for keyboard, time zone, name and account.
    mkdir -p /etc/systemd/system/getty@tty1.service.d
    cat > /etc/systemd/system/getty@tty1.service.d/firstboot.conf <<'UNIT'
[Service]
ExecStart=
ExecStart=-/usr/sbin/kilobyte-firstboot
Environment=TERM=linux
UNIT
    : > /etc/kilobyte/resize-root
    systemctl enable kilobyte-resize
    cat > /etc/fstab <<'FSTAB'
# <file system>  <mount point>    <type>  <options>          <dump>  <pass>
LABEL=KBROOT     /                ext4    errors=remount-ro  0       1
LABEL=KBBOOT     /boot/firmware   vfat    umask=0077         0       2
FSTAB
    # raspi-firmware writes cmdline.txt and config.txt from these settings.
    sed -i -e 's/^#\?ROOTPART=.*/ROOTPART=LABEL=KBROOT/' -e 's/^#\?CONSOLES=.*/CONSOLES="tty1"/' \
        /etc/default/raspi-firmware
    grep -q '^ROOTPART=' /etc/default/raspi-firmware || echo 'ROOTPART=LABEL=KBROOT' >> /etc/default/raspi-firmware
    # Pi 1 and Zero: Debian's kernel for them (6.12.48 and later) hangs before
    # it shows anything when cmdline.txt sets a CMA size (Debian bug #1116251).
    # Without it the kernel takes the size from the device tree.
    if [ "$(dpkg --print-architecture)" = armel ]; then
        sed -i 's/^#\?CMA=.*/CMA=0/' /etc/default/raspi-firmware
        grep -q '^CMA=' /etc/default/raspi-firmware || echo 'CMA=0' >> /etc/default/raspi-firmware
    fi
    # 64-bit images run Raspberry Pi's own kernel. Its packages put the
    # kernel, the initramfs and the device trees on the boot partition and
    # leave these two files to whoever makes the image.
    if ls /boot/vmlinuz-*-rpi-v8 >/dev/null 2>&1; then
        mkdir -p /boot/firmware
        cat > /boot/firmware/config.txt <<'CONFIG'
# Kilobyte on the Raspberry Pi 3, 4, 400, 5, 500 and Zero 2 W.
# What can be set here:
# https://www.raspberrypi.com/documentation/computers/config_txt.html

arm_64bit=1
# The initramfs that goes with the kernel (it finds the root file system).
auto_initramfs=1
disable_overscan=1
arm_boost=1

# Sound, and the display driver of the kernel.
dtparam=audio=on
dtoverlay=vc4-kms-v3d
max_framebuffers=2
disable_fw_kms_setup=1

[cm4]
otg_mode=1

[cm5]
dtoverlay=dwc2,dr_mode=host

[all]
CONFIG
        echo 'console=tty1 root=LABEL=KBROOT rw rootwait fsck.repair=yes net.ifnames=0' > /boot/firmware/cmdline.txt
    fi
    ;;
esac

# --- optical drives: any user may read discs and mount data discs
mkdir -p /media/cdrom
grep -q /media/cdrom /etc/fstab 2>/dev/null ||
    echo '/dev/sr0  /media/cdrom  udf,iso9660  ro,user,noauto  0  0' >> /etc/fstab

# --- Windows programs: X only for Wine, startable from anywhere (kb-x)
echo "xserver-xorg-legacy xserver-xorg-legacy/xwrapper/allowed_users select Anybody" | debconf-set-selections
chmod 644 /etc/X11/Xwrapper.config 2>/dev/null || true

# --- services
systemctl enable systemd-networkd systemd-resolved systemd-timesyncd gpm kilobyte-wifi kilobyte-post kilobyte-bootlogo kilobyte-swap kilobyte-undo
# Macs with Apple's chips: PipeWire plays all sound (it protects the speakers),
# and it brings Bluetooth headphones itself. BlueALSA would take them first.
[ ! -e /etc/kilobyte/apple ] || systemctl mask bluealsa.service bluealsa-aplay.service
# Automatic backups (for those who switch them on in Backup), and speech or
# braille asked for at start-up (kilobyte.speech=1).
systemctl enable kilobyte-backup.timer kilobyte-access.service 2>/dev/null || true
# Speech and braille are off until Settings > Accessibility switches them on
# (Debian would start them as soon as they are installed).
systemctl disable espeakup.service brltty.service 2>/dev/null || true
# NVIDIA's driver or the free one, by the card (the drivers version). Until the
# first start it is the free one.
if [ -e /etc/kilobyte/drivers ]; then
    systemctl enable kilobyte-graphics.service
    update-alternatives --set glx /usr/lib/mesa-diverted
fi
systemctl disable wpa_supplicant.service hostapd.service 2>/dev/null || true   # started on demand
# Remote login is off until Settings > Remote login switches it on; every
# computer makes its own host keys then (none are in the image).
systemctl disable ssh.service ssh.socket 2>/dev/null || true
rm -f /etc/ssh/ssh_host_*
systemctl mask systemd-networkd-wait-online.service
# Megabyte's light edition (the first Raspberry Pis): the log in memory stays
# small, and what runs at all is only what is needed.
if [ -e /etc/kilobyte/light ]; then
    mkdir -p /etc/systemd/journald.conf.d
    printf '[Journal]\nRuntimeMaxUse=8M\nSystemMaxUse=32M\n' > /etc/systemd/journald.conf.d/kilobyte-light.conf
    systemctl disable cups.service cups-browsed.service ModemManager.service 2>/dev/null || true
    # compressed memory of 1.5 times the memory, packed with lz4 (quick on an
    # ARM11), and swapped to readily, as is usual with it (Settings > Swap)
    printf 'zram=150\nalgo=lz4\n' > /etc/kilobyte/swap
    printf '# Set in Settings > Swap.\nvm.swappiness = 100\n' > /etc/sysctl.d/90-kilobyte-swap.conf
    # The graphics chip keeps less of the memory (64 MB at first): Megabyte
    # draws everything itself. 32, not 16: the screen's picture lives there
    # with Debian's kernel on a Pi 1, and at 16 the firmware is a cut-down one.
    # (raspi-firmware adds this file to config.txt at every kernel update)
    if [ "$(dpkg --print-architecture)" = armel ]; then
        grep -qs '^gpu_mem=' /etc/default/raspi-firmware-custom || printf 'gpu_mem=32\n' >> /etc/default/raspi-firmware-custom
    fi
fi
ln -sf /run/systemd/resolve/stub-resolv.conf /etc/resolv.conf
passwd -l root

# --- console font and keyboard: console-setup applies a cache made when the
# package was installed, before Kilobyte's settings were in place; renew it.
setupcon --save-only --force

# --- slim down (on a Pi, the initramfs hook also fills the boot partition)
if [ "$(cat /etc/kilobyte/variant 2>/dev/null)" = megabyte ]; then
    # the boot animation, and a boot menu that goes with it
    systemctl enable megabyte-splash.service
    /usr/lib/kilobyte/boot-style config
    # its own name, and the picture while it turns off
    /usr/lib/kilobyte/megabyte-identity
fi
update-initramfs -u -k all
apt-get clean
rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /tmp/* /root/.bash_history
: > /etc/machine-id
