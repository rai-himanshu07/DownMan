import { useEffect, useMemo, useState, type ReactElement } from "react";
import clsx from "clsx";
import { api, GrabSession, GrabSessionChild } from "../lib/api";
import { fmtBytes, fmtSpeed } from "../lib/format";
import { useStore } from "../store";
import { I } from "./icons";
import { toast } from "../lib/toast";

type ChildLayout = "site" | "atomic";

type TreeNode = {
  name: string;
  children: Map<string, TreeNode>;
  file?: GrabSessionChild;
};

function childSegments(child: GrabSessionChild): string[] {
  const rel = (child.relPath || child.name || "").split("/").filter(Boolean);
  return rel.length ? rel : [child.name || child.url || "file"];
}

function buildTree(children: GrabSessionChild[]): TreeNode {
  const root: TreeNode = { name: "", children: new Map() };
  for (const child of children) {
    const segs = childSegments(child);
    let node = root;
    segs.forEach((seg, index) => {
      let next = node.children.get(seg);
      if (!next) {
        next = { name: seg, children: new Map() };
        node.children.set(seg, next);
      }
      if (index === segs.length - 1) next.file = child;
      node = next;
    });
  }
  return root;
}

function nodeTotals(node: TreeNode): { size: number; done: number; files: number } {
  let size = +(node.file?.totalLength || 0);
  let done = +(node.file?.completedLength || 0);
  let files = node.file ? 1 : 0;
  for (const child of node.children.values()) {
    const sub = nodeTotals(child);
    size += sub.size;
    done += sub.done;
    files += sub.files;
  }
  return { size, done, files };
}

function collectGids(children: GrabSessionChild[]): string[] {
  return children.map((child) => child.gid).filter((gid) => gid && !gid.startsWith("gfile-"));
}

function statusClass(status: string): string {
  if (status === "complete") return "text-lime-400";
  if (status === "error") return "text-rose-400";
  if (status === "paused") return "text-amber-300";
  if (status === "active") return "text-aurora-300";
  return "text-slate-400";
}

function statusLabel(session: GrabSession): string {
  if (session.status === "active") return "Downloading";
  if (session.status === "waiting") return "Queued";
  if (session.status === "paused") return "Paused";
  if (session.status === "error") return session.failedCount ? `${session.failedCount} failed` : "Error";
  return "Done";
}

