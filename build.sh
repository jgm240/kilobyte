#!/bin/sh
# Build Kilobyte images with Docker.
#
#   ./build.sh                  64-bit PC ISO and USB stick image (amd64)
#   ./build.sh --arch i386      32-bit PC ISO (Debian 13, Debian 12's kernel; old computers)
#   ./build.sh --arch arm64     Raspberry Pi 3 / 4 / 400 SD card image
#   ./build.sh --arch armhf     Raspberry Pi 2 / 3 SD card image (32-bit)
#   ./build.sh --arch armel     Raspberry Pi 1 / Zero / Zero W SD card image
#   ./build.sh --arch all       all five
#   ./build.sh --lite ...       leave the big Wi-Fi firmware out
#   ./build.sh --cd ...         CD version: DOSBox instead of Wine, so the
#                               32-bit PC ISO fits on a 650 MB CD
#   ./build.sh --wsl            Kilobyte for Windows: a WSL system (amd64; with
#                               --arch arm64 for Windows on ARM), for kb.exe
#   ./build.sh --mac            the Mac version (amd64): for Intel Macs, with
#                               Broadcom's Wi-Fi driver (wl), F-keys as F-keys,
#                               fan control and boot entries for old Macs
#   ./build.sh --megabyte ...   Megabyte: Kilobyte with a desktop of real pixels
#                               (megabyte/), for any of the PCs and Pis above
#   ./build.sh --nox ...        Megabyte's noX edition: the desktop runs only on the
#                               computer's own screen, never on an X server (X programs
#                               open in its windows all the same)
#   ./build.sh --drivers ...    (amd64, also with --megabyte or --nox) more for the
#                               graphics card: NVIDIA's own driver, firmware for
#                               AMD, Intel and NVIDIA, 3D for Windows games
#   ./build.sh --apple ...      (arm64, with --megabyte) for Macs with Apple's M1 and
#                               M2 chips: an ISO that starts from the boot part
#                               Asahi Linux's installer makes, and a ZIP for the
#                               installer in macOS that needs no stick
#                               (jgm240/megabyte-mac-installer). On Debian testing,
#                               with the kernel of Debian's Bananas team
#   ./build.sh --kindle         KilobytEink: Kilobyte for jailbroken Kindles
#                               (Paperwhite 2 and others), a ZIP with a scriptlet
#   ./build.sh --fresh ...      build the Debian base system anew (it is
#                               otherwise reused for two weeks, unless the
#                               package lists change)
#   ./build.sh --fast ...       quick compression, for test images
#
# Debian is installed in a container of the target architecture (emulated if
# the computer has a different one); compression runs natively.
set -e
cd "$(dirname "$0")"

ARCHES=amd64
LITE=
CD=
KINDLE=
WSL=
MAC=
MEGA=
NOX=
APPLE=
DRIVERS=
FRESH=
FAST=
while [ $# -gt 0 ]; do
    case $1 in
        --lite) LITE=1 ;;
        --cd) CD=1 ;;
        --kindle) KINDLE=1 ARCHES=armhf ;;
        --wsl) WSL=1 ;;
        --mac) MAC=1 ;;
        --megabyte) MEGA=1 ;;
        --nox) MEGA=1 NOX=1 ;;
        --apple) APPLE=1 ARCHES=arm64 ;;
        --drivers) DRIVERS=1 ;;
        --fresh) FRESH=1 ;;
        --fast) FAST=1 ;;
        --arch) shift; ARCHES=$1 ;;
        --arch=*) ARCHES=${1#--arch=} ;;
        *) echo "usage: $0 [--arch amd64|i386|arm64|armhf|armel|all] [--lite] [--cd] [--mac] [--megabyte] [--nox] [--drivers] [--apple] [--kindle] [--wsl] [--fresh] [--fast]" >&2; exit 2 ;;
    esac
    shift
done
[ "$ARCHES" = all ] && ARCHES="amd64 i386 arm64 armhf armel"
mkdir -p out

# The image remembers which commit it was built from, for Kilobyte Update.
KB_COMMIT=$(git rev-parse HEAD 2>/dev/null || echo unknown)
git diff --quiet HEAD 2>/dev/null || echo "Note: uncommitted changes; the image will still say $KB_COMMIT"

