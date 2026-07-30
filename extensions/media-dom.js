(function (root, factory) {
  const api = factory();
  root.DownManMediaDom = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const MEDIA_SELECTOR = "video, audio";

  function isMedia(node) {
    const tag = String(node?.tagName || "").toUpperCase();
    return tag === "VIDEO" || tag === "AUDIO";
  }

  function composedParent(node) {
    if (!node) return null;
    if (node.parentElement) return node.parentElement;
    const root = node.getRootNode?.();
    return root && root.host ? root.host : null;
  }

  function closestComposed(node, selector) {
    let current = node && node.nodeType === 1 ? node : node?.parentElement || null;
    while (current) {
      const match = current.closest?.(selector);
      if (match) return match;
      const root = current.getRootNode?.();
      current = root && root.host ? root.host : null;
    }
    return null;
  }

  function openRoots(root, limit = 64) {
    const roots = [];
    const pending = root ? [root] : [];
    const seen = new Set();
    let scanned = 0;
    while (pending.length && roots.length < limit && scanned < 10000) {
      const current = pending.shift();
      if (!current || seen.has(current)) continue;
      seen.add(current);
      roots.push(current);
      if (current.shadowRoot) pending.push(current.shadowRoot);
      const descendants = current.querySelectorAll?.("*") || [];
      for (const element of descendants) {
        scanned += 1;
        if (element.shadowRoot) pending.push(element.shadowRoot);
        if (scanned >= 10000) break;
      }
    }
    return roots;
  }

  function queryAll(root, selector, limit = 256) {
    const matches = [];
    const seen = new Set();
    for (const scope of openRoots(root)) {
      if (scope.matches?.(selector) && !seen.has(scope)) {
        seen.add(scope);
        matches.push(scope);
      }
      for (const element of scope.querySelectorAll?.(selector) || []) {
        if (seen.has(element)) continue;
        seen.add(element);
        matches.push(element);
        if (matches.length >= limit) return matches;
      }
    }
    return matches;
  }

  function pointNodes(root, x, y, limit = 64) {
    const nodes = [];
    const pending = root ? [root] : [];
    const seenRoots = new Set();
    const seenNodes = new Set();
    while (pending.length && nodes.length < limit) {
      const scope = pending.shift();
      if (!scope || seenRoots.has(scope)) continue;
      seenRoots.add(scope);
      let hits = [];
      try {
        hits = scope.elementsFromPoint?.(x, y) || [];
        if (!hits.length && scope.elementFromPoint) {
          const hit = scope.elementFromPoint(x, y);
          if (hit) hits = [hit];
        }
      } catch (_) { /* detached root */ }
      for (const node of hits) {
        if (!seenNodes.has(node)) {
          seenNodes.add(node);
          nodes.push(node);
        }
        if (node?.shadowRoot) pending.push(node.shadowRoot);
        const nodeRoot = node?.getRootNode?.();
        if (nodeRoot && nodeRoot !== scope && nodeRoot.host) pending.push(nodeRoot);
        if (nodes.length >= limit) break;
      }
    }
    return nodes;
  }

  function mediaAtPoint(root, x, y, worthy = () => true) {
    const candidates = new Set();
    for (const node of pointNodes(root, x, y)) {
      if (isMedia(node)) candidates.add(node);
      const direct = node?.closest?.(MEDIA_SELECTOR);
      if (direct) candidates.add(direct);
      const nodeRoot = node?.getRootNode?.();
      for (const media of queryAll(nodeRoot && nodeRoot.host ? nodeRoot : node, MEDIA_SELECTOR, 32)) {
        candidates.add(media);
      }
    }
    const containing = [...candidates].filter((media) => {
      if (media.isConnected === false || !worthy(media)) return false;
      const rect = media.getBoundingClientRect?.();
      return rect && x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
    });
    return containing.length === 1 ? containing[0] : null;
  }

  function mediaFromEvent(event, root, worthy = () => true) {
    for (const node of event?.composedPath?.() || []) {
      if (isMedia(node) && worthy(node)) return node;
      const direct = node?.closest?.(MEDIA_SELECTOR);
      if (direct && worthy(direct)) return direct;
    }
    return mediaAtPoint(root, event?.clientX || 0, event?.clientY || 0, worthy);
  }

  return {
    MEDIA_SELECTOR,
    closestComposed,
    composedParent,
    isMedia,
    mediaAtPoint,
    mediaFromEvent,
    openRoots,
    pointNodes,
    queryAll,
  };
});