export default function SiteGrabsView({ onGrab }: { onGrab: () => void }) {
  const [sessions, setSessions] = useState<GrabSession[]>([]);
  const selected = useStore((s) => s.selected);
  const setSelected = useStore((s) => s.setSelected);
  const toggleSelected = useStore((s) => s.toggleSelected);
  const poll = useStore((s) => s.poll);
  const query = useStore((s) => s.query);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [layouts, setLayouts] = useState<Record<string, ChildLayout>>({});
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<string>("");
  const [confirm, setConfirm] = useState<GrabSession | null>(null);
  const [loaded, setLoaded] = useState(false);

  // Grouping reads the SiteGrab tree, so it runs only while this view is open.
  useEffect(() => {
    let disposed = false;
    let timer = 0;
    const refresh = () => {
      api.grabSessions()
        .then((items) => {
          if (disposed) return;
          setSessions(items);
          setLoaded(true);
        })
        .catch(() => { if (!disposed) setLoaded(true); })
        .finally(() => {
          if (!disposed) timer = window.setTimeout(refresh, 2000);
        });
    };
    refresh();
    return () => { disposed = true; window.clearTimeout(timer); };
  }, []);

  async function reload() {
    const items = await api.grabSessions().catch(() => null);
    if (items) setSessions(items);
  }

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const rows = [...sessions].sort((a, b) => (b.createdAt || 0) - (a.createdAt || 0));
    if (!q) return rows;
    return rows.filter((session) =>
      session.host.toLowerCase().includes(q)
      || session.startUrl.toLowerCase().includes(q)
      || session.children.some((child) => child.name.toLowerCase().includes(q) || child.url.toLowerCase().includes(q)),
    );
  }, [sessions, query]);

  async function act(id: string, fn: () => Promise<unknown>) {
    setBusy(id);
    try {
      await fn();
      await reload();
      await poll();
    } catch (error) {
      toast.error("Site grab action failed", String(error).replace(/^Error:\s*/, ""));
    } finally {
      setBusy("");
    }
  }

  function selectChildren(session: GrabSession) {
    const gids = collectGids(session.children);
    setSelected([...new Set([...selected, ...gids])]);
  }

  function renderTree(session: GrabSession, node: TreeNode, depth: number, path: string): ReactElement {
    const folders = [...node.children.values()].filter((child) => child.children.size > 0).sort((a, b) => a.name.localeCompare(b.name));
    const files = [...node.children.values()].filter((child) => child.children.size === 0).sort((a, b) => a.name.localeCompare(b.name));
    return (
      <>
        {folders.map((folder) => {
          const folderPath = `${session.id}:${path}/${folder.name}`;
          const opened = !collapsed.has(folderPath);
          const totals = nodeTotals(folder);
          return (
            <div key={folderPath}>
              <button
                type="button"
                className="flex items-center gap-1.5 w-full text-left rounded hover:bg-white/5 py-0.5 text-xs"
                style={{ paddingLeft: depth * 16 }}
                onClick={() => setCollapsed((current) => {
                  const next = new Set(current);
                  if (next.has(folderPath)) next.delete(folderPath); else next.add(folderPath);
                  return next;
                })}
              >
                <I.Down className={clsx("w-3 h-3 shrink-0 text-slate-500 transition-transform", !opened && "-rotate-90")} />
                <I.Folder className="w-3.5 h-3.5 shrink-0 text-amber-300/80" />
                <span className="truncate flex-1 min-w-0 text-slate-200 font-medium">{folder.name}</span>
                <span className="text-slate-600 shrink-0">{totals.files}</span>
                <span className="text-slate-600 shrink-0">{fmtBytes(totals.size)}</span>
              </button>
              {opened && renderTree(session, folder, depth + 1, `${path}/${folder.name}`)}
            </div>
          );
        })}
        {files.map((fileNode) => fileNode.file && (
          <ChildRow key={`${session.id}:${fileNode.file.gid || fileNode.file.path}`} child={fileNode.file} depth={depth} selected={selected} toggleSelected={toggleSelected} />
        ))}
      </>
    );
  }

  if (!shown.length) {
    return (
      <div className="h-full grid place-items-center px-6">
        <div className="w-full max-w-xl animate-fade-up">
          <div className="text-[10px] font-mono uppercase text-slate-600">Site grabs</div>
          <h2 className="mt-1 text-xl font-semibold text-white">{loaded ? "No site sessions yet" : "Loading site grabs…"}</h2>
          <p className="mt-1 text-sm text-slate-400">Explore a site, then download selected files. They stay grouped here by crawl session, in the same folders written to disk.</p>
          <button className="btn-primary mt-5" onClick={onGrab}><I.Globe className="w-4 h-4" /> Grab a site</button>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {shown.map((session) => {
        const expanded = !!open[session.id];
        const layout = layouts[session.id] || "site";
        const total = +session.totalLength || 0;
        const done = +session.completedLength || 0;
        const pct = total ? Math.min(100, (done / total) * 100) : session.status === "complete" ? 100 : 0;
        const childGids = collectGids(session.children);
        const allSelected = childGids.length > 0 && childGids.every((gid) => selected.has(gid));
        return (
          <div key={session.id} className="card p-0 overflow-hidden">
            <div className="flex items-center gap-3 px-3 py-3">
              <input
                type="checkbox"
                className="shrink-0"
                checked={allSelected}
                disabled={!childGids.length}
                onChange={() => setSelected(allSelected ? [...selected].filter((gid) => !childGids.includes(gid)) : [...new Set([...selected, ...childGids])])}
                title="Select all children"
              />
              <button type="button" className="flex items-center gap-2 min-w-0 flex-1 text-left" onClick={() => setOpen((current) => ({ ...current, [session.id]: !expanded }))}>
                <I.Down className={clsx("w-3.5 h-3.5 shrink-0 text-slate-500 transition-transform", expanded && "rotate-180")} />
                <I.Globe className="w-4 h-4 shrink-0 text-aurora-300" />
                <div className="min-w-0">
                  <div className="text-sm font-medium truncate" title={session.startUrl || session.host}>{session.host || session.startUrl || "Site grab"}</div>
                  <div className="text-[11px] text-slate-500 truncate">
                    {session.recovered ? "Recovered from disk · " : ""}{session.fileCount} file{session.fileCount === 1 ? "" : "s"}
                    {session.startUrl ? ` · ${session.startUrl}` : ""}
                  </div>
                </div>
              </button>
              <div className="hidden sm:block w-28">
                <div className="h-1.5 rounded-full bg-ink-600 overflow-hidden">
                  <div className={clsx("h-full", session.status === "complete" ? "bg-lime-500" : "bg-aurora-500")} style={{ width: `${pct}%` }} />
                </div>
                <div className="mt-1 text-[10px] text-slate-500 tabular-nums">{fmtBytes(done)} / {fmtBytes(total)}</div>
              </div>
              <span className={clsx("text-xs shrink-0", statusClass(session.status))}>{statusLabel(session)}</span>
              <div className="flex items-center gap-1 shrink-0">
                {(session.status === "active" || session.status === "waiting") && (
                  <button className="btn-ghost !p-2" title="Pause all" disabled={busy === session.id} onClick={() => act(session.id, () => api.grabSessionPause(session.id))}><I.Pause className="w-4 h-4" /></button>
                )}
                {session.status === "paused" && (
                  <button className="btn-ghost !p-2" title="Resume all" disabled={busy === session.id} onClick={() => act(session.id, () => api.grabSessionResume(session.id))}><I.Play className="w-4 h-4" /></button>
                )}
                {session.failedCount > 0 && (
                  <button className="btn-ghost !p-2 text-amber-300" title="Retry failed" disabled={busy === session.id} onClick={() => act(session.id, () => api.grabSessionRetry(session.id, localStorage.getItem("dm-cookies-browser") || undefined))}>Retry</button>
                )}
                {session.folder && (
                  <button className="btn-ghost !p-2" title="Open site folder" onClick={() => api.revealPath(session.folder).catch(() => toast.error("Could not open folder"))}><I.Folder className="w-4 h-4" /></button>
                )}
                <button className="btn-ghost !p-2" title="Remove from list" disabled={busy === session.id} onClick={() => act(session.id, () => api.grabSessionRemove(session.id))}><I.Close className="w-4 h-4" /></button>
                <button className="btn-ghost !p-2 !text-rose-300" title="Delete files from disk" onClick={() => setConfirm(session)}><I.Trash className="w-4 h-4" /></button>
              </div>
            </div>
            {expanded && (
              <div className="border-t border-white/5 px-3 py-2 bg-ink-900/30">
                <div className="flex items-center gap-2 text-xs mb-2">
                  <div className="flex rounded-lg border border-white/5 overflow-hidden">
                    {(["site", "atomic"] as const).map((mode) => (
                      <button
                        key={mode}
                        className={clsx("px-2.5 py-1", layout === mode ? "bg-white/10 text-aurora-300" : "text-slate-500 hover:text-slate-300")}
                        onClick={() => setLayouts((current) => ({ ...current, [session.id]: mode }))}
                      >
                        {mode === "site" ? "Site structure" : "Atomic list"}
                      </button>
                    ))}
                  </div>
                  <button className="text-aurora-300 hover:underline" onClick={() => selectChildren(session)}>Select all children</button>
                  {session.recovered && <span className="text-slate-600">Recovered from disk — old crawls had no session id.</span>}
                </div>
                {layout === "atomic" ? (
                  <div className="space-y-0.5">
                    {session.children.map((child) => (
                      <ChildRow key={child.gid || child.path || child.url} child={child} depth={0} selected={selected} toggleSelected={toggleSelected} showPath />
                    ))}
                  </div>
                ) : (
                  <div className="space-y-0.5">{renderTree(session, buildTree(session.children), 0, "")}</div>
                )}
              </div>
            )}
          </div>
        );
      })}

      {confirm && (
        <div className="fixed inset-0 z-[70] grid place-items-center bg-black/60 backdrop-blur-sm" onClick={() => setConfirm(null)}>
          <div className="card w-[440px] max-w-[92vw] p-6" onClick={(event) => event.stopPropagation()}>
            <h2 className="text-lg font-semibold mb-1">Delete this site grab?</h2>
            <p className="text-sm text-slate-500 mb-4">Removes {confirm.fileCount} file{confirm.fileCount === 1 ? "" : "s"} from the list and deletes the grabbed folder from disk. This cannot be undone.</p>
            <div className="flex justify-end gap-2">
              <button className="btn-ghost" onClick={() => setConfirm(null)}>Cancel</button>
              <button className="btn-danger" onClick={() => { const session = confirm; setConfirm(null); act(session.id, () => api.grabSessionDelete(session.id)); }}>Delete files</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function ChildRow({ child, depth, selected, toggleSelected, showPath }: {
  child: GrabSessionChild;
  depth: number;
  selected: Set<string>;
  toggleSelected: (gid: string) => void;
  showPath?: boolean;
}) {
  const selectable = !!child.gid && !child.gid.startsWith("gfile-");
  const total = +child.totalLength || 0;
  const done = +child.completedLength || 0;
  return (
    <div className="flex items-center gap-2 text-xs py-0.5" style={{ paddingLeft: depth * 16 }}>
      <input type="checkbox" disabled={!selectable} checked={selectable && selected.has(child.gid)} onChange={() => selectable && toggleSelected(child.gid)} />
      <I.File className="w-3.5 h-3.5 shrink-0 text-slate-500" />
      <span className="truncate flex-1 min-w-0 text-slate-300" title={showPath ? child.relPath || child.name : child.name}>{showPath ? child.relPath || child.name : child.name}</span>
      <span className={clsx("shrink-0", statusClass(child.status))}>{child.missing ? "missing" : child.status}</span>
      <span className="text-slate-600 shrink-0 tabular-nums">{fmtBytes(done)}{total ? ` / ${fmtBytes(total)}` : ""}</span>
      {+child.downloadSpeed > 0 && <span className="text-slate-600 shrink-0">{fmtSpeed(child.downloadSpeed)}</span>}
      {child.path && <button className="btn-ghost !p-1" title="Open folder" onClick={() => api.revealPath(child.path).catch(() => {})}><I.Folder className="w-3.5 h-3.5" /></button>}
    </div>
  );
}
