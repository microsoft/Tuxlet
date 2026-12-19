# lxfido: WebAuthn redirection for xrdp

This Linux-only demo lets a browser or other FIDO client in an xrdp desktop use
the authenticator on the RDP client. The relay opens the session's
`WebAuthN_Channel` through xrdp-chansrv and speaks
[MS-RDPEWA](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-rdpewa/68f2df2e-7c40-4a93-9bb0-517e4283a991).
A socket-activated UHID broker exposes a virtual FIDO key to the session user.
No custom Windows software is needed. This is for use **after** desktop login,
not for authentication to xrdp itself.

## Try it

Use a Linux host with systemd, udev 247 or newer, `/dev/uhid`, and hidraw
support. This demo was tested with xrdp 0.9.24 and requires its flat chansrv
socket layout: `/run/xrdp/sockdir/xrdpapi_<display>`. The per-user socket
layout used by xrdp 0.10 is not supported. Use an RDP client with WebAuthn
redirection enabled.

Access is per Linux account (UID), not per desktop session. Two xrdp sessions
under the same account can use each other's virtual keys and trigger a prompt
on the other RDP client. Use separate Linux accounts for session isolation.

From `demos/lxfido` on Linux:

```sh
cargo build --workspace --locked --release
sudo bash ./install.sh
```

The installer authorizes the account invoking `sudo`. To authorize a different
account, pass its Linux username, for example `sudo bash ./install.sh alice`.
The installer adds the account to `lxfido` and installs the broker, its udev
rule, and an XDG autostart entry. Log out and sign back in via xrdp so the new
group membership and autostart take effect. Run `fido2-token -L` in a
desktop terminal to find the virtual key. Choose **Security key** when a browser
offers it and approve the request on the RDP client. Relay logs are available
with `journalctl --user -t lxfido-relay`.

## Trust and limits

See [ARCHITECTURE.md](ARCHITECTURE.md) for the design, the trust boundaries,
and why other HID and FIDO devices are unaffected.

Use this only on hosts and accounts you trust. Any process running as the
session user can use the virtual key while it is available. The broker owns
`/dev/uhid` and restricts access to the virtual device to the connecting UID.
By default, the host allows 64 active virtual keys across all users. To change
that limit, run `sudo systemctl edit lxfido-uhid-broker.socket` and set
`MaxConnections=` in the `[Socket]` section.
The RDP client mediates approval; the relay requires user verification and
does not support silent probes, CTAP extensions, or PIN/UV auth parameters.

The relay sends the client-data hash, not `clientDataJSON`. Passkey providers
that require the JSON may not work. One third-party passkey manager returned
`ERROR_CANCELLED` in testing; the cause is unconfirmed.

By default, the relay logs lifecycle and status events. Set
`LXFIDO_TRACE_WEBAUTHN=1` in the relay's environment only when debugging:
request and response details can include RP IDs and credential fingerprints.

This is a standalone demo, not part of Tuxlet provisioning. The direct channel
has been exercised with xrdp 0.9.24, XFCE, and Windows Remote Desktop Connection.
To run the Rust tests without a live RDP session:

```sh
cargo test --workspace --locked
```
