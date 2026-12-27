# Kilobyte shared helpers. Sourced by every Kilobyte program; never run directly.
#
# Everything on screen is drawn by dialog(1): coloured character cells, line
# drawing and block glyphs, the way classic text-mode programs and raspi-config look.

KB_VERSION="1.5"
KB_SHARE=/usr/share/kilobyte
KB_LIB=/usr/lib/kilobyte
KB_CONF="${XDG_CONFIG_HOME:-$HOME/.config}/kilobyte"
KB_DOCS="$HOME/Documents"
KB_DESKTOP="$HOME/Desktop"      # its files are the icons on the desktop of Kilobyte Desktop

export LANG="${LANG:-C.UTF-8}"
export ESCDELAY=25   # make Esc react at once instead of after a second
export PATH="$PATH:/usr/games:/usr/sbin:/sbin"
# Distinguish every way out of a dialog box.
export DIALOG_OK=0 DIALOG_CANCEL=1 DIALOG_HELP=2 DIALOG_EXTRA=3 \
       DIALOG_ITEM_HELP=4 DIALOG_TIMEOUT=5 DIALOG_ESC=255

[ -d "$KB_CONF" ] || mkdir -p "$KB_CONF" 2>/dev/null

# Ctrl-C must not kill a Kilobyte screen. A handler (rather than ignoring the
# signal) is used so that programs started from here still get Ctrl-C, and
# a dialog box interrupted by it simply returns, like Cancel.
trap : INT QUIT

kb_is_live() { [ -d /run/live/medium ]; }

# --- theme ----------------------------------------------------------------

# Themes that were renamed in Kilobyte 1.5: the old name in, the new one out.
kb_theme_alias() {
    case $1 in
        norton) KB_T=panels ;;   windows) KB_T=cyan ;;  c64) KB_T=lightblue ;;
        amiga)  KB_T=orange ;;   mac)     KB_T=mono ;;  hotdog) KB_T=mustard ;;
        *)      KB_T=$1 ;;
    esac
}

# The theme in use: its name in KB_T and its folder in KB_TD. Themes made in
# the theme editor are called my-NAME and are kept in $KB_CONF/themes.
kb_theme_find() {
    local t="${KB_THEME:-}"
    # (none was ever chosen: that is no error, Setup runs with set -e)
    [ -n "$t" ] || { read -r t < "$KB_CONF/theme"; } 2>/dev/null || true
    kb_theme_alias "$t"; t=$KB_T
    case $t in
        my-*/* | */*) t="" ;;
        my-*) KB_TD="$KB_CONF/themes/$t"; [ -f "$KB_TD/dialogrc" ] || t="" ;;
        *)    KB_TD="$KB_SHARE/themes/$t"; [ -n "$t" ] && [ -d "$KB_TD" ] || t="" ;;
    esac
    [ -n "$t" ] || { t=classic; KB_TD="$KB_SHARE/themes/classic"; }
    KB_T=$t
}

kb_theme_name() {
    kb_theme_find
    echo "$KB_T"
}

# Recolour the Linux console's 16-entry palette from a file of 16 rrggbb
# lines. Other terminals ignore the escape, so this is always safe.
kb_palette() {
    # Only when writing to the console itself: output that is captured
    # (x=$(some-kilobyte-script)) must not contain the colour codes.
    [ "$TERM" = linux ] && [ -t 1 ] || return 0
    if [ -f "$1" ]; then
        local i=0 c
        while read -r c; do
            case $c in [0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]) ;; *) continue ;; esac
            printf '\033]P%X%s' "$i" "$c"
            i=$((i + 1))
        done < "$1"
    else
        printf '\033]R'
    fi
}

kb_load_theme() {
    # (Every Kilobyte script loads this file and so runs this: no programs.)
    kb_theme_find
    local dir=$KB_TD
    export DIALOGRC="$dir/dialogrc"
    MC_SKIN=""
    { read -r MC_SKIN < "$dir/mc-skin"; } 2>/dev/null
    export MC_SKIN="${MC_SKIN:-default}"
    kb_palette "$dir/palette"
}

