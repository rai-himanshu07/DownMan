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
- **One read-only `personal-files` plug** is retained: `read-browser-cookies`. yt-dlp's
  `--cookies-from-browser` needs the real browser profile directories, which the normal `home`
  interface intentionally excludes. The explicit name makes the sensitive access visible to users
  before they connect it.
- **Autostart uses Snap's native mechanism.** `apps.downman.autostart` names the desktop file that
  DownMan creates under `$SNAP_USER_DATA/.config/autostart`; no access to the host's
  `~/.config/autostart` is requested.
- **The Snap does not mutate host MIME defaults.** Its exported desktop file advertises magnet,
  torrent, and Metalink support, so desktop settings can offer DownMan as a handler. The confined
  build directs users to Open With / Default Applications instead of writing
  `~/.config/mimeapps.list`.
- **Wayland window placement is compositor-owned in the Snap.** DownMan uses Tauri's
  `primary_monitor()` where available and otherwise leaves placement to the compositor; it does not
  read GNOME's private `~/.config/monitors.xml`. The unpackaged and deb/AppImage builds may retain
  the GNOME-specific fallback because they are not confined.
- **`shutdown` is retained** for the optional "suspend/shut down when downloads finish" action,
  over `org.freedesktop.login1.Manager` (see `power.rs` for why this is a direct D-Bus call rather
  than a shell-out to `systemctl`/`systemd-inhibit`).
- A further set of manual-connect plugs — `password-manager-service`, `removable-media`, `unity7`,
  `screen-inhibit-control`, `network-manager-observe`, `system-observe`, `hardware-observe` — round
  out feature parity with the `.deb` build (cookie decryption, taskbar progress, sleep inhibition,
  metered-network detection, etc.); none of these block installation.
- **Privileged plugs are not requested for auto-connection.** The local
  `scripts/snap_connect.sh` helper keeps maintainer testing repeatable; Store users receive
  feature-specific `snap connect` instructions in the listing/install documentation.

## Alternatives considered

- **`classic` confinement** — no sandboxing friction, but requires a separate, harder Canonical
  manual-review process for every release, not just once for interface access; rejected as more
  ongoing overhead than strict confinement plus explicit plugs.
- **Skip Snap, ship only `.deb`/AppImage** — simplest, but loses Snap Store discoverability and
  store-managed updates, which was the whole point of adding a third channel.

## Consequences

- Positive: one listing reachable from any snap-enabled distro's software center; store-managed
  updates; sandboxed by default aside from the explicitly declared plugs.
- Negative / trade-offs: `read-browser-cookies` (`personal-files`) and `shutdown` are
  **super-privileged interfaces** — snapd's base declaration blocks `allow-installation` until
  Canonical approves the Store request.
- Follow-ups / risks: **as of 2026-08-29, v1.5.0 revision 1 remains blocked on review.** Reviewer
  feedback rejected host write access for autostart and MIME defaults and questioned the private
  Mutter display file. Those three plugs have now been removed; a replacement revision must be
  built and uploaded after agreeing the `read-browser-cookies` name. Update this ADR once approval
  lands (approval scope, any conditions attached, and the channel it first released to).
