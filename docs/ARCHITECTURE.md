# Architecture

DownMan has a **React UI** inside a **Tauri/Rust core**, with **aria2** for direct downloads and
**yt-dlp/ffmpeg** for extracted media. Browser **extensions** feed downloads through a local HTTP
bridge. Versioned SQLite state keeps profiles and bounded media workflows independent of the
window lifecycle.

## Component diagram

```mermaid
flowchart TB
    subgraph Browser["Browser (Chromium / Firefox)"]
        EXT["MV3 Extension<br/>background · content · popup"]
    end

    subgraph App["DownMan (Tauri 2)"]
        UI["React UI<br/>Vite · Tailwind · Zustand"]
        CORE["Rust core (src-tauri)<br/>commands · policy · workers"]
        BRIDGE["HTTP bridge<br/>tiny_http :6802"]
        DB[("SQLite state<br/>profiles · workflows · archive")]
    end

    ENGINE["aria2c (system dep)<br/>JSON-RPC :6810"]
    AUTHHTTP["reqwest transfer<br/>ephemeral authenticated GET"]
    YTDLP["yt-dlp<br/>media extraction"]
    FFMPEG["ffmpeg<br/>merge · transcode · clips"]
    FS["~/Downloads/DownMan"]

    UI -->|"invoke() IPC"| CORE
    EXT -->|"POST /add"| BRIDGE
    BRIDGE --> CORE
    CORE <-->|"migrations + transactions"| DB
    CORE -->|"JSON-RPC + token"| ENGINE
    CORE -->|"memory-only request context"| AUTHHTTP
    CORE -->|"spawn bounded jobs"| YTDLP
    CORE -->|"spawn"| FFMPEG
    YTDLP --> FFMPEG
    ENGINE --> FS
    AUTHHTTP --> FS
    YTDLP --> FS
    FFMPEG --> FS
```

## Processes & ports

| Component        | Bind                | Auth                       | Purpose                                   |
| ---------------- | ------------------- | -------------------------- | ----------------------------------------- |
| aria2 JSON‑RPC   | `127.0.0.1:6810`    | random 32‑char secret token | download control (add/pause/status/stat)  |
| Extension bridge | `127.0.0.1:6802`    | capability token + web-page Origin refusal | extension add/rules/list/actions |
| Vite dev server  | `localhost:1420`    | —                          | UI during `tauri dev` only                |

`aria2c` is launched with `--rpc-listen-all=false`, so RPC is reachable only from localhost.
The RPC secret is generated per app launch and never leaves the process.

## Data flow

### Adding a download
1. **From UI** → `AddModal` → `invoke("add_download", { uris, options })` → Rust → `aria2.addUri`.
2. **From browser** → the paired extension sends `X-DownMan-Token` with
    `POST http://127.0.0.1:6802/add` → bridge → `decide_route`
    picks the engine from URL, content-type, and DOM evidence (direct file → aria2; page/stream →
    yt‑dlp; HLS/DASH merged by ffmpeg). Media actions carry a ranked candidate bundle so a failed
    source can advance to the next candidate.

Before either engine starts, Rust resolves the selected or active `DownloadProfile`, validates its
semantic media policy, and stores a full snapshot with the job. Later profile edits therefore do
not change queued work. Per-job schedule and network overrides are applied after the profile, so an
explicit job setting wins without mutating the reusable profile.

Ordinary browser-download interception is transaction-based: only newly-created in-progress items
are eligible; state persists across MV3 worker suspension; completed/history replay events are
ignored. The browser download is paused before handoff, canceled after DownMan accepts it, and
resumed if the bridge rejects the request.

Authenticated interception is capability-based rather than host-based. The extension passively
correlates request and response headers by request ID. When the user has opted in, a credentialed
GET can use `POST /takeover`: the paired bridge receives a bounded one-shot header set,
and reqwest replays the final URL with redirects disabled and identity encoding. The native response
itself becomes the transfer; MIME, reported size and ETag when available, output allocation, and
initial payload signature validate before the bridge returns `accepted`. Byte ranges are used for
interruption recovery when available but are not required. Only then does the
extension cancel the browser copy. Opaque claim IDs and `/takeover/status` resolve bridge timeouts
and MV3 worker restarts without putting credentials in browser session storage.