# --- dialog wrappers ------------------------------------------------------

# Top line of the screen, like a menu bar: product, user, date and time.
# The network in a few words: "Wi-Fi NAME ■■■·", "Wired" or "Offline".
kb_network() {
    local dev="" d dest rest ssid level bars
    # The interface of the default route (IPv4), read without running a program.
    while read -r d dest rest; do
        [ "$dest" = 00000000 ] && { dev=$d; break; }
    done 2>/dev/null < /proc/net/route
    if [ -z "$dev" ]; then
        echo "Offline"
        return 1
    fi
    if [ -d "/sys/class/net/$dev/wireless" ]; then
        ssid=$(wpa_cli -i "$dev" status 2>/dev/null | sed -n 's/^ssid=//p' | cut -c1-20)
        level=""
        while read -r d rest; do
            [ "$d" = "$dev:" ] || continue
            read -r _ _ level _ <<< "$rest"
            level=${level%.}
        done 2>/dev/null < /proc/net/wireless
        bars=""
        if [ -n "$level" ] && [ "$level" -lt 0 ]; then
            if   [ "$level" -ge -55 ]; then bars=" ■■■■"
            elif [ "$level" -ge -67 ]; then bars=" ■■■·"
            elif [ "$level" -ge -75 ]; then bars=" ■■··"
            else                            bars=" ■···"
            fi
        fi
        echo "Wi-Fi ${ssid:-connected}$bars"
    else
        echo "Wired"
    fi
}

# The mixer control that sets the loudness, if there is a sound card.
kb_mixer() {
    local c
    for c in Master PCM Speaker Headphone; do
        amixer -M sget "$c" >/dev/null 2>&1 && { echo "$c"; return 0; }
    done
    # (wireless headphones: their only control has their name)
    c=$(amixer scontents 2>/dev/null | awk -F"'" '/^Simple mixer control/ { n = $2 } /Playback.*%/ { print n; exit }')
    [ -n "$c" ] && echo "$c"
}

# kb_volume [get | set PERCENT | up | down | mute]: "get" prints 0-100 or "mute".
kb_volume() {
    local c
    c=$(kb_mixer) || return 1
    case ${1:-get} in
        get)  amixer -M sget "$c" 2>/dev/null | awk -F'[][]' '/%/ { v = $2; sub("%", "", v); print ($0 ~ /\[off\]/) ? "mute" : v; exit }' ;;
        set)  amixer -q -M sset "$c" "${2:-50}%" unmute 2>/dev/null || amixer -q -M sset "$c" "${2:-50}%" ;;
        up)   amixer -q -M sset "$c" 5%+ unmute 2>/dev/null || amixer -q -M sset "$c" 5%+ ;;
        down) amixer -q -M sset "$c" 5%- ;;
        mute) amixer -q -M sset "$c" toggle ;;
    esac
}

# --- where the sound goes: this computer, or wireless headphones ------------
# Usually BlueALSA carries the sound to them, and ~/.asoundrc sends programs
# there. Where PipeWire plays the sound (Macs with Apple's chips: it protects
# their speakers), PipeWire does all of that itself.

kb_pipewire() { [ -S "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pipewire-0" ] && command -v wpctl >/dev/null; }

# PipeWire's name (a number) for the headphones MAC, or for the best way to
# play on this computer ("local").
kb_sink() {
    pw-dump 2>/dev/null | python3 -c '
import json, sys
want, best = sys.argv[1].upper(), None
for o in json.load(sys.stdin):
    p = (o.get("info") or {}).get("props") or {}
    if p.get("media.class") != "Audio/Sink":
        continue
    mac = str(p.get("api.bluez5.address", "")).upper()
    if mac == want or want == "LOCAL" and not mac:
        n = int(p.get("priority.session") or 0)
        if best is None or n > best[0]:
            best = n, o["id"]
if best is None:
    sys.exit(1)
print(best[1])' "$1"
}

