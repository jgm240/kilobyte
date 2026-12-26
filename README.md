# Kilobyte

**A desktop environment that is not really one.** Website, downloads and a
version to try in the browser: <https://jgm240.github.io/kilobyte/>

Kilobyte is a small Debian-based Linux system whose desktop is drawn entirely
with coloured character cells: box-drawing lines, block characters and
shadows, like the text-mode programs of the 1980s or `raspi-config`. It
has no graphics server, no window system and no toolkit. It is shell scripts
on top of [`dialog`](https://invisible-island.net/dialog/) and classic
text-mode programs, plus a few small Python programs for the real-time parts
(games, Paint, screen saver).

It runs on 64-bit and 32-bit PCs and on the Raspberry Pi.

**Want to keep your data?** Add Kilobyte next to your system, then type
`kb open`:

```bash
# Debian, Ubuntu, Raspberry Pi OS
cd /tmp && wget -q https://jgm240.github.io/kilobyte/kilobyte-transition.deb && sudo apt install ./kilobyte-transition.deb
# macOS (Kilobyte.app in Applications; runs in a small Lima machine)
brew trust jgm240/kilobyte && brew install --cask jgm240/kilobyte/kilobyte
# Windows (runs in WSL, in Windows Terminal)
winget install Kilobyte.Transition
```

([more about it](#on-a-normal-debian-ubuntu-or-raspberry-pi-os); the whole
system as an ISO or SD card image: [Downloads](#downloads-and-builds))


## What's inside

| Program Manager entry | Program | |
|---|---|---|
| Editor | `mcedit` | classic text-mode editor with a menu bar (F9); also opens and saves DOCX and ODT |
| Spreadsheet | `sc-im` | formulas; opens and saves XLSX, ODS and CSV, `:w` saves |
| Web | `elinks` | web browser with CSS and JavaScript, menus on Esc |
| Email | `alpine` | Pine's successor; a setup wizard knows Gmail, Outlook, iCloud, Yahoo, GMX, WEB.DE, Posteo, mailbox.org |
| Internet › Chat | `weechat` | IRC: pick a network and a room |
| Internet › BBS Dialer | Kilobyte (`py/bbsterm.py`), `lrzsz`, `ssh`, `luit` | bulletin boards that still run today, with modem sounds and CP437 ANSI art; files they send (ZMODEM) land in `~/Downloads` |
| Internet › Host a BBS | hostbbs from [rBBS](https://github.com/jgm240/rbbs) (`py/hostbbs.py`), `lrzsz` | this computer as a BBS friends dial into: chat rooms, boards, mail, file areas (ZMODEM), games and multiplayer, apps, polls, news, pastebin, ANSI art, and Kids mode and Parent mode (features by age; parents approve who may write to their children); hostbbs's own setup dialog sets it up; it runs as `kilobyte-bbs.service`, sandboxed as the user `kbbs`; a sysop's `op update` (or Update) brings the newest hostbbs from rBBS, installed by `kilobyte-bbs-update.service` beside Kilobyte's copy, and `kb-bbs-run` starts whichever is newer |
| Internet › Messenger | Kilobyte (`py/messenger.py`) | talk to the people on Kilobyte computers on the same network, and send them files: they find each other by themselves, no account, no server |
| Internet › News feeds | `newsboat` | news sites, blogs and YouTube channels in one list; finds a site's feed by itself; videos open in the Online videos program |
| Internet › Online videos | `yt-dlp` + QuickJS | search, watch, read (the subtitles or automatic captions as text, with times), save video (MP4) or sound (MP3) |
| Files | `mc` | Midnight Commander, a two-panel file manager |
| Terminal | `bash` | fullscreen shell, `exit` returns |
| Media › Video Player | `mpv` | video and music as coloured character blocks, or the real picture |
| Media › Pictures | `mpv` | photos in coloured blocks or the real picture; opens them in Paint |
| Media › Disc Player | `mpv`, `lsdvd` | DVD titles, audio CDs, data discs |
| Internet › Internet Time Machine | the Internet Archive's Wayback Machine, ELinks | web sites as they were, years ago: famous old sites (1992 to 2001), any site in any year the archive has, or a surprise; the copies come without the archive's toolbar and their links lead on in the same years |
| Internet › Shared folders | `samba`, `wsdd2` (installed when first used) | folders of this computer for Windows, Mac and Linux computers in the same network (SMB) |
| Internet › Network drives | `cifs-utils`, `sshfs` | shared folders of Windows PCs, NAS boxes (SMB) and SSH servers (SFTP) as folders in `~/Network` |
| Internet › Remote Kilobyte | `ssh` | another Kilobyte (its Program Manager and windows) inside a window |
| Internet › Company desktops | Citrix's own client | installs the package you download from Citrix and runs it on the graphics screen; see below |
| Media › Music Player | Kilobyte (`ffmpeg`, `aplay`) | songs and playlists with spectrum bars |
| Media › Camera | `mpv`, `ffmpeg`, zbar (`libzbar0t64`) | a webcam's picture in the Video Player's picture modes, photos into `~/Pictures/Camera`, and QR codes and bar codes (live, or from a picture): web addresses open, Wi-Fi codes connect, contacts become index cards |
| Media › Podcasts | Kilobyte, fyyd | find podcasts (the fyyd directory) or add one by its address; episodes download into `~/Music/Podcasts` and play in the Music Player |
| Accessories › Today | Kilobyte, `calcurse`, wttr.in | the date, weather, appointments, to-dos, headlines and unread feeds on one screen; can open at start-up |
| Accessories › Notes | Kilobyte | quick notes as text files in `~/Documents/Notes`, with search and `#tags`; opens them in the chosen editor |
| Accessories › Dictionary | WordNet (`dict-wn`), dict.org, MyMemory | English words without the Internet (WordNet), translation of words and sentences on-line |
| Accessories › Encyclopedia | `kiwix-tools` | downloads a Wikipedia from Kiwix (130 MB to 50 GB, many languages) and reads it in the web browser without the Internet |
| Accessories › Sync | `unison` | keeps `~/Documents` the same on several Kilobyte computers and a Kindle, over SSH or through a USB stick; deletions sync too, the newer change wins |
| Accessories › Backup | Kilobyte, `restic` | encrypted backups to a USB stick, an SSH server or a network drive, by hand or every day or week by themselves; any file comes back as it was on a chosen day |
| Accessories › ASCII Art Generator | Kilobyte (`py/asciiart.py`), `figlet` | a heading in big letters (figlet's fonts, or a built-in block font), a subheading and art (big letters, a picture made of characters, or your own text) in a border of any characters; saved as text, printed portrait or landscape and scaled to the page |
| Accessories › Fan control | hwmon, applesmc, thermal cooling devices | temperatures and fans; automatic, quiet, normal, cool (curves by temperature), full or a fixed speed, run by `kilobyte-fan.service`; full speed above 85 °C in every mode. With no fans found it loads the drivers of the fan chips that answer (`kb-root fan detect`: nct6775, it87, dell-smm-hwmon and others, kept in `/etc/modules-load.d/kilobyte-fans.conf`) and offers `acpi_enforce_resources=lax` when the firmware claims the chip. PC fan chips, ThinkPads, Intel Macs, the Raspberry Pi 5's fan, a fan on a Pi's GPIO pin |
| Accessories › Typing tutor | `gtypist` | learn to type with ten fingers: courses in English and 20 other languages |
| Accessories › Trash | Kilobyte | the freedesktop trash: put back or delete for good |
| Accessories › Store | Kilobyte, `apt` | a curated list of text-mode programs from Debian, installed with a keypress |
| More programs | `apt`, `.desktop` files | what the Store installed, and programs installed with APT that have a menu entry |
| More programs › Open program in X | Xvfb, matchbox, ffmpeg, xdotool | graphical programs (Qt, GTK, any X program) in a Kilobyte window: real pixels or coloured blocks |
| Accessories › Lock the screen | Kilobyte | hides everything until the user's password is typed |
| Accessories › Windows programs | Wine, box64, box86 | runs `.exe` and `.msi` files; see below |
| Accessories | Kilobyte | Paint, calculator, agenda (calcurse), block clock, cardfile, calendar, battery meter, character map, print, USB sticks, screen saver |
| Games | Kilobyte, bsdgames, moon-buggy | Mines, Solitaire, Reversi, Moon Buggy, Snake, Robots, Hangman, Adventure |
| Games › Chess | Kilobyte, `gnuchess` | chess against GNU Chess (three strengths): arrows and Space, the mouse, or typed moves; the game is kept |
| Games › Sudoku | `nudoku` | Sudoku in three difficulties |
| Games › Text adventures | `frotz` | interactive fiction: free classics (9:05, Lost Pig, Bronze, Spider and Web, Anchorhead...) download from the IF Archive with a keypress; own story files in `~/Documents/Stories` |
| Settings | Kilobyte | Kilobyte Update, Wi-Fi, hotspot, Bluetooth, network, theme and theme editor, wallpaper, default programs, font, accessibility, swap, screen saver, desktop tiles, sound, printers, battery, email, keyboard, date and time, software, login and startup, password, task manager |
| KBFind (Ctrl+Space) | Kilobyte (`py/kbfind.py`) | find anything as you type: programs, Settings pages, files by name and by the words in notes, index cards and text documents, the agenda and the help; Ctrl+Space opens it in Kilobyte Desktop, in programs started from Kilobyte (`kb-guard`) and in the Terminal |
| Parental controls | `kilobyte-parentalctl` (only with `kbutils dl parentalctl`, from Kilobyte's APT repository) | per child's account: minutes per day, allowed hours, programs turned off, the Internet (nftables, per user); counted every minute by a timer, logins refused outside computer time (PAM), sessions ended when the time is up, a report of the last 7 days |
| `kbutils` (Terminal) | Kilobyte | the settings from the command line (`kbutils settings chg theme mustard`, `kbutils settings wifi disp`), and extras to download or remove (`kbutils dl accessibility`, `kbutils del typing`) |
| Install | `kilobyte-install` | installs the live system to disk (PC live medium only) |

**Swap** (Settings › Swap, `kb-swap`): compressed memory (zram, a quarter to
one and a half times the memory's size, zstd), a swap file on the disk
(`/swapfile`, installed systems only: the live system runs from memory) and
how readily the kernel swaps (swappiness). Compressed memory is set up again
at every start by `kilobyte-swap.service`. Nothing is on by default; on a
computer with little memory, compressed memory is the one to switch on.

**Default programs** (Settings › Defaults): which program opens for each job:
the text editor (Kilobyte's mcedit, nano, vi, Vim, Micro, Emacs), the web
browser (ELinks, Lynx, w3m), the file manager (mc, Ranger), email (Alpine,
NeoMutt), the spreadsheet (sc-im, VisiData) and the music player. The choice
is kept in `~/.config/kilobyte/defaults`; the list is
`/usr/share/kilobyte/defaults.tsv`. A program that is not installed yet is
installed when chosen. The editor is also `$EDITOR`, and mc's F4 opens it.

**Themes** (Settings › Appearance): Classic Blue, Blue Panels, Cyan Desk,
Light Blue (8-bit), Blue and Orange (16-bit), Black and White (1984), Green
Screen, Amber Screen, Ketchup and Mustard, and E-ink. On the Linux console the
themes reprogram the 16-colour palette, so the phosphor, 8-bit, 16-bit and
black-and-white themes recolour every program. The **theme editor** makes
themes of your own from any of them (in `~/.config/kilobyte/themes/my-NAME`):
every part of the screen in its colours, and on the console the 16 exact
colours too; the editor's own screens show each change at once. A theme is
shared as a small `.kbtheme` file (Export, Import), or through the **theme
gallery** on the website: Upload shows a QR code and a link carrying the
theme as a short code; the page shows it and submits it as a GitHub issue,
and the label `theme-approved` publishes it (`.github/workflows/theme-gallery.yml`).
Gallery in the theme editor installs themes from there.

**Accessibility** (Settings › Accessibility): a screen reader (Speakup with
`espeakup`; the voice's language and speed), braille displays (`brltty`),
large letters and high contrast. The live ISO's boot menu beeps; **S** there
starts Kilobyte with speech, **B** also with braille (kernel options
`kilobyte.speech=1`, `kilobyte.braille=1`, which work in a Raspberry Pi's
`cmdline.txt` too), and installing from it keeps speech on. The CD version
has no room for them: it says so at the first start, and
`kbutils dl accessibility` downloads them.

**Kilobyte Desktop** (`py/desk.py`, `py/deskbg.py`) is a desktop in text
mode. Its mouse pointer can be any character(s), in any colours and in five sizes
(1: the characters themselves, 2 to 5: an arrow that many rows tall; Settings ›
Mouse pointer, `~/.config/kilobyte/pointer`). Every program runs in a window of its own: a pseudo terminal emulated
with `pyte` and drawn with the same character cells as everything else. The
Program Manager is one of those windows and stays where it is.

- **Windows** have a title bar with close `[X]`, minimise and maximise boxes,
  a double frame when active and a shadow. Drag a title bar to move a window
  or its corner to resize it: an outline shows where it will go and it moves
  when you let go. Alt+Tab or the bottom bar switch between them.
- **Menu bar** (top): `■ Kilobyte` or F12 opens the *Programs* menu, a
  pull-down with every program by category, the desktop's files, window
  actions, copy and paste, volume, lock, switch user, log out, restart and
  shut down. On the right: update notice, network (Wi-Fi name and signal,
  Wired or Offline), volume (click for a slider), battery and clock; each
  part can be clicked.
- **Desktop**: a wallpaper (Settings › Wallpaper: 15 patterns, your own
  characters, two colours, or a picture dithered into half-block pixels),
  the weather and news tiles, and **icons**: the programs chosen in
  Settings › Desktop icons and every file and folder in `~/Desktop`.
  Double-click opens (files with the program for their kind, `kb-open`); the
  right mouse button offers "Open with" and "Move to the trash".
- **Copy and paste**: drag over text to copy it (with Shift where the program
  uses the mouse itself); the middle button or F11 pastes into the window in
  front, as bracketed paste where the program supports it.
- **Notes** pop up in the lower right corner: download finished, USB stick
  plugged in or removed, network changed, battery low, update available.
  Any program can show one with `kb-notify TITLE TEXT`.
- **Screen saver and lock**: the saver covers every window after the idle
  time from Settings; the lock screen (`py/lock.py`) checks the password
  with PAM's `unix_chkpwd`, so it needs no root.

Programs talk to Kilobyte Desktop over a private socket (`KB_DESK_SOCK`,
`py/deskrun.py`): open a window for a program, show a note, put text on the
clipboard, or borrow the whole screen.

**Video in Kilobyte Desktop**: a window is a pseudo terminal, so it cannot
switch the console to a pixel font. For the block modes `kb-play` therefore
borrows the whole screen: the windows step aside, the video plays exactly as
without windows, and they return when it ends. The Text picture mode and
sound play inside the window. So does the real picture, on a computer's own
screen: `py/fbwin.py` plays it with mpv's library (libmpv's software
renderer) and writes the pixels into the framebuffer (`/dev/fb0`) exactly
where the window is. It asks Kilobyte Desktop ten times a second where its
window is (`KB_WIN`, the `where` request), draws nothing while another
window, a menu or a note is over it, and leaves the mouse pointer's cells
alone. Elsewhere (SSH, a terminal emulator) the real picture still borrows
the whole screen.

**Graphical programs in a window** (`kb-xwin`, More programs › Open program
in X, and Wine with windows): the program runs in Xvfb, an X server that
draws into memory, with matchbox as its window manager. `py/xwin.py` takes
the picture with ffmpeg (x11grab) and shows it the same way as the real
picture of a video, or as coloured half blocks where that cannot be done; the
mouse and the keys go on to X with xdotool. F9 has its menu (real pixels or
blocks, zoom, keys such as Alt+F4, close). Programs installed with APT that
have a menu entry (`/usr/share/applications`) are listed under More programs
(`py/aptapps.py`); graphical ones open this way.

**Files**: the file manager (mc) opens files with Kilobyte's programs
(`~/.config/mc/mc.ext.ini`, set up on the first start): documents in the
editor, tables in the spreadsheet, pictures in the block viewer (`kb-view`,
also F3), music in the Music Player, PDF as text. Its F2 menu has "Open
with", "Move to the trash", "Put on the desktop" and "Print".

**Several people**: Settings › Users adds and removes users. "Switch user"
shows another console (a login prompt, or a session that is already there)
while your programs keep running.

**Remote Kilobyte and Citrix**: Settings › Remote login switches the SSH
server on (it is off, and has no host keys, until then); Internet › Remote
Kilobyte on another computer then runs that Kilobyte in a window. Citrix
Workspace is proprietary and may not be redistributed, so Kilobyte cannot
include it: Internet › Company desktops installs the Debian package you
download from Citrix (amd64, arm64, armhf) and runs it, and `.ica` files, on
the graphics screen that Windows programs use (`kb-x`).

**Undoing an update**: Kilobyte Update keeps the previous Kilobyte in
`/var/lib/kilobyte/previous`. Settings › Kilobyte Update can go back to it,
and installed PCs get a boot menu entry "Kilobyte: undo the last update"
(`/etc/grub.d/11_kilobyte_undo`, `kilobyte-undo.service`) for the day an
update leaves Kilobyte unusable.

**Office files**: `kb-office` turns Word and Writer documents (DOCX, ODT) into
plain text for the Editor. Headings become `#`, lists `-` and table rows
`| a | b |`. On saving, the text goes back into the document and its styles,
headers and page layout are kept. Excel and Calc sheets (XLSX, ODS) open in
sc-im with values, text and formulas (SUM, AVERAGE, IF... are translated),
and are written back. Bold, italics, pictures and cell colours are not kept.
The old version is kept as `FILE~`. It uses only Python's standard library.

**The web browser** is ELinks, rebuilt for Kilobyte with JavaScript (MuJS)
and real CSS (NetSurf's libcss and libdom, compiled from source because
Debian does not package them): `image/debs/elinks`. It runs the scripts of
ordinary pages; large web applications are beyond it.

**Mouse**: a click on a menu item highlights it, a click on the highlighted
item (so a double-click) runs it. That is a small patch to `dialog`
(`image/debs/dialog`), rebuilt as a Debian package for each architecture.

**Paint** draws with half blocks: every character cell is two square
pixels in 16 colours. It has pencil, line, box, ellipse, fill, eraser and
colour picker, undo and mouse support. It saves PNG, exports ANSI art (`.ans`)
and imports any picture.

**Video and pictures as coloured blocks.** The video player switches the
console to one of Kilobyte's pixel fonts while a film plays. These fonts are
generated by `tools/make-fonts.py` with 1×2, 2×4 or 4×8 pixels per character.
libcaca (through mpv) draws each cell with a foreground colour, a background
colour and a character from the ramp ` .:;t%SX@8`, and in these fonts each
ramp character is an ordered-dither pattern with exactly that much ink. With
the 1×2 font on a 1280×800 screen the picture is 1280×400 cells, made of
single pixels. "Real picture" plays through DRM straight onto the screen,
still without any graphical desktop.

**Screen saver**: Starfield, bouncing lines or flying floppies, in the 2×4
pixel font, after a few idle minutes in the Program Manager.

**Start-up**: a BIOS-style power-on screen with the real processor, memory
test, drives, network and sound, then the POST beep. Kilobyte plays its own
8-bit start-up and shut-down tunes, generated by `tools/make-sounds.py`.
Each can be switched off.

**Desktop tiles**: on screens at least 132 characters wide, the weather
(wttr.in) and news headlines (any RSS feed) appear beside the Program
Manager.

**Wi-Fi is on by default.** At boot `kilobyte-wifi.service` unblocks the
radios and starts `wpa_supplicant` on every wireless adapter;
`systemd-networkd` gets addresses over DHCP for cable and Wi-Fi. Settings ›
Wi-Fi scans, connects and forgets networks. The **hotspot** turns the Wi-Fi
adapter into an access point that shares the computer's other connection
(`hostapd` plus networkd's DHCP server and masquerading). **Bluetooth**
pairs keyboards, mice, headphones and speakers; sound goes to headphones
through BlueALSA.

**Printing** is driverless (IPP Everywhere, AirPrint, IPP over USB): CUPS
finds printers on the network and on USB.

**USB sticks** open, safely remove and format (FAT32 or exFAT) without a
password, but only removable drives. **Backup** copies documents, pictures,
music, index cards and settings to a stick as a `.tar.gz`, and restores them.

**YouTube** changes often, so the image ships the current `yt-dlp` release
from GitHub rather than Debian's. The downloader can update itself. QuickJS
runs YouTube's JavaScript challenges.

**Windows programs** (Accessories › Windows programs): Wine runs many
Windows programs without Windows. On the 64-bit PC image it is Debian's Wine
with 32-bit support (i386 multiarch), so both 64- and 32-bit programs run; on
the 32-bit PC image, 32-bit programs. On the Raspberry Pi, Wine for PCs (the
newest stable build from WineHQ, in `/opt/wine`) runs through **box64**
(64-bit image, from Debian: 64-bit Windows programs) or **box86** (32-bit
image, built from source by the image build: 32-bit Windows programs), which
translate x86 code to ARM while it runs. Expect it to be slow on a Pi, and
not every program works. With windows, graphical programs open in a window
of their own, in a Windows desktop (`kb-xwin`, see above). Without windows
they open full screen in a Windows desktop in an X server of their own
(`kb-x`, started only for them), and you are back in Kilobyte when they
close; Ctrl+Alt+Backspace leaves at once.
Text-mode programs can run right in the terminal.

**Start-up**: the Kilobyte logo is on screen from the boot menu on. GRUB shows
a graphical Kilobyte menu (text if the screen can't), and from the initramfs
on the logo stays at the top of the console while every kernel and systemd
message scrolls below it (a scroll region; `/usr/lib/kilobyte/bootlogo`).
The boot is verbose by default; the live medium's "quiet start" entry is the
old silent boot.

**Optical drives**: `cdrom`, `sr_mod`, `usb_storage`, `uas`, `isofs` and
`udf` load at boot. Users are in the `cdrom` group, and `/media/cdrom` can be
mounted without root. Encrypted commercial DVDs need `libdvdcss`, which
Debian does not ship (see Help › DVDs).

**Battery**: on laptops the top line shows the charge (`Battery 87%`, `+`
while charging), and Kilobyte warns once below 10%. Accessories › Battery
shows the charge, the capacity (how much of its design capacity the battery
still holds), time left and charge cycles.

**Ctrl-C never drops you into a shell.** In a program it closes the program
and returns to the Program Manager. mcedit, mc, sc-im, calcurse and a few
games read the keyboard raw and would ignore Ctrl-C, so they run under
`kb-guard`, a small pty relay written against `perl-base`. It types the
program's own quit key on the first Ctrl-C (mcedit then offers to save) and
ends the program on the second. In a menu Ctrl-C goes back. In the Program
Manager it opens the Shut Down dialog. Ctrl-Z is disabled. In the Terminal,
Ctrl-C keeps its usual meaning.

**Font**: the console uses Kilobyte's VGA font (`tools/make-console-font.py`).
It is Debian's IBM VGA font with every DOS graphics character and the Western
European letters combined.

**Mouse**: `gpm` provides a block pointer on the text console. Programs that
run under `kb-guard` are on a pseudo terminal and get no mouse there.

## Megabyte

Megabyte is Kilobyte with a desktop of real pixels: its own window system,
written in Rust without other libraries (`megabyte/`), with a pixel font of its
own.

- **It runs on an X server** that it starts on the console somebody logged in on
  (`megabyte/src/xserver.rs`), and looks after the windows there
  (`wm.rs`, `guest.rs`, `guests.rs`): Browser, LibreOffice, Wine and all other X programs have
  windows like the desktop's own, and draw into the screen themselves. The desktop's picture is one
  window; each program's lies in it, with holes where the desktop shows something above it.
- **Without an X server** (none is installed, it does not start, the desktop had to be started again,
  or it is switched off in Settings, X server) it draws on the framebuffer or through the
  graphics driver (KMS). Each X program then runs in an X server that draws into memory (Xvfb), and
  the desktop shows its picture (`xapp.rs`).
- **On another desktop** `megabyte --x` is a window (F11 fills the screen; `--x 1280x800`, `--x full`),
  and for login managers there is `/usr/share/xsessions/megabyte.desktop`.
- **The noX edition** (`./build.sh --nox`): always without an X server, on the computer's own screen. X programs open in its windows all the same. On an installed system, Settings, X server (`kb-session x on|off`) switches between the two; the update channel (normal, test) is independent of it.
- **Glass** (`megabyte/src/glass.rs`, off unless switched on in Settings): the dock, menus and, if wanted, windows let through what is behind them. How clear, how thick (light and bent edges) and how frosted is adjustable; behind text it is less clear by itself where that is needed to read it.
- **Wireless screens** (`megabyte/src/cast.rs`, `py/cast.py`): Miracast in both directions, over Wi-Fi Direct (wpa_supplicant, systemd-networkd) or the network (port 7250). The picture is H.264 from ffmpeg, sound AAC through `snd-aloop`. `tests/cast` has a sender and a receiver talk to each other, also with pretended Wi-Fi adapters.
- **The icons of installed programs** (`megabyte/src/appicon.rs`): PNG, XPM and SVG (`vector.rs`) from
  the icon folders, and what an X window says about its icon.
- **Programs with windows of their own:** Files, Editor, Spreadsheet (CSV, SC,
  XLSX, ODS), Web, Email, Chat, Messenger, Music, Pictures, Pixel Paint,
  Calculator, Clock, Calendar (calcurse's appointments), Character Map, Sound,
  Fan Control, Find, Typing Tutor, System Monitor, and the games.
- **Everything else** that asks questions in Kilobyte (Settings, Notes, Backup,
  Podcasts, the Store...) does it with real forms: `kb_dialog` hands dialog's
  boxes to the desktop (`megabyte --dialog`). What is text by nature stays in a
  terminal window: the Terminal, BBSes, text adventures.
- **Browser** is Chromium in a window of the desktop, for the whole web, with a profile of its own
  (bookmarks from Firefox, which it was before, come along).
- **Web** is small and quick: text, links, pictures and forms, without scripts
  or styles; the Browser is in its menu for pages that need more. **Email** uses the account of
  the email setup; accounts that sign in with a web browser (Outlook) open in
  Alpine.
- **Looks** (also in Settings): colours, any accent colour, wallpaper, the dock
  at any side of the screen, how round corners are, the pointer's size.
- **Keys:** Super or F12 the programs, Alt+Tab windows, Super+arrows a side of
  the screen, Super+1 to 4 workspaces, Super+L the lock screen, Super+Q close.

- **For people who are new**: a first look around at the first login, Help that
  answers "How do I…?" and opens the right program (F1), a start page and a
  search in Programs that also finds settings, files, answers and works out
  sums, Get Programs (more than 170 graphical programs from Debian, `usr/share/kilobyte/shop.tsv`),
  notes with buttons ("Put back" after throwing something away), sticky notes,
  night light, tips, and an animal on the desktop, if you like (`megabyte/src/easy.rs`). To Do, Journal,
  Converter, World Clock, Flashcards, Piano, Recorder, Breathe, the Trash
  (`more.rs`) and games (`play.rs`).
- **News, podcasts and the weather** in windows of their own: News (`news.rs`,
  `py/news.py`) shows whole articles from the sites, blogs and channels you follow, not
  only their first lines; Podcasts (`podcasts.rs`, `py/podcasts.py`) finds and follows
  podcasts, plays them while they come from the Internet or keeps them, and remembers
  where you stopped; Weather (`forecast.rs`, `py/weather.py`) has the next hours, eight
  days and as many places as you like. The weather data is by
  [Open-Meteo](https://open-meteo.com) (CC BY 4.0).
- **Remote Computer** (`remote.rs`, `py/rdp.py`): Windows, or Linux with xrdp, in a
  window, with sound, copy and paste and a folder to exchange files, through
  [FreeRDP](https://www.freerdp.com); Kilobyte and other computers with SSH in a
  terminal. Passwords are not saved, and a computer whose certificate changed is not
  given one without asking.
- **Other desktops** (`kb-session`, Settings > Other desktops): Xfce, KDE Plasma, GNOME
  and whatever else was installed with APT, once or always after the login. "Back to
  Megabyte" is in their menus, and one that does not start gives way to Megabyte.
- **A desktop pet** (`megabyte/src/pets.rs`): a cat, a dog, a penguin, a rabbit, a
  fox, a duck, a hedgehog or a turtle, each with its own coats and sayings. It
  has a name, a temperament and friends; it likes to be stroked, fed and played with. It puts up
  ladders to climb onto windows and into the dock, rides along when a window is moved
  and falls when it is closed. Their voices are synthesized each time anew, folds, breath
  and mouth (`megabyte/src/voice.rs`); there are no recordings.
- **Rewind** (`rewind.rs`): Documents, Desktop and Pictures as they were an hour, a
  day or a month ago. Versions are kept by themselves, once an hour in which something
  changed; the days of the encrypted Backup can be looked at, too.
- **Living valley** (`living.rs`): a wallpaper that follows the time of day, the season,
  the moon and the weather outside. Snow lies down on the windows.
- **Pet visits** (`visit.rs`, off at first): a pet walks to another Megabyte computer in the
  same network, with a few words and a file. UDP port 47475 finds them; nothing
  leaves the network.
- **From My Phone** (`phone.rs`, `qr.rs`): photos and files from a phone and to it, over a
  small web page that exists only while the window is open, behind a QR code.
- **Build a Game** (`maker.rs`): draw a hero, place blocks, press Play.
- **See inside** (Super+I, `inside.rs`): which process every window is, its memory, its
  open files and its connections.
- **Your own picture** (`megabyte/src/face.rs`) for the lock screen and Programs:
  ready-made, drawn on a grid, or cut from a photo (also saved as `~/.face`).
- **Settings** has pages of its own (`megabyte/src/tune.rs`: mouse, messages, clock, night
  light, dock, typing, brightness, start afresh); what is only about the text-mode desktop
  (colour theme, console font, character pointer, block pictures) is not there.
  The programs' questions become pages with cards (`megabyte/src/page.rs`).
- **Wallpapers** in large pixels or in the screen's full resolution
  (`megabyte/src/fine.rs`), and **screen savers** in 3D: floppies, flash drives,
  hard drives, SSDs and discs fly by, a flight through a city, and more. They
  are drawn by the processor alone (`megabyte/src/three.rs`).
- **Boot animation** (`megabyte --splash`, from the initramfs until the desktop is
  there); Settings > Start-up and login, or `kilobyte.boot=text` on the kernel's
  command line, brings the start-up messages back
  (`/usr/lib/kilobyte/boot-style`).

There is an experimental version for [Macs with M1 and M2 chips](docs/apple-silicon.md),
not yet tried on a real Mac.

Build it with `./build.sh --megabyte`. Where it cannot run (no graphics driver),
Kilobyte's text-mode windows start instead. After a crash it starts again by
itself, unless that happens three times within a minute. `megabyte --script FILE` runs it
without a screen, for tests; `cargo test` in `megabyte/` has the others.

## Downloads and builds

| Image | For | Build |
|---|---|---|
| `kilobyte-1.5-amd64.iso` | 64-bit PCs (BIOS, UEFI, and 32-bit EFI such as early Intel Macs) | `./build.sh` |
| `kilobyte-1.5-amd64-usb.img` | USB stick for UEFI PCs and Intel Macs | `./build.sh` |
| `kilobyte-1.5-amd64-mac-usb.img`, `kilobyte-1.5-amd64-mac.iso` | The Mac version, for Intel Macs (2006-2015): Broadcom's Wi-Fi driver, F1-F12 as F-keys, fan control, and boot entries for Macs whose graphics stay on the boot menu's picture (see below) | `./build.sh --mac` |
| `megabyte-1.5-amd64-drivers.iso`, `megabyte-1.5-amd64-drivers-usb.img` | 64-bit PCs with a graphics card that wants more: NVIDIA's own driver, firmware for AMD, Intel and NVIDIA, 3D for Windows games (see below) | `./build.sh --megabyte --drivers` |
| `kilobyte-1.5-i386.iso` | 32-bit PCs, from the Pentium 4 era on (BIOS and 32-bit UEFI); Debian 13 with Debian 12's kernel | `./build.sh --arch i386` |
| `kilobyte-1.5-i386-cd.iso` | The same for a 650 MB CD (PCs and laptops that only start from CDs): DOSBox for DOS programs instead of Wine; starts without windows | `./build.sh --arch i386 --cd` |
| `kilobyte-1.5-raspberrypi-arm64.img.xz` | Raspberry Pi 3, 4, 400, 5, 500, Zero 2 W (with Raspberry Pi's own kernel) | `./build.sh --arch arm64` |
| `kilobyte-1.5-raspberrypi-armhf.img.xz` | Raspberry Pi 2, 3 (32-bit) | `./build.sh --arch armhf` |
| `kilobyte-1.5-raspberrypi-armel.img.xz` | Raspberry Pi 1, Zero, Zero W (ARMv6); no Windows programs, and it starts without windows | `./build.sh --arch armel` |

`./build.sh --arch all` builds all five (the PC builds also write a
`-usb.img`).

**On GitHub instead** (`.github/workflows/images.yml`): pushing a tag builds
its images on GitHub's runners, one job per version side by side, and puts
them with `.sha256` checksums on the tag's release (a draft if there is none
yet): `v1.6` the PC, CD and Raspberry Pi images, `mac-v1.6` the Mac version,
`kilobyteink-v1.6` KilobytEink. Actions › Images › Run workflow builds any
versions by hand (kept as the run's artifacts for a week, or on a release
you name). Nothing is cached there, so each job takes about as long as a
first build, and your own disk stays free.

**The Mac version** (`./build.sh --mac`): most Intel Macs from 2006 to 2015
have Broadcom Wi-Fi (BCM4321, 4322, 4331, 4360...), which only Broadcom's
own driver handles well. The Mac version has it: `wl`, from Debian's
non-free section (Broadcom's licence), built for the kernel with DKMS; the
kernel headers and compiler stay, so that kernel updates build it again.
The kernel's drivers it would clash with (b43, ssb, bcma, brcmsmac) are left
out; Atheros Wi-Fi (ath9k) and the newer Broadcom chips (brcmfmac) work as
in the other images. Apple keyboards' F1-F12 are F-keys (`hid_apple
fnmode=2`; Fn gives brightness and volume), `mbpfan` runs the fans by
temperature, and the boot menu keeps GRUB's screen for Linux
(`gfxpayload=keep`: old Mac firmware gives Linux no screen of its own) and
has two more entries for Macs whose graphics do not take over: "graphics
driver off" (`nouveau.modeset=0 radeon.modeset=0`) and "firmware screen
only" (`nomodeset`). Installing keeps the options the Mac was started with.
Start a Mac from the stick by holding Option (⌥) at the chime and choosing
"EFI Boot".

**The drivers version** (`./build.sh --drivers`, also with `--megabyte` or
`--nox`; 64-bit PCs) has `image/packages-drivers.txt` as well, about 450 MB:
the firmware that the kernel's drivers for AMD, Intel and NVIDIA cards ask
for (the other images leave it out: AMD cards from the HD 2000 on then have
only the plain picture of the start), OpenGL and Vulkan for 64-bit and
32-bit programs, decoding of videos on the card, and NVIDIA's own driver 550
from Debian's non-free section (NVIDIA's licence), built for the kernel with
DKMS. `kb-graphics` (`kilobyte-graphics.service`) decides at every start,
before the first graphics driver is loaded: NVIDIA's own driver if it knows
the card (GTX 750 of 2014 to RTX 40), otherwise the free one, nouveau; and
nouveau, too, if NVIDIA's does not start. Settings, Graphics shows the cards
and their drivers and has the choice; `kilobyte.graphics=free` on the
kernel's command line (an entry of the boot menu) does without NVIDIA's.
`tests/graphics/` tests the choice with made-up cards and with Debian's
packages, and `tools/boot-pictures.sh` starts the image with several emulated ones.
Not in it: older drivers of NVIDIA (Debian 13 has none; nouveau is for
those cards) and a driver for the RTX 50 series.

The long part of a build, installing Debian and some 1,500 packages in an
emulated container, is **cached**: the base system of each architecture is
kept in its Docker volume and reused until the package lists or the patched
packages change (or it is two weeks old). A rebuild after changing only
Kilobyte's own files copies the base, adds the files and runs
`image/customize.sh`: minutes instead of most of an hour. Downloaded
packages and the compiler cache of the patched packages (ccache) are kept
too. `--fresh` rebuilds the base, `--fast` compresses quickly for test
images.

You need Docker. Debian is installed in a container of the target
architecture (emulated when your computer has a different one); compression
runs natively. `--lite` leaves out the large
Wi-Fi firmware (about 70 MB).

The 64-bit image boots from 64-bit UEFI and falls back to 32-bit EFI GRUB
(`BOOTIA32.EFI`) on machines whose firmware is 32-bit although the processor
is 64-bit (old EFI 1.x PCs, the first Intel Macs); Setup installs both, at
the removable-media paths that every firmware looks at.

**Intel Macs** (and UEFI PCs that don't list the ISO stick in their boot
menu): write `kilobyte-1.5-amd64-usb.img` to the stick instead (`dd`, Etcher),
hold ⌥ Option at the chime and choose **EFI Boot**. It is a plain stick: one
FAT32 EFI partition with GRUB, the kernel and the live system, listed in both
a GPT and a hybrid MBR, which is what Apple's firmware looks for. The hybrid
ISO carries a blessed HFS+ volume too, so macOS shows it under Startup Disk,
but the firmware of Macs from around 2008 does not start it from a USB stick.
The USB image is UEFI only; BIOS PCs use the ISO.

The PC images are hybrid ISOs. Burn one to a DVD or write it to a USB stick
(`dd`, Etcher, Rufus in DD mode). Secure Boot must be off. The 32-bit image is
Debian 13 like the others, with the kernel from Debian 12 (6.1 LTS), because
Debian 13 still builds its packages for i386 but no longer a 32-bit PC kernel.

Write the Raspberry Pi images to an SD card with Raspberry Pi Imager
("Use custom") or `xzcat … | dd`. On the first start Kilobyte grows the root
partition to fill the card and asks for keyboard, time zone, computer name
and your account.

## On a normal Debian, Ubuntu or Raspberry Pi OS

The package **kilobyte-transition** adds Kilobyte to a computer that keeps its
own desktop. Kilobyte runs on a text console of its own (tty6); the command
`kb` moves between the two, and each stays as it was while the other shows:

```
kb open             go to Kilobyte (the first time it starts it)
kb close            go back to the desktop (starts it if it is not running)
kb autolaunch on    the computer starts into Kilobyte instead of the desktop
kb autolaunch off   the computer starts into the desktop again
```

Exit › "Back to the desktop" in the Program Manager does the same as
`kb close`. Settings shows only Kilobyte's own settings there (the computer's
own tools look after the network, users and fonts), and updates come with
`apt upgrade` instead of Kilobyte Update. Installing:

```bash
cd /tmp && wget -q https://jgm240.github.io/kilobyte/kilobyte-transition.deb && sudo apt install ./kilobyte-transition.deb
```

The package brings its APT repository along (on GitHub Pages: the entry
`/etc/apt/sources.list.d/kilobyte.sources` and the signing key
`/etc/apt/keyrings/kilobyte-archive-keyring.gpg`), so `sudo apt upgrade`
keeps it up to date. `apt remove` leaves the repository set up (so
`apt install kilobyte-transition` brings it back); `apt purge` removes it too. The packages it
recommends (video, games, the offline encyclopedia...) take a few hundred MB;
for the bare Program Manager add `--no-install-recommends` after `install`.

The website (`site/`, published with `tools/publish-site.sh`) has a
Download page, a Transition page and a Try page that runs the CD version in
the browser with [v86](https://github.com/copy/v86) (`tools/make-web-vm.sh`
prepares that virtual PC).

`tools/make-transition-deb.sh` builds the package (from `transition/` and
`rootfs/`), and `tools/publish-apt-repo.sh` signs and publishes the repository.

## Try it in QEMU

```bash
test/qemu.sh
```

Choose **Install Kilobyte** in the boot menu, or run Setup from the Program
Manager. It installs to the empty test disk. Afterwards boot the result with
`test/qemu.sh --disk`. `--bios` uses a legacy BIOS instead of UEFI.

## Installing

Setup (`kilobyte-install`) is a dialog wizard like the rest. It asks for the
disk, keyboard layout, time zone, computer name, user name, password, and
whether to log in automatically. It then:

1. erases the disk and creates a GPT with a BIOS boot partition, a 512 MB EFI
   partition and an ext4 root, so the disk boots with BIOS or UEFI;
2. copies the live system's pristine root file system onto it;
3. replaces the live user with your account (administrator via `sudo`),
   removes the live-boot tools and installs GRUB for BIOS, UEFI and (on
   64-bit PCs) 32-bit EFI.

The live session's keyboard, font, Wi-Fi networks and theme are carried over.
Automatic login can be changed later in Settings › Login and startup.

## Updates

**Settings › Kilobyte Update** gets new versions of Kilobyte straight from
this repository (`jgm240/kilobyte`, branch `main`; set in
`/usr/share/kilobyte/update.conf`). Every image records the commit it was
built from in `/usr/share/kilobyte/commit`. The update:

1. asks the GitHub API for the newest commit and lists what changed;
2. downloads that commit, checks the shell scripts and the sudoers file;
3. swaps in Kilobyte's own files (`/usr/lib/kilobyte`, `/usr/share/kilobyte`,
   the programs in `/usr/bin` and `/usr/sbin`, Kilobyte's files in `/etc`);
4. installs packages that were added to the package lists since this system
   was built (programs you removed stay removed);
5. restarts the Program Manager.

The owner's settings (keyboard, font, host name, Wi-Fi, accounts, theme) are
never touched. Kilobyte checks once a day in the background and shows
`▲ Update available` in the top line. Debian packages are updated in
Settings › Software. On the live system an update lasts until a restart.

So publishing an update means pushing to `main`.

## Live session

The PC live system logs in as `user` (password `live`) on tty1 and starts the
Program Manager. Ctrl+Alt+F2...F6 give ordinary login consoles. Kilobyte
starts automatically after any login on tty1-tty6; this can be turned off in
Settings › Login and startup.

## Layout

```
build.sh                     host entry point (Docker), --arch amd64|i386|arm64|armhf|armel|all
image/
  build-in-container.sh      mmdebstrap -> squashfs -> grub-mkrescue, or -> Pi SD image
  customize.sh               runs in the chroot: live user or Pi first start, services
  packages.txt               packages on every architecture
  packages-pc.txt            PCs: live-boot, GRUB, laptop sound firmware
  packages-pi.txt            Raspberry Pi: boot firmware, SD card resize
  packages-wifi.txt          Wi-Fi firmware (skipped by --lite)
  grub.cfg                   live medium boot menu
  debs/                      Debian packages rebuilt for Kilobyte (dialog, elinks)
rootfs/                      copied over the Debian root file system
  usr/bin/kilobyte           the Program Manager
  usr/lib/kilobyte/lib.sh    shared dialog helpers, theming, sounds, USB
  usr/lib/kilobyte/apps/     settings, player, pictures, youtube, disc, mail,
                             chat, bbs, paint, mines, solitaire, reversi, saver,
                             usb, backup, print, battery, calculator, clock...
  usr/lib/kilobyte/py/       kbui.py (half-block canvas for the Python programs), tiles.py
  usr/lib/kilobyte/kb-root   the few root actions allowed without a password
  usr/lib/kilobyte/kb-guard  makes Ctrl-C close programs that ignore it
  usr/lib/kilobyte/kb-play   mpv in block, real-picture or audio mode
  usr/lib/kilobyte/kb-update Kilobyte Update from GitHub
  usr/lib/kilobyte/kb-hotspot, kb-tiles, post, wifi-up, resize-root
  usr/sbin/kilobyte-install  the PC installer
  usr/sbin/kilobyte-firstboot  the Raspberry Pi first start
  usr/share/kilobyte/        themes, pixel fonts, sounds, help, start page
  usr/share/consolefonts/    Kilobyte's VGA console font
tools/                       generators for themes, fonts, sounds, console font
test/qemu.sh                 boot the ISO or the installed disk in QEMU
```

On any Debian or Ubuntu machine, Kilobyte also runs without the image: install
the packages from `image/packages.txt`, copy `rootfs/usr` into place and run
`kilobyte`.

## Licence

Copyright (C) 2026 Kilobyte contributors.

Kilobyte is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the details.

This covers Kilobyte's own files (this repository), with two exceptions: the
console fonts (`rootfs/usr/share/consolefonts`, made from Debian's
console-setup fonts in `tools/data`) and the website's font made from them
(`site/fonts`) are under the GPL version 2 or later, and
the patches in `image/debs` are under the licences of the programs they change
(dialog: LGPL 2.1; ELinks: GPL 2). Kilobyte's sounds, themes, wallpapers,
icons and boot logo are its own, made by the scripts in `tools/`.

The images also contain Debian and other programs (Wine, DOSBox, box86, yt-dlp,
Raspberry Pi's kernel and firmware, ...), each under its own licence; on a
running system they are in `/usr/share/doc/*/copyright`.

**Source code.** `/usr/share/doc/kilobyte/SOURCES` in every image says where
the source of each part is, and `source-packages.txt` beside it lists the
exact Debian source package versions (each release also has that list as
`NAME-source-packages.txt`). Debian keeps every version at
[snapshot.debian.org](https://snapshot.debian.org/).

**Names.** Kilobyte is not affiliated with the companies whose services it
can use or whose names appear in its texts (for example YouTube, Wikipedia,
Citrix, Microsoft, Apple, Amazon, Raspberry Pi): their names belong to them and
are used only to say what works with what. Wikipedia articles (CC BY-SA),
the stories of Text adventures (their authors' terms, from the IF Archive) and
everything else fetched from the Internet is downloaded by the user, from its
source, when they ask for it; none of it is part of Kilobyte.
