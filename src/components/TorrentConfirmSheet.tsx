import { useEffect, useMemo, useState } from "react";
import { PendingItem, api } from "../lib/api";
import { fmtBytes } from "../lib/format";
import { I } from "./icons";
import { useDialogFocus } from "../lib/useDialogFocus";
import { useStore } from "../store";

// Confirm/select-files sheet for a torrent that hasn't started downloading yet —
// either a locally-parsed .torrent file (kind: "torrent-file") or a magnet whose
// metadata just arrived and whose real gid is already paused, waiting on us
// (kind: "torrent-magnet"). Neither case existed before: torrents used to skip any
// confirm/duplicate-detection step that HTTP downloads already had.
export default function TorrentConfirmSheet({ item, onDone }: { item: PendingItem; onDone: () => void }) {
  const files = item.files || [];
  const [selected, setSelected] = useState<Set<number>>(() => new Set(files.map((_, i) => i)));
  const [busy, setBusy] = useState(false);
  const [base, setBase] = useState("");
  const [dir, setDir] = useState("");
  const [customDir, setCustomDir] = useState(false);
  const cats = useStore((s) => s.categories);
  const cancel = () => { api.cancelPending(item.id).catch(() => {}); onDone(); };
  const dialogRef = useDialogFocus<HTMLDivElement>(cancel);

  useEffect(() => {
    api.info().then((i) => setBase(i.dir)).catch(() => {});
  }, []);

  const folder = cats.find((c) => c.name === "Torrents")?.folderAbs || (base ? `${base}/Torrents` : "");
  const effectiveDir = customDir ? dir : folder;

  const selectedSize = useMemo(
    () => files.reduce((sum, f, i) => sum + (selected.has(i) ? f.size : 0), 0),
    [files, selected],
  );

  function toggle(index: number) {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(index)) next.delete(index); else next.add(index);
      return next;
    });
  }

  async function browse() {
    const f = await api.pickFolder().catch(() => null);
    if (f) { setDir(f); setCustomDir(true); }
  }

  async function start(paused: boolean) {
    if (!selected.size) return;
    setBusy(true);
    const indices = selected.size === files.length
      ? "" // everything selected — no restriction needed
      : [...selected].map((i) => i + 1).sort((a, b) => a - b).join(",");
    try {
      await api.confirmPendingTorrent(item.id, indices, customDir ? effectiveDir : "", paused);
    } catch {
      /* ignore — the torrent stays in the pending queue on failure */
    }
    onDone();
  }

  const duplicate = item.duplicate;

  return (
    <div className="fixed inset-0 z-[60] grid place-items-center bg-black/60 backdrop-blur-sm animate-fade-up">
      <div ref={dialogRef} role="dialog" aria-modal="true" aria-labelledby="torrent-confirm-title" tabIndex={-1} className="card w-[560px] max-w-[94vw] max-h-[85vh] flex flex-col p-6">
        <div className="flex items-center gap-3 mb-1 shrink-0">
          <div className="w-9 h-9 rounded-xl bg-aurora-600 grid place-items-center shadow-glow text-white"><I.Logo /></div>
          <div className="min-w-0">
            <h2 id="torrent-confirm-title" className="text-lg font-semibold leading-5 truncate" title={item.filename}>{item.filename || "New torrent"}</h2>
            <div className="text-xs text-slate-500">
              {item.kind === "torrent-magnet" ? "Magnet metadata is ready" : "From a .torrent file"} — {fmtBytes(item.totalSize || 0)}
              {item.infoHash && <span className="ml-2 font-mono text-slate-600" title={item.infoHash}>hash {item.infoHash.slice(0, 12)}…</span>}
            </div>
          </div>
        </div>

        {duplicate && (
          <div className="mt-3 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-sm text-amber-100 shrink-0">
            {duplicate.kind === "active"
              ? <>You're already downloading this torrent{duplicate.name ? ` (${duplicate.name})` : ""}.</>
              : <>You already downloaded this torrent before{duplicate.name ? ` (${duplicate.name})` : ""}{duplicate.completedAt ? ` on ${new Date(duplicate.completedAt).toLocaleDateString()}` : ""}.</>}
          </div>
        )}

        <label className="block mt-3 text-xs text-slate-500 shrink-0">Save to</label>
        <div className="flex gap-2 mt-1 shrink-0">
          <input
            value={effectiveDir}
            onChange={(e) => { setDir(e.target.value); setCustomDir(true); }}
            className="flex-1 bg-ink-900/60 border border-white/5 rounded-lg px-3 py-2 text-sm font-mono focus:outline-none focus:ring-1 focus:ring-aurora-500/50"
          />
          <button className="btn-ghost" title="Browse" onClick={browse}><I.Folder className="w-4 h-4" /></button>
        </div>
        {customDir && (
          <button className="mt-1 text-[11px] text-aurora-300 shrink-0 text-left" onClick={() => setCustomDir(false)}>↺ Use default folder</button>
        )}

        <div className="flex items-center justify-between mt-4 mb-1 shrink-0">
          <span className="text-xs text-slate-500">{files.length} file{files.length === 1 ? "" : "s"} — {selected.size} selected ({fmtBytes(selectedSize)})</span>
          <div className="flex gap-2">
            <button className="text-xs text-aurora-300 hover:underline" onClick={() => setSelected(new Set(files.map((_, i) => i)))}>Select all</button>
            <button className="text-xs text-aurora-300 hover:underline" onClick={() => setSelected(new Set())}>Select none</button>
          </div>
        </div>

        <div className="flex-1 min-h-0 overflow-auto rounded-lg border border-white/5 bg-ink-900/40">
          {files.map((file, i) => (
            <label key={`${file.path}-${i}`} className="flex items-center gap-2 px-3 py-1.5 text-xs hover:bg-white/5 cursor-pointer border-b border-white/5 last:border-0">
              <input type="checkbox" checked={selected.has(i)} onChange={() => toggle(i)} className="shrink-0" />
              <span className="flex-1 min-w-0 truncate font-mono text-slate-300" title={file.path}>{file.path}</span>
              <span className="shrink-0 text-slate-500 tabular-nums">{fmtBytes(file.size)}</span>
            </label>
          ))}
        </div>

        <div className="flex justify-end gap-2 mt-5 shrink-0">
          <button className="btn-ghost" disabled={busy} onClick={cancel}>Cancel</button>
          <button className="btn-ghost" disabled={busy || !selected.size} onClick={() => start(true)}>Add paused</button>
          <button className="btn-primary" disabled={busy || !selected.size} onClick={() => start(false)}>
            <I.Plus className="w-4 h-4" /> {busy ? "Starting…" : "Start"}
          </button>
        </div>
      </div>
    </div>
  );
}
