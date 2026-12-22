'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { JSDOM } = require('jsdom');

const EXT = path.resolve(__dirname, '..');
const SP = require('../lib/selector.js');
const Schema = require('../lib/studio-schema.js');
const Recovery = require('../lib/recovery.js');

function fixture(name) {
  return fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
}

function loadHtml(html, url = 'https://example.test/movie/dune-2/') {
  const dom = new JSDOM(html, { url });
  return { dom, doc: dom.window.document, window: dom.window };
}

function clean(value) {
  return String(value == null ? '' : value).replace(/\s+/g, ' ').trim();
}

// Mirrors the metadata the content-script picker stores alongside a field.
function metaFor(el, pick, attr) {
  const attrs = {};
  for (const a of Array.from(el.attributes || [])) {
    if (/^(id|class|itemprop|role|name|title|alt|aria-label|data-[\w-]+)$/i.test(a.name)) {
      if (/^(id|class)$/i.test(a.name) && /\d{4,}/.test(a.value)) continue;
      if (a.value && a.value.length <= 80) attrs[a.name.toLowerCase()] = a.value;
    }
  }
  const ancestors = [];
  let node = el.parentElement;
  while (node && node.nodeType === 1 && ancestors.length < 4) {
    const tag = node.tagName.toLowerCase();
    if (tag === 'html') break;
    const classes = Array.from(node.classList || []).filter((c) => !/^(css|sc|jsx)-/i.test(c)).slice(0, 2);
    ancestors.push(tag + (node.id && !/\d{4,}/.test(node.id) ? '#' + node.id : '') + (classes.length ? '.' + classes.join('.') : ''));
    node = node.parentElement;
  }
  let depth = 0;
  let cur = el;
  while (cur && cur.parentElement && cur.parentElement.nodeType === 1) { depth++; cur = cur.parentElement; }
  const text = clean(el.textContent);
  return {
    tag: el.tagName.toLowerCase(),
    attrs,
    classes: Array.from(el.classList || []).slice(0, 6),
    ancestorContext: ancestors,
    depth,
    isLeaf: el.children.length === 0,
    textLength: text.length,
    sampleText: text.slice(0, 160),
    attrName: attr || 'text',
    selector: pick ? pick.css : '',
    xpath: pick ? pick.xpath : '',
  };
}

function pickField(doc, semantic, selector, attr = 'text', url = 'https://example.test/movie/dune-2/') {
  const el = doc.querySelector(selector);
  assert.ok(el, `missing fixture element ${selector}`);
  const pick = SP.pick(el);
  const draft = {
    sem: semantic,
    selector: pick.css,
    xpath: pick.xpath,
    attr,
    meta: metaFor(el, pick, attr),
    url,
    at: 1700000000000,
  };
  if (semantic === 'genres' || semantic === 'cast' || semantic === 'trailer') draft.multiple = true;
  return draft;
}

function buildDraftFromV1() {
  const { doc } = loadHtml(fixture('movie-v1.html'));
  let draft = Schema.emptyDraft({
    siteKey: 'site_moviezone',
    siteName: 'MovieZone',
    baseUrl: 'https://example.test',
    urlPattern: 'example.test/movie/',
    itemPathRegex: '^/movie/[^/]+/?$',
  });
  const picks = [
    pickField(doc, 'title', 'h1.movie-title'),
    pickField(doc, 'original_title', '.original-title'),
    pickField(doc, 'release_year', '.release-year'),
    pickField(doc, 'poster', 'img.poster', 'src'),
    pickField(doc, 'synopsis', '.storyline'),
    pickField(doc, 'rating', '.rating'),
    pickField(doc, 'imdb_id', '.imdb-id'),
    pickField(doc, 'genres', '.genres a'),
    pickField(doc, 'cast', '.actor-name'),
    pickField(doc, 'trailer', '.trailer-link', 'href'),
  ];
  for (const picked of picks) draft = Schema.addFieldToDraft(draft, picked);
  return { draft, doc };
}

