#!/bin/sh
# Test driver for get-ssh-session-count.sh. Usage: run-session-check.sh <script> <mode>
# Replaces who and loginctl with shell functions that print fixed, fictional sessions, and
# hides the real commands by emptying PATH, so no file needs an executable bit.
# Modes: with-loginctl, who-only, who-fails, loginctl-fails, loginctl-show-fails, loginctl-malformed.
set -u
script=$1
mode=$2
real_awk=$(command -v awk) || exit 90

awk() { "$real_awk" "$@"; }

who() {
    printf '%s\n' \
        'alice    pts/0        2026-11-28 02:00 (192.0.2.10)' \
        'bob      pts/1        2026-11-28 02:05 (tmux(4242).%0)' \
        'carol    tty1         2026-11-28 01:00'
}

loginctl() {
    case "$1" in
        list-sessions)
            printf '%s\n' \
                '      3 1000 alice        pts/0' \
                '      5 1001 bob          pts/1' \
                '      7 1002 carol  seat0 tty1'
            ;;
        show-session)
            [ "$mode" != loginctl-show-fails ] || return 1
            if [ "$mode" = loginctl-malformed ]; then
                printf '%s\n' 'TTY=pts/0'
                return
            fi
            case "$2" in
                3) printf '%s\n' 'Service=sshd' 'TTY=pts/0' ;;
                5) printf '%s\n' 'Service=login' 'TTY=pts/1' ;;
                7) printf '%s\n' 'Service=login' 'TTY=tty1' ;;
                *) return 1 ;;
            esac
            ;;
        *) return 1 ;;
    esac
}

case "$mode" in
    with-loginctl|loginctl-show-fails|loginctl-malformed) ;;
    who-only) unset -f loginctl ;;
    who-fails) who() { return 1; } ;;
    loginctl-fails) loginctl() { return 1; } ;;
    *) exit 91 ;;
esac

PATH=/nonexistent
(. "$script")