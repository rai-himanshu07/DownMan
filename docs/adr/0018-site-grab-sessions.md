# ADR-0018: Site Grab crawl sessions as parent nodes

- **Status:** Accepted
- **Date:** 2026-08-15
- **Deciders:** Project owner
- **Relates to:** [ADR-0006](0006-file-organization.md), [ADR-0013](0013-host-agnostic-media-resolver.md), [ADR-0014](0014-sqlite-policy-state.md)

## Context

The Site Grabber writes files under `SiteGrab/<host>/…`, preserving the crawled
site's structure on disk. The queue, however, received one independent aria2 GID
per file with no record of the crawl that produced them. A grab of a few hundred
files therefore appeared as a few hundred unrelated rows: the on-disk grouping
existed, but the app could not show it, and there was no way to act on a grab as
a unit.

Marking grabbed URLs in `.downman-grabbed.json` was enough to filter the Site
Grabs view, but a boolean per URL carries no identity — it cannot say which
crawl a file came from, where the session started, or which files belong
together.

Grabs made before this decision have no session record at all, and deleting that
history to gain a cleaner model would lose the user's existing files.

## Decision

1. A **parent is one crawl session** — a single Explore → Download cycle — not a
   host and not a start URL. Repeating a download inside the same session merges
   into the existing record.
2. Persist sessions in `.downman-grab-sessions.json` under the state directory:
   session id, start URL, host, layout, folder, creation time, and one child per
   file (engine gid, source URL, output path, path relative to the SiteGrab root,
   and file name).
3. **Grouping is scoped to the Site Grabs view.** All downloads, Torrents, and
   the category views remain a flat ledger of individual transfers.
4. Expanding a parent shows the **on-disk site structure by default**, with a
   per-parent toggle to a flat list. The tree mirrors what was written to disk
   rather than inventing a second hierarchy.
5. Parent actions operate on the session's children through the existing task
   commands: pause, resume, retry failed, remove from list, delete from disk,
   open the site folder, and select all children into the bulk bar.
6. **Recover pre-existing grabs** by deriving sessions from the `SiteGrab/<host>`
   tree plus the grabbed-URL map. Recovered parents are marked as such, sort after
   persisted sessions, and dismissing one records that host so it stays hidden.
7. Site Grabs reads through a **dedicated command on its own cadence**, not the
   one-second snapshot. Disk recovery is cached and invalidated when sessions
   change; child progress still comes from the live task list on every read.
8. A retried child keeps its explicit destination, so replacement jobs are never
   auto-sorted out of the site tree.

## Alternatives considered

- **Group by host** — matches the folder layout and needs no new state, but two
  separate crawls of the same site collapse into one row that cannot be acted on
  independently.
- **Reuse the torrent file tree** — visually similar, but a torrent is a single
  GID owning many files while a grab is many GIDs; the torrent widget has no
  concept of per-child engine state.
- **Introduce one durable task record for every download** — a larger model that
  would also cover media and browser transfers, but it replaces working identity
  handling across the whole app to solve a problem that is specific to grabs.
- **Derive sessions from disk on every read** — no new persisted state, but it
  rescans the tree continuously and still cannot distinguish two crawls of one
  host.
- **Show parents everywhere** — consistent, but it changes the meaning of the
  main ledger, where each row is deliberately one transfer.

## Consequences

- Positive: a grab can be reviewed, paused, retried, and deleted as one unit, and
  the app finally shows the structure it already writes to disk.
- Positive: existing grabs appear without migrating or discarding user data.
- Positive: keeping grouping out of the snapshot leaves the common views free of
  the cost of reading the SiteGrab tree.
- Negative: session state is a further JSON store alongside the legacy files,
  rather than SQLite as used by the 1.1 workflows.
- Negative: recovered sessions are heuristic — they group by host because the
  original crawl boundaries were never recorded.
- Risk: files moved or deleted outside DownMan are reflected only after the
  recovery cache refreshes.
