set -eu
. /etc/os-release
if [ "$ID" != ubuntu ] || [ "$VERSION_ID" != 24.04 ]; then
    echo 'Remote Desktop setup supports Ubuntu 24.04 only.' >&2
    exit 1
fi
sudo -n apt-get update
sudo -n env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends xfce4 xfce4-terminal xrdp xorgxrdp dbus-x11
printf '%s\n' 'exec startxfce4' > "$HOME/.xsession"
chmod 700 "$HOME/.xsession"
# RDP is carried inside authenticated SSH, not exposed to the VM network.
sudo -n sed -i 's/^port=3389$/port=tcp:\/\/127.0.0.1:3389/' /etc/xrdp/xrdp.ini
sudo -n adduser xrdp ssl-cert
sudo -n systemctl enable --now xrdp
sudo -n systemctl restart xrdp
systemctl is-active --quiet xrdp
printf 'Desktop installed. Set your guest password with: tux ssh VM -- sudo passwd %s\n' "$(id -un)"
