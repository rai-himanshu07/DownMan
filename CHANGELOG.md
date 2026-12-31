# Changelog

All notable changes to DownMan are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project aims to follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Security

- Update the bundled SQLite from 3.50.2 to 3.55.0 (`rusqlite` 0.37 to 0.44) to fix
  CVE-2026-119375 (RUSTSEC-2026-0459). The state database schema is unchanged. Building from
  source now needs Rust 1.89 or newer.

## [1.5.1] — 2026-12-31

### Security

- Update `tiny_http`, `rustls`, `h2`, `url`, `serde_json`, `zbus`, `cookie` and other dependencies
  with published advisories.
- Pass `--` before URLs given to yt-dlp, and only look for yt-dlp in a relative `binaries/` folder
  in debug builds.
- The extension ignores script-generated clicks on its page button.
- Document that aria2's session file holds passwords and cookies of unfinished downloads in plain
  text, and that the optional remote web UI listens on the whole network over plain HTTP.

### Added

- Publish DownMan on the Snap Store (`sudo snap install downman`, 1.5.0 in `latest/stable`).
  The README now covers installing the snap and the optional permissions it needs, and shows the
  Snap Store badge.

### Fixed

- Window minimise, maximise and close buttons work on native Wayland (including the Snap) on first
  open and after reopening (Tauri 2.12.7).
- The extension's close button stays closed on embedded videos instead of reappearing at once, and
  is large enough that a near miss no longer starts a download.
- Settings shows which browser paired and offers to pair another; the bridge is no longer reported
  as running when its port could not be opened.
- Rename and Move no longer overwrite an existing file, and report failures.
- A crash while saving no longer risks truncating the download history.
- Snap installs are no longer told to update from GitHub, and the extension folder shown in
  Settings survives snap updates.
- Restore importing of files the browser finished downloading itself (`blob:` downloads, and
  authenticated downloads left in the browser while takeover is off). 1.5.0 checked them against
  DownMan's own save folder (`~/Downloads/DownMan`) instead of the user's Downloads folder, so every
  import failed with "browser file must be a regular file inside Downloads". Confined Snap builds
  now resolve that folder from the real home rather than the remapped one.

### Changed

- Use Snap's supported per-user autostart mechanism instead of requesting write access to
  `~/.config/autostart`.
- Remove Snap access to `~/.config/mimeapps.list` and `~/.config/monitors.xml`. Confined builds
  now leave default-app selection and Wayland window placement to the desktop environment.
- Split the read-only browser profile permission into one per browser (`read-firefox-secrets`,
  `read-chrome-secrets`, `read-chromium-secrets`, `read-brave-secrets`, `read-edge-secrets`,
  `read-vivaldi-secrets`, `read-opera-secrets`), so a Snap user can grant only the browser they use
  for authenticated downloads. The `-secrets` suffix makes the sensitive purpose explicit at manual
  connection time, and `snapcraft.yaml` and the Store listing document exactly what each exposes
  and why it cannot be narrowed. In Snap builds, every place a cookie browser can be chosen
  (Settings, followed sources, per-download overrides) shows the `sudo snap connect` command for
  the selected browser.
- Show why the Add dialog's *Video & subtitles…* quality list could not load (for example an
  unreadable browser profile) instead of silently showing an empty list.
- Let the Firefox permission reach Firefox profiles in every location yt-dlp searches: the XDG
  location used by new installs, Ubuntu's Firefox snap, and Flatpak. Previously only
  `~/.mozilla/firefox` was readable, so cookies from those installs could not be used.

## [1.5.0] — 2026-08-24

### Added

- Confirm dialog for torrents and magnets, matching what other downloads already get: a
  file list with per-file selection and a destination-folder picker, shown for `.torrent`
  files immediately and for magnet links once their metadata resolves.
