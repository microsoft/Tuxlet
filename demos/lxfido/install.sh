#!/bin/bash
# Install or update lxfido from a built linux/ workspace. Run as root via sudo;
# the invoking user (or the first argument) is authorized to use the broker.
set -euo pipefail

user=${1:-${SUDO_USER:-}}
[[ $EUID -eq 0 ]] || { echo "Run with sudo." >&2; exit 1; }
[[ -n "$user" && "$user" != root ]] || { echo "Usage: sudo $0 [desktop-user]" >&2; exit 1; }
id "$user" >/dev/null
if ! udev_version=$(udevadm --version) ||
    [[ ! $udev_version =~ ^[0-9]+$ ]] || (( 10#$udev_version < 247 )); then
    echo "lxfido requires udev 247 or newer to enforce virtual key ownership." >&2
    exit 1
fi
[[ -c /dev/uhid ]] || { echo "This kernel has no /dev/uhid." >&2; exit 1; }

cd "$(dirname "$0")"
for file in target/release/lxfido-uhid-broker target/release/lxfido-relay; do
    [[ -f "$file" ]] || { echo "Missing $file; build the workspace first." >&2; exit 1; }
done

getent group lxfido >/dev/null || groupadd --system lxfido
usermod -aG lxfido "$user"
install -Dm0755 target/release/lxfido-uhid-broker /usr/local/libexec/lxfido-uhid-broker
install -Dm0755 target/release/lxfido-relay /usr/local/bin/lxfido-relay
install -m0644 broker/systemd/lxfido-uhid-broker.socket broker/systemd/lxfido-uhid-broker@.service /etc/systemd/system/
install -m0644 broker/systemd/lxfido.conf /etc/tmpfiles.d/lxfido.conf
install -m0644 broker/udev/69-lxfido.rules /etc/udev/rules.d/69-lxfido.rules
# Starts the relay in each desktop session; it exits unless the session is xrdp's.
install -Dm0644 relay/autostart/lxfido-xrdp.desktop /etc/xdg/autostart/lxfido-xrdp.desktop
systemd-tmpfiles --create /etc/tmpfiles.d/lxfido.conf
udevadm control --reload
systemctl daemon-reload
systemctl enable lxfido-uhid-broker.socket
# Apply socket unit changes. Connected broker instances keep running.
systemctl restart lxfido-uhid-broker.socket

printf 'Installed lxfido for %s; %s is %s and starts at boot.\n' \
    "$user" lxfido-uhid-broker.socket "$(systemctl is-active lxfido-uhid-broker.socket)"
