// DownMan content script: a per-media Download button that targets the exact
// video or audio under the pointer. Some sites also get an explicit quality menu.

const Z = 2147483647;
const TOP = window.top === window;
const MEDIA_SCHEMA_VERSION = 2;
const MediaResolver = globalThis.DownManMediaResolver;
const MediaDom = globalThis.DownManMediaDom;
// Verbose per-action diagnostics. Off for releases; flip to true and reload the
// extension to trace media-intent/result/resolve decisions in the console.
const DM_DEBUG = false;
const mediaIds = new WeakMap();
const mediaObservedAt = new WeakMap();
const MSE_SIGNAL = "__downmanMseSignalV1";
const MSE_CONTROL = "__downmanMseControlV1";
const MSE_EVIDENCE_TTL_MS = 2 * 60 * 1000;
const mseSourceByObjectUrl = new Map();
const mseEvidenceBySource = new Map();
let mediaSequence = 0;

window.addEventListener("message", (event) => {
  if (event.source !== window || !event.data || event.data[MSE_SIGNAL] !== true) return;
  const signal = event.data;
  if (signal.kind === "object-url" && typeof signal.sourceId === "string" && typeof signal.objectUrl === "string") {
    mseSourceByObjectUrl.set(signal.objectUrl, signal.sourceId);
    return;
  }
  if (signal.kind !== "owned-url" || typeof signal.sourceId !== "string" || !/^https?:/i.test(signal.url || "")) return;
  const now = Date.now();
  const evidence = mseEvidenceBySource.get(signal.sourceId) || new Map();
  evidence.set(signal.url, {
    url: signal.url,
    contentType: typeof signal.contentType === "string" ? signal.contentType : "",
    observedAt: Number.isFinite(signal.observedAt) ? signal.observedAt : now,
  });
  for (const [url, item] of evidence) {
    if (now - item.observedAt > MSE_EVIDENCE_TTL_MS) evidence.delete(url);
  }
  while (evidence.size > 8) evidence.delete(evidence.keys().next().value);
  mseEvidenceBySource.set(signal.sourceId, evidence);
}, false);
window.postMessage({ [MSE_CONTROL]: true, kind: "ready" }, "*");

function el(tag, css, html) {
  const e = document.createElement(tag);
  if (css) e.style.cssText = css;
  if (html != null) e.innerHTML = html;
  return e;
}
function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

// Messaging that survives the extension being reloaded/updated. A stale content
// script (old context) throws "Extension context invalidated" on sendMessage —
// catch it and tell the user to refresh instead of emitting uncaught errors.
function rt(msg, cb) {
  try {
    if (!chrome.runtime || !chrome.runtime.id) throw 0;
    chrome.runtime.sendMessage(msg, (res) => {
      const err = chrome.runtime.lastError; // read it to silence the console warning
      if (!cb) return;
      if (!err) {
        cb(res);
        return;
      }
      const message = String(err.message || err);
      const invalidated = !chrome.runtime?.id || /context invalidated|extension.*reloaded/i.test(message);
      cb({ ok: false, error: invalidated ? "Extension reloaded — refresh this page" : message || "DownMan extension worker is unavailable" });
    });
  } catch (_) {
    if (cb) cb({ ok: false, error: "Extension reloaded — refresh this page" });
  }
}

/* ============================ per-video button ============================ */
let btn, menu, target = null, hideT = null, menuOpen = false;
// Media whose button was closed, and the page address it was closed on.
const dismissed = new WeakMap();
let curTitle = ""; // title of the last-rendered format list (sent with the pick)
// Cache the (slow) yt-dlp format lookups so re-opening the menu is instant.
const fmtCache = new Map(); // url -> { formats, title, ts }
const FMT_TTL = 5 * 60 * 1000;

// Only offer a button for media a human would actually want to save.
function worthy(v) {
  if (v.tagName === "AUDIO") {
    const ar = v.getBoundingClientRect();
    if (ar.width < 120 || ar.height < 20) return false;       // needs a visible player
    const src = v.currentSrc || v.src || "";
    return (v.controls || (v.duration && v.duration > 30)) && !!src;
  }
  const r = v.getBoundingClientRect();
  if (r.width < 240 || r.height < 150) return false;          // thumbnails / icons
  return true;
}

// Any directly-downloadable file (video OR image) — gifs/images/progressive video
// should go straight to aria2 rather than through yt-dlp.
const DIRECT_FILE_RE = /\.(mp4|m4v|webm|mkv|mov|m4a|mp3|aac|flac|ogg|wav|opus|ts|gif|jpe?g|png|webp|avif|bmp|svg)(\?|$)/i;