When browser confirmations are enabled, `accepted` means the validated response and its first bytes
are staged in native memory, not that a visible task has started. DownMan opens the existing
confirmation sheet with a forced prompt even when that category has a remembered auto-save rule.
Download allocates the selected output and starts the response; Download later creates it paused;
Cancel drops the response and ephemeral headers without creating a task or file.

Request correlation is scoped to `(request ID, exact redirect-hop URL)`, and a distinct final URL
never falls back to credentials from the origin hop. The extension pauses the provisional browser
item before waiting up to 500 ms for late response evidence. A bounded in-memory diagnostic ring
records only stage codes, booleans, outcomes, and sanitized reasons; URLs and request headers are
not accepted by that trace.

At service-worker startup, request events can arrive before the asynchronous rules fetch returns,
and a failed warm-up can leave policy unknown until the next interception refresh. While policy is
unknown, bounded replay headers may be retained in memory. An explicitly disabled or repeatedly
unavailable result immediately purges all captured values; a confirmed opt-in keeps only the
bounded contexts needed for negotiation.

POST, disabled, mismatched, and otherwise unreplayable requests remain browser-owned.
The extension imports their completed local file through the same constrained browser-local path.
Cookie and Authorization values remain only in extension/native memory for the transfer lifetime;
they never enter aria2 sessions, SQLite/history, logs, or process arguments.

Browser-local `blob:` downloads cannot be fetched by aria2. For those, the extension lets Chrome
finish, then asks the local bridge to adopt the completed path. Rust accepts only canonical regular
files below the user's Downloads directory, moves the file into the configured category, records it
as completed, and the extension removes the obsolete Chrome history row.

### Live updates
The UI polls once per second: the Rust `snapshot` command aggregates
`aria2.tellActive` + `tellWaiting` + `tellStopped` + `getGlobalStat` and returns one payload.
Zustand stores it; cards re‑render with progress, speed, and ETA.
Each visible task carries an added timestamp; completed history also carries its completion time.

### Collections, preflight, follows, and search

Large media sources never become one unbounded frontend payload:

1. Collection and search workers ask yt-dlp for bounded ranges and persist normalized rows in
    SQLite.
2. React requests fixed-size pages, filters and selection counts through Tauri commands.
3. Enqueue workers resolve one profile snapshot, skip archived identities, and process selected
    rows sequentially so cancellation and progress remain deterministic.
4. The archive records `(extractor, media_id)` after confirmed completion, using canonical URL only
    as a fallback identity. Repeated playlist imports and subscription polls can then skip completed
    media safely.

Followed channels and playlists poll in Rust, not React. Poll intervals and result counts are
bounded; new matches go to the Review Inbox by default, while auto-download is an explicit per-source
choice. Keyword search uses the same paged selection and archive checks.

Bulk URL imports use a separate preflight session: normalize and classify first, show duplicates,
conflicts, optional size/ETA estimates, then commit only the selected accepted rows.

### Scheduling and lifecycle

Rust evaluates global, queue, and per-job windows even when the WebView is hidden or unavailable.
Precedence is per-job → queue → global. DownMan records which jobs the scheduler paused and resumes
only those jobs when a window reopens, preserving pauses made by the user. Site jobs are controlled
through their process groups, authenticated HTTP jobs use memory-only cancellation/pause controls,
and aria2 jobs use JSON-RPC.

The subscription poller also runs in the backend. A persisted `running` claim prevents overlapping
polls, and startup clears stale claims left by an interrupted process.

### Persistence and migration

`~/.local/share/DownMan/downman-state.sqlite3` uses bundled SQLite with foreign keys, WAL journaling, a busy timeout, and
idempotent schema migrations. It owns profiles, collection/preflight/search sessions, media archive,
subscriptions, review inbox, and scheduler settings. The first database creation copies existing
state from the legacy `~/Downloads/DownMan` root through an atomic, integrity-checked migration.
The legacy files remain untouched as a rollback copy.

Existing history, rules, categories, queues, and download metadata remain readable in their legacy
stores. Job metadata includes the resolved profile snapshot, schedule, and non-secret network
override; transient passwords stay in process memory only.

