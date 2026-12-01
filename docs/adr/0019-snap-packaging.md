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
- **One read-only `personal-files` plug per browser** — `read-firefox-secrets`,
  `read-chrome-secrets`, `read-chromium-secrets`, `read-brave-secrets`, `read-edge-secrets`,
  `read-vivaldi-secrets`, `read-opera-secrets` — so a user can grant only the browser they use for
  authenticated downloads (least privilege, suggested by the Snap Store reviewers on 2026-11-16).
  yt-dlp's `--cookies-from-browser` needs the real browser profile directories, which the normal
  `home` interface intentionally excludes. DownMan passes yt-dlp exactly one browser name, and
  yt-dlp reads only that browser's directories, so an unconnected plug affects only that browser.
  The only cost is one `snap connect` per browser a user actually uses (Chromium-family browsers
  also need the existing `password-manager-service` plug, because their cookies are encrypted with
  a key in the desktop keyring — confirmed with yt-dlp's cookie version breakdown on a real Chrome
  profile; Firefox cookies are not encrypted). DownMan shows the exact command wherever a cookie
  browser can be chosen (Settings, followed sources, per-download overrides), plus the yt-dlp
  error in the Add dialog when the lookup fails. The `-secrets` suffix follows the reviewers'
  request (cookies carry authentication, so "secrets" is the clearer warning). The reviewers also
  asked for a plug `description:` stating what is read and why, but the Store's `snap.json` schema
  rejects that key on plugs ("Additional properties are not allowed ('description' was
  unexpected)", revision 2 upload, 2026-11-08), so the explanation lives in a comment above the
  plugs in `snapcraft.yaml` and in the Store listing text. The grant is recursive over each listed
  directory, so it covers the whole browser profile, not only the cookie database DownMan actually
  reads.
- **Firefox is covered in every layout yt-dlp searches**, because the grant is matched against the
  exact path list and adding a path later would need another Store review: `~/.mozilla/firefox`
  (<= 146), `~/.config/mozilla/firefox` (147+ fresh installs), `~/snap/firefox/common/.mozilla/firefox`
  (Ubuntu's snap; the `home` interface excludes `~/snap`), and the two Flatpak profile locations
  under `~/.var/app/org.mozilla.firefox`. All five belong to `read-firefox-secrets`. The Flatpak
  entries are the exact subpaths, not the whole app data directory. Chromium-family browsers have
  one path and one plug each, because yt-dlp only searches `~/.config/<browser>` for them.
- **The plug paths cannot be narrowed to cookie files** (tested against yt-dlp 2026.08.19 with
  synthetic Chromium and Firefox profiles):
  - yt-dlp finds the cookie database by searching a *directory* (`os.walk` for `Cookies` in
    Chromium-family browsers, a glob for `cookies.sqlite` in Firefox). Passing the file itself, as
    `--cookies-from-browser chrome:<profile>/Cookies`, fails with "could not find chrome cookies
    database"; passing the profile directory works.
  - `personal-files` has no globs, and Firefox profile folders have random names
    (`<random>.default-release`), so they cannot be listed statically.
  - Chromium-family profiles can be named `Default`, `Profile 1`, `Profile 2`, and so on. A
    default-profile-only path such as `$HOME/.config/google-chrome/Default` would work only if
    DownMan passed that profile explicitly to yt-dlp (it passes just the browser name today) and
    would drop every other profile.
  - On Linux, yt-dlp decrypts Chromium cookies through the keyring (`password-manager-service`),
    not through `Local State`, so no further file is needed.
  - Per-browser use stays opt-in: DownMan passes `--cookies-from-browser` only when the user selects
    a browser, and the default is none. If the plug is not connected, yt-dlp exits with a "could not
    find ... cookies database" error for that job; DownMan does not retry without cookies.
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
- Negative / trade-offs: the seven `read-<browser>-secrets` plugs (`personal-files`) and `shutdown`
  are **super-privileged interfaces** — snapd's base declaration blocks `allow-installation` until
  Canonical approves the Store request. Per-browser plugs cost a user one `snap connect` per
  browser they use, and make the Store request larger (seven plug names, 11 paths in total, the
  same set as the single-plug revision 3).
- Follow-ups / risks: **as of 2026-12-01, revision 4 is released to `latest/stable` (1.5.0)** after
  Store review approved it. Revision 1 was rejected, revision 2 failed schema processing, and
  revision 3 (single plug, 2026-11-08) was superseded by **revision 4** (seven per-browser plugs,
  uploaded 2026-11-29). Reviewer feedback rejected host write access
  for autostart and MIME defaults and questioned the private Mutter display file. Those three
  plugs have been removed. On 2026-08-31 and 2026-09-01 the reviewers agreed to the `shutdown`
  grant and to manual connection for the browser plug, conditional on the `-secrets` rename and a
  confirmation that file-level paths are infeasible; both are addressed above. On 2026-11-16 the
  reviewers suggested one plug per browser, which this ADR adopts. The Store
  rejected the revision 1 upload ("Version 1.5.0 (1) ... has been rejected"); revision 1 cannot be
  reopened. Any conditions the reviewers attached to the approval should be recorded here. Future
  revisions that add or change a plug or its paths need a new review, because the grant is matched
  against the exact plug and path list.
