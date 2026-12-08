#!/bin/sh
# Tuxlet maintenance: counts interactive SSH sessions so a reboot is held while one is open.
#
# Sent to the VM with Run Command (RunShellScript). It is read-only. It prints exactly
# {"sshSessions":<n>} and exits 0. It never prints user names, commands, addresses or any
# other session detail. Any internal error prints nothing and exits non-zero, which the
# operator treats as "session state unknown" and holds the reboot.
#
# A session counts when it is on a pts/* terminal listed by who and, where loginctl exists,
# its logind session has Service=sshd on that terminal. Without loginctl, every pts/* entry
# from who counts.
set -u
LC_ALL=C
export LC_ALL

command -v who >/dev/null 2>&1 || exit 2
command -v awk >/dev/null 2>&1 || exit 2

# Keep only the terminal column; the user column is never stored.
who_output=$(who 2>/dev/null) || exit 3
ttys=$(printf '%s\n' "$who_output" | awk '$2 ~ /^pts\// { print $2 }') || exit 3
who_output=

count=0
if command -v loginctl >/dev/null 2>&1; then
    sessions=$(loginctl list-sessions --no-legend 2>/dev/null) || exit 4
    ids=$(printf '%s\n' "$sessions" | awk 'NF { print $1 }') || exit 4
    sessions=
    for id in $ids; do
        case "$id" in
            *[!A-Za-z0-9]*) exit 4 ;;
        esac
        # A disappearing or unreadable session cannot prove that rebooting is safe.
        info=$(loginctl show-session "$id" -p Service -p TTY 2>/dev/null) || exit 4
        service=$(printf '%s\n' "$info" | awk -F= '$1 == "Service" { print $2 }') || exit 4
        tty=$(printf '%s\n' "$info" | awk -F= '$1 == "TTY" { print $2 }') || exit 4
        [ -n "$service" ] || exit 4
        [ "$service" = "sshd" ] || continue
        case "$tty" in
            pts/*) ;;
            *) continue ;;
        esac
        if printf '%s\n' "$ttys" | awk -v t="$tty" '$0 == t { found = 1 } END { exit !found }'; then
            count=$((count + 1))
        fi
    done
else
    count=$(printf '%s\n' "$ttys" | awk 'NF { n++ } END { print n + 0 }') || exit 5
fi

case "$count" in
    '' | *[!0-9]*) exit 6 ;;
esac
printf '{"sshSessions":%s}\n' "$count"