- Duplicate detection for torrents and magnets by info hash, from every entry point —
  opening a magnet link or `.torrent` file, the browser extension, a link copied to the
  clipboard, bulk URL import, and manually pasted links. Re-adding something already
  downloading or already downloaded is now caught and reported instead of silently
  restarting it from scratch.
- One-click "Set DownMan as default" for magnet links and `.torrent`/`.metalink` files, in
  Settings > Automation and as a new first-run setup step. Once set, clicking a magnet link
  or opening one of these files anywhere on the system opens it directly in DownMan.

### Changed

- Opening a new torrent/magnet, site grab, or other download now switches to the relevant
  view (Torrents / Site Grab / All) instead of staying on whatever view was previously open.

### Fixed

- Center the window on the correct primary monitor at launch on multi-monitor Linux setups,
  instead of an arbitrary or wrong-screen position.
- Stop the taskbar/dock icon from getting stuck in a persistent "attention requested" wobble.
- Make single-instance detection (refusing to start a second copy of DownMan) work reliably
  under Snap confinement, where the previous D-Bus-based check silently never fired.
- Make sleep prevention and shutdown/suspend-when-done take effect reliably under Snap
  confinement, including a timing bug where a very fast download could complete before
  shutdown had a chance to trigger.
- Persist and correctly re-apply Settings (ask before download, clipboard monitoring, pause
  on metered networks, keep system awake, auto-extract archives, auto-organize into folders,
  shutdown when done) and performance/network settings (connections, concurrency, speed
  limits, proxy, headers) across app restarts.
- Retry now works for magnet-only torrents, not just ones with a direct web-seed URL.
- Keep a torrent visible and recoverable instead of silently disappearing from the list
  after certain destination-file conflicts.
- Make "Open folder" fall back to a working alternative when the primary method fails.
- Make run-at-startup and browser-cookie-based imports more reliable under Snap confinement.
- Collapse the Discovery sidebar section by default on a fresh install.

## [1.4.0] — 2026-08-16

### Added

- Group Site Grabs by crawl session. The Site Grabs view shows a parent row that
  expands to the on-disk site structure or a flat file list, with pause, retry,
  remove, delete, and open-folder actions. Older grabs without a session id are
  recovered from `SiteGrab/<host>` and the grabbed-URL map.
- Collect files from the page already open in the browser. "Grab files from this
  page" now sends the images and direct file links present in the rendered
  document, so pages that build their URLs in JavaScript no longer depend on a
  fresh server-side crawl. The extension only reports URLs; DownMan still
  performs every download, and typed URLs still crawl as before.

### Changed

- Move About & diagnostics from the sidebar into a Settings tab, and collapse the
  Discovery group (Follows, Library) so the sidebar stays short.
- Show the number of unread Review Inbox items next to Follows.

### Fixed

- Keep an explicitly chosen destination when a download is retried. The
  replacement job inherits the original folder instead of being auto-sorted into
  a category folder, so retried Site Grab files stay inside their site tree.
- Preserve checksum, profile snapshot, schedule, and on-complete metadata when a
  retry resolves to a download that is already queued.
- Keep a retried download visible in place instead of removing its row and
  re-adding it after the next poll.
- Retry only the failed files in a site grab instead of probing every child.
- Release a download's explicit-destination marker when it leaves the list.
- Handle rate limiting during a site grab. A `429`/`503` reply is retried once
  after the site's `Retry-After` delay, the rest of that crawl is slowed to match,
  and the message explains the wait instead of reporting a bare status code.
  Sign-in responses now say that cookies can be supplied under Advanced.
- Report a readable message when a window has no engine to call, instead of
  surfacing an internal `invoke` type error.

### Packaging

- The bridge protocol is now version 4. `POST /grab` accepts an optional list of
  file URLs read from the rendered page; older connectors that omit it continue
  to work and fall back to the crawl.

## [1.3.0] — 2026-07-30

### Added

