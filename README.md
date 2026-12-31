<p align="center">
  <img src="branding/logo.png" alt="DownMan" width="200">
</p>

<p align="center">
  <a href="https://snapcraft.io/downman"><img alt="Get it from the Snap Store" src="https://snapcraft.io/static/images/badges/en/snap-store-black.svg"></a>
</p>

<p align="center">
  <a href="https://snapcraft.io/downman"><img alt="Snap Store version" src="https://img.shields.io/snapcraft/v/downman/latest/stable?logo=snapcraft"></a>
  <a href="https://github.com/rai-himanshu07/DownMan/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/rai-himanshu07/DownMan"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Linux x86_64" src="https://img.shields.io/badge/platform-Linux%20x86__64-informational">
</p>

A modern, low‑footprint **download manager for Linux**, built on the
[aria2](https://aria2.github.io/) engine — a fast, click‑to‑grab download experience with a custom UI,
torrent/magnet support, smart media capture, and companion browser extensions.

> Personal project. Target platform: Ubuntu 26.04 / GNOME 50 (x86_64).
>
> **Note:** Built with heavy use of AI coding agents — architecture, feature decisions, testing, and review are human (mine).

---

## Install (the easy way)

Just want to use DownMan? Here's the simplest way to install it on **Ubuntu** (or any
Debian‑based Linux) with the `.deb` package — no Linux experience needed.