test('A. manifest is valid MV3 and references existing, parseable files', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(EXT, 'manifest.json'), 'utf8'));
  assert.equal(manifest.manifest_version, 3);
  assert.equal(manifest.name, 'EXOBOX Universal Scraper Studio');
  assert.ok(manifest.background && manifest.background.service_worker);
  assert.ok(manifest.action && manifest.action.default_popup);
  // Minimal permissions: no all-urls access, no permanent content script, no tabs permission.
  assert.deepEqual(manifest.permissions.slice().sort(), ['activeTab', 'scripting', 'storage']);
  assert.deepEqual(manifest.host_permissions.slice().sort(), ['http://127.0.0.1/*', 'http://localhost/*']);
  assert.equal(manifest.content_scripts, undefined);
  for (const file of [manifest.background.service_worker, manifest.action.default_popup]) {
    assert.ok(fs.existsSync(path.join(EXT, file)), `${file} missing`);
  }
  const popupHtml = fs.readFileSync(path.join(EXT, manifest.action.default_popup), 'utf8');
  for (const match of popupHtml.matchAll(/<script src="([^"]+)"/g)) {
    assert.ok(fs.existsSync(path.join(EXT, match[1])), `popup script ${match[1]} missing`);
  }
  const background = fs.readFileSync(path.join(EXT, manifest.background.service_worker), 'utf8');
  for (const match of background.matchAll(/importScripts\(([^)]+)\)/g)) {
    for (const file of match[1].matchAll(/'([^']+)'/g)) {
      assert.ok(fs.existsSync(path.join(EXT, file[1])), `importScript ${file[1]} missing`);
    }
  }
  const injectBlock = /const INJECT_FILES = \[([\s\S]*?)\];/.exec(background);
  assert.ok(injectBlock, 'INJECT_FILES list missing');
  for (const file of injectBlock[1].matchAll(/'([^']+)'/g)) {
    assert.ok(fs.existsSync(path.join(EXT, file[1])), `injected file ${file[1]} missing`);
  }
});

test('A2. every extension JavaScript file parses without syntax errors', () => {
  for (const rel of ['background.js', 'popup.js', 'content/studio.js', 'lib/selector.js', 'lib/studio-schema.js', 'lib/recovery.js']) {
    const source = fs.readFileSync(path.join(EXT, rel), 'utf8');
    assert.doesNotThrow(() => new vm.Script(source, { filename: rel }), `${rel} has a syntax error`);
  }
});

test('B/C/D. visual pick generates CSS, XPath, element info and a semantic draft field', () => {
  const { doc } = loadHtml(`
    <main>
      <article class="movie-card">
        <h1 id="film-title" class="title">The Film</h1>
        <img class="poster" data-testid="poster-img" src="/p.jpg" width="200">
      </article>
    </main>`);
  const title = doc.getElementById('film-title');
  const pick = SP.pick(title);
  assert.equal(pick.css, '#film-title');
  assert.ok(pick.xpath && (pick.xpath.startsWith('//') || pick.xpath.startsWith('/')));
  assert.ok(pick.xpath.includes("id='film-title'") || pick.xpath.includes('id="film-title"'));
  assert.equal(pick.info.tag, 'h1');
  assert.equal(pick.info.text, 'The Film');
  const poster = doc.querySelector('img.poster');
  const posterCss = SP.getCssSelector(poster);
  assert.ok(posterCss.includes('data-testid') || posterCss.includes('poster'), `selector was ${posterCss}`);
  assert.ok(!/^[a-z]+:nth-child\(\d+\)$/.test(posterCss), 'selector must not rely only on nth-child');
  const draft = Schema.addFieldToDraft(Schema.emptyDraft({ url: 'https://site.test/movie/x/' }), {
    sem: 'title', selector: pick.css, xpath: pick.xpath, attr: 'text', meta: metaFor(title, pick, 'text'), url: 'https://site.test/movie/x/',
  });
  assert.equal(draft.fields.title.detailKey, 'title_fa');
  assert.deepEqual(draft.fields.title.selectors, ['#film-title']);
  assert.equal(draft.fields.title.meta.tag, 'h1');
  // Second pick for the same field adds a fallback selector instead of replacing it.
  const draft2 = Schema.addFieldToDraft(draft, {
    sem: 'title', selector: 'h1.title', xpath: '//h1', attr: 'text', meta: metaFor(title, pick, 'text'), url: 'https://site.test/movie/x/',
  });
  assert.deepEqual(draft2.fields.title.selectors, ['#film-title', 'h1.title']);
});

test('E. repeated list structure is detected for picked elements', () => {
  const { doc } = loadHtml(fixture('movie-v1.html'));
  const actor = doc.querySelector('.actor-name');
  const info = Recovery.repeatedInfo(actor);
  assert.equal(info.count, 2);
  assert.equal(info.sameTagSiblings, 2);
  assert.ok(info.listParent.includes('cast'));
  assert.ok(info.selector.includes('actor-name'));
});

