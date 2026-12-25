ok() { if [[ "$2" == $3 ]]; then echo "ok    $1"; else echo "WRONG $1: $2"; bad=1; fi; }
bad=0
# (in run.sh's container) Folders are shared, and others try what they may.
cat > /usr/local/bin/systemctl <<'S'
#!/bin/sh
case "$*" in *restart*smbd*) pkill -x smbd; sleep .5; smbd -D --option="log level=0" ;; *disable*--now*smbd*) pkill -x smbd ;; esac; exit 0
S
chmod +x /usr/local/bin/systemctl; useradd -m -s /bin/bash ann; useradd -m bob; S=/k/kb-share; c() { smbclient "$@" 2>&1 | grep -v 'Anonymous\|WINS\|^$' | tail -2 | tr '\n' ' '; }
su ann -c 'mkdir -p ~/Public ~/Documents "$HOME/50%"; chmod 700 ~; echo hello > ~/Public/a.txt; ln -s /etc/passwd ~/Public/link'
for t in "x|/etc|root" "global|/home/ann/Public|ann" "y|/home/bob|ann" "z|/home/ann/50%|ann" "a]b|/home/ann/Public|ann" "w|/home/ann/none|ann"; do
    IFS='|' read -r name folder who <<< "$t"
    ok "not shared: $name, $folder" "$($S add "$name" "$folder" "$who" all ro >/dev/null 2>&1; echo $?)$($S list)" 1
done
ok "nor by somebody who is not root" "$(su ann -c "$S add q /home/ann/Public ann all ro" 2>&1)" "this needs root"
ok "a folder for all" "$($S add Public /home/ann/Public ann all ro 2>&1)" ""
ok "one for Ann" "$($S add 'My Papers' /home/ann/Documents ann me rw 2>&1)" ""
printf 'pw-%s\n' "$USERPW" | $S password ann; ok "she has a password for it" "$($S known ann; echo $?)$($S known bob; echo $?)" 01
sleep 1; P=//127.0.0.1/Public M='//127.0.0.1/My Papers'
ok "everybody reads" "$(c $P -N -c 'get a.txt -')" "hello*"
ok "but does not write" "$(c $P -N -c 'put /etc/hostname h')" "*ACCESS_DENIED*"
ok "strangers do not see Ann's" "$(c "$M" -N -c ls)" "*ACCESS_DENIED*"
ok "nor with a wrong password" "$(c "$M" -U ann%nope -c ls)" "*LOGON_FAILURE*"
c "$M" -U "ann%pw-$USERPW" -c 'put /etc/hostname new.txt' >/dev/null
ok "she writes there, and it is hers" "$(stat -c '%U %a' /home/ann/Documents/new.txt 2>&1)" "ann 644"
ok "no way out by a link" "$(c $P -N -c 'get link -')" "*NT_STATUS_*"
ok "both are in the list" "$(smbclient -L 127.0.0.1 -N 2>/dev/null | grep -c Disk)" 2
$S remove Public; sleep 1
ok "gone when it is removed" "$(c $P -N -c ls)" "*BAD_NETWORK_NAME*"
$S off; sleep 1
ok "off: no server any more" "$(pgrep -c -x smbd)$($S list)" 0
exit $bad