- Add opt-in authenticated browser takeover for GET downloads. The extension correlates
  request/response evidence, sends only the exact bounded request headers over the paired bridge,
  and cancels the browser copy only after the native response and initial payload bytes validate.

### Fixed

- Read the installed package version at runtime in About and copied diagnostics instead of showing
  a stale hardcoded `1.2.0` label after upgrading to 1.3.0.
- Stop calling Chromium's filename `suggest()` callback after DownMan has already canceled and
  erased the provisional browser row, eliminating the extension-level `Invalid downloadId` error.
  Fallback and cancellation-failure paths still release filename ownership normally.
- Detect media inside open custom-element shadow roots with composed-tree ancestry, recursive
  lifecycle observation, overlay-aware point hit testing, and composed context-menu paths. This
  restores exact-player controls for players such as Reddit's `<shreddit-player>` without host
  selectors, and canonicalizes `/comments/<id>/…` detail-page identities as bound fallbacks.
- Stop wrapping every page `fetch` and XHR call in the MAIN-world MSE probe. Passive Resource
  Timing now supplies bounded media ownership evidence, so unrelated site preload warnings are no
  longer attributed to DownMan while the resolver's webRequest-only URL gate remains intact.
- Bound generated and browser-provided output names below the filesystem's 255-byte component
  limit with room for engine control/partial suffixes, preserving extensions and collision suffixes,
  and use browser/probed MIME evidence for opaque extensionless downloads such as multi-photo archives.
- Replace authenticated-download host lists with passive capability classification. Non-GET,
  disabled, or unverified requests stay browser-owned and import after completion;
  sign-in HTML masquerading as a file is rejected before native ownership or local import.
- Pause configured browser downloads before waiting briefly for late response evidence, scope
  credentials to the exact redirect hop with the final URL authoritative, prioritize Cookie and
  Authorization inside the bounded header budget, and expose a secret-free in-memory takeover
  trace so native rejection reasons are observable instead of silently resuming Chrome.
- Stage a validated authenticated response in memory and show the normal confirmation sheet before
  creating its task or output file. Cancel drops the prepared response and credentials; Download
  later creates a paused native task. Authenticated prompts ignore remembered category auto-save
  rules when global confirmations are enabled.
- Preserve the first authenticated request when it wakes a fresh extension worker before `/rules`
  finishes loading or after a failed policy warm-up leaves policy unknown. Bounded headers are
  held only in memory until policy resolves and purged immediately if takeover is explicitly
  disabled or remains unavailable; a terminal browser fallback is not paused or classified twice.

### Security

- Keep Cookie and Authorization values memory-only: they are never written to extension session
  storage, aria2 sessions, SQLite/history, logs, or process arguments, and are dropped when the
  one-shot native transfer ends. Redirects are rejected to prevent cross-origin credential replay.

## [1.2.0] — 2026-07-24

### Added

- Add one-time, user-approved browser-extension pairing with a persisted capability token,
  rotation/revocation controls, protocol metadata, and authenticated bridge task actions.
- Add pause/resume/retry/open/reveal controls to the extension popup.
- Add bounded MAIN-world MediaSource ownership evidence that correlates network URLs with the
  exact player consuming them, without capturing media bodies or introducing unobserved URLs.
- Add bounded URL-pattern expansion to bulk preflight, including padded/stepped number ranges,
  letter ranges, enumerations, escaping, and a hard 10,000-item limit.
- Add guarded source-URL editing for paused single-file HTTP downloads. Partial data is reused
  only when both sources prove the same strong ETag and size; otherwise restart requires explicit
  confirmation and preserves task policy/queue metadata plus a bounded edit-history lineage.
- Add a daily, notification-only app release check and a manual About-page check; DownMan never
  downloads or installs an app update without the user.

### Changed

- Move app-owned state from the download folder to `~/.local/share/DownMan`, with an atomic,
  integrity-checked, non-destructive migration that leaves the old state available as backup.