See [ADR-0014](adr/0014-sqlite-policy-state.md) for the persistence and snapshot boundary, and
[ADR-0015](adr/0015-backend-bounded-automation.md) for worker bounds and schedule ownership.
[ADR-0016](adr/0016-ephemeral-authenticated-browser-takeover.md) defines the authenticated request
replay and browser-fallback boundary.

### Completion & organization
When a task reaches `complete`, the completion watcher moves its file into a category subfolder under a
name that is not taken (rename, with copy fallback across mounts). Rename and Move from the UI never
replace an existing file.
Completed extracted media is added to the media archive only after its final output path is known.

## Per-media downloads

```mermaid
sequenceDiagram
    participant Media as Video/audio element
    participant CS as Extension content script
    participant BG as Extension background
    participant App as DownMan bridge

    BG->>BG: Record expiring media candidates per tab/frame
    Media->>CS: Hover/play reveals one Download control
    CS->>BG: MediaIntent (player ID, context, page identity, geometry)
    BG->>BG: Canonicalize + correlate + score candidates
    BG->>BG: Apply pure resolution plan
    alt Collection has exact source or one bound non-competing post
        BG->>App: POST /add (one selected candidate)
    else Collection identity is ambiguous
        BG-->>CS: Ask user to open post and retry
    else High confidence
        BG->>App: POST /add (ranked candidate bundle)
    else Ambiguous
        BG-->>CS: Show top source choices
        CS->>BG: Explicit candidate selection
        BG->>App: POST /add (selected candidate)
    else No viable evidence
        alt One page fallback
            BG->>App: Submit page extractor directly
        else Nothing usable
            BG-->>CS: Ask user to play media and retry
        end
    end
    App->>App: Validate schema + route candidate
    App->>App: On failure, advance only within an unselected ranked bundle
```

The key UX rule is **one action on the media the user chose**. There is no separate stream pill,
badge, or global stream list. Passive network detection is correlated with a stable per-player ID,
frame, playback time, content type, response size, visible geometry, and (for MSE players) which
`MediaSource` consumed an observed URL. The MAIN-world probe reports URL/MIME/timing evidence only;
it never copies media bytes and cannot introduce URLs absent from the network ledger. Candidates expire, are
bounded per tab, and are stored in browser session storage so MV3 worker suspension does not erase
them. Partial byte-range media responses are excluded from download candidates; nearby semantic page
links are generic extractor evidence only when bound by direct ancestry or the nearest timestamp.
Concurrent players in one frame keep ambiguous streams unbound, and video intents reject known
audio-only manifests. If concurrent playback leaves no bound permalink or exact source, DownMan
fails safely with “Open post, retry” rather than selecting a neighboring stream. A shared URL
identity classifier collapses equivalent post and query-driven detail URLs
without host checks. Collection captures send only an exact HTTP element source or one canonical,
uniquely bound post with no visibly competing media; an extractor failure cannot fall through to
another feed manifest. Raw signed media URLs are retained for downloading; separately canonicalized
keys are used only to deduplicate those observations. Some sites also offer an explicit quality segment on the same control. See
[ADR‑0005](adr/0005-smart-media-capture.md) and [ADR‑0010](adr/0010-multi-engine-media-capture.md).

Media discovery walks the composed tree rather than only the light DOM. Open shadow roots are
bounded and observed independently for non-composed playback/metadata events; hover and context
menu hit testing descend through shadow overlays, while ancestry and owner-media counts cross back
through each shadow host. Closed shadow roots remain inaccessible unless their host exposes an HTTP
source or the page provides another independently bindable player signal.

## Rust core surface (`src-tauri/src`)

`lib.rs` is the Tauri **composition root**: plugin setup, application-handle effects, aria2 process
startup/shutdown, command registration, and cross-service wiring. It retains thin bridge and engine
entry points, while implementation state and behavior live with focused owner modules:

- **Engine, routing, and task shaping** — `aria2.rs`, `routing.rs`, `snapshot.rs`, `task_utils.rs`,
    `pending.rs`, `url_utils.rs`, `file_naming.rs`, and `torrent_meta.rs` own RPC, route selection,
    pure snapshot overlays, task identities, pending state, URL/MIME helpers, bounded output
    allocation, and local bencode parsing for torrent preview/info-hash (no aria2 round-trip needed;
    magnet info hashes come straight from the URI).
