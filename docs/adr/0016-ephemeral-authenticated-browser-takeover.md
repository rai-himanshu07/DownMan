# ADR-0016: Ephemeral authenticated browser takeover

- **Status:** Accepted
- **Date:** 2026-07-30
- **Deciders:** DownMan maintainer

## Context

Some browser downloads depend on the exact authenticated request context that produced them. Passing only the final URL to aria2 can return a sign-in page instead of the file. A host list is not a valid boundary: authenticated, one-shot, and browser-only requests occur on arbitrary services, while many URLs on those same hosts are replayable without browser state.

DownMan must prove native ownership before canceling the browser transfer. Cookie and Authorization values must not enter persistent extension state, aria2 sessions, SQLite/history, logs, or process arguments. yt-dlp remains a media extractor and is not a general authenticated file engine.

## Decision

Authenticated takeover is an explicit opt-in browser-interception capability.

1. The extension passively correlates `onSendHeaders` and `onHeadersReceived` evidence by request ID. It records only whether authentication was present unless takeover is enabled.
	Correlation is additionally scoped to the exact redirect-hop URL. When Chrome exposes a distinct final URL, credentials from an earlier hop are never selected.
2. Only credentialed `GET` responses with matching browser response evidence are eligible. POST requests and requests with missing response evidence remain browser-owned. Byte-range support is recorded for recovery but is not required for initial ownership.
3. For an eligible request, the extension sends a bounded, one-shot header set over the paired loopback bridge. Hop-by-hop headers, Host, Content-Length, Range, Accept-Encoding, and proxy headers are rejected.
4. Rust replays the final request URL with reqwest, identity encoding, and redirects disabled. Disabling redirects prevents Cookie or Authorization values from crossing an origin boundary.
5. The same native response becomes the download; there is no separate destructive probe. Status, MIME, reported size and ETag when available, output allocation, and initial payload signature must validate before native acceptance.
6. The browser copy is canceled only after the bridge returns `accepted`. Claim IDs, status lookup, and cancellation resolve bridge timeout and MV3 service-worker restart races without persisting credentials.
	The provisional browser item is paused before a bounded wait for response evidence, keeping its transferred byte count at zero during negotiation.
	With confirmations enabled, acceptance stages the validated native response in memory and forces the existing confirmation sheet. No task or output file exists until Download or Download later; Cancel drops the staged response and credentials.
7. Request headers remain in process memory only for the lifetime of the transfer. Native retries use byte ranges against that same ephemeral context when supported; sequential responses remain native but cannot recover from a broken connection.
8. Any ineligible, rejected, canceled, or unavailable takeover resumes or retains the browser transfer. After browser completion, DownMan imports the local file and labels it as a browser import.
9. A 64-entry memory-only diagnostic ring may record whitelisted stage, method, boolean capability, outcome, and bounded reason fields. It cannot retain URLs, request headers, or arbitrary payload fields.
10. If a request wakes a fresh extension worker before policy loading completes, or a failed warm-up leaves policy unknown, bounded headers may be held provisionally in memory. They are purged immediately when the paired backend explicitly disables takeover or remains unavailable during interception; confirmed opt-in retains only the bounded context required for negotiation.

## Alternatives considered

- **Per-host rules** - rejected because authentication is a request capability, not a hostname property.
- **Always let the browser finish** - reliable but does not give DownMan network ownership, progress control, scheduling, or pause/resume semantics.
- **yt-dlp with browser cookies** - retained for media only; its generic extractor, naming, fragments, and post-processing are not safe for arbitrary files.
- **Read the browser cookie database** - broader privilege and less portable than forwarding only the Cookie header the browser actually sent.
- **Pass headers to the persistent aria2 daemon or subprocess arguments** - rejected because secrets could enter session files, logs, or process listings.
- **Probe first, then start a second request** - rejected because probes can consume single-use URLs and do not prove the transfer request will succeed.

## Consequences

- Positive: authenticated takeover is global, capability-based, least-privilege, and uses a verifiable cancel order.
- Positive: browser completion remains a reliable fallback for POST, TLS-bound, mismatched, or otherwise unreplayable requests.
- Positive: credentials are not durable and redirects cannot leak them to another origin.
- Trade-off: authenticated native jobs cannot survive an app restart because their credentials are intentionally not persisted.
- Trade-off: native transfers without byte-range support cannot recover from a broken connection and must be restarted from the browser.
- Risk: browser request-header APIs differ; missing evidence must always fail toward browser ownership.