// Some sites wrap the real media in a viewer link like
// <host>/media?url=<encoded real url> — unwrap it to the actual file.
function unwrapMediaUrl(url) {
  try {
    const u = new URL(url, location.href);
    const inner = u.searchParams.get("url");
    if (inner && /\/media$/i.test(u.pathname)) return inner;
  } catch (_) { /* ignore */ }
  return url;
}

// A directly-downloadable file for a media element: its own src, or the real file
// behind a nearby viewer link. Returns null if only a stream/permalink is available.
function directFileFor(m) {
  if (!m) return null;
  const src = m.currentSrc || m.src || "";
  if (/^https?:/i.test(src) && DIRECT_FILE_RE.test(src)) return src;
  if (m.closest) {
    const a = MediaDom.closestComposed(m, "a[href]");
    if (a) {
      const real = unwrapMediaUrl(a.href);
      if (/^https?:/i.test(real) && DIRECT_FILE_RE.test(real)) return real;
    }
  }
  return null;
}

function mediaIdFor(media) {
  if (!mediaIds.has(media)) {
    mediaSequence += 1;
    mediaIds.set(media, `${Date.now().toString(36)}-${mediaSequence.toString(36)}`);
  }
  return mediaIds.get(media);
}

// The innermost nested post boundary between the media and its article. Some sites
// render a quoted or embedded post as a role="link" block that navigates to its OWN
// permalink, so a video inside one belongs to that inner post, never the outer post.
function nestedPostUnit(media, article) {
  if (!media || !article) return null;
  let node = MediaDom.composedParent(media);
  while (node && node !== article) {
    if (node.getAttribute?.("role") === "link") return node;
    node = MediaDom.composedParent(node);
  }
  return null;
}

function nearbyPageUrls(media) {
  const ranked = new Map();
  const current = MediaResolver.pageIdentity(location.href);
  const article = MediaDom.closestComposed(media, "article, [role='article']");
  const mediaUnit = nestedPostUnit(media, article);

  function distanceToMedia(node) {
    const mediaAncestors = new Map();
    let currentNode = media;
    let depth = 0;
    while (currentNode) {
      mediaAncestors.set(currentNode, depth++);
      currentNode = MediaDom.composedParent(currentNode);
    }
    currentNode = node;
    depth = 0;
    while (currentNode) {
      if (mediaAncestors.has(currentNode)) return depth + mediaAncestors.get(currentNode);
      currentNode = MediaDom.composedParent(currentNode);
      depth += 1;
    }
    return Number.POSITIVE_INFINITY;
  }

  function add(rawUrl, proximity, bound, anchor, binding) {
    if (!rawUrl) return;
    try {
      const identity = MediaResolver.pageIdentity(rawUrl, location.href);
      const url = new URL(identity.url);
      if (!/^https?:$/.test(url.protocol) || url.origin !== location.origin) return;
      if (url.pathname === "/" || DIRECT_FILE_RE.test(url.href)) return;
      const segments = url.pathname.split("/").filter(Boolean);
      const idLike = segments.some((segment) => /\d/.test(segment) || segment.length >= 8);
      const hasTime = !!anchor?.querySelector?.("time");
      const imageOnly = !!anchor?.querySelector?.("img") && !(anchor?.textContent || "").trim();
      const strength = Math.min(40, proximity + segments.length * 3 + (idLike ? 8 : 0) + (hasTime ? 10 : 0) - (imageOnly ? 8 : 0));
      if (strength < 10) return;
      const previous = ranked.get(identity.key);
      const candidate = {
        url: identity.url,
        identityKey: identity.key,
        strength: Math.max(strength, previous?.strength || 0),
        bound: !!(bound || previous?.bound),
        binding: binding || previous?.binding || "nearby",
      };
      ranked.set(identity.key, candidate);
    } catch (_) { /* ignore malformed page links */ }
  }

  // Bind only a permalink that lives in the SAME post unit as the clicked media,
  // so the outer post's link is never attached to an embedded/related video and an
  // embedded permalink is never attached to the outer video.
  function bindNearestStatus(scope) {
    if (!scope) return;
    const links = MediaDom.queryAll(scope, "a[href]", 128)
      .map((anchor) => {
        try {
          const identity = MediaResolver.pageIdentity(anchor.href, location.href);
          const hasTime = !!anchor.querySelector("time");
          if (!identity.specific && !hasTime) return null;
          return { anchor, identity, hasTime, distance: distanceToMedia(anchor), unit: nestedPostUnit(anchor, article) };
        } catch (_) {
          return null;
        }
      })
      .filter(Boolean)
      .filter((entry) => entry.unit === mediaUnit)
      .sort((left, right) => left.distance - right.distance || Number(right.hasTime) - Number(left.hasTime));
    const nearest = links[0];
    if (nearest) add(nearest.identity.url, nearest.hasTime ? 40 : 30, true, nearest.anchor, nearest.hasTime ? "timestamp" : "semantic-link");
  }

  if (mediaUnit && mediaUnit.tagName === "A" && mediaUnit.getAttribute("href")) {
    add(mediaUnit.getAttribute("href"), 38, true, mediaUnit, "quoted-link");
  } else if (!mediaUnit) {
    const closestAnchor = MediaDom.closestComposed(media, "a[href]");
    if (closestAnchor && !nestedPostUnit(closestAnchor, article)) add(closestAnchor.href, 32, true, closestAnchor, "ancestor");
  }

  bindNearestStatus(mediaUnit || article);

  // The current document is the OUTER post's permalink; only trust it for the outer
  // post's own video, so an embedded/related video is never bound to the post URL.
  if (current.specific && !mediaUnit) add(current.url, 40, true, document.documentElement, "document");

  return [...ranked.values()].sort((left, right) => right.strength - left.strength).slice(0, 3);
}

