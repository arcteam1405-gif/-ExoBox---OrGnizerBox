'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');

const SP = require('../src/selector.js');
const { makeDom } = require('./helpers.js');

// A selector is "good" if it resolves to exactly the element we asked about.
function assertUniquelySelects(doc, selector, el, message) {
  const found = doc.querySelectorAll(selector);
  assert.equal(found.length, 1, message + ` (expected 1 match, got ${found.length} for "${selector}")`);
  assert.equal(found[0], el, message + ` (matched the wrong element for "${selector}")`);
}

function assertXPathResolves(evaluate, xpathExpr, el, message) {
  const nodes = evaluate(xpathExpr);
  assert.ok(nodes, message + ` (evaluation failed for "${xpathExpr}")`);
  assert.equal(nodes.length, 1, message + ` (expected 1 node, got ${nodes.length} for "${xpathExpr}")`);
  assert.equal(nodes[0], el, message + ` (resolved the wrong node for "${xpathExpr}")`);
}

// ---------------------------------------------------------------------------
// CSS selector
// ---------------------------------------------------------------------------

test('prefers a unique id', () => {
  const { doc } = makeDom(`
    <main>
      <div class="card"><span id="price">$42</span></div>
    </main>`);
  const el = doc.getElementById('price');
  const sel = SP.getCssSelector(el);
  assert.equal(sel, '#price');
  assertUniquelySelects(doc, sel, el, 'id selector');
});

test('uses a stable data-testid over a positional path', () => {
  const { doc } = makeDom(`
    <ul>
      <li>one</li>
      <li data-testid="target">two</li>
      <li>three</li>
    </ul>`);
  const el = doc.querySelector('[data-testid="target"]');
  const sel = SP.getCssSelector(el);
  assert.equal(sel, 'li[data-testid="target"]');
  assertUniquelySelects(doc, sel, el, 'data-testid selector');
});

test('uses a stable class combination when it is unique', () => {
  const { doc } = makeDom(`
    <div>
      <p class="lead">intro</p>
      <p class="body highlight">the one</p>
      <p class="body">other</p>
    </div>`);
  const el = doc.querySelector('.highlight');
  const sel = SP.getCssSelector(el);
  assert.ok(sel.includes('highlight'), 'should key on the meaningful class');
  assertUniquelySelects(doc, sel, el, 'class selector');
});

test('ignores machine-generated classes and still resolves uniquely', () => {
  const { doc } = makeDom(`
    <section>
      <article class="css-1a2b3c product">A</article>
      <article class="css-9z8y7x product">B</article>
    </section>`);
  const el = doc.querySelectorAll('article')[1];
  const sel = SP.getCssSelector(el);
  assert.ok(!sel.includes('css-9z8y7x'), 'should not use the hashed class: ' + sel);
  assertUniquelySelects(doc, sel, el, 'selector avoiding dynamic classes');
});

test('falls back to :nth-of-type when siblings are otherwise identical', () => {
  const { doc } = makeDom(`
    <table><tbody>
      <tr><td>r1c1</td><td>r1c2</td></tr>
      <tr><td>r2c1</td><td>r2c2</td></tr>
    </tbody></table>`);
  const el = doc.querySelectorAll('tr')[1].querySelectorAll('td')[1]; // r2c2
  const sel = SP.getCssSelector(el);
  assertUniquelySelects(doc, sel, el, 'nth-of-type path');
  assert.equal(doc.querySelector(sel).textContent, 'r2c2');
});

test('builds a descendant path for a deeply nested plain element', () => {
  const { doc } = makeDom(`
    <div id="root">
      <div><div><span>a</span><span>b</span></div></div>
    </div>`);
  const el = doc.querySelectorAll('#root span')[1]; // 'b'
  const sel = SP.getCssSelector(el);
  assertUniquelySelects(doc, sel, el, 'nested descendant path');
  assert.equal(doc.querySelector(sel).textContent, 'b');
});