- **Browser integration** — `browser_bridge.rs`, `browser_takeover.rs`, `browser_rules.rs`, and
    `browser_import.rs` own the loopback transport, pairing/claim protocol, ephemeral authenticated
    replay, interception policy, and constrained local-file adoption.
- **Download state and completion** — `download_categories.rs`, `download_files.rs`,
    `download_meta.rs`, `download_queues.rs`, `history.rs`, `completion_watcher.rs`,
    `completion_actions.rs`, and `redownload.rs` own durable metadata, file operations, queue
    membership, history, completion harvesting/actions, retry state, and validated replacement.
- **Media pipeline** — `media_jobs.rs`, `media_routing.rs`, `media_progress.rs`, and
    `media_policy.rs` own candidate routing, bounded yt-dlp/ffmpeg process lifecycles, progress
    parsing, payload validation, and semantic media policy.
- **Profiles and workflow state** — `profiles.rs`, `collections.rs`, `preflight.rs`, `search.rs`,
    `archive.rs`, `subscriptions.rs`, and `state_db.rs` own reusable policy, paged workflows,
    completed-media identity, followed-source claims, Review Inbox state, and SQLite migration.
- **Runtime policy** — `job_policy.rs`, `scheduler.rs`, `queue_runtime.rs`, `source_edit.rs`,
    `network_policy.rs`, `runtime_monitor.rs`, and `power.rs` own memory-only job credentials,
    schedule/network precedence, queue enforcement, identity-safe source replacement, metered
    policy, telemetry, shared engine statistics, and sleep inhibition. `power.rs` calls
    `org.gnome.SessionManager`/`org.freedesktop.login1` directly over D-Bus rather than shelling out
    to `systemd-inhibit`/`systemctl`, since those binaries aren't visible inside strict Snap
    confinement's mount namespace (see [ADR-0019](adr/0019-snap-packaging.md)).
- **Application services** — `site_jobs.rs`, `site_grabber.rs`, `clipboard.rs`, `remote.rs`,
    `settings.rs`, `system.rs`, `trackers.rs`, `updater.rs`, `autostart.rs`, and `mime_defaults.rs`
    own their respective worker state, OS integration, persisted settings, bounded background
    services, and default-handler registration for magnet/`.torrent`/`.metalink`. The deb and
    AppImage builds can update `mimeapps.list`; the Snap only advertises the handlers in its
    exported desktop entry and leaves default selection to desktop settings (see ADR-0019).
    Site Grabber persists crawl sessions (start URL, host, child gids/paths) and recovers
    older host trees from disk plus the grabbed-URL map so the Site Grabs view can show a
    parent node. It also adopts file URLs the extension reads from a rendered page, which
    skips the crawl for JavaScript-built links; the engine still performs every download. That grouping is served by its own command on the view's cadence rather
    than the one-second snapshot, with the disk scan cached and invalidated when sessions
    change. All downloads stays a flat ledger. See [ADR-0018](adr/0018-site-grab-sessions.md).

Owner modules expose narrow crate-level APIs. Root-only effects are supplied through small callback
runtime values rather than a shared all-purpose state object. See
[ADR-0017](adr/0017-ownership-first-rust-services.md).

**Command groups exposed to the UI:** engine control and snapshots; profile/media-policy CRUD;
collection inspection; preflight review; archive/M3U export; scheduler and per-job policy;
subscriptions/Review Inbox; bounded media search; browser rules; settings and diagnostics.

## Security notes

- RPC and bridge bind to loopback only; aria2 secret token is required on every RPC call.
- Bridge is loopback-bound, **origin-gated**, and capability-authenticated. Requests carrying a
    web-page `Origin` (`http(s)://…` or `null`) are refused with `403`; operational routes also require
    the paired extension's 48-character token. Pairing is a one-shot, 60-second user-approved window;
    Settings shows which browser used it.
- aria2's session file (`.downman-session`) stores each unfinished task's options **in plain text**,
    including HTTP passwords and `Cookie`/custom headers, so those downloads can resume after a
    restart. It relies on the `0700` state directory to keep other users out.
- DownMan's own databases never store aria2's RPC secret or per-job HTTP passwords. Profiles and job policy may
    persist user-supplied proxy/header configuration, so diagnostics must not print those values.
- Presentation preferences remain in `localStorage`; backend-owned workflows and schedules use
    SQLite so they continue without the WebView.