- Cache global schedule policy in the backend, suspend frontend snapshots while hidden, share
  monitor statistics, and reap completion-command children instead of repeatedly opening SQLite
  or leaving helper processes behind.

### Fixed

- Keep login startup in the tray/background and automatically repair enabled 1.1 autostart entries
  that omitted `--hidden`, while preserving entries the desktop session has explicitly disabled.
- Retry transient media TLS/curl connection failures once and hand browser-resolved direct media
  from aria2 to yt-dlp when aria2's GnuTLS transport cannot establish the connection.
- Detect HLS, DASH, HTML, or JSON responses masquerading as completed audio/video files. HLS/DASH
  responses retry once through ffmpeg with the matching forced demuxer instead of leaving a tiny
  playlist file marked as a successful download.
- Preserve manifest/page routing evidence even when a stream URL has a misleading direct-media
  suffix such as `.mp4`.
- Show the resolved media title before transfer and report live bytes, elapsed media time, and
  processing speed while ffmpeg recovers a stream whose total size is unknown.
- Mark yt-dlp size estimates as approximate, allow revised estimates to move down as well as up,
  and accumulate only bytes actually downloaded when video/audio progress counters restart.

### Security

- Require the bridge capability token on operational routes while retaining loopback binding,
  webpage-Origin rejection, bounded request bodies, and bounded bridge workers.
- Keep MSE probe output as correlation evidence only: it can bind only URLs independently observed
  by the extension's network ledger.

### Packaging

- The Firefox extension source changed and requires a new Mozilla signature for permanent
  installation; stale signed packages are removed automatically during extension builds.

## [1.1.0] — 2026-07-17

### Added

- Add reusable download profiles with built-in presets, active-profile selection, immutable
  per-job policy snapshots, output rules, and per-download network overrides.
- Add a paged Collection Inspector for playlists and channels with filtering, persistent
  selection, cancellation, archive indicators, and bounded 10,000-item handling.
- Add semantic media policies for quality, container, codec, FPS, audio extraction, subtitles,
  SponsorBlock, metadata, thumbnails, chapters, clip ranges, and live-stream behavior.
- Add bulk URL preflight with normalization, classification, duplicate/conflict review, optional
  size and ETA estimates, and selected-item commit.
- Add extractor archive deduplication, playlist synchronization, and M3U export backed by SQLite.
- Add backend-owned global, queue, and per-job schedules that continue while the UI is hidden,
  plus proxy, headers, user-agent, connection, split, retry, and speed policy overrides.
- Add followed channel/playlist polling with bounded review or opt-in auto-download actions,
  notifications, filters, browser cookies, live overrides, and duplicate suppression.
- Add paged keyword media search with selectable results and profile-aware downloads.
- Add per-download clip and live-stream overrides to the media download dialog.

### Changed

- Introduce a versioned bundled-SQLite state store while preserving and backing up legacy 1.0.1
  files; early 1.1 subscription schemas migrate in place without losing followed sources.
- Promote Profiles, Library, Follows, and Search workflows into the main desktop interface.
- Consolidate the media archive into the single Library view (dropping the duplicate Settings
  tab) and wrap the Settings tab strip instead of scrolling it horizontally.

### Fixed

- Treat an end-only clip as an absolute range from zero instead of yt-dlp's relative
  "last N seconds" syntax.
- Trap focus and expose modal, tab, and active-profile state to assistive technology across the
  confirmation dialog and new 1.1 workspaces.
- Capture the exact clicked video in a busy social feed by preferring its own media manifest, so a
  quoted or embedded post's video is no longer downloaded instead.

## [1.0.1] — 2026-07-17

### Added

- Automatically add file extensions introduced in Categories to browser auto-capture and
  report which types were added.
- Enable separate production and development Content Security Policies for the Tauri WebView.

### Fixed