test('generated selectors are unique across a realistic page', () => {
  const { doc } = makeDom(`
    <html><body>
      <header><nav><a href="/">Home</a><a href="/about">About</a></nav></header>
      <main>
        <section class="products">
          <article class="product"><h2>Widget</h2><span class="price">$10</span><button class="buy">Buy</button></article>
          <article class="product"><h2>Gadget</h2><span class="price">$20</span><button class="buy">Buy</button></article>
          <article class="product featured"><h2>Gizmo</h2><span class="price">$30</span><button class="buy">Buy</button></article>
        </section>
      </main>
    </body></html>`);

  const targets = Array.from(doc.querySelectorAll('a, h2, span, button, article'));
  for (const el of targets) {
    const sel = SP.getCssSelector(el);
    assert.ok(sel, 'a selector was produced for <' + el.tagName.toLowerCase() + '>');
    assertUniquelySelects(doc, sel, el, 'realistic page element <' + el.tagName.toLowerCase() + '>');
  }
});

// ---------------------------------------------------------------------------
// XPath
// ---------------------------------------------------------------------------

test('absolute XPath resolves to the target element', () => {
  const { doc, evaluate } = makeDom(`
    <div><p>one</p><p>two</p><p>three</p></div>`);
  const el = doc.querySelectorAll('p')[2];
  const xp = SP.getAbsoluteXPath(el);
  assert.ok(xp.startsWith('/'), 'absolute xpath starts at root');
  assertXPathResolves(evaluate, xp, el, 'absolute xpath');
});

test('relative XPath keys on id when available', () => {
  const { doc, evaluate } = makeDom(`
    <div><span id="total">100</span></div>`);
  const el = doc.getElementById('total');
  const xp = SP.getRelativeXPath(el, { evaluate });
  assert.ok(xp.includes('@id'), 'relative xpath uses @id: ' + xp);
  assertXPathResolves(evaluate, xp, el, 'relative xpath by id');
});

test('relative XPath keys on leaf text when there is no id/attribute', () => {
  const { doc, evaluate } = makeDom(`
    <ul><li>Apples</li><li>Bananas</li><li>Cherries</li></ul>`);
  const el = doc.querySelectorAll('li')[1]; // Bananas
  const xp = SP.getRelativeXPath(el, { evaluate });
  assertXPathResolves(evaluate, xp, el, 'relative xpath by text');
});

test('XPath literal escapes embedded quotes with concat()', () => {
  const lit = SP.xpathLiteral(`it's a "quote"`);
  assert.ok(lit.startsWith('concat('), 'mixed quotes use concat: ' + lit);
});

// ---------------------------------------------------------------------------
// Python snippets
// ---------------------------------------------------------------------------

test('snippets embed the selector and the discreet site credit', () => {
  const { doc } = makeDom(`<div><a id="link" href="/x">go</a></div>`);
  const el = doc.getElementById('link');
  const out = SP.pick(el);

  assert.equal(out.css, '#link');
  for (const key of ['beautifulsoup', 'parsel', 'scrapy']) {
    assert.ok(out.snippets[key].includes('python-web-scraping.com'), key + ' credits the site');
  }
  assert.ok(out.snippets.beautifulsoup.includes('select_one("#link")'), 'bs4 uses select_one');
  assert.ok(out.snippets.parsel.includes('sel.css("#link")'), 'parsel uses css()');
  assert.ok(out.snippets.parsel.includes('sel.xpath('), 'parsel offers an xpath form');
  assert.ok(out.snippets.scrapy.includes('response.css('), 'scrapy uses response.css');
});

test('pick() returns element info with text preview and attributes', () => {
  const { doc } = makeDom(`<div><button class="buy" data-sku="A1">  Add to cart  </button></div>`);
  const el = doc.querySelector('button');
  const out = SP.pick(el);
  assert.equal(out.info.tag, 'button');
  assert.equal(out.info.text, 'Add to cart');
  assert.equal(out.info.attributes['data-sku'], 'A1');
  assert.ok(out.info.classes.includes('buy'));
});

// ---------------------------------------------------------------------------
// looksDynamic heuristic
// ---------------------------------------------------------------------------

test('looksDynamic flags generated tokens and keeps meaningful ones', () => {
  assert.equal(SP.looksDynamic('css-1a2b3c'), true);
  assert.equal(SP.looksDynamic('sc-bdVaJa'), true);
  assert.equal(SP.looksDynamic('item-83920'), true);
  assert.equal(SP.looksDynamic('product-card'), false);
  assert.equal(SP.looksDynamic('price'), false);
  assert.equal(SP.looksDynamic('nav-primary'), false);
});
