#!/bin/bash
# Builds a Kilobyte image in stages, each in its own container started by
# ../build.sh. The project is mounted at /src, the work area (a Docker volume
# per architecture) at /work and the output directory at /out.
#
#   debs     container of the target architecture: Kilobyte's patched packages
#   base     container of the target architecture: Debian and every package,
#            with mmdebstrap. Kept and reused until the package lists change
#            (or it is two weeks old), so most builds skip this long stage
#   megabyte container of the target architecture: Megabyte's desktop (MEGA=1),
#            compiled from ../megabyte with Debian's Rust
#   rootfs   container of the target architecture: a copy of the base with
#            Kilobyte's own files and settings (image/customize.sh)
#   squash   any architecture: compress it for the live ISO
#   iso      container of the target architecture: kernel, initrd, GRUB
#   usbimg   the same as a USB stick image for UEFI PCs and Intel Macs
#   piimage  any architecture: Raspberry Pi SD card image (.img.xz)
#   macimage container of the target architecture: what the installer in macOS
#            puts on a Mac with Apple's chip (after rootfs with IMAGE=1)
#
# Caches in the work volume: base/ (above), apt-cache/ (downloaded packages),
# debs/ (the patched packages), ccache/ (their compiler cache).
# FRESH=1 rebuilds the base; FAST=1 compresses quickly (bigger test images).
#
# ARCH picks the image: amd64 and i386 are PC ISOs; arm64, armhf and armel
# are Raspberry Pi images (Pi 3/4, Pi 2/3, Pi 1/Zero). LITE=1 leaves the big Wi-Fi firmware out.
set -euo pipefail

ARCH=${ARCH:-amd64}
MIRROR=http://deb.debian.org/debian
VERSION=$(sed -n 's/^KB_VERSION="\(.*\)"/\1/p' /src/rootfs/usr/lib/kilobyte/lib.sh)
WORK=/work

case $ARCH in
    amd64) SUITE=trixie   KERNEL=linux-image-amd64 KIND=pc EFI=grub-efi-amd64-bin EFI32=grub-efi-ia32-bin FOREIGN=i386 ;;
    # Debian 13 still builds its packages for i386, but no longer a 32-bit PC
    # kernel: that one comes from Debian 12 (KERNEL_SUITE, 6.1 LTS).
    i386)  SUITE=trixie   KERNEL=linux-image-686   KIND=pc EFI=grub-efi-ia32-bin KERNEL_SUITE=bookworm ;;
    # 64-bit Raspberry Pis run Raspberry Pi's own kernel (RPI_REPO): Debian's
    # has no driver for the SD card, USB or network of a Pi 5. Everything
    # else stays Debian's.
    arm64) SUITE=trixie   KERNEL=linux-image-rpi-v8,raspberrypi-archive-keyring,bluez-firmware KIND=pi EFI= RPI_REPO=1 ;;
    armhf) SUITE=trixie   KERNEL=linux-image-armmp KIND=pi EFI= ;;
    # The first Raspberry Pis (1, Zero) have an ARMv6 processor, older than
    # what Debian's armhf needs: their system is Debian's armel with its
    # kernel for exactly these boards.
    armel) SUITE=trixie   KERNEL=linux-image-rpi   KIND=pi EFI= ;;
    *) echo "unknown ARCH $ARCH" >&2; exit 2 ;;
esac
EFI32=${EFI32:-} FOREIGN=${FOREIGN:-} KERNEL_SUITE=${KERNEL_SUITE:-} RPI_REPO=${RPI_REPO:-}
# Macs with Apple's chips (APPLE=1, arm64): a live ISO as for PCs, on Debian
# testing (the kernel for them is no longer kept up for Debian 13), with the
# kernel and U-Boot of Debian's Bananas team from their archive.
APPLE=${APPLE:-} BANANAS=
if [ -n "$APPLE" ]; then
    [ "$ARCH" = arm64 ] || { echo "the version for Apple's chips is built for arm64" >&2; exit 2; }
    SUITE=forky KIND=pc KERNEL=linux-image-asahi EFI=grub-efi-arm64-bin RPI_REPO= BANANAS=1
fi
BANANAS_MIRROR=https://bananas-archive.debian.net/bananas-archive
BANANAS_KEY=/etc/apt/keyrings/bananas-archive-keyring.gpg
# KilobytEink (KINDLE=1, 32-bit ARM): Kilobyte in a chroot on a jailbroken
# Kindle, which brings its own kernel, drivers and screen.
KINDLE=${KINDLE:-}
if [ -n "$KINDLE" ]; then
    [ "$ARCH" = armhf ] || { echo "KilobytEink is built for armhf" >&2; exit 2; }
    KIND=kindle KERNEL= EFI=
fi
# Kilobyte for Windows (WSL=1): a WSL system; Windows brings the kernel.
WSL=${WSL:-}
if [ -n "$WSL" ]; then
    case $ARCH in amd64 | arm64) ;; *) echo "Kilobyte for Windows is built for amd64 or arm64" >&2; exit 2 ;; esac
    KIND=wsl KERNEL= EFI= EFI32= FOREIGN= RPI_REPO=
fi
# The Mac version (MAC=1, amd64): Broadcom's Wi-Fi driver (wl, from Debian's
# non-free section, built for the kernel with DKMS) and image/packages-mac.txt.
MAC=${MAC:-}
if [ -n "$MAC" ]; then
    [ "$ARCH" = amd64 ] || { echo "the Mac version is built for amd64" >&2; exit 2; }
    KERNEL="$KERNEL,linux-headers-amd64"
fi
# Megabyte (MEGA=1): the same system with the desktop of ../megabyte.
MEGA=${MEGA:-}
# Its noX edition (NOX=1): the desktop never runs on an X server.
NOX=${NOX:-}
# Megabyte on the first Raspberry Pis (armel, 700 MHz, no X programs at all):
# always noX, and light (packages-megabyte-light.txt, lighter settings).
LIGHT=
if [ "$ARCH" = armel ] && [ -n "$MEGA" ]; then
    NOX=1 LIGHT=1
