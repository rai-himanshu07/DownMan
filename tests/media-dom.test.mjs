import assert from "node:assert/strict";
import test from "node:test";

await import("../extensions/media-dom.js");
const mediaDom = globalThis.DownManMediaDom;

function node(tagName, rect = { left: 0, top: 0, right: 640, bottom: 360 }) {
  return {
    nodeType: 1,
    tagName,
    parentElement: null,
    shadowRoot: null,
    isConnected: true,
    children: [],
    getBoundingClientRect: () => rect,
    getRootNode() { return this.root || this; },
    matches(selector) {
      return selector.split(/,\s*/).some((part) => part === "*" || part.toUpperCase() === this.tagName);
    },
    closest(selector) {
      let current = this;
      while (current) {
        if (current.matches?.(selector)) return current;
        current = current.parentElement;
      }
      return null;
    },
    querySelectorAll(selector) {
      const output = [];
      const visit = (current) => {
        for (const child of current.children || []) {
          if (child.matches?.(selector)) output.push(child);
          visit(child);
        }
      };
      visit(this);
      return output;
    },
  };
}

function shadowFixture() {
  const documentRoot = node("DOCUMENT");
  const article = node("ARTICLE");
  const host = node("SHREDDIT-PLAYER");
  const shadow = node("#SHADOW-ROOT");
  const overlay = node("DIV");
  const video = node("VIDEO");
  documentRoot.children = [article];
  article.parentElement = documentRoot;
  article.children = [host];
  host.parentElement = article;
  host.shadowRoot = shadow;
  shadow.host = host;
  shadow.children = [video, overlay];
  video.root = shadow;
  overlay.root = shadow;
  documentRoot.elementsFromPoint = () => [host, article];
  shadow.elementsFromPoint = () => [overlay, video];
  return { article, documentRoot, host, overlay, shadow, video };
}

test("composed ancestry crosses an open shadow root", () => {
  const { article, video } = shadowFixture();
  assert.equal(mediaDom.composedParent(video).tagName, "SHREDDIT-PLAYER");
  assert.equal(mediaDom.closestComposed(video, "article"), article);
});

test("open-root queries include shadow media but not duplicate light nodes", () => {
  const { documentRoot, video } = shadowFixture();
  assert.deepEqual(mediaDom.queryAll(documentRoot, "video, audio"), [video]);
  assert.equal(mediaDom.openRoots(documentRoot).length, 2);
});

test("point hit testing reaches a video behind a shadow overlay", () => {
  const { documentRoot, video } = shadowFixture();
  assert.equal(mediaDom.mediaAtPoint(documentRoot, 320, 180), video);
});

test("composed context-menu paths preserve the exact shadow video", () => {
  const { documentRoot, host, overlay, shadow, video } = shadowFixture();
  const event = {
    clientX: 320,
    clientY: 180,
    composedPath: () => [video, overlay, shadow, host, documentRoot],
  };
  assert.equal(mediaDom.mediaFromEvent(event, documentRoot), video);
});
