# kbupdate-mac

Updates Megabyte on a Mac with Apple's chip **from macOS**, without starting
Megabyte. Handy when Megabyte's own update cannot finish (a very slow line), or
simply to have it ready the next time you start it.

## How it works

1. You press **Check** or **Update**. macOS asks for your password: reading a
   partition of the disk needs administrator rights.
2. The helper (`kbupdate-run.sh`) finds Megabyte's partition: a Linux partition
   on the internal disk whose file system is named `megabyte`. It stops if it
   does not find exactly one. It takes Megabyte's own kernel and the first
   drivers from it, read only (with `debugfs`).
3. A little Linux machine starts in macOS's own Virtualization framework
   (`kbupdate-vm`). It gets two partitions and nothing else: Megabyte's, and
   Megabyte's boot partition (always read only). A whole disk is refused.
4. Inside, `kbvm.sh` starts the network, asks GitHub for the newest Megabyte of
   your channel (normal or test, as set in Megabyte), downloads it without a
   time limit and checks it as Megabyte's updater does.
5. **Update** only: Megabyte's own updater, the new one, installs it. **Check**
   stops before this and opens the partition read only.

Nothing is written to Megabyte's partition before the step *Installing*: the
download and the checks are in the machine's memory. **Stop** works until then.

## What it needs

- macOS 14 or newer, on a Mac with an M1 or M2 chip with Megabyte installed
- `debugfs`: `brew install e2fsprogs`

## Building

`./build.sh` makes `build/kbupdate-mac.app`. It needs Xcode's command line
tools, and Docker with the image `mb-rust` for the machine's first program
(`init/`, a static Linux program).