// Some sites name a video's media by an ID that appears both in the
// player's poster thumbnail and in its HLS manifest URL. Capturing it lets the
// resolver pick the EXACT manifest for the clicked player even when one post
// holds several videos that share a page URL.
function mediaKeysFor(media) {
  const keys = new Set();
  const urls = [media.poster, media.currentSrc, media.src];
  media.querySelectorAll?.("source").forEach((source) => urls.push(source.src || source.getAttribute?.("src")));
  for (const url of urls) {
    const match = String(url || "").match(/(?:amplify_video|ext_tw_video|tweet_video)(?:_thumb)?\/([A-Za-z0-9]+)/);
    if (match) keys.add(match[1]);
  }
  return [...keys];
}

function mseEvidenceFor(media) {
  const src = media?.currentSrc || media?.src || "";
  const sourceId = mseSourceByObjectUrl.get(src);
  if (!sourceId) return [];
  const now = Date.now();
  const evidence = mseEvidenceBySource.get(sourceId);
  if (!evidence) return [];
  return [...evidence.values()]
    .filter((item) => now - item.observedAt <= MSE_EVIDENCE_TTL_MS)
    .slice(-8);
}

function mediaIntent(media, trigger) {
  const rect = media.getBoundingClientRect();
  const owner = MediaDom.closestComposed(media, "article, [role='article']");
  const documentIdentity = MediaResolver.pageIdentity(location.href);
  const visibleWidth = Math.max(0, Math.min(rect.right, innerWidth) - Math.max(rect.left, 0));
  const visibleHeight = Math.max(0, Math.min(rect.bottom, innerHeight) - Math.max(rect.top, 0));
  const direct = directFileFor(media);
  const currentSrc = direct || media.currentSrc || media.src || "";
  return {
    schemaVersion: MEDIA_SCHEMA_VERSION,
    intentId: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 9)}`,
    mediaId: mediaIdFor(media),
    trigger,
    triggeredAt: Date.now(),
    frameUrl: location.href,
    topUrl: TOP ? location.href : document.referrer || "",
    title: document.title || "",
    referer: location.href,
    pageUrls: nearbyPageUrls(media),
    feedContext: !!owner,
    nested: !!nestedPostUnit(media, owner),
    mediaKeys: mediaKeysFor(media),
    mseEvidence: mseEvidenceFor(media),
    contextKind: documentIdentity.specific ? "detail" : owner ? "collection" : "document",
    ownerMediaCount: owner ? MediaDom.queryAll(owner, MediaDom.MEDIA_SELECTOR, 32).length || 1 : 1,
    element: media.tagName.toLowerCase(),
    currentSrc,
    sourceKind: /^https?:/i.test(currentSrc) ? "http" : /^blob:/i.test(currentSrc) ? "blob" : "empty",
    playing: !media.paused && !media.ended,
    muted: !!media.muted,
    duration: Number.isFinite(media.duration) ? media.duration : null,
    width: Math.round(rect.width),
    height: Math.round(rect.height),
    viewportArea: Math.round(visibleWidth * visibleHeight),
  };
}

function observeMedia(media, trigger) {
  const now = Date.now();
  if (now - (mediaObservedAt.get(media) || 0) < 1500) return;
  mediaObservedAt.set(media, now);
  rt({ dm: "media-observed", intent: mediaIntent(media, trigger) });
}

function build() {
  if (btn) return;
  // The parts are siblings with their own padding and click handlers, so the
  // close column is a full-height target and a near miss cannot start a download.
  btn = el(
    "div",
    "display:none;align-items:stretch;position:fixed;z-index:" + Z +
      ";background:linear-gradient(135deg,#1f93ff,#f04ec0);color:#fff;border-radius:10px;overflow:hidden;" +
      "font:700 12px Inter,system-ui,sans-serif;cursor:pointer;box-shadow:0 6px 20px -6px rgba(31,147,255,.7);user-select:none"
  );
  // A label span (status text updates here) + a ✕ to dismiss the button so it
  // never blocks the player's own controls on an embed we can't escape.
  const lbl = el("span", "display:inline-flex;align-items:center;gap:6px;padding:8px 10px 8px 12px", '<span style="font-size:15px;line-height:1">⤓</span> Download');
  lbl.className = "dm-lbl";
  lbl.onclick = trustedClick(onClick);
  const quality = el("span", "display:none;align-items:center;padding:8px;border-left:1px solid rgba(255,255,255,.4);font-size:11px;line-height:1", "Quality ▾");
  quality.className = "dm-quality";
  quality.title = "Choose video quality";
  quality.onclick = trustedClick(openMenu);
  const x = el("span", "display:inline-flex;align-items:center;justify-content:center;min-width:34px;border-left:1px solid rgba(255,255,255,.4);opacity:.9;font-size:13px;line-height:1", "✕");
  x.title = "Hide (lets you use the player's controls)";
  x.onclick = trustedClick(dismissBtn);
  btn.appendChild(lbl);
  btn.appendChild(quality);
  btn.appendChild(x);
  btn.onmouseenter = () => clearTimeout(hideT);
  btn.onmouseleave = scheduleHide;

  menu = el(
    "div",
    "display:none;position:fixed;z-index:" + Z +
      ";width:256px;max-height:320px;overflow:auto;background:rgba(17,20,33,.97);backdrop-filter:blur(14px);" +
      "border:1px solid rgba(255,255,255,.12);border-radius:12px;box-shadow:0 16px 50px -12px rgba(0,0,0,.7);" +
      "font:600 12px Inter,system-ui,sans-serif;color:#fff"
  );
  menu.onmouseenter = () => clearTimeout(hideT);
  menu.onmouseleave = scheduleHide;

  document.body.appendChild(btn);
  document.body.appendChild(menu);
}

// The button lives in the page's DOM, so page scripts could "click" it. Only act
// on clicks the browser attributes to the person.
function trustedClick(action) {
  return (e) => {
    e.stopPropagation();
    e.preventDefault();
    if (e.isTrusted) action();
  };
}

function isDismissed(media) {
  return dismissed.get(media) === location.href;
}

function showFor(v) {
  build();
  if (menuOpen) { clearTimeout(hideT); return; } // keep an already-open menu intact
  if (isDismissed(v)) return; // user closed the button for this media
  target = v;
  menu.style.display = "none";
  setLabel('<span style="font-size:15px;line-height:1">⤓</span> Download');
  const quality = btn.querySelector(".dm-quality");
  if (quality) quality.style.display = supportsExactQuality(scoped()) ? "inline-flex" : "none";
  btn.style.display = "flex";
  placeButton(v);
}

function placeButton(v) {
  const r = v.getBoundingClientRect();
  const bh = btn.offsetHeight || 34;
  const above = r.top - bh - 6;
  // Hang just outside the top-right corner so we don't cover the player's own
  // controls (e.g. the player's own info/share buttons); sit inside only if there's no room above.
  btn.style.top = (above >= 8 ? above : r.top + 8) + "px";
  const visibleRight = Math.min(r.right, innerWidth - 8);
  btn.style.left = Math.max(8, visibleRight - btn.offsetWidth) + "px";
}
function scheduleHide() {
  if (menuOpen) return; // never hide while the quality menu is open or loading
  clearTimeout(hideT);
  hideT = setTimeout(() => {
    if (menuOpen) return;
    if (btn) btn.style.display = "none";
    if (menu) menu.style.display = "none";
  }, 450);
}
// The ✕ on the button: hide it so the user can reach the player's own controls
// underneath (which we can't move out from under on a cross-origin embed). It
// stays away for this media until the page address changes; the right-click menu
// still offers the download.
function dismissBtn() {
  if (target) dismissed.set(target, location.href);
  menuOpen = false;
  detachDismiss();
  clearTimeout(hideT);
  if (btn) btn.style.display = "none";
  if (menu) menu.style.display = "none";
}
function setLabel(t) {
  const lbl = btn && btn.querySelector(".dm-lbl");
  if (lbl) lbl.innerHTML = t;
}
function reset() {
  setLabel('<span style="font-size:15px;line-height:1">⤓</span> Download');
}
function done(res) {
  const reload = res && !res.ok && /refresh|reload/i.test(res.error || "");
  const openPost = res && !res.ok && /open .*post/i.test(res.error || "");
  const playFirst = res && !res.ok && /play (?:the )?(?:video|media)|no media/i.test(res.error || "");
  const workerUnavailable = res && !res.ok && /receiving end|message port|worker/i.test(res.error || "");
  setLabel(res && res.ok ? "Sent ✓" : reload ? "Refresh page ↻" : openPost ? "Open post, retry" : playFirst ? "Play video, retry" : workerUnavailable ? "Extension unavailable" : "App offline");
  setTimeout(reset, 1900);
}

let pendingMediaBundle = null;

function handleMediaResult(res) {
  if (res && res.code === "choose" && res.bundle && Array.isArray(res.choices)) {
    showCandidateChooser(res);
    return;
  }
  done(res);
}

function showCandidateChooser(result) {
  build();
  // Asking again (from the right-click menu) brings a closed button back.
  if (target) {
    dismissed.delete(target);
    showFor(target);
  }
  pendingMediaBundle = result.bundle;
  menuOpen = true;
  clearTimeout(hideT);
  attachDismiss();
  setLabel("Choose source");
  menu.innerHTML = "";
  const head = el("div", "display:flex;align-items:center;gap:8px;padding:9px 13px;font-size:11px;color:#8b93b0;border-bottom:1px solid rgba(255,255,255,.08)");
  head.appendChild(el("span", "flex:1", "Choose the media you meant"));
  const close = el("span", "cursor:pointer;opacity:.6;font-size:14px;line-height:1;padding:0 2px", "✕");
  close.onclick = closeMenu;
  head.appendChild(close);
  menu.appendChild(head);
  result.choices.forEach((choice) => {
    const row = el(
      "div",
      "padding:9px 13px;cursor:pointer;border-bottom:1px solid rgba(255,255,255,.04)",
      `<div>${esc(choice.label)}</div><div style="margin-top:3px;color:#8b93b0;font-size:10px;font-weight:500">${esc(choice.detail || "")}</div>`
    );
    row.onmouseenter = () => (row.style.background = "rgba(31,147,255,.2)");
    row.onmouseleave = () => (row.style.background = "transparent");
    row.onclick = trustedClick(() => pickMediaCandidate(choice.index));
    menu.appendChild(row);
  });
  placeMenu();
  menu.style.display = "block";
}

function pickMediaCandidate(index) {
  const bundle = pendingMediaBundle;
  pendingMediaBundle = null;
  menuOpen = false;
  detachDismiss();
  menu.style.display = "none";
  setLabel("Sending…");
  rt({ dm: "media-choice", bundle, selectedIndex: index }, done);
}

// Explicit quality selection is a page-extractor workflow. Generic media capture
// below does not guess post permalinks or maintain a site allowlist.
function scoped() {
  return location.href;
}

function supportsExactQuality(url) {
  try {
    const host = new URL(url).hostname.toLowerCase();
    return host === "youtu.be" || host === "youtube.com" || host.endsWith(".youtube.com")
      || host === "youtube-nocookie.com" || host.endsWith(".youtube-nocookie.com");
  } catch (_) {
    return false;
  }
}

// Remember the exact media player under the context-menu click. The background
// correlates this intent with network evidence from the same frame and session.
let lastCtx = { intent: null, wrapFile: null };
document.addEventListener(
  "contextmenu",
  (e) => {
    const t = e.target;
    const m = MediaDom.mediaFromEvent(e, document, worthy);
    let wrapFile = null;
    if (t && t.closest) {
      // A media-viewer link in the click ancestry (e.g. a /media?url=… viewer wrapper).
      const a = MediaDom.closestComposed(t, "a[href]");
      if (a) {
        const real = unwrapMediaUrl(a.href);
        if (/^https?:/i.test(real) && DIRECT_FILE_RE.test(real)) wrapFile = real;
      }
    }
    if (m) target = m;
    const intent = m ? mediaIntent(m, "context-menu") : null;
    if (intent && wrapFile && !/^https?:/i.test(intent.currentSrc || "")) {
      intent.currentSrc = wrapFile;
      intent.sourceKind = "http";
    }
    lastCtx = { intent, wrapFile };
  },
  true
);

function onClick() {
  let v = target;
  if (!v || !v.isConnected || !worthy(v)) {
    const fallback = mediaAtPoint(pointX, pointY);
    if (fallback) v = fallback;
  }
  if (!v || !v.isConnected || !worthy(v)) {
    if (DM_DEBUG) console.log("[DownMan] Download clicked but no media is under the button", { hadTarget: !!target });
    done({ ok: false, error: "Play the media briefly, then retry Download." });
    return;
  }
  target = v;
  setLabel("Sending…");
  let intent;
  try {
    intent = mediaIntent(v, "button");
  } catch (err) {
    console.error("[DownMan] failed to read the clicked media", err);
    done({ ok: false, error: "Extension reloaded — refresh this page" });
    return;
  }
  if (DM_DEBUG) console.log("[DownMan] media-intent", JSON.stringify({
    build: chrome.runtime.getManifest().version,
    context: intent.contextKind,
    element: intent.element,
    currentSrc: intent.currentSrc,
    ownerMediaCount: intent.ownerMediaCount,
    nested: intent.nested,
    mediaKeys: intent.mediaKeys,
    pageUrls: intent.pageUrls,
  }));
  rt({ dm: "media-intent", intent }, (res) => {
    if (DM_DEBUG) console.log("[DownMan] media-result", JSON.stringify(res));
    handleMediaResult(res);
  });
}

function openMenu() {
  build();
  menuOpen = true;
  clearTimeout(hideT);
  attachDismiss();
  const url = scoped();
  const cached = fmtCache.get(url);
  if (cached && Date.now() - cached.ts < FMT_TTL) {
    render(cached.formats, cached.title);
    placeMenu();
    menu.style.display = "block";
    return;
  }
  menu.innerHTML = '<div style="padding:11px 13px;color:#9aa3c0">Loading qualities…</div>';
  placeMenu();
  menu.style.display = "block";
  rt({ dm: "formats", url, referer: location.href }, (res) => {
    if (!menuOpen) return; // user dismissed it while we waited
    if (!res || !res.ok) {
      menu.innerHTML = '<div style="padding:11px 13px;color:#ff8b8b">' + esc((res && res.error) || "Could not read formats") + "</div>";
      return;
    }
    fmtCache.set(url, { formats: res.formats || [], title: res.title || "", ts: Date.now() });
    render(res.formats || [], res.title || "");
    placeMenu();
  });
}

function placeMenu() {
  const b = btn.getBoundingClientRect();
  const mh = Math.min(320, menu.offsetHeight || 320);
  let top = b.bottom + 6;
  if (top + mh > innerHeight - 8) top = Math.max(8, b.top - 6 - mh); // flip above if it would overflow
  menu.style.top = top + "px";
  menu.style.left = Math.max(8, Math.min(b.right - 256, innerWidth - 264)) + "px";
}

function render(formats, title) {
  curTitle = title || "";
  if (!formats.length) {
    menu.innerHTML = '<div style="padding:11px 13px;color:#ff8b8b">No downloadable formats</div>';
    return;
  }
  menu.innerHTML = "";
  const head = el("div", "display:flex;align-items:center;gap:8px;padding:9px 13px;font-size:11px;color:#8b93b0;border-bottom:1px solid rgba(255,255,255,.08)");
  head.appendChild(el("span", "flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis", title ? esc(title) : "Choose quality"));
  const x = el("span", "cursor:pointer;opacity:.6;font-size:14px;line-height:1;padding:0 2px", "✕");
  x.onclick = closeMenu;
  head.appendChild(x);
  menu.appendChild(head);
  formats.forEach((f) => {
    const tag = f.kind === "audio" ? "♪" : f.kind === "video" ? "▷" : "◆";
    const row = el(
      "div",
      "padding:9px 13px;cursor:pointer;display:flex;align-items:center;gap:9px;border-bottom:1px solid rgba(255,255,255,.04)",
      '<span style="opacity:.6;width:12px;text-align:center">' + tag + "</span><span>" + esc(f.label) + "</span>"
    );
    row.onmouseenter = () => (row.style.background = "rgba(31,147,255,.2)");
    row.onmouseleave = () => (row.style.background = "transparent");
    row.onclick = trustedClick(() => pick(f.selector, f.label));
    menu.appendChild(row);
  });
}

function pick(selector, label) {
  menuOpen = false;
  detachDismiss();
  menu.style.display = "none";
  setLabel("Sending…");
  rt({ dm: "site", url: scoped(), format: selector, referer: location.href, title: curTitle, quality: label || "" }, done);
}

function closeMenu() {
  menuOpen = false;
  pendingMediaBundle = null;
  detachDismiss();
  if (menu) menu.style.display = "none";
  scheduleHide();
}
function attachDismiss() {
  detachDismiss();
  // Defer so the very click that opened the menu doesn't instantly close it.
  setTimeout(() => {
    if (!menuOpen) return;
    document.addEventListener("mousedown", onDocDown, true);
    document.addEventListener("keydown", onKeyDown, true);
  }, 0);
}
function detachDismiss() {
  document.removeEventListener("mousedown", onDocDown, true);
  document.removeEventListener("keydown", onKeyDown, true);
}
function onDocDown(e) {
  if ((menu && menu.contains(e.target)) || (btn && btn.contains(e.target))) return;
  closeMenu();
}
function onKeyDown(e) {
  if (e.key === "Escape") closeMenu();
}

// Players often put an interaction overlay above <video>, so delegated mouseover
// never targets the media itself. Walk the full hit-test stack and
// nearby containers to find the actual player under the pointer.
function mediaAtPoint(x, y) {
  return MediaDom.mediaAtPoint(document, x, y, worthy);
}

function revealPlayingMedia(root) {
  for (const nestedRoot of MediaDom.openRoots(root)) {
    if (nestedRoot !== root && nestedRoot.host) observeMediaRoot(nestedRoot);
  }
  const items = MediaDom.queryAll(root, MediaDom.MEDIA_SELECTOR, 128);
  const playable = items.filter((media) => !media.paused && !media.ended && media.readyState >= 2 && worthy(media) && !isDismissed(media));
  playable.forEach((media) => {
    observeMedia(media, "playing");
  });
  if (playable.length === 1) {
    const media = playable[0];
    clearTimeout(hideT);
    showFor(media);
    clearTimeout(window.__dmPlayHide);
    window.__dmPlayHide = setTimeout(scheduleHide, 4000);
  }
}

// Hover detection (delegated; cheap) + keep the button glued while scrolling.
function isMedia(t) {
  return MediaDom.isMedia(t);
}
document.addEventListener(
  "mouseover",
  (e) => {
    const v = MediaDom.mediaFromEvent(e, document, worthy);
    if (v && worthy(v)) {
      clearTimeout(hideT);
      showFor(v);
    }
  },
  true
);

let pointFrame = 0;
let pointX = 0;
let pointY = 0;
let lastPointScan = 0;
document.addEventListener(
  "pointermove",
  (e) => {
    if ((btn && btn.contains(e.target)) || (menu && menu.contains(e.target))) return;
    pointX = e.clientX;
    pointY = e.clientY;
    if (pointFrame) return;
    pointFrame = requestAnimationFrame(() => {
      pointFrame = 0;
      const now = performance.now();
      if (now - lastPointScan < 80) return;
      lastPointScan = now;
      const media = mediaAtPoint(pointX, pointY);
      if (media) {
        clearTimeout(hideT);
        showFor(media);
      } else if (btn && btn.style.display !== "none" && !menuOpen) {
        scheduleHide();
      }
    });
  },
  true
);
document.addEventListener(
  "mouseout",
  (e) => {
    if (MediaDom.mediaFromEvent(e, document, () => true)) scheduleHide();
  },
  true
);
// Reveal the capture button on the media you actually start playing, then
// let it fade if you don't reach for it.
function onMediaPlaying(e) {
  const v = MediaDom.mediaFromEvent(e, document, () => true);
  if (!v || !worthy(v) || isDismissed(v)) return;
  observeMedia(v, "playing");
  clearTimeout(hideT);
  showFor(v);
  clearTimeout(window.__dmPlayHide);
  window.__dmPlayHide = setTimeout(scheduleHide, 4000);
}

function onMediaReady(e) {
  const media = MediaDom.mediaFromEvent(e, document, () => true);
  revealPlayingMedia(media || e.target);
}

// Content scripts can arrive after autoplay has started, and SPA feeds add
// players long after document_idle. Cover both without polling the whole page.
setTimeout(() => revealPlayingMedia(document), 0);
setTimeout(() => revealPlayingMedia(document), 800);
let mutationFrame = 0;
let mutationTimer = 0;
const pendingMediaRoots = new Set();
const observedMediaRoots = new WeakSet();

function onMediaMutations(mutations) {
  for (const mutation of mutations) {
    mutation.addedNodes.forEach((node) => {
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      pendingMediaRoots.add(node);
      for (const nestedRoot of MediaDom.openRoots(node)) {
        if (nestedRoot !== node && nestedRoot.host) observeMediaRoot(nestedRoot);
      }
    });
  }
  if (!mutationFrame) {
    mutationFrame = requestAnimationFrame(() => {
      mutationFrame = 0;
      [...pendingMediaRoots].slice(0, 40).forEach(revealPlayingMedia);
    });
  }
  clearTimeout(mutationTimer);
  mutationTimer = setTimeout(() => {
    [...pendingMediaRoots].slice(-80).forEach(revealPlayingMedia);
    pendingMediaRoots.clear();
  }, 300);
}

function observeMediaRoot(root) {
  if (!root || observedMediaRoots.has(root)) return;
  observedMediaRoots.add(root);
  root.addEventListener("playing", onMediaPlaying, true);
  root.addEventListener("loadedmetadata", onMediaReady, true);
  root.addEventListener("canplay", onMediaReady, true);
  new MutationObserver(onMediaMutations).observe(root, { childList: true, subtree: true });
  for (const nestedRoot of MediaDom.openRoots(root)) {
    if (nestedRoot !== root && nestedRoot.host) observeMediaRoot(nestedRoot);
  }
}

observeMediaRoot(document);
window.addEventListener(
  "scroll",
  () => {
    if (btn && btn.style.display !== "none" && target) {
      const r = target.getBoundingClientRect();
      if ((r.bottom < 0 || r.top > innerHeight) && !menuOpen) {
        btn.style.display = "none";
        menu.style.display = "none";
      } else {
        placeButton(target);
        if (menuOpen) placeMenu();
      }
    }
  },
  true
);

// Collect every sizeable image + direct file link on the page (the "grab all" feature).
const PAGE_FILE_RE = /\.(jpe?g|png|gif|webp|bmp|svg|avif|tiff?|pdf|epub|zip|rar|7z|tar|gz|xz|mp4|mkv|webm|mov|avi|mp3|flac|wav|m4a|ogg|docx?|xlsx?|pptx?|csv|iso|deb|appimage|exe|msi)(\?|$)/i;

function largestFromSrcset(srcset) {
  let best = "";
  let bestWidth = -1;
  for (const entry of String(srcset || "").split(",")) {
    const parts = entry.trim().split(/\s+/);
    const url = parts[0];
    if (!/^https?:/i.test(url)) continue;
    const width = parseInt(parts[1] || "", 10) || 0;
    if (width > bestWidth) { best = url; bestWidth = width; }
  }
  return best;
}

function scanImages() {
  const urls = new Set();
  document.querySelectorAll("img").forEach((img) => {
    const w = img.naturalWidth || img.width || 0;
    const h = img.naturalHeight || img.height || 0;
    const src = img.currentSrc || img.src || "";
    if (w >= 200 && h >= 200 && /^https?:/i.test(src)) urls.add(src);
  });
  document.querySelectorAll("a[href]").forEach((a) => {
    if (PAGE_FILE_RE.test(a.href)) urls.add(a.href);
  });
  document.querySelectorAll("source[srcset]").forEach((s) => {
    const best = largestFromSrcset(s.srcset);
    if (best) urls.add(best);
  });
  return [...urls];
}

chrome.runtime.onMessage.addListener((m, _s, reply) => {
  if (m.dm === "scan-images") { reply(scanImages()); return; }
  if (m.dm === "media-chooser" && m.result) {
    showCandidateChooser(m.result);
    reply({ ok: true });
    return;
  }
  if (m.dm === "ctx-url") {
    if (lastCtx.intent) reply({ kind: "intent", intent: lastCtx.intent });
    else if (lastCtx.wrapFile) reply({ kind: "file", url: lastCtx.wrapFile });
    else reply({ kind: "none" });
    return;
  }
});
