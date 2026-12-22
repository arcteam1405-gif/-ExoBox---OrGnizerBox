'use strict';

const { JSDOM } = require('jsdom');

/**
 * Build a jsdom document from an HTML string and return the pieces the tests
 * need: the document plus an `evaluate` function backed by the same
 * `document.evaluate` API the extension uses in a real browser.
 */
function makeDom(html) {
  const dom = new JSDOM(html);
  const doc = dom.window.document;

  // Expose CSS.escape to selector.js if it reaches for it.
  global.CSS = dom.window.CSS;

  const XPathResult = dom.window.XPathResult;
  const evaluate = (expr) => {
    try {
      const result = doc.evaluate(expr, doc, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
      const nodes = [];
      for (let i = 0; i < result.snapshotLength; i++) {
        nodes.push(result.snapshotItem(i));
      }
      return nodes;
    } catch (e) {
      return null;
    }
  };

  return { dom, doc, evaluate };
}

module.exports = { makeDom };