# The ~/.asoundrc that is ours (somebody may have written one).
kb_asoundrc() { grep -qs '^pcm.!default bluealsa' "$HOME/${1:-.asoundrc}"; }

# kb_sound_to MAC|local: from now on sound plays there.
kb_sound_to() {
    local id i
    if kb_pipewire; then
        ! kb_asoundrc || rm -f "$HOME/.asoundrc"
        # (just connected, it takes a moment until they can play)
        for ((i = 0; i < 40; i++)); do
            id=$(kb_sink "$1") && wpctl set-default "$id" && return 0
            sleep 0.25
        done
        return 1
    fi
    rm -f "$HOME/.asoundrc.away"
    if [ "$1" = local ]; then
        ! kb_asoundrc || rm -f "$HOME/.asoundrc"
        return 0
    fi
    [ ! -e "$HOME/.asoundrc" ] || kb_asoundrc || mv "$HOME/.asoundrc" "$HOME/.asoundrc.before"
    printf 'defaults.bluealsa.device "%s"\ndefaults.bluealsa.profile "a2dp"\npcm.!default bluealsa\nctl.!default bluealsa\n' "$1" > "$HOME/.asoundrc"
    for ((i = 0; i < 40; i++)); do
        kb_mixer >/dev/null && return 0
        sleep 0.25
    done
    rm -f "$HOME/.asoundrc"
    return 1
}

# Headphones that were switched off must not take the sound with them, and get
# it again when they are back (BlueALSA; PipeWire knows by itself).
kb_sound_follow() {
    local f mac there
    # (PipeWire follows them itself; a BlueALSA setting from before would send
    # all sound to nowhere)
    if kb_pipewire; then
        for f in .asoundrc .asoundrc.away; do
            ! kb_asoundrc $f || rm -f "$HOME/$f"
        done
        return 0
    fi
    for f in .asoundrc .asoundrc.away; do
        kb_asoundrc $f || continue
        mac=$(sed -n 's/^defaults.bluealsa.device "\(.*\)"/\1/p' "$HOME/$f")
        bluetoothctl info "$mac" 2>/dev/null | grep -q 'Connected: yes' && there=1 || there=
        case $f$there in
            .asoundrc)       mv "$HOME/.asoundrc" "$HOME/.asoundrc.away" ;;
            .asoundrc.away1) [ -e "$HOME/.asoundrc" ] || mv "$HOME/.asoundrc.away" "$HOME/.asoundrc" ;;
        esac
        return 0
    done
}

# For the menu bar of Kilobyte Desktop, five lines: network, battery,
# "update" when a newer Kilobyte is known, volume, USB sticks (a;b;c).
kb_status() {
    local net bat vol usb
    net=$(kb_network)
    bat=$(kb_battery)
    kb_sound_follow
    vol=$(kb_volume get 2>/dev/null)
    usb=$(kb_usb_list 2>/dev/null | awk -F'|' '{ l = substr($2, 1, 12); gsub(/ +$/, "", l); print l }' | paste -sd';' -)
    printf '%s\n%s\n%s\n%s\n%s\n' "$net" "$bat" "$(kb_update_available && echo update)" "$vol" "$usb"
}

