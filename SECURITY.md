# Security Policy

## Supported versions

DownMan ships from a single line of development. Security fixes land on
the latest release and `main`; older builds are not maintained.

| Version                 | Supported |
| ----------------------- | --------- |
| latest `1.x` / `main`   | ✅        |
| anything older          | ❌        |

## Reporting a vulnerability

**Please do not open a public issue for security problems.**

Report privately using GitHub's **“Report a vulnerability”** button on the repository's
**Security** tab (GitHub Security Advisories). Please include:

- what you found and its impact,
- steps to reproduce (a proof‑of‑concept if possible),
- the affected version / commit, and your OS + desktop environment.

You can expect an acknowledgement within a few days. Once a fix is ready we'll coordinate
a release and credit you in the advisory unless you prefer to remain anonymous.

## Security model

DownMan runs entirely on the local machine. Its surfaces are **loopback‑bound**, except the optional remote
web UI:

- **Browser bridge** — `http://127.0.0.1:6802`, used by the companion extension to hand off
  downloads. It is **origin-gated and capability-authenticated**: requests carrying a web-page
  `Origin` (`http(s)://…` or `null`) are rejected, and operational routes require a token obtained
  through a one-shot pairing window explicitly opened by the user. Resetting paired extensions
  rotates that token immediately.
- **Authenticated browser takeover** — opt-in credentialed `GET` downloads are classified by
  request capability rather than host. Cookie and Authorization values are bounded to the exact
  redirect hop and remain only in extension/native process memory; they are never written to
  browser session storage, aria2 sessions, SQLite/history, logs, or process arguments. Native
  replay disables redirects so credentials cannot cross an origin boundary, and the browser copy
  is canceled only after the native response and initial payload validate. See
  [ADR-0016](docs/adr/0016-ephemeral-authenticated-browser-takeover.md).
- **aria2 JSON‑RPC** — `127.0.0.1:6810`, protected by a random per‑session secret token.
- **Remote web UI** — **off by default**; when enabled it listens on **all network interfaces**
  (port 6803) over **plain HTTP**, with its token in the URL. Enable it only on a network you trust.

The app also launches **aria2**, **yt‑dlp**, and **FFmpeg** as subprocesses and keeps
**yt‑dlp** current by downloading official releases (checksum‑verified).
App-owned workflow state is kept under `~/.local/share/DownMan` with a private state directory;
the SQLite database and bridge token are readable only by the current user.

To resume downloads after a restart, aria2's session file in that directory holds the options of
unfinished tasks **in plain text**, including any HTTP password, `Cookie` or custom header you
supplied for them. The directory keeps other users out, but not programs running as you, and copies
or backups of it carry those values. (Authenticated browser takeover, above, does not use this file.)

### In scope

- The DownMan app (Rust core and UI) and its browser extension.
- The local bridge, RPC handling, the remote web UI, URL routing/unwrapping, and file handling.

### Out of scope

- Vulnerabilities **within** the invoked tools themselves (**aria2**, **yt‑dlp**, **FFmpeg**) —
  report those to their respective upstream projects. If DownMan *uses* them insecurely,
  that **is** in scope.
- Content you choose to download. You are responsible for the sites you access and the files
  you retrieve (see [`LICENSE`](LICENSE)).
