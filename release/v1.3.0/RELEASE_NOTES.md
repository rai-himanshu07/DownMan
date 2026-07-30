# DownMan 1.3.0

DownMan 1.3.0 makes authenticated browser handoffs native, improves exact-player media capture on modern sites, and hardens download naming and recovery.

## Highlights

- **Authenticated downloads stay in DownMan** - eligible credentialed GET downloads are paused in the browser, validated through the paired loopback bridge, confirmed in DownMan, and replayed with bounded one-hop credentials held only in memory.
- **Safer ownership and fallback** - DownMan rejects login pages and mismatched payloads before claiming a browser download. Cancel and failure paths return ownership to the browser without leaving provisional files or stale rows.
- **Shadow DOM media capture** - composed-tree traversal, context-menu paths, and overlay-aware hit testing identify the exact player inside open shadow roots, including Reddit's modern player components.
- **Quieter MSE evidence** - passive Resource Timing replaces page-wide `fetch` and XHR wrapping while retaining the resolver's independently observed URL gate.
- **Filesystem-safe output names** - generated and browser-provided names stay below Linux component limits while preserving useful extensions and collision suffixes.
- **Maintainable backend ownership** - the Rust composition root was split into focused services for bridge, media, policy, monitoring, completion, source editing, snapshots, and file operations without changing public command behavior.

## Maintenance Refresh

Desktop packages refreshed on 2026-07-30 now read the installed package version dynamically in
About and copied diagnostics. This corrects the stale `1.2.0` label shown by the original 1.3.0
desktop build; extension packages are unchanged.

## Downloads

| File | Platform |
| --- | --- |
| `downman_1.3.0_amd64.deb` | Linux desktop app; installs aria2 and ffmpeg dependencies |
| `downman_1.3.0_amd64.AppImage` | Linux portable app; aria2 and ffmpeg must be installed separately |
| `downman-1.3.0-firefox.xpi` | AMO-signed Firefox connector |
| `downman-1.3.0-chrome.zip` | Chrome/Chromium connector for Load unpacked |

## Upgrade Notes

- The 1.3.0 app upgrades the existing `downman` package in place and preserves app state under `~/.local/share/DownMan`.
- Reload or reinstall the browser connector after upgrading so its bridge protocol and authenticated takeover behavior match the desktop app.
- In Firefox, open the signed XPI and confirm installation.
- In Chromium, extract the ZIP, open `chrome://extensions`, enable Developer mode, and choose **Load unpacked**.
- Pair the connector again only if the existing bridge token was revoked or the extension reports that pairing is required.

## Install

Debian/Ubuntu:

```bash
sudo apt install ./downman_1.3.0_amd64.deb
```

AppImage:

```bash
sudo apt install aria2 ffmpeg
chmod +x ./downman_1.3.0_amd64.AppImage
./downman_1.3.0_amd64.AppImage
```

See [CHANGELOG.md](../../CHANGELOG.md) for the complete change list. Verify downloads with `sha256sum -c SHA256SUMS.txt`.