# lxfido architecture

lxfido gives an xrdp desktop session a virtual FIDO security key. FIDO clients on
Linux use it like a USB key. Each request goes to the RDP client's WebAuthn
redirection, so the user approves it with the authenticator on the client PC.

## Request path

```mermaid
flowchart TB
    subgraph host["Linux host (xrdp session)"]
        app["browser / libfido2"]
        dev["kernel UHID device<br/>&quot;lxfido FIDO&quot;"]
        broker["lxfido-uhid-broker@<br/>(root, one instance per connection)"]
        relay["lxfido-relay<br/>(session user, started by XDG autostart)"]
        chansrv["xrdp-chansrv"]
    end
    subgraph client["RDP client"]
        webauthn["WebAuthn redirection<br/>(Windows Hello, phone, security key)"]
    end

    app -- "CTAPHID over /dev/hidrawN" --> dev
    dev -- "/dev/uhid, owned by the broker" --> broker
    broker -- "/run/lxfido-uhid-broker.sock<br/>64-byte HID reports" --> relay
    relay -- "/run/xrdp/sockdir/xrdpapi_&lt;display&gt;" --> chansrv
    chansrv -- "WebAuthN_Channel<br/>(dynamic virtual channel)" --> webauthn
```

| Component | Runs as | Responsibility |
| --- | --- | --- |
| `lxfido-uhid-broker.socket` | systemd | Listens on `/run/lxfido-uhid-broker.sock` (`root:lxfido`, `0660`) and starts one broker instance per connection, up to 16 connections host-wide. |
| `lxfido-uhid-broker serve` | root, sandboxed | Records the connecting UID, creates one UHID FIDO device, and copies HID reports between the device and the socket. |
| `69-lxfido.rules` and `lxfido-uhid-broker udev-owner` | udev | Makes the device node `0600`, owned by the UID that created it. |
| `lxfido-relay` | session user | Implements CTAPHID, answers GetInfo, validates CTAP requests, and exchanges MS-RDPEWA messages with the RDP client. |
| xrdp-chansrv | session user | Part of xrdp. Opens the dynamic virtual channel to the RDP client on the relay's behalf. |

The broker only holds `/dev/uhid` and forwards reports. All CTAP and MS-RDPEWA
parsing happens in the unprivileged relay.

## Lifecycle

1. **Session start.** The XDG autostart entry runs `lxfido-relay` in every
   desktop session. The relay exits unless `XRDP_SESSION=1` and `DISPLAY`
   contains a valid display number. It also exits if access to the broker socket
   is denied, which usually means the user is not in the `lxfido` group.
   Missing broker or xrdpapi sockets are retried while the session is running.
   The relay also exits if another relay holds the display lock at
   `$XDG_RUNTIME_DIR/lxfido-xrdp-<display>.lock`.

   It also asks the kernel to send it `SIGTERM` when the desktop session that
   started it exits.
2. **Channel open.** The relay connects to the xrdpapi socket and asks for
   `WebAuthN_Channel` as a dynamic channel. xrdp-chansrv answers only after the
   RDP client accepts the channel. The relay then sends an MS-RDPEWA API-version
   request. A non-zero version means WebAuthn redirection is available.
3. **Device creation.** Only then does the relay connect to the broker. systemd
   starts a broker instance, which reads the peer UID with `SO_PEERCRED` and
   reserves one of four per-UID quota slots before writing a lease in
   `/run/lxfido/leases`. The lease is named after a random 128-bit ID and is
   held with an exclusive lock. The broker then creates a UHID device:
   - name `lxfido FIDO`, with the lease ID as `uniq`;
   - USB bus, vendor 0 and product 0;
   - the FIDO usage page and 64-byte reports.
4. **Permissions.** udev sees the new hidraw node and runs `udev-owner`, which
   maps the node back to the lease and its UID. The node becomes `0600`, owned
   by that user.
5. **Teardown.** When the RDP connection drops, the channel closes. The relay
   closes its broker connection, and the broker destroys the UHID device and
   removes the lease. The relay retries the channel every 3 s while the desktop
   session lives, so the key returns when the user reconnects. A logout ends the
   session and the relay.

## Handling a request

The relay reassembles CTAPHID packets into messages. It handles INIT, PING,
CANCEL and CBOR, and answers authenticatorGetInfo itself. The fixed GetInfo
response advertises:

- FIDO 2.0;
- `rk`, `up` and `uv`;
- a 4096-byte maximum message;
- up to 16 credentials per list, each ID up to 256 bytes.

Advertising those limits makes Chromium send a whole allow list in one request
rather than probing credentials one at a time with silent requests.

Before forwarding a makeCredential or getAssertion, the relay applies the same
policy as the RDP client's own redirection:

- user presence and verification must not be turned off;
- extensions and PIN/UV auth parameters are rejected;
- a request must name an RP ID and include a 32-byte client data hash.