kb_backtitle() {
    # (Every dialog shows this line: only shell built-ins here, no programs.)
    local where="${USER:-$(id -un)}@${HOSTNAME:-$(hostname 2>/dev/null)}" note="" bat now
    kb_is_live && where="$where (live)"
    # In Kilobyte Desktop the menu bar above already shows the rest.
    if [ -n "${KILOBYTE_DESK:-}" ]; then
        printf ' ■ Kilobyte %s  │  %s' "$KB_VERSION" "$where"
        return
    fi
    note+="  │  $(kb_network)"
    # Parental controls: the computer time left today.
    local left=""
    { read -r left _ < "/run/kilobyte-parental/${USER:-x}"; } 2>/dev/null
    case $left in
        "" | unlimited) ;;
        0) note+="  │  Time is up" ;;
        *) note+="  │  Time left: $left min" ;;
    esac
    bat=$(kb_battery) && note+="  │  Battery $bat"
    kb_update_available && note+="  │  ▲ Update available"
    printf -v now '%(%a %d %b  %H:%M)T' -1
    printf ' ■ Kilobyte %s  │  %s  │  %s%s' "$KB_VERSION" "$where" "$now" "$note"
}

# --- battery --------------------------------------------------------------

KB_POWER=${KB_POWER:-/sys/class/power_supply}

# Which Kilobyte this is: "" (a PC or Raspberry Pi image), "cd" (the 32-bit
# CD version), "kindle" (KilobytEink, in a chroot on a Kindle) or
# "transition" (the kilobyte-transition package on a normal Debian, Ubuntu or
# Raspberry Pi OS, next to its own desktop; see /usr/bin/kb) or "wsl"
# (Kilobyte for Windows, a WSL system started by kb.exe) or "megabyte".
KB_VARIANT=""
{ read -r KB_VARIANT < /etc/kilobyte/variant; } 2>/dev/null

kb_psu() { cat "$1/$2" 2>/dev/null; }  # kb_psu DEVICE ATTRIBUTE

