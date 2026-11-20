# Run in an Ubuntu 24.04 container. All privileged/package operations are doubles.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export TEST_ROOT="$root"
mkdir "$root/bin"
cat > "$root/bin/stub" <<'STUB'
#!/bin/bash
set -eu
cmd=${0##*/}
printf '%s %s\n' "$cmd" "$*" >> "$TEST_ROOT/calls"
case "$cmd" in
    sudo)
        test "${FAIL_SUDO:-0}" != 1
        shift
        exec "$@"
        ;;
    apt-get)
        test "${FAIL_APT:-0}" != 1
        if [[ "$*" == *microsoft-identity-broker=3.0.3-noble* ]] && [ "${FAIL_BROKER:-0}" = 1 ]; then exit 1; fi
        if [[ "$*" == *linux-modules-extra-* ]]; then touch "$TEST_ROOT/module"; fi
        if [[ "$*" == *microsoft-identity-broker=3.0.3-noble* ]]; then echo 3.0.3-noble > "$TEST_ROOT/broker"; fi
        ;;
    dpkg)
        case "$1" in
            --print-architecture) echo "${ARCH:-amd64}" ;;
            --compare-versions) test "$2" = 4.0.0-noble ;;
            -i) touch "$TEST_ROOT/repo" ;;
            *) exit 2 ;;
        esac
        ;;
    dpkg-query)
        if [[ "$*" == *packages-microsoft-prod* ]]; then
            test -f "$TEST_ROOT/repo"
            echo 'install ok installed'
        else
            test -f "$TEST_ROOT/broker"
            if [[ "$*" == *Status* ]]; then printf 'install ok installed '; fi
            cat "$TEST_ROOT/broker"
        fi
        ;;
    modinfo|modprobe) test -f "$TEST_ROOT/module" ;;
    uname) echo test-azure ;;
    curl) touch "${@: -1}" ;;
    usbip|fido2-token|setfacl) ;;
    *) exit 2 ;;
esac
STUB
chmod +x "$root/bin/stub"
for cmd in sudo apt-get dpkg dpkg-query modinfo modprobe uname curl usbip fido2-token setfacl; do
    ln -s stub "$root/bin/$cmd"
done
export PATH="$root/bin:$PATH"
script=${1:?setup script path required}
bash "$script"
grep -q 'apt-get install -y microsoft-identity-broker=3.0.3-noble' "$root/calls"
grep -q 'linux-modules-extra-test-azure' "$root/calls"
grep -q 'packages.microsoft.com/config/ubuntu/24.04/' "$root/calls"
echo '' > "$root/calls"
bash "$script"
if grep -q 'apt-get install -y microsoft-identity-broker=' "$root/calls"; then exit 1; fi
echo 4.0.0-noble > "$root/broker"
if bash "$script"; then echo 'Accepted unexpected broker downgrade' >&2; exit 1; fi
if FAIL_SUDO=1 bash "$script"; then echo 'Ignored sudo failure' >&2; exit 1; fi
if ARCH=arm64 bash "$script"; then echo 'Accepted unsupported architecture' >&2; exit 1; fi
if FAIL_APT=1 bash "$script"; then echo 'Ignored package failure' >&2; exit 1; fi
rm "$root/broker"
if FAIL_BROKER=1 bash "$script"; then echo 'Ignored unavailable pinned broker' >&2; exit 1; fi
printf '%s\n' 'YubiKey setup script: fresh install, repeat, downgrade refusal, sudo, architecture, and apt failure checks passed.'
