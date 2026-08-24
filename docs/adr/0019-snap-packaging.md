# ADR‑0019: Snap Store packaging

- **Status:** Accepted
- **Date:** 2026-08-24
- **Deciders:** Project owner

## Context

`.deb` and AppImage (ADR‑0009) cover Debian/Ubuntu package installs and portable downloads, but
neither is discoverable through a general-purpose Linux software store, and neither auto-updates.
The Snap Store gives DownMan a searchable listing and store-managed updates across any
snap-enabled distro, at the cost of running under a sandboxed confinement model.

## Decision

Package as a **strict-confinement** snap (`base: core24`, `grade: stable`) using the `gnome`
extension for the GTK/WebKit runtime, built by dumping the already-built `.deb`'s contents
(`snap/local/deb-root`, staged by `scripts/prepare_snap_source.sh`) rather than rebuilding from
source inside the snap.

- **Version** is derived from the `.deb`, not hand-maintained: `prepare_snap_source.sh` writes
  `dpkg-deb -f <deb> Version` to `snap/local/version.txt`, and `parts.downman.override-pull` reads
  it via `craftctl set version`. A `snapcraft clean` is required before repacking after a version
  bump — incremental build caching can silently keep the old version in `meta/snap.yaml`.
- **Four `personal-files` plugs plus `shutdown`** exist because strict confinement's `home`
  interface excludes dotfiles, and several features need exactly those hidden paths:
  - `browser-cookies` (read-only) — yt-dlp's `--cookies-from-browser` reads real browser profile dirs.
  - `autostart-entry` (read/write `~/.config/autostart`) — the "run at startup" toggle.
  - `mime-defaults` (read/write `~/.config/mimeapps.list`) — the "set as default" button.
  - `display-config` (read-only `~/.config/monitors.xml`) — centers the window on the real primary
    monitor under Wayland, which has no API for that.
  - `shutdown` — the optional "suspend/shut down when downloads finish" action, over
    `org.freedesktop.login1.Manager` (see `power.rs`, ADR‑0002 update, for why this is a direct
    D-Bus call rather than a shell-out to `systemctl`/`systemd-inhibit`).
- A further set of manual-connect plugs — `password-manager-service`, `removable-media`, `unity7`,
  `screen-inhibit-control`, `network-manager-observe`, `system-observe`, `hardware-observe` — round
  out feature parity with the `.deb` build (cookie decryption, taskbar progress, sleep inhibition,
  metered-network detection, etc.); none of these block installation.
- **None of these are auto-connected.** Users opt in via `scripts/snap_connect.sh`, which runs
  `snap connect` for each plug explicitly, rather than requesting Store auto-connection.

## Alternatives considered

- **`classic` confinement** — no sandboxing friction, but requires a separate, harder Canonical
  manual-review process for every release, not just once for interface access; rejected as more
  ongoing overhead than strict confinement plus explicit plugs.
- **Skip Snap, ship only `.deb`/AppImage** — simplest, but loses Snap Store discoverability and
  store-managed updates, which was the whole point of adding a third channel.

## Consequences

- Positive: one listing reachable from any snap-enabled distro's software center; store-managed
  updates; sandboxed by default aside from the explicitly declared plugs.
- Negative / trade-offs: the four `personal-files` declarations plus `shutdown` are
  **super-privileged interfaces** — snapd's base declaration blocks `allow-installation` for them
  until Canonical approves a forum request (`forum.snapcraft.io` → store-requests →
  privileged-interfaces), a one-time review with no fixed SLA.
- Follow-ups / risks: **as of 2026-08-24, v1.5.0 (revision 1) is uploaded but blocked on that
  review** — the snap cannot be installed by anyone until it clears. Update this ADR once approval
  lands (approval scope, any conditions attached, and the channel it first released to).
