# ADR-0017: Ownership-first Rust service decomposition

- **Status:** Accepted
- **Date:** 2026-07-30
- **Deciders:** DownMan maintainer

## Context

DownMan's Tauri backend grew from a composition root into a 12,454-line implementation module.
It mixed command registration, persisted state, browser transport, media processes, download
completion, runtime policy, file operations, and pure snapshot shaping. The behavior was tested,
but ownership was implicit: changing one service required navigating unrelated state and side
effects, and shared globals made a large state-object rewrite tempting.

The 1.3.0 authenticated-download work also introduced security-sensitive, memory-only request
context. That context needs a clear owner and must not be folded into persisted application state.
The refactor therefore had to improve boundaries without changing Tauri command names, bridge
protocols, stored formats, process behavior, or release semantics.

## Decision

Decompose the Rust backend by **behavioral ownership before state redesign**.

1. Keep `lib.rs` as the Tauri composition root. It owns plugin setup, command registration,
   application-handle effects, process startup/shutdown, and cross-service wiring.
2. Use flat, focused owner modules rather than a nested framework or a giant `CoreState`. A module
   owns the state and transformations for one lifecycle, such as browser takeover, completion,
   source editing, queue runtime, monitoring, or re-download replacement.
3. Keep persisted state with its storage owner and ephemeral secrets with their runtime owner.
   In particular, authenticated request headers and per-job passwords remain memory-only and are
   never introduced into SQLite, history, snapshots, or serialized engine sessions.
4. Pass root-only effects through narrow callback runtime values. Owner modules may request
   notification, window, queue, or process actions without importing the global Tauri app handle.
5. Expose only the crate-level API required by callers (`pub(crate)`). Pure transformations, such
   as snapshot overlays and retry-chain collapse, remain independently testable.
6. Move one ownership slice at a time and validate it before opening another slice. Preserve all
   public command names and protocol payloads. Favor small symbol-bounded edits because broad
   deletions in the former root are difficult to review safely.
7. Stop decomposition when the remaining root is primarily orchestration. Further extraction must
   have a concrete owner and reduce coupling; line count alone is not a reason to add a module.

## Alternatives considered

- **Leave the monolith in place** - rejected because feature and security changes crossed too many
  unrelated states and made ownership difficult to review.
- **Introduce one comprehensive `CoreState`** - rejected because it would centralize unrelated
  lifecycles, obscure which values may persist, and turn most commands into broad state borrowers.
- **Redesign storage and protocols during extraction** - rejected because combining ownership moves
  with behavioral changes would make parity failures hard to localize.
- **Create deep domain/service/infrastructure hierarchies** - rejected for the current codebase;
  flat owner modules keep navigation and crate visibility straightforward.
- **Split only by command count or file size** - rejected because arbitrary slices do not establish
  ownership and tend to recreate cross-module global access.

## Consequences

- Positive: runtime and persisted state have explicit owners, including security-sensitive
  authenticated transfer context.
- Positive: browser, media, policy, monitoring, completion, source-editing, snapshot, and file
  behavior can evolve behind smaller crate-level APIs.
- Positive: `lib.rs` remains the visible integration point for Tauri commands and side effects.
- Positive: behavior-neutral commits and focused validation make regressions easier to bisect.
- Trade-off: some root callbacks remain while effects depend on the Tauri app handle or coordinate
  multiple owners.
- Trade-off: legacy integration tests still live in `lib.rs`; they may move only when their fixture
  dependencies can follow a clear owner without weakening coverage.
- Constraint: new backend state must be placed with an existing owner or justify a new owner module;
  it must not silently accumulate in the composition root.