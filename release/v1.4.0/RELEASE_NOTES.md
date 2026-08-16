# DownMan 1.4.0

DownMan 1.4.0 makes site grabs reviewable as a unit, lets the browser hand over the files it can already see, and keeps a retried download the same download.

## Highlights

- **Site grabs are grouped by crawl session** — the Site Grabs view shows one parent row per grab that expands to the site structure written to disk, or to a flat file list. Pause, resume, retry failed, remove, delete from disk, open the site folder, and select every child for the bulk bar act on the whole grab.
- **Earlier grabs are recovered** — files already under `SiteGrab/<host>` are grouped and labelled as recovered, so existing downloads appear without any migration.
- **Grab files from the page you are on** — "Grab files from this page" now sends the images and direct file links present in the rendered document. Pages that build their URLs in JavaScript no longer depend on a fresh server-side crawl, which also avoids a second round of rate limiting. The connector only reports URLs; DownMan performs every download, applies the selected profile, and organizes the results.
- **Retry keeps the download** — a retried job inherits its original destination instead of being auto-sorted elsewhere, keeps its checksum, profile snapshot, schedule, and on-complete action even when the retry joins an existing queue entry, and stays visible in place instead of disappearing until the next refresh.
- **Rate limiting is handled** — a `429` or `503` is retried once after the site's `Retry-After` delay and the rest of that crawl slows to match, with messages that explain the wait instead of printing a bare status code.
- **Calmer navigation** — About & diagnostics moved into Settings, Follows and Library collapse under Discovery, and the number of unread Review Inbox items is shown next to Follows.

## Downloads

| File | Platform |
| --- | --- |
| `downman_1.4.0_amd64.deb` | Linux desktop app; installs aria2 and ffmpeg dependencies |
| `downman_1.4.0_amd64.AppImage` | Linux portable app; aria2 and ffmpeg must be installed separately |
| `downman-1.4.0-firefox.xpi` | AMO-signed Firefox connector |
| `downman-1.4.0-chrome.zip` | Chrome/Chromium connector for Load unpacked |

## Upgrade Notes

- The 1.4.0 app upgrades the existing `downman` package in place and preserves app state under `~/.local/share/DownMan`.
- Reload or reinstall the browser connector after upgrading. The bridge protocol is now version 4; an older connector keeps working and simply falls back to crawling a page instead of reporting its files.
- In Firefox, open the signed XPI and confirm installation.
- In Chromium, extract the ZIP, open `chrome://extensions`, enable Developer mode, and choose **Load unpacked**.
- Existing pairing is unaffected. Pair again only if the bridge token was revoked or the connector reports that pairing is required.
- Site grabs made before this release appear as recovered sessions grouped by host, because the original crawl boundaries were never recorded.

## Install

Debian/Ubuntu:

```bash
sudo apt install ./downman_1.4.0_amd64.deb
```

AppImage:

```bash
sudo apt install aria2 ffmpeg libfuse2t64   # libfuse2 on releases older than Ubuntu 24.04
chmod +x ./downman_1.4.0_amd64.AppImage
./downman_1.4.0_amd64.AppImage
```

Ubuntu 24.04 and later ship only FUSE 3, which the AppImage runtime cannot use. Install
`libfuse2t64` alongside `aria2` and `ffmpeg`, or use the `.deb`, which has no FUSE requirement.

See [CHANGELOG.md](../../CHANGELOG.md) for the complete change list. Verify downloads with `sha256sum -c SHA256SUMS.txt`.
