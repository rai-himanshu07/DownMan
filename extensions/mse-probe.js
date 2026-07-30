// DownMan MSE ownership probe. Runs in the page's MAIN world at document_start.
// It reports URL/MediaSource timing evidence only; media bytes are never copied.
(() => {
  "use strict";
  if (window.__downmanMseProbeInstalled) return;
  window.__downmanMseProbeInstalled = true;

  const SIGNAL = "__downmanMseSignalV1";
  const CONTROL = "__downmanMseControlV1";
  const RECENT_LIMIT = 16;
  const REPLAY_LIMIT = 32;
  const CORRELATION_MS = 2500;
  const REPLAY_TTL_MS = 2 * 60 * 1000;
  const MEDIA_URL_RE = /\.(?:m3u8|mpd|mp4|m4v|webm|mkv|mov|m4a|mp3|aac|flac|ogg|wav|opus|ts)(?:[?#]|$)/i;
  const sourceIds = new WeakMap();
  const recent = [];
  const objectUrls = new Map();
  const ownership = [];
  let resourceCursor = 0;
  let sequence = 0;

  function sourceId(source) {
    let id = sourceIds.get(source);
    if (!id) {
      sequence += 1;
      id = `dm-ms-${sequence}`;
      sourceIds.set(source, id);
    }
    return id;
  }

  function emit(payload) {
    try { window.postMessage({ [SIGNAL]: true, ...payload }, "*"); } catch (_) { /* detached frame */ }
  }

  function rememberOwnership(payload) {
    ownership.push(payload);
    if (ownership.length > REPLAY_LIMIT) ownership.shift();
    emit(payload);
  }

  window.addEventListener("message", (event) => {
    if (event.source !== window || !event.data || event.data[CONTROL] !== true || event.data.kind !== "ready") return;
    const now = Date.now();
    for (const [objectUrl, id] of objectUrls) emit({ kind: "object-url", sourceId: id, objectUrl });
    for (const payload of ownership) {
      if (now - payload.observedAt <= REPLAY_TTL_MS) emit(payload);
    }
  }, false);

  function mediaLike(url, contentType) {
    return /^https?:/i.test(url)
      && (/^(?:video|audio)\//i.test(contentType)
        || /(?:mpegurl|dash\+xml)/i.test(contentType)
        || MEDIA_URL_RE.test(url));
  }

  function record(url, contentType, observedAt = performance.now()) {
    if (!mediaLike(url, contentType)) return;
    recent.push({ url, contentType, at: observedAt });
    if (recent.length > RECENT_LIMIT) recent.shift();
  }

  function refreshResourceTimings() {
    try {
      const entries = performance.getEntriesByType?.("resource") || [];
      if (entries.length < resourceCursor) resourceCursor = 0;
      for (let index = resourceCursor; index < entries.length; index += 1) {
        const entry = entries[index];
        const initiator = String(entry?.initiatorType || "").toLowerCase();
        if (initiator && !["audio", "fetch", "other", "video", "xmlhttprequest"].includes(initiator)) continue;
        const observedAt = Number(entry?.responseEnd) || performance.now();
        record(String(entry?.name || ""), String(entry?.contentType || ""), observedAt);
      }
      resourceCursor = entries.length;
    } catch (_) { /* Resource Timing is best-effort */ }
  }

  try {
    const original = URL.createObjectURL;
    URL.createObjectURL = function downmanCreateObjectURL(value) {
      const url = original.call(this, value);
      if (typeof MediaSource !== "undefined" && value instanceof MediaSource) {
        const id = sourceId(value);
        objectUrls.set(url, id);
        while (objectUrls.size > REPLAY_LIMIT) objectUrls.delete(objectUrls.keys().next().value);
        emit({ kind: "object-url", sourceId: id, objectUrl: url });
      }
      return url;
    };
  } catch (_) { /* frozen API */ }

  if (typeof MediaSource !== "undefined") {
    try {
      const originalAdd = MediaSource.prototype.addSourceBuffer;
      MediaSource.prototype.addSourceBuffer = function downmanAddSourceBuffer(mimeType) {
        const buffer = originalAdd.call(this, mimeType);
        const id = sourceId(this);
        try {
          const originalAppend = buffer.appendBuffer;
          buffer.appendBuffer = function downmanAppendBuffer(data) {
            refreshResourceTimings();
            const now = performance.now();
            const matches = recent
              .filter((entry) => now - entry.at <= CORRELATION_MS)
              .slice(-4);
            for (const entry of matches) {
              rememberOwnership({
                kind: "owned-url",
                sourceId: id,
                url: entry.url,
                contentType: mimeType || entry.contentType,
                observedAt: Date.now(),
              });
            }
            return originalAppend.call(this, data);
          };
        } catch (_) { /* frozen SourceBuffer */ }
        return buffer;
      };
    } catch (_) { /* frozen MediaSource */ }
  }

})();