test('J/K. configuration serialization maps fields, preserves versions and validates shape', () => {
  const { draft } = buildDraftFromV1();
  // Add special fields and a custom field.
  let next = Schema.addFieldToDraft(draft, {
    sem: 'download_links', selector: '.trailer-link', attr: 'href', multiple: true, meta: { tag: 'a' },
  });
  next = Schema.addFieldToDraft(next, { sem: 'next_page', selector: '.next-link', attr: 'href', meta: { tag: 'a' } });
  next = Schema.addFieldToDraft(next, { sem: 'language_note', selector: '.info-extra', attr: 'text', meta: { tag: 'div' } });
  next.siteName = 'MovieZone';
  const config = Schema.buildConfig(next);
  assert.equal(config.key, 'site_moviezone');
  assert.equal(config.base_url, 'https://example.test');
  assert.equal(config.detail.title_fa.selectors[0], 'h1[itemprop="name"]');
  assert.equal(config.detail.poster.attr, 'src');
  assert.equal(config.detail.trailers.attr, 'href');
  assert.equal(config.detail.trailers.multiple, true);
  assert.equal(config.detail.year.regex, '((?:18|19|20)\\d{2})');
  assert.equal(config.detail.imdb_id.regex, '(tt\\d{7,10})');
  assert.equal(config.downloads.links, '.trailer-link');
  assert.equal(config.listing.next_page, '.next-link');
  assert.ok(config.detail.language_note, 'custom field should be stored in detail');
  assert.deepEqual(config.studio.requiredFields, ['title_fa', 'year']);
  assert.ok(config.studio.fieldMeta.title_fa.selector);
  const roundTrip = JSON.parse(JSON.stringify(config));
  assert.deepEqual(roundTrip.detail.title_fa, config.detail.title_fa);
  const shape = Schema.validateConfigShape(config);
  assert.equal(shape.ok, true, shape.errors.join('; '));

  // Version metadata is part of the serialized config and preserved through round-trip.
  const versioned = JSON.parse(JSON.stringify(config));
  versioned.studio.configVersion = 3;
  assert.equal(JSON.parse(JSON.stringify(versioned)).studio.configVersion, 3);
});

test('K. shape validation rejects missing key, bad base URL, missing required fields and script tags', () => {
  const { draft } = buildDraftFromV1();
  const config = Schema.buildConfig(draft);
  const badKey = { ...config, key: '../evil' };
  assert.equal(Schema.validateConfigShape(badKey).ok, false);
  const badUrl = { ...config, base_url: 'ftp://example.test' };
  assert.equal(Schema.validateConfigShape(badUrl).ok, false);
  const noYear = JSON.parse(JSON.stringify(config));
  delete noYear.detail.year;
  assert.equal(Schema.validateConfigShape(noYear).ok, false);
  const script = JSON.parse(JSON.stringify(config));
  script.detail.title_fa.selectors = ['<script>alert(1)</script>'];
  assert.equal(Schema.validateConfigShape(script).ok, false);
  const emptyYear = JSON.parse(JSON.stringify(config));
  emptyYear.detail.year = {};
  assert.equal(Schema.validateConfigShape(emptyYear).ok, false);
  const emptyRule = JSON.parse(JSON.stringify(config));
  emptyRule.detail.poster = { selectors: [] };
  assert.equal(Schema.validateConfigShape(emptyRule).ok, false);
});

test('K2. validation accepts an original-title-only config and maps the required title field', () => {
  const { doc } = loadHtml(fixture('movie-v1.html'));
  let draft = Schema.emptyDraft({
    siteKey: 'site_en_only', siteName: 'English Only', baseUrl: 'https://example.test', urlPattern: 'example.test/movie/',
  });
  draft = Schema.addFieldToDraft(draft, pickField(doc, 'original_title', '.original-title'));
  draft = Schema.addFieldToDraft(draft, pickField(doc, 'release_year', '.release-year'));
  const config = Schema.buildConfig(draft);
  assert.equal(config.detail.title_fa, undefined);
  assert.ok(config.detail.title_en);
  assert.deepEqual(config.studio.requiredFields, ['title_fa', 'year']);
  const shape = Schema.validateConfigShape(config);
  assert.equal(shape.ok, true, shape.errors.join('; '));
  const validation = Recovery.validateConfig(doc, config, { baseUrl: 'https://example.test/movie/dune-2/' });
  assert.equal(validation.passed, true, JSON.stringify(validation.missingRequired));
  assert.deepEqual(validation.requiredFields, ['title_en', 'year']);
  assert.equal(validation.fields.title_en.value, 'Dune Part Two');
  const broken = JSON.parse(JSON.stringify(config));
  broken.detail.title_en.selectors = ['h2.missing'];
  broken.detail.title_en.xpath = [];
  assert.equal(Recovery.validateConfig(doc, broken).passed, false);
});

