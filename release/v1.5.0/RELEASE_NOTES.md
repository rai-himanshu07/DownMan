# DownMan 1.5.0

DownMan 1.5.0 gives torrents and magnets the same confirm-before-starting treatment as every other download, catches duplicates by info hash instead of silently re-downloading, and hardens the Snap build so background features (sleep prevention, shutdown-when-done, autostart, single-instance detection) actually work under strict confinement.

## Highlights

- **Confirm dialog for torrents and magnets** — a file list with per-file selection and a destination-folder picker now appears for `.torrent` files immediately, and for magnet links once their metadata resolves, matching the confirm flow other downloads already have.
- **Duplicate detection by info hash** — re-adding something you're already downloading or already downloaded is now caught and reported, from every entry point: opening a magnet link or `.torrent` file, the browser extension, a link copied to the clipboard, bulk URL import, and manually pasted links.
- **One-click default-app registration** — "Set DownMan as default" for magnet links and `.torrent`/`.metalink` files, in Settings > Automation and as a new first-run step. Once set, clicking a magnet link or opening one of these files anywhere on the system opens it directly in DownMan.
- **Smarter navigation** — opening a new torrent/magnet, site grab, or other download now switches to the relevant view instead of staying on whatever view was previously open.
- **Snap confinement hardening** — single-instance detection, sleep prevention, shutdown/suspend-when-done, run-at-startup, and cookie-based imports now work reliably under strict Snap confinement, where several of these previously failed silently.
- **Window placement fixed** — the window now reliably centers on the correct primary monitor at launch on multi-monitor Linux/Wayland setups.

## Downloads

| File | Platform |
| --- | --- |
| `downman_1.5.0_amd64.deb` | Linux desktop app; installs aria2 and ffmpeg dependencies |
| `downman_1.5.0_amd64.AppImage` | Linux portable app; aria2 and ffmpeg must be installed separately |
| `downman-1.5.0-firefox.xpi` | AMO-signed Firefox connector |
| `downman-1.5.0-chrome.zip` | Chrome/Chromium connector for Load unpacked |

## Upgrade Notes

- The 1.5.0 app upgrades the existing `downman` package in place and preserves app state under `~/.local/share/DownMan`.
- Reload or reinstall the browser connector after upgrading; existing pairing is unaffected.
- In Firefox, open the signed XPI and confirm installation.
- In Chromium, extract the ZIP, open `chrome://extensions`, enable Developer mode, and choose **Load unpacked**.
- If DownMan was previously registered as the handler for magnet/torrent files, no action is needed. Otherwise, use the new "Set as default" button in Settings > Automation.

## Install

Debian/Ubuntu:

```bash
sudo apt install ./downman_1.5.0_amd64.deb
```

AppImage:

```bash
sudo apt install aria2 ffmpeg libfuse2t64   # libfuse2 on releases older than Ubuntu 24.04
chmod +x ./downman_1.5.0_amd64.AppImage
./downman_1.5.0_amd64.AppImage
```

Ubuntu 24.04 and later ship only FUSE 3, which the AppImage runtime cannot use. Install
`libfuse2t64` alongside `aria2` and `ffmpeg`, or use the `.deb`, which has no FUSE requirement.

See [CHANGELOG.md](../../CHANGELOG.md) for the complete change list. Verify downloads with `sha256sum -c SHA256SUMS.txt`.
