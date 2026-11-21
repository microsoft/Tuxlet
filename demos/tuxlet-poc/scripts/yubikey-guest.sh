set -euo pipefail
command -v usbip >/dev/null
command -v fido2-token >/dev/null
command -v setfacl >/dev/null
sudo -n modprobe vhci-hcd
bus='__BUS_ID__'
port=''
nodes=''
cleanup() {
    if [ -n "$port" ]; then
        current=$(sudo -n usbip port | awk -v target="usbip://127.0.0.1:3240/$bus" '/^Port / {p=$2; sub(/:$/, "", p)} $NF == target {print p}')
        if [ "$current" = "$port" ]; then sudo -n usbip detach --port="$port"; fi
    fi
}
trap cleanup EXIT HUP INT TERM
sudo -n usbip attach --remote=127.0.0.1 --busid="$bus"
sleep 1
mapping=$(sudo -n usbip port | awk -v target="usbip://127.0.0.1:3240/$bus" '/^Port / {p=$2; sub(/:$/, "", p)} $NF == target {print p, $1}')
test -n "$mapping"
port=${mapping%% *}
local_bus=${mapping#* }
device=$(readlink -f "/sys/bus/usb/devices/$local_bus")
case "$device" in */vhci_hcd.*/*) ;; *) echo 'Imported device is not on the USB/IP controller' >&2; exit 1 ;; esac
test "$(cat "$device/idVendor")" = 1050
for node in $(find "$device" -type d -name 'hidraw[0-9]*'); do
    node="/dev/$(basename "$node")"
    sudo -n setfacl -m "u:$(id -un):rw" "$node"
    nodes="$nodes $node"
done
test -n "$nodes"
found=false
for node in $nodes; do
    if fido2-token -I "$node"; then found=true; fi
done
test "$found" = true
printf '%s\n' 'TUX_USB_ATTACHED'
# Keep the session open until the worker closes its input; EXIT detaches this import.
read -r _ || true