# "87%" or "87%+" (charging) for the first battery; nothing without one.
kb_battery() {
    local b type present capacity status
    for b in "$KB_POWER"/*; do
        type="" present="" capacity="" status=""
        { read -r type < "$b/type"; read -r present < "$b/present"
          read -r capacity < "$b/capacity"; read -r status < "$b/status"; } 2>/dev/null
        [ "$type" = Battery ] && [ "$present" != 0 ] && [ -n "$capacity" ] || continue
        [ "$status" = Charging ] && status=+ || status=""
        printf '%s%%%s' "$capacity" "$status"
        return 0
    done
    return 1
}

# --- sounds ---------------------------------------------------------------

# kb_sound NAME [wait]: play one of Kilobyte's sounds unless switched off.
kb_sound() {
    [ -e /etc/kilobyte/sounds-off ] || [ -e "$KB_CONF/sounds-off" ] && return 0
    local f="$KB_SHARE/sounds/$1.wav"
    [ -r "$f" ] || return 0
    if [ "${2:-}" = wait ]; then
        timeout 4 aplay -q "$f" >/dev/null 2>&1
    else
        (aplay -q "$f" >/dev/null 2>&1 &)
    fi
}

# --- USB sticks -------------------------------------------------------------

# Removable drives, one "PARTITION|description" line each.
kb_usb_list() {
    local live NAME TYPE TRAN RM SIZE MODEL PKNAME LABEL FSTYPE MOUNTPOINT disk
    live=$(lsblk -no PKNAME "$(findmnt -no SOURCE /run/live/medium 2>/dev/null)" 2>/dev/null | head -n 1)
    while read -r line; do
        eval "$line"
        [ -n "$FSTYPE" ] || continue
        [ "$TYPE" = part ] && disk=$PKNAME || disk=${NAME#/dev/}
        disk=${disk#/dev/}
        [ "$disk" = "$live" ] && continue
        case $disk in sr* | loop* | zram*) continue ;; esac
        [ "$(cat "/sys/block/$disk/removable" 2>/dev/null)" = 1 ] ||
            [ "$(lsblk -dno TRAN "/dev/$disk" 2>/dev/null)" = usb ] || continue
        printf '%s|%-12s %6s  %-6s %s%s
' "$NAME" "${LABEL:-no name}" "$SIZE" "$FSTYPE"             "$(lsblk -dno MODEL "/dev/$disk" | xargs)" "${MOUNTPOINT:+  (open)}"
    done < <(lsblk -Ppno NAME,TYPE,TRAN,RM,SIZE,MODEL,PKNAME,LABEL,FSTYPE,MOUNTPOINT 2>/dev/null)
}

# Mount a stick (if needed) and print where it is.
kb_usb_mount() {
    local mnt
    mnt=$(findmnt -no TARGET "$1" 2>/dev/null | head -n 1)
    [ -n "$mnt" ] || mnt=$(sudo -n "$KB_LIB/kb-root" usb mount "$1" 2>/dev/null) || return 1
    [ -d "$mnt" ] && printf '%s\n' "$mnt"
}

# --- default programs (Settings > Defaults) --------------------------------
# $KB_CONF/defaults has lines KIND=ID; the choices are in defaults.tsv.

# kb_default_id KIND: the chosen program's id ("kilobyte": Kilobyte's own).
kb_default_id() {
    local k v id=kilobyte
    if [ -r "$KB_CONF/defaults" ]; then
        while IFS='=' read -r k v; do
            [ "$k" = "$1" ] && [ -n "$v" ] && id=$v
        done < "$KB_CONF/defaults"
    fi
    printf '%s' "$id"
}

# kb_default KIND: the command line of the chosen program; false when that is
# Kilobyte's own, or the chosen one is not installed (any more).
kb_default() {
    local id k i name cmd pkg
    id=$(kb_default_id "$1")
    [ "$id" = kilobyte ] && return 1
    while IFS='|' read -r k i name cmd pkg; do
        [ "$k" = "$1" ] && [ "$i" = "$id" ] && [ -n "$cmd" ] || continue
        command -v "${cmd%% *}" >/dev/null 2>&1 || return 1
        printf '%s' "$cmd"
        return 0
    done < "$KB_SHARE/defaults.tsv"
    return 1
}

# The editor other programs start (git, crontab, mc's F4, sudoedit ...).
kb_export_editor() {
    local e
    if e=$(kb_default editor); then
        export EDITOR="$e" VISUAL="$e"
    else
        export EDITOR=mcedit VISUAL=mcedit
    fi
}

# --- updates from GitHub --------------------------------------------------

# True when the last check found a newer Kilobyte than the installed one.
kb_update_available() {
    local latest="" installed=""
    { read -r latest < "$KB_CONF/update-latest"; } 2>/dev/null || return 1
    { read -r installed < "$KB_SHARE/commit"; } 2>/dev/null
    [ -n "$latest" ] && [ "$latest" != "$installed" ]
}

# Look for a new version at most once a day, quietly, in the background.
kb_update_check_later() {
    local stamp="$KB_CONF/update-latest"
    [ -n "$(find "$stamp" -mmin -1440 2>/dev/null)" ] && return 0
    (
        read -r _ new < <("$KB_LIB/kb-update" check 2>/dev/null) && echo "$new" > "$stamp"
    ) </dev/null >/dev/null 2>&1 &
    disown 2>/dev/null || true
}

# Run dialog with the common options; the selection is printed on stdout and
# dialog's exit status is returned unchanged.
kb_dialog() {
    # In Megabyte these boxes are real forms in the program's window.
    if [ -n "${KB_MEGABYTE:-}" ] && [ -x /usr/bin/megabyte ]; then
        /usr/bin/megabyte --dialog --colors --cr-wrap "$@" 3>&1 1>&2 2>&3
        return
    fi
    dialog --backtitle "$(kb_backtitle)" --colors --cr-wrap "$@" 3>&1 1>&2 2>&3
}

kb_msg() {   # kb_msg TITLE TEXT [HEIGHT WIDTH]
    kb_dialog --title " $1 " --msgbox "$2" "${3:-10}" "${4:-60}"
}

kb_info() {  # kb_info TEXT: a box that stays while a command runs
    kb_dialog --infobox "$1" 5 $(( ${#1} + 6 > 40 ? ${#1} + 6 : 40 ))
}

kb_yesno() { # kb_yesno TITLE TEXT [HEIGHT WIDTH]
    kb_dialog --title " $1 " --yesno "$2" "${3:-9}" "${4:-60}"
}

kb_input() { # kb_input TITLE TEXT [DEFAULT]
    kb_dialog --title " $1 " --inputbox "$2" 10 60 "$3"
}

kb_password() { # kb_password TITLE TEXT
    kb_dialog --title " $1 " --insecure --passwordbox "$2" 10 60
}

kb_textfile() { # kb_textfile TITLE FILE
    kb_dialog --title " $1 " --exit-label "Close" --textbox "$2" 0 0
}

# kb_own ID [FILE]: in Megabyte, one of its own programs in this window; it
# fails where there is none (then the text-mode program is used).
kb_own() {
    [ -n "${KB_MEGABYTE:-}" ] && [ -n "${KB_WIN:-}" ] && [ -x /usr/bin/megabyte ] || return 1
    /usr/bin/megabyte --native "$@"
    [ $? -ne 125 ]
}

# kb_title TEXT: name the window this runs in (Kilobyte Desktop' title bar
# and taskbar). Does nothing outside a window.
kb_title() {
    # (A program in a window of its own keeps the name the window was given.)
    [ -n "${KILOBYTE_DESK:-}" ] && [ -z "${KB_APP_WINDOW:-}" ] && printf '\033]2;%s\007' "$1"
    return 0
}

# A friendly window title for a program.
kb_program_title() {
    local p=$1
    [ "$(basename "$p")" = kb-guard ] && { shift; [ "${1:-}" = -q ] && shift 2; p=${1:-$p}; }
    case $(basename "$p") in
        mcedit) echo Editor ;;      sc-im) echo Spreadsheet ;;  elinks) echo Web ;;
        alpine) echo Email ;;       mc) echo Files ;;           weechat) echo Chat ;;
        calcurse) echo Agenda ;;    htop) echo Tasks ;;         mpv | kb-play) echo Player ;;
        paint) echo Paint ;;        mines) echo Mines ;;        solitaire) echo Solitaire ;;
        reversi) echo Reversi ;;    alsamixer) echo Sound ;;    gtypist) echo "Typing tutor" ;;
        *) basename "$p" ;;
    esac
}

# Leave dialog's screen and run a fullscreen program on a clean terminal.
kb_run() {
    kb_title "$(kb_program_title "$@")"
    clear
    tput cnorm 2>/dev/null
    "$@"
    local rc=$?
    kb_load_theme   # a program may have reset the console palette
    kb_title "Program Manager"
    return $rc
}

# kb_guarded QUIT-KEYS PROGRAM [ARGS]: kb_run through kb-guard, so Ctrl-C
# closes the program even if it reads the keyboard raw. QUIT-KEYS are typed
# into the program on the first Ctrl-C (empty: end it at once).
kb_guarded() {
    local keys=$1
    shift
    if [ -n "$keys" ]; then
        kb_run "$KB_LIB/kb-guard" -q "$keys" "$@"
    else
        kb_run "$KB_LIB/kb-guard" "$@"
    fi
}

# Run a program, then wait so its output can be read before returning.
kb_run_pause() {
    kb_run "$@"
    local rc=$?
    printf '\n\033[7m Press Enter to return to Kilobyte \033[0m'
    read -r _
    return $rc
}

# Megabyte: the administrator's password in a form. A wrong one is said, and
# asked for again; only Cancel gives up.
kb_sudo_form() {
    local pw said why="This changes the computer, so it needs your password." n=0
    while :; do
        pw=$(kb_dialog --title " Administrator " --ok-label "Continue" --insecure --passwordbox "$why" 0 0) || return 1
        if [ -z "$pw" ]; then
            why="\Z1Please type the password you log in with.\Zn"
            continue
        fi
        kb_info "Checking the password..."
        said=$(printf '%s\n' "$pw" | LC_ALL=C sudo -S -p '' -v 2>&1) && return 0
        case $said in
            *"not in the sudoers"* | *"may not run sudo"* | *"not allowed to"*)
                kb_msg "Administrator" "\Z1$USER may not change this computer.\Zn\n\nAsk whoever set it up to do this, or to make you an administrator."
                return 1 ;;
        esac
        n=$((n + 1))
        why="\Z1That is not the right password.\Zn Please try again."
        [ $n -lt 2 ] || why+="\n\nIs Caps Lock on? It is the password you log in with."
    done
}

# Make sure sudo works before a dialog screen needs it, so a password prompt
# never lands in the middle of a drawn box.
kb_sudo() {
    sudo -n true 2>/dev/null && return 0
    if [ -n "${KB_MEGABYTE:-}" ] && [ -x /usr/bin/megabyte ]; then
        kb_sudo_form
        return
    fi
    clear
    printf '\n  \033[1mKilobyte needs administrator rights for this.\033[0m\n\n'
    sudo -v
}

# kb_pick_file TITLE PATTERN...: choose an existing document or ask for a new
# name. Prints the chosen path; returns non-zero if cancelled.
kb_pick_file() {
    local title=$1 items=() f choice names=() p
    shift
    for p in "$@"; do names+=(${names[0]:+-o} -name "$p"); done
    mkdir -p "$KB_DOCS"
    items+=("<New>" "Create a new file")
    items+=("<Browse>" "Open a file anywhere on the system")
    while IFS= read -r f; do
        items+=("${f#"$KB_DOCS"/}" "$(date -r "$f" '+%d %b %Y %H:%M')")
    done < <(find "$KB_DOCS" -maxdepth 2 -type f \( "${names[@]}" \) 2>/dev/null | sort)

    choice=$(kb_dialog --title " $title " --ok-label "Open" --cancel-label "Back" \
        --menu "Documents in ~/Documents:" 18 64 10 "${items[@]}") || return 1
    case $choice in
        "<New>")
            f=$(kb_input "$title" "Name for the new file (saved in ~/Documents):") || return 1
            [ -n "$f" ] || return 1
            case $f in /*) ;; *) f="$KB_DOCS/$f" ;; esac
            ;;
        "<Browse>")
            f=$(kb_dialog --title " $title - Browse " --fselect "$HOME/" 14 64) || return 1
            [ -f "$f" ] || { kb_msg "$title" "\"$f\" is not a file."; return 1; }
            ;;
        *) f="$KB_DOCS/$choice" ;;
    esac
    printf '%s\n' "$f"
}

# Things Kilobyte expects in a home folder: the Desktop folder, and once per
# version the file manager's Kilobyte settings (file kinds, F2 menu).
kb_setup_home() {
    local mc="$HOME/.config/mc" mark="$HOME/.config/mc/.kilobyte-$KB_VERSION"
    mkdir -p "$KB_DESKTOP" "$KB_CONF" 2>/dev/null
    [ -e "$mark" ] && return 0
    mkdir -p "$mc" || return 0
    if [ -r "$KB_SHARE/mc/ext.ini" ]; then
        { cat "$KB_SHARE/mc/ext.ini"
          [ -r /etc/mc/mc.ext.ini ] && sed '/^\[mc\.ext\.ini\]/,/^$/d' /etc/mc/mc.ext.ini
        } > "$mc/mc.ext.ini.new" && mv "$mc/mc.ext.ini.new" "$mc/mc.ext.ini"
    fi
    if [ -r "$KB_SHARE/mc/menu" ]; then
        { cat "$KB_SHARE/mc/menu"
          [ -r /etc/mc/mc.menu ] && grep -v '^shell_patterns=' /etc/mc/mc.menu
        } > "$mc/menu.new" && mv "$mc/menu.new" "$mc/menu"
    fi
    : > "$mark"
}

kb_load_theme