case $(docker info -f '{{.Architecture}}') in
    aarch64 | arm64) NATIVE=linux/arm64 ;;
    *)               NATIVE=linux/amd64 ;;
esac

for ARCH in $ARCHES; do
    case $ARCH in
        amd64) PLATFORM=linux/amd64  SUITE=trixie ;;
        i386)  PLATFORM=linux/386    SUITE=trixie ;;
        arm64) PLATFORM=linux/arm64  SUITE=trixie ;;
        armhf) PLATFORM=linux/arm/v7 SUITE=trixie ;;
        armel) PLATFORM=linux/arm/v5 SUITE=trixie ;;
        *) echo "unknown architecture: $ARCH" >&2; exit 2 ;;
    esac
    [ -z "$APPLE" ] || SUITE=forky
    echo "######## ${MEGA:+Megabyte, }${NOX:+noX, }Kilobyte for $ARCH${APPLE:+ (Apple)}${DRIVERS:+, with graphics drivers}"
    # A variant has a work area of its own (its base system differs); the
    # first time, it starts with the downloads and packages of the usual one.
    VOL="kilobyte-work-$ARCH${CD:+-cd}${MAC:+-mac}${MEGA:+-megabyte}${APPLE:+-apple}${DRIVERS:+-drivers}${KINDLE:+-kindle}${WSL:+-wsl}"
    if ! docker volume inspect "$VOL" >/dev/null 2>&1; then
        docker volume create "$VOL" >/dev/null
        if [ "$VOL" != "kilobyte-work-$ARCH" ] && docker volume inspect "kilobyte-work-$ARCH" >/dev/null 2>&1; then
            docker run --rm -v "kilobyte-work-$ARCH:/from:ro" -v "$VOL:/to" "debian:$SUITE" \
                sh -c 'for d in apt-cache debs ccache; do [ -d /from/$d ] && cp -a /from/$d /to/; done; true'
        fi
    fi

    stage() { # stage NAME [docker options...]
        name=$1
        shift
        docker run --rm "$@" -e ARCH="$ARCH" -e LITE="$LITE" -e CD="$CD" -e KINDLE="$KINDLE" -e WSL="$WSL" -e MAC="$MAC" -e MEGA="$MEGA" -e APPLE="$APPLE" -e NOX="$NOX" -e DRIVERS="$DRIVERS" -e KB_COMMIT="$KB_COMMIT" \
            -e FRESH="$FRESH" -e FAST="$FAST" -e IMAGE="${IMAGE:-}" \
            -v "$PWD:/src:ro" -v "$VOL:/work" -v "$PWD/out:/out" \
            "debian:$SUITE" bash /src/image/build-in-container.sh "$name"
    }

    stage debs --platform "$PLATFORM"
    if [ -n "$KINDLE" ]; then
        stage base --privileged --platform "$PLATFORM"
        stage rootfs --privileged --platform "$PLATFORM"
        stage kindlezip --platform "$NATIVE"
        stage clean --platform "$NATIVE"
        continue
    fi
    if [ -n "$WSL" ]; then
        stage base --privileged --platform "$PLATFORM"
        stage rootfs --privileged --platform "$PLATFORM"
        stage wsltar --platform "$NATIVE"
        stage clean --platform "$NATIVE"
        continue
    fi
    [ "$ARCH" = armhf ] && stage box86 --platform "$NATIVE"
    stage base --privileged --platform "$PLATFORM"
    [ -n "$MEGA" ] && stage megabyte --platform "$PLATFORM"
    stage rootfs --privileged --platform "$PLATFORM"
    case $ARCH$APPLE in
        arm641)
            stage squash --platform "$NATIVE"
            stage iso --platform "$PLATFORM"
            # and the same system for the installer in macOS, without a stick
            if [ -n "$MEGA" ]; then
                IMAGE=1 stage rootfs --privileged --platform "$PLATFORM"
                stage macimage --platform "$PLATFORM"
            fi ;;
        amd64 | i386)
            stage squash --platform "$NATIVE"
            stage iso --platform "$PLATFORM"
            stage usbimg --platform "$PLATFORM" ;;
        *)
            stage piimage --platform "$NATIVE" ;;
    esac
    stage clean --platform "$NATIVE"
done
echo "Done:"
ls -1t out/kilobyte-* out/megabyte-* 2>/dev/null | head -n 8
