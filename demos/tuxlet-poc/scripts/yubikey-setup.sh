set -euo pipefail
trap 'echo "YubiKey guest setup failed; inspect the package/kernel error above. No device was attached." >&2' ERR
. /etc/os-release
if [ "$ID" != ubuntu ] || [ "$VERSION_ID" != 24.04 ] || [ "$(dpkg --print-architecture)" != amd64 ]; then
    echo 'YubiKey setup supports Ubuntu 24.04 amd64 only.' >&2
    exit 1
fi
sudo -n true
broker_version=3.0.3-noble
kernel=$(uname -r)
sudo -n apt-get update
sudo -n env DEBIAN_FRONTEND=noninteractive apt-get install -y \
    ca-certificates curl kmod usbutils acl fido2-tools "linux-tools-$kernel"
if ! modinfo vhci-hcd >/dev/null 2>&1; then
    sudo -n env DEBIAN_FRONTEND=noninteractive apt-get install -y "linux-modules-extra-$kernel"
fi
sudo -n modprobe vhci-hcd
usbip version
installed=$(dpkg-query -W -f='${Version}' microsoft-identity-broker 2>/dev/null || true)
if [ "$installed" != "$broker_version" ]; then
    if [ -n "$installed" ] && dpkg --compare-versions "$installed" gt "$broker_version"; then
        echo "Broker $installed is newer than required $broker_version; refusing an automatic downgrade." >&2
        exit 1
    fi
    if ! dpkg-query -W -f='${Status}' packages-microsoft-prod 2>/dev/null | grep -qx 'install ok installed'; then
        package=$(mktemp)
        trap 'rm -f "$package"' EXIT
        curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
            https://packages.microsoft.com/config/ubuntu/24.04/packages-microsoft-prod.deb -o "$package"
        sudo -n dpkg -i "$package"
    fi
    sudo -n apt-get update
    sudo -n env DEBIAN_FRONTEND=noninteractive apt-get install -y "microsoft-identity-broker=$broker_version"
fi
test "$(dpkg-query -W -f='${Status} ${Version}' microsoft-identity-broker)" = "install ok installed $broker_version"
command -v fido2-token >/dev/null
command -v setfacl >/dev/null
printf '%s\n' 'YubiKey guest dependencies installed (Microsoft Identity Broker 3.0.3). Application login still requires a user session.'
