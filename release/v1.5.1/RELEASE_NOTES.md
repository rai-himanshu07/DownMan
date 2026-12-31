# DownMan 1.5.1

A fix release: window buttons on Wayland, the browser extension's close button, pairing more than
one browser, and protection against losing files.

## Fixed

- **Window buttons** (minimise, maximise, close) work on native Wayland, including the Snap, on
  first open and after reopening from the tray.
- **Extension close button** stays closed on embedded videos, and a near miss no longer starts a
  download. It returns when the page address changes; right-click download always works.
- **Pairing** — Settings now says which browser paired and offers to pair another.
- **Browser file import** works again. In 1.5.0 every import of a file the browser had already
  downloaded failed.
- **Rename and Move** no longer overwrite an existing file.
- Safer history saving, an honest "Bridge offline" state, and no GitHub update notices in the Snap.

## Security

Dependency updates for published advisories, including the bundled SQLite, and small hardening. Note that aria2 keeps passwords
and cookies of unfinished downloads in its session file in plain text; see
[SECURITY.md](../../SECURITY.md).

## Downloads

| File | Platform |
| --- | --- |
| `downman_1.5.1_amd64.deb` | Linux desktop app; installs aria2 and ffmpeg dependencies |
| `downman_1.5.1_amd64.AppImage` | Linux portable app; aria2 and ffmpeg must be installed separately |
| `downman-1.5.1-firefox.xpi` | AMO-signed Firefox connector |
| `downman-1.5.1-chrome.zip` | Chrome/Chromium connector for Load unpacked |

## Upgrade notes

- **Update the browser extension too** — it does not update itself. In Firefox, open the new signed
  XPI. In Chromium, replace the unpacked folder (or keep the one inside the app) and press reload on
  `chrome://extensions`. Existing pairing is unaffected.
- App state under `~/.local/share/DownMan` is preserved.

See [CHANGELOG.md](../../CHANGELOG.md) for the complete change list. Verify downloads with
`sha256sum -c SHA256SUMS.txt`.