test('J/M. validation extracts values from the page and passes across representative fixtures', () => {
  const { draft, doc } = buildDraftFromV1();
  const config = Schema.buildConfig(draft);
  const validation = Recovery.validateConfig(doc, config, { baseUrl: 'https://example.test/movie/dune-2/' });
  assert.equal(validation.passed, true, JSON.stringify({ missing: validation.missingRequired, errors: validation.errors }));
  assert.equal(validation.fields.title_fa.value, 'Dune: Part Two');
  assert.equal(validation.fields.year.value, '2024');
  assert.equal(validation.fields.imdb_rating.value, '8.5');
  assert.equal(validation.fields.imdb_id.value, 'tt15239678');
  assert.equal(validation.fields.poster.value, 'https://example.test/images/dune2.jpg');
  assert.equal(validation.fields.trailers.value[0], 'https://example.test/trailer/dune2.mp4');
  // The nav/related/cast decoys must never leak into the title.
  assert.ok(!validation.fields.title_fa.value.includes('Other Movie'));

  // A second layout with only the required fields still validates.
  const minimal = loadHtml(fixture('minimal.html')).doc;
  const sharedConfig = JSON.parse(JSON.stringify(config));
  sharedConfig.detail.title_fa.selectors = ['.movie-title'];
  const result = Recovery.validateAgainstFixtures(
    [
      { url: 'https://example.test/movie/dune-2/', html: fixture('movie-v1.html') },
      { url: 'https://example.test/movie/minimal/', html: fixture('minimal.html') },
    ],
    sharedConfig,
    { documentFactory: (html) => loadHtml(html).doc }
  );
  assert.equal(result.passed, true, JSON.stringify(result.errors));
  assert.equal(result.samples, 2);

  // Missing required selector fails validation.
  const broken = JSON.parse(JSON.stringify(config));
  broken.detail.title_fa.selectors = ['h1.does-not-exist'];
  const failed = Recovery.validateConfig(minimal, broken);
  assert.equal(failed.passed, false);
  assert.ok(failed.missingRequired.includes('title_fa'));
});

test('F/G/H/I. broken selector is detected, correct replacement wins, wrong elements are rejected', () => {
  const { draft, doc: v1 } = buildDraftFromV1();
  const config = Schema.buildConfig(draft);
  // Simulate an older stored selector that now matches a related-title link (phantom swap).
  config.detail.title_fa.selectors = ['.movie-title'];
  config.detail.title_fa.xpath = [];
  config.studio.fieldMeta.title_fa.selector = '.movie-title';

  const v2 = loadHtml(fixture('movie-v2.html')).doc;
  const validation = Recovery.validateConfig(v2, config, { baseUrl: 'https://example.test/movie/dune-2/' });
  assert.equal(validation.fields.title_fa.status, 'MISSING', 'related-title decoy must not count as the title');

  const result = Recovery.detectAndPropose(v2, config, { selectorPicker: SP, baseUrl: 'https://example.test/movie/dune-2/' });
  assert.ok(result.brokenFields.includes('title_fa'));
  const proposal = result.proposals.find((p) => p.field === 'title_fa');
  assert.ok(proposal, 'title proposal missing');
  assert.ok(proposal.recommended, `expected a confident replacement, got ${JSON.stringify(proposal)}`);
  assert.equal(proposal.recommended.confidence, 'HIGH');
  assert.equal(proposal.requiresApproval, false);
  assert.ok(proposal.candidates[0].value.includes('Dune: Part Two'));
  for (const cand of proposal.candidates) {
    assert.ok(!/Other Movie|Timothee|Zendaya|MovieZone/.test(cand.textSample), `wrong element proposed: ${cand.textSample}`);
    assert.ok(!/\.related|\.actor-name|\.site-title|\.site-nav/.test(cand.cssSelector), `noise selector proposed: ${cand.cssSelector}`);
  }

  // The candidate list sent to the UI must carry the fields needed to apply
  // and record the repair (attr, regex and element metadata).
  const candidate = proposal.candidates[0];
  assert.equal(candidate.attr, 'text');
  assert.equal(candidate.meta.tag, 'h1');
  const fixed = Recovery.applyRepair(config, 'title_fa', candidate);
  assert.equal(fixed.studio.fieldMeta.title_fa.selector, candidate.cssSelector);
  assert.equal(fixed.studio.fieldMeta.title_fa.tag, 'h1');
  const after = Recovery.validateConfig(v2, fixed, { baseUrl: 'https://example.test/movie/dune-2/' });
  assert.equal(after.passed, true, JSON.stringify(after.missingRequired));
  assert.equal(after.fields.title_fa.value, 'Dune: Part Two');
  assert.equal(fixed.studio.repairHistory.length, 1);
  assert.equal(fixed.studio.repairHistory[0].newSelector, candidate.cssSelector);
});