- Leave unconfigured, extensionless, small, blocked, and offline-fallback downloads with the
  browser while keeping its download UI visible; configured JSON files now preserve the
  browser-resolved filename when handed to DownMan.
- Bound browser-extension and aria2 requests, make bridge handling concurrent and size-limited,
  invalidate stale endpoint rules, and prevent a slow request from blocking browser downloads.
- Start silently at login, keep duplicate hidden launches silent, render tray labels on first
  launch, and synchronize the tray speed-limit check state.
- Clean up aria2, yt-dlp, ffmpeg, and sleep-inhibitor processes on normal exit or parent crash,
  without terminating unrelated aria2 instances.
- Keep deleted queue assignments under Main queue controls and safely quote autostart paths.
- Re-resolve selected video qualities by height instead of reusing session-specific format IDs,
  preventing an available 480p selection from failing as "Requested format is not available."
- Persist and validate performance settings, provide one consistent browser-rule save path, and
  keep category controls and save feedback usable at narrow widths.

### Maintenance

- Apply standard Rust formatting and resolve all Clippy warnings; strict Clippy now passes with
  warnings treated as errors.

## [1.0.0] — 2026-07-15

First stable release. Consolidates the host-agnostic media resolver and cross-site capture
into a 1.0 milestone.

### Added

- Download the exact clicked video on posts that contain several videos: each player's
  poster/manifest media ID is matched to its own HLS manifest, so a post that shows a main
  video plus an embedded or related video (or several videos) downloads the one you clicked.
- Read browser cookies automatically from the browser the extension runs in, so logged-in,
  private, and age-restricted content works without extra setup; an explicit "Don't use
  cookies" option remains on the extension options page.
- Hide Chrome's own download bubble while interception is active so handed-off downloads no
  longer flash a vanishing entry; it is restored when interception is off or DownMan closes.

### Changed

- Bind a permalink only within the clicked video's own post unit, so an embedded or related
  video is never attributed to the outer post, and refuse rather than guess when a nested
  video exposes no permalink of its own.
- Keep a structurally bound permalink and the clicked video's own manifest in the candidate
  bundle even when a busy feed surfaces many unrelated players' streams.
- Normalize the various post and permalink URL shapes through one host-neutral identity
  classifier and sync interception file types from the app within ~15 seconds.

### Packaging

- Produce an AMO-clean Firefox package: rewrite the background to an event page and strip the
  Chromium-only `key` and `downloads.shelf`/`downloads.ui` permissions.

## [0.1.4] — 2026-07-11

### Changed

- Replace site-specific media URL guessing with a versioned media-intent resolver that correlates
  the chosen player with recent frame-scoped network evidence.
- Rank direct files, HLS/DASH manifests, and page-extractor fallbacks by deterministic evidence;
  ambiguous matches now show a source chooser instead of silently selecting the newest request.
- Preserve a bounded, expiring candidate ledger across MV3 service-worker suspension, while keeping
  signed download URLs unchanged and using canonical URLs only for deduplication.
- Send ranked candidate bundles to the Rust bridge, where one route planner selects aria2 or yt-dlp
  and advances to the next candidate when an engine rejects a source.
- Replace separate Speed/Time-left table columns with live transfer information and one sortable
  Date/time column for added and completed timestamps.
- Rebalance the table around a readable Name column, fold active speed/ETA into compact Status,
  and move Queue assignment from every row into Properties.
- Let Settings use the available content width and keep its eight tabs on one adaptive row as the
  window expands.
- Preserve each Settings tab label at narrow widths and scroll the tab strip horizontally instead
  of wrapping or overlapping text.
- Use one persisted browser-interception rule set across the app, extension popup, and options page;
  matching downloads are captured through Chromium and Firefox download events.

### Fixed

- Detect already-playing and overlay-covered videos without requiring users to pause and replay.
- Reject byte-range media fragments that produced unplayable social-feed files, and prefer nearby
  semantic page links as generic extractor fallbacks without website-specific selectors.