1. **Download** the latest `downman_…_amd64.deb` from the
   [**Releases**](https://github.com/rai-himanshu07/DownMan/releases) page.
2. **Open the folder** you saved it in (usually **Downloads**), right‑click an empty
   spot, and choose **"Open Terminal Here."**
3. **Copy‑paste this one line** and press <kbd>Enter</kbd>. When it asks for your password,
   type it (it stays invisible as you type — that's normal) and press <kbd>Enter</kbd> again:
   ```bash
   sudo apt install ./downman_*_amd64.deb
   ```
4. **Launch DownMan** — open *Activities* / the app grid and search for **"DownMan."**

That's it! The installer automatically pulls in the two helper tools DownMan needs
(`aria2` and `ffmpeg`), so there's nothing else to set up.

> **Tip:** You can also just **double‑click** the `.deb` file to open it in your software
> installer and press **Install**. If no Install button appears (some Ubuntu versions can't
> install local `.deb` files this way), use the one‑line command above instead.

**Update** later by downloading the newer `.deb` and running the same command.
**Uninstall** any time with `sudo apt remove downman`.

---

## Install from the Snap Store

DownMan is also on the [Snap Store](https://snapcraft.io/downman) for any snap-enabled
distribution, and the snap updates itself. It is one command:

```bash
sudo snap install downman
```

Then open **DownMan** from the app grid. Remove it with `sudo snap remove downman`.

The snap is strictly confined. Downloading, torrents, and browser-extension capture work straight
away. A few optional features need access that you grant once with `snap connect`:

| To use… | Run once |
| --- | --- |
| Signed-in video sites with **Firefox** cookies | `sudo snap connect downman:read-firefox-secrets` |
| Signed-in video sites with **Chrome** cookies | `sudo snap connect downman:read-chrome-secrets` and `sudo snap connect downman:password-manager-service` |
| Cookies from Chromium, Brave, Edge, Vivaldi or Opera | the same two commands, with `read-chromium-secrets`, `read-brave-secrets`, `read-edge-secrets`, `read-vivaldi-secrets` or `read-opera-secrets` |
| Suspend or shut down when downloads finish | `sudo snap connect downman:shutdown` |
| Save downloads to a USB drive or other media | `sudo snap connect downman:removable-media` |
| Pause on metered connections | `sudo snap connect downman:network-manager-observe` |

Each `read-…-secrets` permission is read-only and covers one browser's profile folder, so grant
only the browser you use. DownMan reads just that browser's cookie database, and only when you pick
the browser under *Settings → Automation → Cookies from browser*; the app shows the exact command
for your choice. Chromium-family browsers also need `password-manager-service` to decrypt their
cookies, and Firefox does not. The reasoning, and what each permission can see, is in
[ADR‑0019](docs/adr/0019-snap-packaging.md).

> **Snap or `.deb`?** Both are the same app. The `.deb` has no sandbox, so nothing above needs
> connecting; the snap trades a few one-time commands for automatic updates and confinement.

---

## Screenshots

<p align="center">
  <img src="docs/screenshots/main.png" alt="DownMan — downloads view" width="840">
</p>
<p align="center">
  <img src="docs/screenshots/capture.png" alt="Add downloads dialog" width="415">
  &nbsp;
  <img src="docs/screenshots/settings.png" alt="Settings" width="415">
</p>

---

## Highlights

- **aria2 engine** — HTTP/FTP, **torrent**, **magnet**, multi‑connection (16 splits/server).
- **Custom UI** — Tauri 2 + React; dark/light "aurora" design system, lightweight (system WebView, no Chromium bundle).
- **One-click media downloads** — a Download button appears on the media you point at; a
  frame-scoped candidate ledger correlates blob/MSE network traffic with that player and asks when
  multiple sources are equally plausible. HLS/DASH are merged to `.mp4` via ffmpeg.
- **Site video capture** — page URLs from 1800+ sites are resolved by **yt‑dlp**
  with optional browser cookies; supported video sites also offer an explicit quality picker. DRM sites are not supported.
- **Profiles & media policy** — reusable presets cover quality, codecs, audio, subtitles,
  SponsorBlock, metadata, output, clip ranges, live streams, and network defaults; queued jobs keep
  an immutable policy snapshot.
- **Collections & library** — inspect large playlists/channels in bounded pages, review and select
  items, skip completed archive identities, synchronize repeated imports, and export M3U playlists.
- **Follows & search** — poll channels/playlists into a review inbox (or opt into bounded
  auto-download), and search/select media through paged yt-dlp results.
- **Auto‑organization** — completed files sorted into `Video / Audio / Images / Documents / Archives / Other`.
- **Browser bridge** — Chromium + Firefox MV3 extensions pair once with the app, then use an
  authenticated local HTTP endpoint to capture configured file types such as ZIP/EXE after redirects.
- **Queue control & schedules** — pause/resume per item and selected items across aria2 and yt-dlp,
  plus backend-owned global/queue/job windows and per-job network overrides that work while hidden.
- **Integrity & mirrors** — checksum verification (MD5 / SHA‑1 / SHA‑256 / SHA‑512), automatically
  after completion or on demand; multi‑source and **Metalink** downloads; `SHA256SUMS` for releases.
- **Duplicate detection** — re‑adding a URL already in the list prompts *Skip / Add anyway*.
- **Per‑download actions** — pick an on‑complete action (open file · reveal folder · run a command)
  for an individual download, overriding the global default.
- **Light & dark themes** — variable‑driven; toggle in *Settings → Appearance*, with accent presets
  and a compact density.

---

## Resource use

DownMan uses the web view your system provides (WebKitGTK) instead of bundling a browser, which
keeps the download small. The web view still runs as DownMan's own processes while the app is open,
so it is counted in the total below.

| Approximate memory (MB)                        | Window open | In the tray |
| ---------------------------------------------- | ----------: | ----------: |
| DownMan itself (Rust core and window toolkit)  |         130 |         139 |
| System web view, running the interface         |         171 |         122 |
| aria2 download engine                          |           7 |           7 |
| **Total**                                      |    **~310** |    **~270** |
| Idle CPU (share of one core)                   |        0.5% |        0.1% |

Measured once with the 1.5.1 native build on Ubuntu 26.04 (Wayland), with an empty profile and no
downloads; "In the tray" means started hidden, as autostart does. Memory is proportional set size
(PSS), which splits shared libraries between the programs using them. Expect different figures on
other systems and with the Snap, and more while downloads run, especially media downloads that use
yt-dlp and ffmpeg.

---

## Quick start (development)

```bash
npm install          # frontend + Tauri CLI
npm run app          # tauri dev — launches the window, starts aria2 + bridge
```

The app writes downloads to `~/Downloads/DownMan/` and keeps app-owned state under
`~/.local/share/DownMan/`.

## Build a package

```bash
npm run app:build -- --bundles deb appimage   # → src-tauri/target/release/bundle/{deb,appimage}/

# .deb — pulls in aria2 + ffmpeg automatically:
sudo apt install ./src-tauri/target/release/bundle/deb/downman_1.5.1_amd64.deb

# AppImage — portable, but install its runtime tools yourself first:
sudo apt install aria2 ffmpeg libfuse2t64   # libfuse2 on releases older than Ubuntu 24.04
chmod +x ./src-tauri/target/release/bundle/appimage/downman_1.5.1_amd64.AppImage
./src-tauri/target/release/bundle/appimage/downman_1.5.1_amd64.AppImage
```

> **AppImage note:** the AppImage bundles the app + the WebKit/GTK runtime, but **not** `aria2`/`ffmpeg`
> — DownMan launches those from `PATH`, so install both once via your package manager. The `.deb`
> handles this for you through its declared dependencies. Ubuntu 24.04+ ships only FUSE 3, so the
> AppImage runtime also needs `libfuse2t64`; without it the AppImage exits with
> `dlopen(): error loading libfuse.so.2`.

> Release checksums: `npm run release` builds the bundles then writes `SHA256SUMS`
> (or `npm run checksums` against an existing build); verify with `sha256sum -c SHA256SUMS`.

> Build profile note: release uses `lto = false`, `codegen-units = 16` on purpose.
> See [ADR‑0008](docs/adr/0008-release-build-profile.md) — LTO + 1 codegen unit hangs on the GTK/WebKit crates.

## Install the browser extension

The connector ships with the app — you do not need to build it. Installing the `.deb` puts every
browser package under `/usr/lib/downman/extensions/`.

**Firefox** — install the AMO-signed add-on, which stays installed permanently:

- Installed from the `.deb`: open `/usr/lib/downman/extensions/DownMan-signed.xpi` in Firefox.
- Installed from the Snap: the same files are under `/snap/downman/current/usr/lib/downman/extensions/`
  (copy `DownMan-signed.xpi` to your home folder first if your browser cannot open files under `/snap`).
- Otherwise: download `downman-1.5.1-firefox.xpi` from the
  [latest release](https://github.com/rai-himanshu07/DownMan/releases/latest) and open it in Firefox.

Confirm the installation prompt. The add-on does not update itself: after upgrading DownMan, open the
new signed `.xpi` the same way (in Chromium, reload the extension on `chrome://extensions`).
Do **not** use `DownMan.xpi` — it is unsigned and Firefox will
refuse it outside developer mode.

**Chromium** (Chrome/Brave/Edge) — there is no Web Store listing, so open `chrome://extensions` and
enable *Developer mode* first:

- Installed from the `.deb`: choose *Load unpacked* and select `/usr/lib/downman/extensions/`.
- Installed from the Snap: choose *Load unpacked* and select `/snap/downman/current/usr/lib/downman/extensions/`.
- Otherwise: download `downman-1.5.1-chrome.zip` from the
  [latest release](https://github.com/rai-himanshu07/DownMan/releases/latest) and either drag the
  ZIP onto the `chrome://extensions` page, or extract it and *Load unpacked* the extracted folder.

### Build the extension yourself

For development, `npm run build:ext` writes `extensions/DownMan.zip` and `extensions/DownMan.xpi`:

- **Chromium**: *Load unpacked* the `extensions/` folder directly.
- **Firefox**: open `about:debugging#/runtime/this-firefox`, choose *Load Temporary Add‑on*, and
  select `extensions/DownMan.xpi`. It is removed when Firefox closes; `npm run sign:ext` produces
  the permanently installable signed XPI.

The extension defaults to the app endpoint `http://127.0.0.1:6802` (configurable in its options page).
After loading or updating it, open *DownMan → Settings → Browser*, click **Allow extension pairing**,
then click **Pair with DownMan** in the extension popup within 60 seconds. Each window pairs one
browser; Settings names it and offers **Pair another browser** for the next one.

### Downloads that need you to be signed in

Some downloads only work while you are logged in to the site (for example Google Photos'
*Download all*). By default DownMan leaves these to the browser: you will see
**"DownMan left this download in Chrome — Authenticated takeover is disabled"**, and DownMan then
imports the finished file from your Downloads folder (asking first if browser download
confirmations are on). This is expected, not an error.

To let DownMan download them itself instead, turn on *DownMan → Settings → Browser → Browser
interception → **Replay authenticated GET requests in DownMan***. The browser's cookies and
authorization headers are then replayed for that one transfer. They are kept in memory only and
never written to aria2 sessions, the database, history, logs, or process arguments. Only plain GET
downloads can be replayed; POST downloads always stay with the browser. Details:
[ADR-0016](docs/adr/0016-ephemeral-authenticated-browser-takeover.md).

---

## Known issues

A cosmetic first-launch quirk, mostly on Linux desktops (GNOME/Wayland in particular):

- **Tray label missing on first start.** The system-tray icon may appear without its text/label the
  very first time DownMan launches — DownMan can publish its tray item before the desktop's
  AppIndicator/StatusNotifier host has finished registering it, so the label renders empty. Quitting
  and relaunching DownMan (or restarting the tray/panel) brings the label back.

---

## Repository layout

```
DownMan/
├── index.html, vite.config.ts, tailwind.config.js   # frontend tooling
├── src/                     # React UI
│   ├── App.tsx, main.tsx, store.ts, index.css
│   ├── lib/                 # api (Tauri invoke wrappers) + formatters
│   └── components/          # Sidebar, TopBar, DownloadCard, AddModal, SettingsView, icons
├── src-tauri/               # Rust core
│   ├── src/lib.rs           # commands, engine spawn, HTTP bridge
│   ├── src/aria2.rs         # aria2 JSON-RPC client
│   ├── src/state_db.rs      # SQLite migrations and legacy backup
│   ├── src/profiles.rs      # reusable download profiles
│   ├── src/media_policy.rs  # validation + aria2/yt-dlp policy arguments
│   ├── src/collections.rs   # paged playlist/channel inspection
│   ├── src/preflight.rs     # bulk URL review and estimates
│   ├── src/archive.rs       # completed-media identity and M3U export
│   ├── src/scheduler.rs     # backend schedule and network policy
│   ├── src/subscriptions.rs # follows, seen state, and review inbox
│   ├── src/search.rs        # bounded media search sessions
│   ├── binaries/            # local build staging (gitignored); aria2/ffmpeg are runtime deps
│   └── tauri.conf.json, Cargo.toml, capabilities/
├── extensions/              # MV3 browser extension (Chromium + Firefox)
└── docs/                    # architecture + ADRs (this documentation)
```

## Documentation

- [Architecture overview](docs/ARCHITECTURE.md)
- [Architecture Decision Records](docs/adr/README.md)
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md)

## License

DownMan is released under the **[MIT License](LICENSE)** — free to use, modify, and distribute,
including in commercial products, provided *as is* with no warranty. Just keep the copyright and
license notice.

You remain solely responsible for how you use it — including compliance with the terms of service of any
site you access, the copyright and licensing of any content you download, and the laws of your
jurisdiction. DownMan does not circumvent DRM.

The tools DownMan runs as separate processes — **aria2** (GPL‑2.0‑or‑later), **FFmpeg** (LGPL/GPL),
**yt‑dlp** (Unlicense) — are not bundled in the `.deb` or AppImage; the Snap includes aria2, FFmpeg and
Node.js. Attribution for these and for the libraries compiled into DownMan's binaries is in [`THIRD-PARTY-LICENSES.md`](THIRD-PARTY-LICENSES.md).

## Credits

Created and maintained by **Himanshu Rai** — [@rai‑himanshu07](https://github.com/rai-himanshu07).

DownMan stands on the shoulders of excellent open‑source projects; thank you to the maintainers of
[aria2](https://aria2.github.io/), [yt‑dlp](https://github.com/yt-dlp/yt-dlp),
[FFmpeg](https://ffmpeg.org/), and [Tauri](https://tauri.app/).