test('G/I. ambiguous or unavailable replacements require human approval', () => {
  const { draft } = buildDraftFromV1();
  const config = Schema.buildConfig(draft);
  config.detail.title_fa.selectors = ['.movie-title'];
  config.detail.title_fa.xpath = [];
  config.studio.fieldMeta.title_fa.selector = '.movie-title';

  const ambiguous = loadHtml(fixture('ambiguous.html')).doc;
  const result = Recovery.detectAndPropose(ambiguous, config, { selectorPicker: SP, baseUrl: 'https://example.test/movie/dune-2/' });
  const proposal = result.proposals.find((p) => p.field === 'title_fa');
  assert.ok(proposal);
  assert.equal(proposal.recommended, null, 'equal-scoring candidates must not be auto-selected');
  assert.equal(proposal.requiresApproval, true);
  assert.ok(proposal.candidates.length >= 2);
  assert.ok(proposal.reason.includes('ambiguous'));

  const noTitle = loadHtml(fixture('movie-no-title.html')).doc;
  const none = Recovery.detectAndPropose(noTitle, config, { selectorPicker: SP, baseUrl: 'https://example.test/movie/dune-2/' });
  const noneProposal = none.proposals.find((p) => p.field === 'title_fa');
  assert.ok(noneProposal);
  assert.equal(noneProposal.recommended, null);
  assert.equal(noneProposal.requiresApproval, true);
  for (const cand of noneProposal.candidates) {
    assert.ok(!/Timothee|Zendaya|Rebecca|Other Movie|MovieZone/.test(cand.textSample), `wrong candidate: ${cand.textSample}`);
  }
});

test('D/P. multiple site configurations match their own URLs and keep separate rules', () => {
  const { draft: movieDraft } = buildDraftFromV1();
  const siteA = Schema.buildConfig(movieDraft);
  const other = Schema.emptyDraft({
    siteKey: 'site_other',
    siteName: 'Other',
    baseUrl: 'https://other.test',
    urlPattern: 'https://other.test/watch/*',
  });
  let otherDraft = Schema.addFieldToDraft(other, { sem: 'title', selector: 'h1.other-title', attr: 'text', meta: {} });
  otherDraft = Schema.addFieldToDraft(otherDraft, { sem: 'release_year', selector: '.other-year', attr: 'text', meta: {} });
  const siteB = Schema.buildConfig(otherDraft);
  assert.notEqual(siteA.key, siteB.key);
  assert.equal(siteA.detail.title_fa.selectors[0], 'h1[itemprop="name"]');
  assert.equal(siteB.detail.title_fa.selectors[0], 'h1.other-title');
  const configs = [siteA, siteB];
  const matchA = configs.find((c) => Schema.matchesUrlPattern(c.studio.urlPattern, 'https://example.test/movie/dune-2/'));
  const matchB = configs.find((c) => Schema.matchesUrlPattern(c.studio.urlPattern, 'https://other.test/watch/123'));
  assert.equal(matchA.key, 'site_moviezone');
  assert.equal(matchB.key, 'site_other');
  assert.equal(Schema.matchesUrlPattern('/^https:\\/\\/example\\.test\\/movie\\//', 'https://example.test/movie/dune-2/'), true);
});