- Submit a lone page-extractor fallback directly instead of showing a one-item source chooser.
- Give every yt-dlp run a collision-safe output name so repeated quality selections cannot report an
  older file as a newly completed download.
- Pause, resume, and remove yt-dlp/ffmpeg process groups from row, selected, global, tray, and remote
  controls.
- Switch row and card Pause/Resume status and icons optimistically, with rollback if the backend
  rejects the command, instead of waiting for the next snapshot poll.
- Make failed retries replace their predecessor instead of adding another row; collapse and remove
  legacy failed retry chains while preserving successful/completed downloads.
- Repair malformed retry output names derived from signed query parameters such as
  `&Filename=...`, and make retry requests idempotent when a successor is already running.
- Capture configured `.exe`, `.zip`, redirected downloads, and manually added extensions reliably;
  DownMan must accept a handoff before the browser download is canceled.
- Ignore completed/old browser-history events after Chrome restarts, while persisting active capture
  transactions across MV3 service-worker suspension.
- Pause new browser downloads before handing them to DownMan, cancel only after acceptance, and
  resume the browser copy if handoff fails so ZIP/EXE files cannot silently download twice.
- Replace the article-wide feed gate with one host-neutral page-identity classifier and pure
  resolution policy shared by social feeds and ordinary media pages.
- Canonicalize equivalent post and query-based detail URLs; preserve the strongest DOM binding
  when duplicate page candidates merge.
- Submit collection media only from an exact HTTP element source or one uniquely bound post with no
  visibly competing player, preventing extractor failure or timing-only manifests from selecting a
  neighboring feed item.
- Reject audio-only adaptive renditions for video intents and expose at most one unresolved stream
  choice instead of several indistinguishable manifests.
- Treat generic shell page titles as confirmation hints only; unless edited, yt-dlp now supplies
  the real extractor title and resolution for the output filename.
- Capture tiny Markdown downloads while Chromium is holding filename finalization, even when the
  file finishes receiving before the downloads API can pause it.
- Adopt browser-local `blob:` downloads such as GitHub-generated Markdown after Chrome completes
  them: securely move the file from Downloads into its DownMan category, record one completed task,
  and remove the stale Chrome history entry.
- Consume callback-style `downloads.pause/cancel/resume/erase/search` runtime errors across Chrome
  API modes, avoiding stale `Unchecked runtime.lastError: Download must be in progress` reports when
  tiny downloads finish before they can be paused.
- Track multiple recent players per frame and refuse automatic stream selection when concurrent
  playback, a missing bound permalink, or a multi-video post makes identity ambiguous; the button
  asks to open the post instead of downloading a random neighboring video.
- Include MD and DEB in fresh browser-interception defaults; assign MD to Documents and DEB to
  Programs in fresh category defaults without overwriting saved user categories.
- Include extractor uploader/media ID in automatic media filenames so weak social-feed titles remain
  attributable even when the extractor supplies an empty or generic title.
- Surface Site Grabber start, crawl, and download errors; explain zero-result behavior on
  JavaScript/session-heavy sites and distinguish empty filters from empty crawls.
- Show the Site Grabber resource warning on the first Explore click instead of silently returning.
- Reject stale signed Firefox packages whenever extension source or manifest content changes.

## [0.1.3] — 2026-07-11

### Changed

- UI redesign
- Consolidated browser media handling into the per-media **Download** button; removed the
  separate stream pill, detected-stream popup list, page-capture controls, and stream badge.
- Downloads now start directly instead of probing every site for qualities. Supported video sites
  keep an explicit quality picker; social sites use their post/page URL, while ordinary
  blob/MSE players use frame-scoped detected media as an invisible fallback.
- Upgraded the frontend to React 19, Framer Motion 12, TypeScript 7, Vite 8, Tailwind CSS 4,
  Zustand 5, and current Tauri 2 JavaScript packages.