fi
# The drivers version (DRIVERS=1, amd64): NVIDIA's own driver (Debian's
# non-free and contrib sections, built for the kernel with DKMS) and more
# firmware, see image/packages-drivers.txt.
DRIVERS=${DRIVERS:-}
if [ -n "$DRIVERS" ]; then
    [ "$ARCH$MAC${CD:-}$WSL$KINDLE" = amd64 ] || { echo "the drivers version is built for amd64 PCs" >&2; exit 2; }
fi
COMPONENTS="main${DRIVERS:+ contrib non-free}${MAC:+ non-free} non-free-firmware"
RPI_MIRROR=http://archive.raspberrypi.com/debian
RPI_KEY=/usr/share/keyrings/raspberrypi-archive-keyring.pgp
if [ $KIND = kindle ]; then
    NAME="kilobyteink-$VERSION"
elif [ $KIND = wsl ]; then
    NAME="kilobyte-$VERSION-wsl-$ARCH"
elif [ $KIND = pc ]; then
    NAME="$([ -n "$MEGA" ] && echo megabyte || echo kilobyte)-$VERSION-$ARCH${LITE:+-lite}${CD:+-cd}${MAC:+-mac}${APPLE:+-apple}${NOX:+-nox}${DRIVERS:+-drivers}"
else
    NAME="$([ -n "$MEGA" ] && echo megabyte || echo kilobyte)-$VERSION-raspberrypi-$ARCH${LITE:+-lite}${NOX:+-nox}"
fi

tools() {
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "$@" >/dev/null
}

pkgs() { sed 's/#.*//' "$@" | xargs | tr ' ' ','; }