Rejected requests get `CTAP2_ERR_INVALID_PARAMETER` locally and never reach the
RDP client.

Accepted requests are wrapped in an MS-RDPEWA CTAP request with a 90 s timeout.
The relay sends CTAPHID keepalives every 100 ms until the reply arrives. A reply
is a little-endian HRESULT followed by a CBOR envelope whose `response` field
holds the CTAP response. xrdp-chansrv delivers channel data as a byte stream
without message boundaries, so the relay finds the end of a reply by parsing the
CBOR. A standalone `ERROR_CANCELLED` completes the request without dropping the
channel or device. For other standalone failures, more reply bytes may still
be in flight, so the relay drops the channel and device, then reconnects.
`NTE_USER_CANCELLED` and `ERROR_CANCELLED` in a decoded envelope also complete
the request without reconnecting.

A CTAPHID CANCEL ends the request on the Linux side. The relay then opens a
second `WebAuthN_Channel` and sends an MS-RDPEWA cancel naming the request's
cancellation ID. In testing, Windows closed its security-key and phone (QR
code) prompts in response, but not the "choose where to sign in" picker it
shows first when several options are available. That picker stays open until
the user dismisses it or it times out, and the relay forwards no new request
meanwhile. Either way, Windows ends the request with `ERROR_CANCELLED`, which
the relay drops for a cancelled request or reports to the Linux client as
`CTAP2_ERR_OPERATION_DENIED`.

## Effect on other HID and FIDO devices

lxfido changes only the devices it creates.

- **udev.** `69-lxfido.rules` jumps to its end unless the node is a hidraw
  device under `/devices/virtual/misc/uhid/` **and** its parent's `uevent`
  contains `HID_NAME=lxfido FIDO`. Every other node is left untouched:
  - USB and NFC security keys;
  - Bluetooth HID devices, which BlueZ also creates through UHID;
  - other virtual FIDO keys.

  For lxfido nodes only, the rule clears `ID_SECURITY_TOKEN` before
  `70-uaccess.rules` runs. That stops the active seat from getting an ACL, and
  the rule sets mode `0600` with the owner from the lease.
- **Name collisions fail closed.** Creating a UHID device requires access to
  `/dev/uhid`. If another such program names its device `lxfido FIDO`, udev
  still applies `0600`, but `udev-owner` finds no live lease for that `uniq`.
  The node stays owned by root, so lxfido can't be used to hand someone else's
  device to a user.
- **The broker.** Each broker instance opens `/dev/uhid` once, and each open
  file creates only its own device. The service is limited to that device node
  by `DevicePolicy=closed` and `DeviceAllow=/dev/uhid rw`, and it has no
  capabilities.
- **FIDO clients.** While connected, the virtual key appears alongside any real
  keys. Browsers send the request to every key and use whichever the user
  completes first, so a real USB key still works, though the RDP client's
  prompt opens at the same time. Tools that pick the first device listed, or
  PAM modules such as `pam_u2f`, may choose lxfido. Specify a device path only
  with clients that support it; `pam_u2f` does not offer that option.

## Trust boundaries

- **Who can create a key:** members of the `lxfido` group, through the broker
  socket. The broker trusts the kernel's `SO_PEERCRED` UID and rejects root.
- **Who can use a key:** only its owner can open the hidraw node. Other users can
  still see the node and its sysfs metadata.
- **Who can reach the RDP client's authenticator:** any process running as the
  session user can open `WebAuthN_Channel` through the xrdpapi socket, with or
  without lxfido. xrdp creates that socket owned by the user and the `xrdp`
  group, mode `0660`. The relay checks that the socket peer's UID matches its
  own before it requests the channel. This verifies the account, not the session.
- **What the RDP client sees:** the client data hash and RP ID, but not which
  Linux process sent the request. Like the RDP client's built-in redirection,
  the relay does not verify origins.

## Source layout

| Path | Contents |
| --- | --- |
| `broker/src/main.rs` | Socket-activated broker and the `udev-owner` helper |
| `broker/src/uhid.rs` | `/dev/uhid` structs, the FIDO report descriptor, and layout checks |
| `broker/src/ownership.rs` | Leases that map a hidraw node to its owner's UID |
| `broker/systemd/`, `broker/udev/` | Socket and service units, tmpfiles entry, and udev rule |
| `relay/src/main.rs` | Session lifecycle, display lock, and the HID and channel event loop |
| `relay/src/hid.rs` | CTAPHID packets and message reassembly |
| `relay/src/ctap.rs` | CTAP command and status codes, and the GetInfo response |
| `relay/src/rdpewa.rs` | xrdpapi channel open, request validation, and MS-RDPEWA encoding |
| `relay/autostart/` | XDG autostart entry |
| `install.sh` | Installs the binaries, units, rules, and autostart entry |