- Migrated the Rust crate to edition 2024 and upgraded reqwest to 0.13, rand to 0.10, dirs to 6,
  Tauri to 2.11.5, and all compatible locked dependencies.
- Refreshed third-party dependency attribution from the current Cargo and npm graphs.
- Added persistent lifetime download statistics with seven-day and category totals, independent
  from removable download history, plus an explicit reset action in Stats.

### Fixed

- Avoid live tooltip mutations on Linux tray hosts, which could intermittently repaint tray-menu
  labels without a visible foreground color.
- Corrected Firefox package guidance and improved keyboard navigation, dialog focus, and offline
  status feedback.

## [0.1.2] — 2026-07-04

Initial public release — a low‑footprint, aria2‑powered download manager for Linux with
a streamlined, click‑to‑grab experience. (Version numbers begin at 0.1.2 so the app and the browser
extension share one version line; the extension's 0.1.0–0.1.1 builds were pre‑release.)

### Added

- **Download engine** — aria2 core: multi‑connection HTTP/FTP, BitTorrent, magnet, and
  Metalink; pause/resume (per item and all), with global and per‑download speed limits.
- **Smart routing** — an evidence‑based router chooses aria2 vs yt‑dlp per download
  (URL shape → DOM context → known‑host list → content‑type probe), so nothing dead‑ends
  and files get correct names and folders — even extensionless URLs.
- **Site & media capture** — yt‑dlp integration for 1800+ sites with a real per‑video
  quality picker, subtitles, SponsorBlock, and optional browser cookies; HLS/DASH stream
  sniffing and merging via FFmpeg.
- **Browser extensions** — Chromium and Firefox (MV3) companions that talk to the app over
  a loopback bridge.
- **Queues & scheduling** — multiple queues with concurrency and speed caps, plus per‑queue
  and global active‑hours windows.
- **Reliability** — automatic retry of transient failures with backoff, checksum
  verification (MD5 / SHA‑1 / SHA‑256 / SHA‑512), safe re‑download, and missing‑file detection.
- **Organization** — automatic sorting into Video / Audio / Images / Documents / Archives,
  editable categories, duplicate detection, per‑download on‑complete actions, archive
  auto‑extract, and optional ClamAV scanning.
- **Linux desktop integration** — a system tray with live speed/count and a speed‑limit toggle,
  dock/launcher progress (Unity LauncherEntry), a sleep inhibitor while downloading, a
  clipboard link watcher, and metered‑connection auto‑pause.
- **Interface** — Tauri 2 + React “aurora” UI, light/dark themes, drag‑and‑drop, keyboard
  shortcuts, history export, and a diagnostics panel.
- **Self‑maintenance** — yt‑dlp auto‑updates on a daily schedule (checksum‑verified), and
  BitTorrent trackers refresh automatically.

### Security

- The local browser bridge (`127.0.0.1:6802`) is **origin‑gated**: requests originating from
  web pages are rejected, so a website cannot drive the download manager. See
  [`SECURITY.md`](SECURITY.md).

[1.3.0]: https://github.com/rai-himanshu07/DownMan/releases/tag/v1.3.0
[1.2.0]: https://github.com/rai-himanshu07/DownMan/releases/tag/v1.2.0
[1.1.0]: https://github.com/rai-himanshu07/DownMan/releases/tag/v1.1.0
[1.0.1]: https://github.com/rai-himanshu07/DownMan/releases/tag/v1.0.1
[1.0.0]: https://github.com/rai-himanshu07/DownMan/releases/tag/v1.0.0
[0.1.4]: https://github.com/rai-himanshu07/DownMan/releases/tag/v0.1.4
[0.1.3]: https://github.com/rai-himanshu07/DownMan/releases/tag/v0.1.3
[0.1.2]: https://github.com/rai-himanshu07/DownMan/releases/tag/v0.1.2
