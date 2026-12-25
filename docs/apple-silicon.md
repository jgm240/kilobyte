# Megabyte on Macs with Apple's M1 and M2 chips

**This is an experiment.** The image starts and installs in an emulator, on a
disk that looks like a Mac's. Nobody has tried it on a real Mac yet: graphics,
Wi-Fi, sound, sleep and the keyboard are untested. Do not use it on a Mac you
need, and have a backup of everything on it.

Megabyte is not made or endorsed by the Asahi Linux project, by Debian or by
Apple. It uses the Asahi Linux project's work, packaged by Debian's Bananas
team. Please report problems with Megabyte
[here](https://github.com/jgm240/kilobyte/issues), not to them.

M3 and later: not supported. (Asahi Linux has support for the M3, the Debian
packages used here do not yet.)

## Never change anything but the free space

A Mac's internal disk holds partitions that the Mac needs to start at all, also
to repair itself. If one of them is changed, moved or deleted, the whole Mac has
to be restored from another computer (a "DFU restore"), and everything on it is
gone. So:

- Make room **only** with the Asahi installer in macOS, as below. Do not use
  another partitioning program, on the Mac or in Megabyte.
- Megabyte's Setup adds one partition in space that belongs to no partition. It
  refuses to go on when there is none, and it compares the partition table before
  and after. It never offers to erase the disk.

## Installing

You need a Mac with an M1 or M2 chip and macOS 13.5 or newer, a USB stick of 2 GB or more, at least
12 GB to spare on the disk (more is better), and an internet connection.

1. **Write the image** [`megabyte-1.5-arm64-apple.iso`](https://github.com/jgm240/kilobyte/releases/tag/megabyte-mac-v1.5) to the stick, for example
   with balenaEtcher. This erases the stick.
2. **Make room, in macOS.** Open Terminal and start
   [Asahi Linux's own installer](https://asahilinux.org/):

   ```
   curl https://alx.sh | sh
   ```

   Let it make macOS smaller, then choose the **UEFI environment only**, and leave
   the rest of the new space free. Read what it says to the end: it explains how
   to finish in the Mac's recovery.
3. **Start from the stick.** Put it in and start the new entry. Megabyte's boot
   menu appears. Try "Megabyte (live)" first: it changes nothing on the disk.
4. **Install.** Choose "Install Megabyte" in the boot menu, or Setup on the
   desktop, and pick the free space.

To choose between macOS and Megabyte, hold the power button while the Mac is off
until the start-up options appear.

## What is in it

Debian testing, because the kernel for these Macs is no longer kept up for Debian
13, and from the [Bananas archive](https://wiki.debian.org/InstallingDebianOn/Apple/M1)
the Asahi kernel and U-Boot. Also m1n1, asahi-scripts, the firmware tools,
asahi-audio with speakersafetyd (it protects the speakers), and tiny-dfr (the
Touch Bar). Windows programs do not run in this version.

## Removing it

Follow the [partitioning cheatsheet](https://asahilinux.org/docs/sw/partitioning-cheatsheet/)
of Asahi Linux, with care.

## For developers

`./build.sh --megabyte --apple` builds it. `tests/setup-apple.sh` and
`tests/install-apple.sh` try Setup on a pretended Mac disk. The rules followed are
the [distribution guidelines](https://asahilinux.org/docs/alt/policy/) of Asahi Linux.