# Debian packages Kilobyte rebuilds (image/debs/PACKAGE/): Debian's source,
# with the *.patch files applied and prepare.sh run in it, gets a "+kilobyte1"
# version and is installed over the original. A package that fails to build
# is left out (the image keeps Debian's version).
stage_debs() {
    local pkg dir p v
    echo "==> Building Kilobyte's versions of Debian packages"
    # Reuse the packages from the last build when their recipes are unchanged.
    local stamp
    stamp=$(cd /src/image/debs && find . -type f | sort | xargs sha256sum | sha256sum | cut -c1-16)-$SUITE
    if [ -z "${FRESH:-}" ] && [ "$(cat "$WORK/debs/.recipes" 2>/dev/null)" = "$stamp" ]; then
        echo "(unchanged, reusing:)"
        ls -1 "$WORK/debs"
        return 0
    fi
    # Source packages too: in the image's own list when it is a deb822 file
    # (its Signed-By must match), otherwise as a list of our own.
    if [ -f /etc/apt/sources.list.d/debian.sources ]; then
        sed -i 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/debian.sources
    else
        echo "deb-src $MIRROR $SUITE main" > /etc/apt/sources.list.d/kilobyte-src.list
    fi
    tools dpkg-dev build-essential fakeroot patch ccache
    rm -rf "$WORK/debs" "$WORK/src" && mkdir -p "$WORK/debs" "$WORK/src" "$WORK/ccache"
    export PATH="/usr/lib/ccache:$PATH" CCACHE_DIR="$WORK/ccache"
    export PKG_CONFIG_PATH=/usr/local/lib/pkgconfig
    local try failed=
    for pkg in $(ls /src/image/debs); do
        # Twice: the sources come from the network, which fails now and then.
        for try in 1 2; do
        (
            set -e
            rm -rf "$WORK/src/$pkg"-* "$WORK"/src/*+kilobyte1_*.deb
            cd "$WORK/src" && apt-get source -qq "$pkg" >/dev/null
            dir=$(find "$WORK/src" -mindepth 1 -maxdepth 1 -type d -name "$pkg-*" | head -n 1)
            cd "$dir"
            for p in /src/image/debs/"$pkg"/*.patch; do
                [ -e "$p" ] && patch -p1 < "$p"
            done
            if [ -x "/src/image/debs/$pkg/prepare.sh" ]; then "/src/image/debs/$pkg/prepare.sh"; fi
            # Build dependencies of the prepared source (prepare.sh may drop some).
            DEBIAN_FRONTEND=noninteractive apt-get build-dep -y -qq . >/dev/null
            v=$(dpkg-parsechangelog -S Version)
            { printf '%s (%s+kilobyte1) %s; urgency=medium\n\n  * Kilobyte build (image/debs/%s).\n\n -- Kilobyte <kilobyte@users.noreply.github.com>  %s\n\n' \
                  "$pkg" "$v" "$SUITE" "$pkg" "$(date -R)"
              cat debian/changelog; } > debian/changelog.new
            mv debian/changelog.new debian/changelog
            DEB_BUILD_OPTIONS="nocheck parallel=$(nproc)" dpkg-buildpackage -b -us -uc > "$WORK/src/$pkg.log" 2>&1 ||
                { tail -n 20 "$WORK/src/$pkg.log"; exit 1; }
            # Only the packages Debian also installs (no -doc, -dbgsym).
            for deb in "$WORK"/src/*+kilobyte1_*.deb; do
                case $deb in *-dbgsym_* | *-doc_* | *-dev_*) continue ;; esac
                cp "$deb" "$WORK/debs/"
            done
        ) && break
        [ "$try" = 1 ] && { echo "($pkg: trying once more)"; continue; }
        echo "WARNING: $pkg could not be rebuilt; the image keeps Debian's version"
        failed=1
        done
    done
    # A failed package is tried again by the next build.
    [ -n "$failed" ] || echo "$stamp" > "$WORK/debs/.recipes"
    ls -1 "$WORK/debs"
}

# box86 (armhf only): not in Debian, so it is built from its source here,
# cross-compiled in a native container (fast) instead of an emulated one.
BOX86_VERSION=v0.3.8
stage_box86() {
    local b="$WORK/box86" v=${BOX86_VERSION#v}
    # (kilobyte2: the package carries box86's licence, as the MIT licence asks)
    local deb="box86_$v-1+kilobyte2_armhf.deb"
    mkdir -p "$WORK/debs"
    if [ -f "$WORK/debs/$deb" ]; then
        echo "(box86 $v already built)"
        return 0
    fi
    rm -f "$WORK/debs/box86_"*.deb
    echo "==> Building box86 $v for armhf"
    tools ca-certificates curl cmake make python3 gcc-arm-linux-gnueabihf libc6-dev-armhf-cross dpkg-dev
    rm -rf "$b" && mkdir -p "$b/src" && cd "$b/src"
    curl -fsSL --retry 5 --retry-all-errors "https://github.com/ptitSeb/box86/archive/refs/tags/$BOX86_VERSION.tar.gz" | tar -xz --strip-components=1
    mkdir build && cd build
    cmake .. -DRPI2=1 -DNOGIT=1 -DCMAKE_BUILD_TYPE=RelWithDebInfo -DCMAKE_INSTALL_PREFIX=/usr \
        -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=armv7l \
        -DCMAKE_C_COMPILER=arm-linux-gnueabihf-gcc -DCMAKE_ASM_COMPILER=arm-linux-gnueabihf-gcc > "$b/cmake.log" 2>&1 ||
        { tail -n 30 "$b/cmake.log"; return 1; }
    make -j"$(nproc)" > "$b/make.log" 2>&1 || { tail -n 30 "$b/make.log"; return 1; }
    make install DESTDIR="$b/pkg" > "$b/install.log" 2>&1 || true
    [ -x "$b/pkg/usr/bin/box86" ] || { tail -n 30 "$b/install.log"; return 1; }
    arm-linux-gnueabihf-strip "$b/pkg/usr/bin/box86"
    mkdir -p "$b/pkg/DEBIAN" "$b/pkg/usr/lib/binfmt.d"
    # Registered for i386 programs at boot by systemd-binfmt.
    [ -f "$b/pkg/etc/binfmt.d/box86.conf" ] && mv "$b/pkg/etc/binfmt.d/box86.conf" "$b/pkg/usr/lib/binfmt.d/"
    rmdir "$b/pkg/etc/binfmt.d" 2>/dev/null || true
    install -D -m 644 "$b/src/LICENSE" "$b/pkg/usr/share/doc/box86/copyright"
    cat > "$b/pkg/DEBIAN/control" <<CONTROL
Package: box86
Version: $v-1+kilobyte2
Architecture: armhf
Maintainer: Kilobyte <kilobyte@users.noreply.github.com>
Depends: libc6
Section: otherosfs
Priority: optional
Homepage: https://github.com/ptitSeb/box86
Description: Linux userspace x86 emulator with a twist
 Runs x86 (i386) Linux programs on 32-bit ARM, translating the code as it
 runs and handing common libraries to their native ARM versions.
 Built for Kilobyte from box86 $v (MIT licence).
CONTROL
    [ -f "$b/pkg/etc/box86.box86rc" ] && echo /etc/box86.box86rc > "$b/pkg/DEBIAN/conffiles"
    dpkg-deb --root-owner-group -b "$b/pkg" "$WORK/debs/$deb"
    ls -l "$WORK/debs/"
}

# The key of a base system: everything that decides what is in it.
base_key() {
    {
        echo "v2 $ARCH $SUITE ${KERNEL_SUITE:-} ${FOREIGN:-} ${LITE:+lite}${RPI_REPO:+ rpi}${KINDLE:+ kindle}${WSL:+ wsl}${MAC:+ mac}${APPLE:+ apple}${DRIVERS:+ drivers}"
        echo "$1"                                   # the package list
        cat "$WORK/debs/.recipes" 2>/dev/null
        ls "$WORK/debs" 2>/dev/null
        if [ $KIND = pi ]; then cat /src/image/wine-x86.sh; fi
    } | sha256sum | cut -c1-16
}

stage_base() {
    local packages key age
    local lists=(/src/image/packages.txt "/src/image/packages-$KIND.txt")
    # KilobytEink: its own list and nothing else (no kernel, firmware or Wine).
    [ $KIND = kindle ] && lists=(/src/image/packages-kindle.txt)
    # Kilobyte for Windows: the same, its own list.
    [ $KIND = wsl ] && lists=(/src/image/packages-wsl.txt)
    # The CD version (CD=1) has its own list for the architecture, if there is one.
    if [ $KIND = wsl ] || [ $KIND = kindle ]; then
        :
    elif [ -n "$APPLE" ]; then
        lists+=(/src/image/packages-apple.txt)
    elif [ -n "${CD:-}" ] && [ -f "/src/image/packages-$ARCH-cd.txt" ]; then
        lists+=("/src/image/packages-$ARCH-cd.txt")
    elif [ -f "/src/image/packages-$ARCH.txt" ]; then
        lists+=("/src/image/packages-$ARCH.txt")
    fi
    [ -n "$MAC" ] && lists+=(/src/image/packages-mac.txt)
    [ -n "$MEGA" ] && lists+=("/src/image/packages-megabyte${LIGHT:+-light}.txt")
    [ -n "$DRIVERS" ] && lists+=(/src/image/packages-drivers.txt)
    # The screen reader: not on the CD version (no room), see packages-accessibility.txt.
    [ $KIND = wsl ] || [ $KIND = kindle ] || [ -n "${CD:-}" ] || lists+=(/src/image/packages-accessibility.txt)
    packages="$(pkgs "${lists[@]}")${KERNEL:+,$KERNEL}${EFI:+,$EFI}${EFI32:+,$EFI32}"
    # (the light edition leaves some out: packages-light-drop.txt)
    if [ -n "$LIGHT" ]; then
        local drop
        drop=" $(sed 's/#.*//' /src/image/packages-light-drop.txt | tr -s ' \n' ' ') "
        packages=$(tr ',' '\n' <<< "$packages" | while read -r p; do [[ $drop == *" $p "* ]] || printf '%s,' "$p"; done)
        packages=${packages%,}
    fi
    [ -n "${LITE:-}" ] || [ $KIND = kindle ] || [ $KIND = wsl ] || packages="$packages,$(pkgs /src/image/packages-wifi.txt)"

    key=$(base_key "$packages")
    if [ -z "${FRESH:-}" ] && [ -d "$WORK/base" ] && [ "$(cat "$WORK/base.key" 2>/dev/null)" = "$key" ]; then
        age=$(( ($(date +%s) - $(stat -c %Y "$WORK/base.key")) / 86400 ))
        if [ "$age" -lt 14 ]; then
            echo "==> Reusing the Debian base system ($age days old, $(cat "$WORK/base.size" 2>/dev/null))"
            return 0
        fi
        echo "(the base system is $age days old: building a new one with Debian's updates)"
    fi

    echo "==> Installing build tools"
    # The firmware is in non-free-firmware: the check below must see it.
    [ -f /etc/apt/sources.list.d/debian.sources ] &&
        sed -i "s/^Components: main\$/Components: $COMPONENTS/" /etc/apt/sources.list.d/debian.sources
    if [ -n "$KERNEL_SUITE" ]; then
        printf 'Types: deb\nURIs: %s\nSuites: %s %s-updates\nComponents: main non-free-firmware\nSigned-By: /usr/share/keyrings/debian-archive-keyring.gpg\n' \
            "$MIRROR" "$KERNEL_SUITE" "$KERNEL_SUITE" > /etc/apt/sources.list.d/kernel-suite.sources
    fi
    if [ -n "$RPI_REPO" ]; then
        # Raspberry Pi's package archive, for the kernel and the firmware only.
        install -D -m 644 /src/image/keys/raspberrypi-archive-keyring.pgp "$RPI_KEY"
        echo "deb [signed-by=$RPI_KEY] $RPI_MIRROR $SUITE main" > /etc/apt/sources.list.d/raspberrypi.list
    fi
    if [ -n "$BANANAS" ]; then
        tools ca-certificates
        install -D -m 644 /src/image/keys/bananas-archive-keyring.gpg "$BANANAS_KEY"
        echo "deb [signed-by=$BANANAS_KEY] $BANANAS_MIRROR unstable-bananas main" > /etc/apt/sources.list.d/bananas.list
    fi
    # (python3: mmdebstrap's filter for --dpkgopt=path-exclude needs it)
    tools mmdebstrap ca-certificates curl python3

    # Leave out what this Debian release does not have, with a warning.
    # (One list of every package name: asking apt about each package takes
    # seconds apiece in an emulated container.)
    local p kept=() missing=() names
    names=$(mktemp)
    apt-cache pkgnames | sort > "$names"
    for p in ${packages//,/ }; do
        if [[ $p == *:* ]] || grep -qxF "$p" "$names"; then
            kept+=("$p")
        else
            missing+=("$p")
        fi
    done
    rm -f "$names"
    [ ${#missing[@]} -eq 0 ] || echo "WARNING: not in Debian $SUITE, left out: ${missing[*]}"
    packages=$(IFS=,; echo "${kept[*]}")
    rm -rf "$WORK/base" "$WORK/base.key" "$WORK/rootfs" "$WORK/iso"
    mkdir -p "$WORK/apt-cache"

    echo "==> Building the Debian $SUITE base system for $ARCH (kept for the next builds)"
    export KERNEL_SUITE RPI_REPO RPI_KEY KINDLE WSL APPLE BANANAS BANANAS_KEY
    # mmdebstrap gives apt hooks such as "cat >&13", which apt runs with
    # /bin/sh; dash only knows file descriptors up to 9, and under Rosetta
    # (amd64 on a Mac) the numbers are higher. Bash knows them all. (This
    # container only lives for the build.)
    ln -sf bash /bin/sh
    # Downloaded packages are kept in apt-cache/ and offered to apt again.
    mmdebstrap --variant=minbase --mode=root --architectures="$ARCH${FOREIGN:+,$FOREIGN}" \
        --components="$COMPONENTS" \
        --include="$packages" \
        --skip=download/empty --skip=essential/unlink \
        --aptopt='APT::Install-Recommends "false"' \
        --dpkgopt='path-exclude=/usr/share/man/*' \
        --dpkgopt='path-exclude=/usr/share/info/*' \
        --dpkgopt='path-exclude=/usr/share/doc/*' \
        --dpkgopt='path-include=/usr/share/doc/*/copyright' \
        --dpkgopt='path-exclude=/usr/share/locale/*' \
        --dpkgopt='path-include=/usr/share/locale/locale.alias' \
        --dpkgopt='path-exclude=/usr/games/tetris-bsd' \
        --dpkgopt='path-exclude=/var/games/bsdgames/tetris-bsd.scores' \
        --dpkgopt='path-exclude=/usr/games/snake' \
        --dpkgopt='path-exclude=/usr/games/snscore' \
        --setup-hook='if [ -n "$KERNEL_SUITE" ]; then mkdir -p "$1/etc/apt/preferences.d" && printf "Package: *\nPin: release n=%s\nPin-Priority: 100\n" "$KERNEL_SUITE" > "$1/etc/apt/preferences.d/kilobyte-kernel"; fi' \
        --setup-hook='if [ -n "$RPI_REPO" ]; then install -D -m 644 "$RPI_KEY" "$1$RPI_KEY" && mkdir -p "$1/etc/apt/preferences.d" && printf "# Raspberry Pi archive: its kernel and firmware, nothing else instead of Debian.\nPackage: *\nPin: origin archive.raspberrypi.com\nPin-Priority: 100\n\nPackage: raspi-firmware firmware-brcm80211 bluez-firmware\nPin: origin archive.raspberrypi.com\nPin-Priority: 990\n" > "$1/etc/apt/preferences.d/kilobyte-raspberrypi"; fi' \
        --setup-hook='if [ -n "$BANANAS" ]; then install -D -m 644 "$BANANAS_KEY" "$1$BANANAS_KEY" && mkdir -p "$1/etc/apt/preferences.d" && printf "Package: *\nPin: release a=unstable-bananas\nPin-Priority: 1050\n" > "$1/etc/apt/preferences.d/bananas.pref"; fi' \
        --setup-hook='mkdir -p "$1/var/cache/apt/archives" && { cp -n /work/apt-cache/*.deb "$1/var/cache/apt/archives/" 2>/dev/null || true; }' \
        --essential-hook='echo "debconf debconf/frontend select Noninteractive" | chroot "$1" debconf-set-selections' \
        --customize-hook='cp -n "$1"/var/cache/apt/archives/*.deb /work/apt-cache/ 2>/dev/null || true' \
        --customize-hook='if ls /work/debs/*.deb >/dev/null 2>&1; then mkdir -p "$1/tmp/kb-debs" && for d in /work/debs/*.deb; do case $d in *box86*) [ -n "$KINDLE$WSL" ] && continue ;; esac; cp "$d" "$1/tmp/kb-debs/"; done && chroot "$1" sh -c "DEBIAN_FRONTEND=noninteractive apt-get install -y -q --allow-downgrades /tmp/kb-debs/*.deb && for d in /tmp/kb-debs/*.deb; do apt-mark hold \$(dpkg-deb -f \$d Package); done && rm -r /tmp/kb-debs"; fi' \
        --customize-hook='mkdir -p "$1/usr/local/bin" && { [ -n "$KINDLE$WSL$APPLE" ] || bash /src/image/wine-x86.sh "$1"; }' \
        --customize-hook='rm -f "$1"/var/cache/apt/archives/*.deb' \
        "$SUITE" "$WORK/base" \
        "deb $MIRROR $SUITE $COMPONENTS" \
        "deb $MIRROR $SUITE-updates $COMPONENTS" \
        "deb http://security.debian.org/debian-security $SUITE-security $COMPONENTS" \
        ${KERNEL_SUITE:+"deb $MIRROR $KERNEL_SUITE main non-free-firmware"} \
        ${KERNEL_SUITE:+"deb $MIRROR $KERNEL_SUITE-updates main non-free-firmware"} \
        ${KERNEL_SUITE:+"deb http://security.debian.org/debian-security $KERNEL_SUITE-security main non-free-firmware"} \
        ${RPI_REPO:+"deb [signed-by=$RPI_KEY] $RPI_MIRROR $SUITE main"} \
        ${BANANAS:+"deb [signed-by=$BANANAS_KEY] $BANANAS_MIRROR unstable-bananas main"}
    # NVIDIA's driver was built for the kernel? (DKMS only warns if not.)
    if [ -n "$DRIVERS" ] && ! ls "$WORK"/base/usr/lib/modules/*/updates/dkms/nvidia-current-drm.ko* 2>/dev/null; then
        echo "NVIDIA's driver could not be built for the kernel:" >&2
        tail -n 40 "$WORK"/base/var/lib/dkms/nvidia-current/*/build/make.log >&2 || true
        return 1
    fi
    # Old versions of packages pile up in the download cache: keep a month.
    find "$WORK/apt-cache" -name '*.deb' -mtime +30 -delete 2>/dev/null || true
    echo "$packages" | tr , '\n' | sort -u > "$WORK/base.packages"
    du -sh "$WORK/base" | cut -f1 > "$WORK/base.size"
    echo "$key" > "$WORK/base.key"
    echo "base system: $(cat "$WORK/base.size")"
}

# Megabyte's desktop: one program, without any libraries but libc.
stage_megabyte() {
    local d="$WORK/megabyte"
    echo "==> Compiling Megabyte's desktop for $ARCH"
    tools rustc cargo gcc libc6-dev
    mkdir -p "$d"
    rm -rf "$d/src" "$d/font" "$d/lang"
    cp -r /src/megabyte/Cargo.toml /src/megabyte/src /src/megabyte/font /src/megabyte/lang "$d/"
    (cd "$d" && cargo build --release --offline --quiet)
    ls -lh "$d/target/release/megabyte"
}

# Kilobyte itself on a copy of the base system: its files, the newest
# yt-dlp, and the settings of image/customize.sh. A few minutes.
stage_rootfs() {
    local r="$WORK/rootfs" m
    [ -d "$WORK/base" ] || { echo "no base system: run the base stage first" >&2; exit 1; }
    echo "==> Adding Kilobyte to a copy of the base system"
    tools ca-certificates curl
    rm -rf "$r" "$WORK/iso"
    cp -a "$WORK/base" "$r"
    tar -C /src/rootfs --owner=0 --group=0 -cf - . | tar -C "$r" -xf -
    # The Mac version's own settings (image/mac).
    [ -z "$MAC" ] || tar -C /src/image/mac --owner=0 --group=0 -cf - . | tar -C "$r" -xf -
    if [ -n "$MEGA" ]; then
        install -m 755 "$WORK/megabyte/target/release/megabyte" "$r/usr/bin/megabyte"
        [ ! -f "$r/etc/hostname" ] || sed -i 's/kilobyte/megabyte/' "$r/etc/hostname" "$r/etc/hosts"
    fi
    curl -fsSL --retry 5 --retry-all-errors -o "$r/usr/local/bin/yt-dlp" https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp
    chmod 755 "$r/usr/local/bin/yt-dlp"
    echo "${KB_COMMIT:-unknown}" > "$r/usr/share/kilobyte/commit"
    cp "$WORK/base.packages" "$r/usr/share/kilobyte/packages.txt"
    # Which version this is, for Kilobyte Update (it picks the package list).
    mkdir -p "$r/etc/kilobyte"
    if [ -n "${CD:-}" ]; then echo cd > "$r/etc/kilobyte/variant"
    elif [ $KIND = kindle ]; then echo kindle > "$r/etc/kilobyte/variant"
    elif [ $KIND = wsl ]; then echo wsl > "$r/etc/kilobyte/variant"
    elif [ -n "$MAC" ]; then echo mac > "$r/etc/kilobyte/variant"
    elif [ -n "$MEGA" ]; then echo megabyte > "$r/etc/kilobyte/variant"
    else rm -f "$r/etc/kilobyte/variant"; fi
    # (for Kilobyte Update: the package list of the Macs, not the Raspberry Pi's)
    if [ -n "$APPLE" ]; then : > "$r/etc/kilobyte/apple"; tar -C /src/image/apple --owner=0 --group=0 -cf - . | tar -C "$r" -xf -; fi
    # (for Kilobyte Update, and the driver is chosen at every start)
    if [ -n "$DRIVERS" ]; then : > "$r/etc/kilobyte/drivers"; fi
    # (megabyte/src/look.rs and Kilobyte Update look for this)
    if [ -n "$NOX" ]; then
        : > "$r/etc/kilobyte/nox"
    fi
    # (customize.sh and Megabyte look for this: lighter settings)
    if [ -n "$LIGHT" ]; then : > "$r/etc/kilobyte/light"; fi
    [ -n "$MEGA" ] || rm -rf "$r/usr/share/xsessions"
    # (kb-session x: put aside, for whoever switches X on later)
    [ -z "$NOX" ] || mv "$r/usr/share/xsessions/megabyte.desktop" "$r/usr/share/xsessions/megabyte.desktop.off"
    cp /src/image/customize.sh "$r/tmp/customize.sh"
    # customize.sh runs in the system: it needs /proc, /sys and /dev there,
    # and no service may be started by a package script.
    printf '#!/bin/sh\nexit 101\n' > "$r/usr/sbin/policy-rc.d"
    chmod 755 "$r/usr/sbin/policy-rc.d"
    for m in proc sys dev; do mount --bind "/$m" "$r/$m"; done
    trap 'for m in dev sys proc; do umount -l "'"$r"'/$m" 2>/dev/null; done' EXIT
    chroot "$r" bash /tmp/customize.sh "$(case $KIND${IMAGE:+image} in pcimage) echo macimage ;; pc) echo live ;; kindle) echo kindle ;; wsl) echo wsl ;; *) echo pi ;; esac)"
    for m in dev sys proc; do umount -l "$r/$m"; done
    trap - EXIT
    rm -f "$r/usr/sbin/policy-rc.d" "$r/tmp/customize.sh"
    # The source packages of this image, published next to it.
    cp "$r/usr/share/doc/kilobyte/source-packages.txt" "/out/$NAME-source-packages.txt"
    du -sh "$r"
}

stage_squash() {
    echo "==> Compressing the root file system"
    tools squashfs-tools
    mkdir -p "$WORK/iso/live"
    if [ -n "${FAST:-}" ]; then     # test images: seconds instead of minutes, a fifth bigger
        mksquashfs "$WORK/rootfs" "$WORK/iso/live/filesystem.squashfs" \
            -noappend -comp zstd -Xcompression-level 6 -b 1M -quiet -progress
    else
        mksquashfs "$WORK/rootfs" "$WORK/iso/live/filesystem.squashfs" \
            -noappend -comp xz $([ -n "$APPLE" ] || echo -Xbcj x86) -b 1M -quiet -progress
    fi
    du -sh "$WORK/iso/live/filesystem.squashfs"
}

# The theme of the boot menu.
grub_theme() { echo "/src/rootfs/usr/share/kilobyte/grub${MEGA:+-megabyte}"; }

# The boot menu; the Mac and drivers versions' have more (image/grub-*.cfg).
grub_cfg() {
    { cat /src/image/grub.cfg; [ -z "$MAC" ] || cat /src/image/grub-mac.cfg; [ -z "$DRIVERS" ] || cat /src/image/grub-drivers.cfg; } |
        if [ -n "$MEGA" ]; then
            # (with the boot animation; the entry that was quiet in Kilobyte
            # is the one with the start-up messages here)
            sed -e '/^ *menuentry/s/Kilobyte/Megabyte/' -e 's/(quiet start)/(start-up messages as text)/' \
                -e '/^ *linux/s/ quiet loglevel=3/ kilobyte.boot=text/' \
                -e '/^ *linux/{/speech=1\|boot=text/!s/consoleblank=0/consoleblank=0 quiet loglevel=3 vt.global_cursor_default=0/}' \
                -e 's/^set menu_color_normal=.*/set menu_color_normal=light-gray\/black/' -e 's/^set menu_color_highlight=.*/set menu_color_highlight=black\/light-red/' \
                -e 's/^set color_normal=.*/set color_normal=light-gray\/black/' -e 's/^# No "quiet".*//'
        else cat; fi
}

stage_iso() {
    local iso="/out/$NAME.iso"
    echo "==> Writing $iso (boots with BIOS and UEFI)"
    # 64-bit ISOs also carry 32-bit EFI GRUB: old EFI 1.x PCs and early Intel
    # Macs have 32-bit firmware on a 64-bit processor (the kernel runs there).
    tools xorriso $([ -n "$APPLE" ] || echo grub-pc-bin) "$EFI" ${EFI32:+"$EFI32"} grub-common mtools dosfstools
    mkdir -p "$WORK/iso/boot/grub" /out
    cp "$WORK"/rootfs/boot/vmlinuz-* "$WORK/iso/live/vmlinuz"
    cp "$WORK"/rootfs/boot/initrd.img-* "$WORK/iso/live/initrd.img"
    grub_cfg > "$WORK/iso/boot/grub/grub.cfg"
    mkdir -p "$WORK/iso/boot/grub/themes"
    cp -r "$(grub_theme)" "$WORK/iso/boot/grub/themes/kilobyte"
    grub-mkrescue -o "$iso.tmp" "$WORK/iso" -- -volid KILOBYTE 2>&1 | grep -v '^xorriso : UPDATE' || true
    mv "$iso.tmp" "$iso"
    ls -lh "$iso"
}

# PCs, USB stick image: one FAT32 EFI partition holding GRUB, the kernel and
# the live system, listed in both a GPT and a hybrid MBR. Macs (2006-2010
# firmware) and fussy UEFI PCs list it in their boot menus ("EFI Boot"),
# which the hybrid ISO's layered GPT/APM/HFS+ does not always manage; a GPT
# whose backup is not at the end of a larger stick is ignored by some, and
# then the MBR still shows the EFI partition. UEFI only (BIOS PCs: the ISO).
stage_usbimg() {
    local img="/out/$NAME-usb.img" esp="$WORK/esp.img" g="$WORK/usb-grub" mb t
    echo "==> Writing $img (USB stick for UEFI PCs and Intel Macs)"
    tools grub-common "$EFI" ${EFI32:+"$EFI32"} mtools dosfstools gdisk
    rm -rf "$g" "$esp" && mkdir -p "$g"
    # The EFI loaders find their partition by a file only it has.
    printf 'search --no-floppy --set=root --file /boot/grub/kilobyte-usb\nset prefix=($root)/boot/grub\n' > "$g/early.cfg"
    for t in x86_64-efi i386-efi; do
        [ -d "/usr/lib/grub/$t" ] || continue
        case $t in x86_64-efi) f=BOOTX64.EFI ;; i386-efi) f=BOOTIA32.EFI ;; esac
        grub-mkimage -O "$t" -o "$g/$f" -p /boot/grub -c "$g/early.cfg" \
            part_gpt part_msdos fat search search_fs_file configfile normal
        mkdir -p "$g/mods/$t" && cp /usr/lib/grub/"$t"/*.mod /usr/lib/grub/"$t"/*.lst "$g/mods/$t/"
    done
    # Size: the live system plus 64 MB for GRUB and room.
    mb=$(( $(du -sm "$WORK/iso/live" | cut -f1) + 64 ))
    mkfs.vfat -C -F 32 -n KILOBYTE "$esp" $(( mb * 1024 )) >/dev/null
    mmd -i "$esp" ::/EFI ::/EFI/BOOT ::/boot ::/boot/grub ::/boot/grub/fonts ::/boot/grub/themes ::/live
    mcopy -i "$esp" "$g"/*.EFI ::/EFI/BOOT/
    mcopy -s -i "$esp" "$g"/mods/* ::/boot/grub/
    grub_cfg > "$g/grub.cfg"
    mcopy -i "$esp" "$g/grub.cfg" ::/boot/grub/grub.cfg
    : > "$g/kilobyte-usb" && mcopy -i "$esp" "$g/kilobyte-usb" ::/boot/grub/
    mcopy -i "$esp" /usr/share/grub/unicode.pf2 ::/boot/grub/fonts/
    mcopy -s -i "$esp" "$(grub_theme)" ::/boot/grub/themes/kilobyte
    mcopy -i "$esp" "$WORK/iso/live/vmlinuz" "$WORK/iso/live/initrd.img" "$WORK/iso/live/filesystem.squashfs" ::/live/
    # Disk: 1 MiB, the partition, 1 MiB for the backup GPT.
    rm -f "$img.tmp"
    truncate -s $(( mb + 2 ))M "$img.tmp"
    # (not sgdisk -q: with it, sgdisk silently writes no partition)
    sgdisk -n 1:2048:+"${mb}M" -t 1:ef00 -c 1:KILOBYTE "$img.tmp" >/dev/null
    sgdisk -h 1 "$img.tmp" >/dev/null          # hybrid MBR: 0xEE, then the EFI partition
    sgdisk -i 1 "$img.tmp" | grep -q "EFI system partition" ||
        { echo "usbimg: the EFI partition is missing" >&2; return 1; }
    dd if="$esp" of="$img.tmp" bs=1M seek=1 conv=notrunc status=none
    rm -f "$esp"
    mv "$img.tmp" "$img"
    sgdisk -p "$img" | tail -n 3
    ls -lh "$img"
}

# Macs with Apple's chips, without a stick: a ZIP for the installer in macOS
# (https://github.com/jgm240/megabyte-mac-installer) with the root file system,
# the files of the boot part and the icon, and the list that describes it.
stage_macimage() {
    local r="$WORK/rootfs" z="$WORK/macimage" zip="/out/$NAME.zip" mb kernel version line
    [ -e "$r/etc/kilobyte/mac-image" ] || { echo "no root file system for a Mac: run the rootfs stage with IMAGE=1 first" >&2; exit 1; }
    echo "==> Writing $zip (for the installer in macOS)"
    tools e2fsprogs grub-efi-arm64-bin grub-common zip python3
    rm -rf "$z" && mkdir -p "$z/esp/EFI/BOOT" "$r/boot/grub"
    mv "$r/boot/first/m1n1" "$z/esp/" && rmdir "$r/boot/first"
    kernel=$(cd "$r/boot" && ls vmlinuz-* | sort -V | tail -n 1) version=${kernel#vmlinuz-}
    [ -s "$r/boot/initrd.img-$version" ] || { echo "no initrd for $version" >&2; exit 1; }
    # The boot menu of the first start; mac-first has Debian make the real one.
    line=$(. "$r/etc/default/grub" && echo "$GRUB_CMDLINE_LINUX $GRUB_CMDLINE_LINUX_DEFAULT")
    cat > "$r/boot/grub/grub.cfg" <<CFG
# (for the first start only)
set timeout=1
search --no-floppy --label --set=root MB-FIRST
menuentry "Megabyte" {
    linux /boot/$kernel root=LABEL=MB-FIRST ro $line
    initrd /boot/initrd.img-$version
}
CFG
    printf 'search --no-floppy --label --set=root MB-FIRST\nset prefix=($root)/boot/grub\n' > "$z/early.cfg"
    grub-mkimage -O arm64-efi -o "$z/esp/EFI/BOOT/BOOTAA64.EFI" -p /boot/grub -c "$z/early.cfg" \
        part_gpt part_msdos fat ext2 search search_label search_fs_uuid search_fs_file configfile normal linux gzio echo test all_video efi_gop gfxterm font sleep
    # (metadata_csum_seed: so that its identity can be changed while it runs)
    mb=$(( $(du -sm --apparent-size "$r" | cut -f1) * 115 / 100 + 700 ))
    mke2fs -q -t ext4 -b 4096 -O metadata_csum_seed -m 1 -L MB-FIRST -d "$r" "$z/root.img" "${mb}M"
    e2fsck -fn "$z/root.img" > /dev/null
    cp /src/image/megabyte.icns "$z/logo.icns"
    rm -f "$z/early.cfg" "$zip"
    (cd "$z" && zip -q -r -X -6 "$zip.tmp" esp logo.icns root.img)
    mv "$zip.tmp" "$zip"
    python3 - "$NAME" "$VERSION" $(( mb * 1048576 )) > "/out/$NAME-installer_data.json" <<'P'
import json, sys
name, version, size = sys.argv[1:]
print(json.dumps({"os_list": [{
    "name": "Megabyte %s (experiment)" % version, "default_os_name": "Megabyte",
    "boot_object": "m1n1.bin", "next_object": "m1n1/boot.bin",
    "package": "https://github.com/jgm240/kilobyte/releases/download/megabyte-mac-v%s/%s.zip" % (version, name),
    "icon": "logo.icns", "supported_fw": ["12.3", "12.3.1", "13.5"],
    "partitions": [
        {"name": "EFI", "type": "EFI", "size": "500MiB", "format": "fat", "copy_firmware": True, "copy_installer_data": True, "source": "esp"},
        {"name": "Root", "type": "Linux", "size": size + "B", "expand": True, "image": "root.img"}]}]}, indent=4))
P
    rm -rf "$z"
    ls -lh "$zip"
    # (what GitHub takes in one file)
    [ "$(stat -c %s "$zip")" -lt 2147483648 ] || { echo "$zip is too large for a release" >&2; exit 1; }
}

stage_piimage() {
    local r="$WORK/rootfs" boot="$WORK/boot.img" root="$WORK/root.img" img="$WORK/$NAME.img"
    local boot_mb=256 used_mb root_mb
    echo "==> Writing /out/$NAME.img.xz (Raspberry Pi SD card)"
    tools dosfstools mtools e2fsprogs fdisk xz-utils
    rm -f "$boot" "$root" "$img"

    # Boot partition: firmware, kernel, initrd, device trees, cmdline.txt.
    mkfs.vfat -C -F 32 -n KBBOOT "$boot" $(( boot_mb * 1024 )) >/dev/null
    mcopy -s -i "$boot" "$r"/boot/firmware/* ::

    # Root partition, filled straight from the directory (no mounting).
    mkdir -p "$WORK/firmware-aside"
    mv "$r"/boot/firmware/* "$WORK/firmware-aside/"
    used_mb=$(du -sm "$r" | cut -f1)
    root_mb=$(( used_mb * 13 / 10 + 256 ))
    mke2fs -q -t ext4 -L KBROOT -d "$r" "$root" "${root_mb}M"
    mv "$WORK"/firmware-aside/* "$r/boot/firmware/"

    # MBR disk: 8 MiB gap, boot (FAT32, LBA), root; grown on first start.
    truncate -s $(( 8 + boot_mb + root_mb + 1 ))M "$img"
    sfdisk -q "$img" <<EOF
label: dos
start=8MiB, size=${boot_mb}MiB, type=c, bootable
start=$(( 8 + boot_mb ))MiB, type=83
EOF
    dd if="$boot" of="$img" bs=1M seek=8 conv=notrunc status=none
    dd if="$root" of="$img" bs=1M seek=$(( 8 + boot_mb )) conv=notrunc status=none
    rm -f "$boot" "$root"
    mkdir -p /out
    xz -T0 ${FAST:+-1} -c "$img" > "/out/$NAME.img.xz.tmp"
    mv "/out/$NAME.img.xz.tmp" "/out/$NAME.img.xz"
    rm -f "$img"
    ls -lh "/out/$NAME.img.xz"
}

# The image is in /out: what is left in the work volume is only worth keeping
# if it saves time next time, and that is the base system and the caches.
# KilobytEink: the system as an ext3 image file (the Kindle's 3.0 kernel reads
# ext3; its own USB storage is FAT32, which cannot hold a Linux system), and
# the scriptlet that starts it, as a ZIP to unpack onto the Kindle.
stage_kindlezip() {
    local r="$WORK/rootfs" z="$WORK/kindlezip" used size
    [ -d "$r" ] || { echo "no root file system: run the rootfs stage first" >&2; exit 1; }
    echo "==> Writing /out/$NAME.zip (Kindle Paperwhite 2 and other jailbroken Kindles)"
    tools e2fsprogs zip
    rm -rf "$z" && mkdir -p "$z/kilobyteink" "$z/documents"
    # Room for documents, settings and a few programs from the Store.
    used=$(du -sm "$r" | cut -f1)
    size=$(( used * 13 / 10 + 256 ))
    mke2fs -q -t ext3 -L kilobyteink -m 0 -d "$r" "$z/kilobyteink/kilobyteink.img" "${size}M"
    install -m 755 /src/kindle/KilobytEink.sh "$z/documents/KilobytEink.sh"
    install -m 755 /src/kindle/enter.sh "$z/kilobyteink/enter.sh"
    install -m 644 /src/kindle/kilobyteink.conf /src/kindle/README.txt "$z/kilobyteink/"
    install -m 644 /src/LICENSE "$z/kilobyteink/COPYING"
    mkdir -p /out
    rm -f "/out/$NAME.zip.tmp"
    # The start-up packages (tools/make-kindle-boot.sh), when they are built.
    cp /out/Update_kilobyteink_boot_install.bin /out/Update_kilobyteink_boot_uninstall.bin "$z/" 2>/dev/null || true
    (cd "$z" && zip -q -r -6 "/out/$NAME.zip.tmp" documents kilobyteink $(cd "$z" && ls Update_*.bin 2>/dev/null))
    mv "/out/$NAME.zip.tmp" "/out/$NAME.zip"
    rm -rf "$z"
    ls -lh "/out/$NAME.zip"
}

# Kilobyte for Windows: the system as a tarball for "wsl --import" (kb.exe
# downloads and imports it), with its checksum.
stage_wsltar() {
    local r="$WORK/rootfs"
    [ -d "$r" ] || { echo "no root file system: run the rootfs stage first" >&2; exit 1; }
    echo "==> Writing /out/$NAME.tar.gz (a WSL system for Windows)"
    tools pigz
    mkdir -p /out
    tar -C "$r" --numeric-owner --xattrs -cf - . | pigz -9 > "/out/$NAME.tar.gz.tmp"
    mv "/out/$NAME.tar.gz.tmp" "/out/$NAME.tar.gz"
    (cd /out && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
    ls -lh "/out/$NAME.tar.gz"
}

stage_clean() {
    rm -rf "$WORK/rootfs" "$WORK/iso" "$WORK/usb-grub" "$WORK/macimage" "$WORK"/*.img
    du -sh "$WORK" 2>/dev/null || true
}

case "${1:-}" in
    debs)    stage_debs ;;
    box86)   stage_box86 ;;
    base)    stage_base ;;
    megabyte) stage_megabyte ;;
    rootfs)  stage_rootfs ;;
    squash)  stage_squash ;;
    iso)     stage_iso ;;
    piimage) stage_piimage ;;
    macimage) stage_macimage ;;
    usbimg)  stage_usbimg ;;
    clean)   stage_clean ;;
    kindlezip) stage_kindlezip ;;
    wsltar)  stage_wsltar ;;
    *) echo "usage: $0 debs|box86|base|megabyte|rootfs|squash|iso|usbimg|piimage|macimage|kindlezip|wsltar|clean" >&2; exit 2 ;;
esac
