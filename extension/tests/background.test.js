'use strict';

// Tests the real service worker script (background.js) in a VM with a fake
// chrome.* API and a local HTTP server that mirrors the Rust bridge protocol.
// This covers messaging, persistence across browser/service-worker restarts,
// token auth and the staged -> approved -> rollback configuration lifecycle.

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const http = require('node:http');

const EXT = path.resolve(__dirname, '..');
const TOKEN = 'test-token-1234567890';

function startBridgeServer() {
  const requests = [];
  const active = new Map();
  const staged = new Map();
  const versions = new Map();
  const server = http.createServer((req, res) => {
    let raw = '';
    req.on('data', (chunk) => { raw += chunk; });
    req.on('end', () => {
      let body = null;
      try { body = raw ? JSON.parse(raw) : null; } catch (e) { body = raw; }
      requests.push({ method: req.method, url: req.url, headers: req.headers, body });
      const send = (status, payload) => {
        res.writeHead(status, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify(payload));
      };
      const [route] = req.url.split('?');
      if (route === '/health') return send(200, { ok: true, app: 'EXOBOX test bridge' });
      if (req.headers['x-cinematec-token'] !== TOKEN) return send(401, { error: 'TOKEN_INVALID: bad token' });
      if (req.method === 'GET' && route === '/scripts') return send(200, { scripts: [] });
      if (req.method === 'GET' && route === '/queue') return send(200, { items: [] });
      if (req.method === 'POST' && route === '/ingest') return send(200, { ok: true, id: 'capture-1' });
      if (req.method === 'GET' && route === '/studio/configs') {
        const configs = Array.from(active.values()).map((c) => ({
          key: c.key, label: c.label, version: c.studio.configVersion, config: c,
        }));
        const stagedList = Array.from(staged.values()).map((r) => ({
          key: r.config.key, label: r.config.label, version: r.config.studio.configVersion,
        }));
        return send(200, { ok: true, configs, staged: stagedList });
      }
      if (req.method === 'POST' && route === '/studio/configs/stage') {
        const { config, validation } = body || {};
        if (!config || !config.key) return send(400, { error: 'STUDIO_INVALID: config is required' });
        if (!validation || validation.passed !== true) return send(400, { error: 'STUDIO_INVALID: validation must pass before staging' });
        staged.set(config.key, { config, validation });
        return send(200, { ok: true, key: config.key, staged: true });
      }
      if (req.method === 'POST' && route === '/studio/configs/approve') {
        const key = body && body.key;
        if (!staged.has(key)) return send(409, { error: `STUDIO_NO_STAGE: no staged config for '${key}'` });
        const record = staged.get(key);
        const next = (active.get(key)?.studio.configVersion || 0) + 1;
        const copy = JSON.parse(JSON.stringify(record.config));
        copy.studio.configVersion = next;
        copy.studio.approvedAt = Date.now();
        const history = versions.get(key) || [];
        history.push({ version: next, config: JSON.parse(JSON.stringify(copy)), approvedAt: Date.now() });
        versions.set(key, history);
        active.set(key, copy);
        staged.delete(key);
        return send(200, { ok: true, key, version: next });
      }
      if (req.method === 'POST' && route === '/studio/configs/rollback') {
        const key = body && body.key;
        if (!active.has(key)) return send(404, { error: `STUDIO_NOT_FOUND: active config '${key}' not found` });
        const history = versions.get(key) || [];
        const current = active.get(key).studio.configVersion;
        const previous = history.filter((entry) => entry.version !== current).pop();
        if (!previous) return send(409, { error: `STUDIO_NO_HISTORY: no previous version for '${key}'` });
        const restored = JSON.parse(JSON.stringify(previous.config));
        restored.studio.configVersion = previous.version;
        restored.studio.rolledBackFrom = current;
        active.set(key, restored);
        return send(200, { ok: true, key, version: previous.version, from: current });
      }
      if (req.method === 'GET' && route === '/studio/configs/history') {
        const key = new URL(req.url, 'http://127.0.0.1').searchParams.get('key');
        const list = (versions.get(key) || []).map((entry) => ({ version: entry.version, approvedAt: entry.approvedAt }));
        return send(200, { ok: true, key, versions: list });
      }
      if (req.method === 'POST' && route === '/studio/proposals') {
        const key = body && body.key;
        if (!key) return send(400, { error: 'STUDIO_INVALID: key is not valid' });
        return send(200, { ok: true, key, file: `${key}-${Date.now()}.json` });
      }
      return send(404, { error: 'not found' });
    });
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({
        url: `http://127.0.0.1:${port}`,
        requests,
        active,
        staged,
        close: () => new Promise((done) => server.close(done)),
      });
    });
  });
}

function loadBackground(storageBacking, options = {}) {
  const listeners = [];
  const injected = [];
  const tabMessages = [];
  const context = {
    console,
    URL,
    URLSearchParams,
    fetch: globalThis.fetch,
    setTimeout,
    clearTimeout,
    TextEncoder,
    TextDecoder,
    AbortController,
    chrome: {
      storage: {
        local: {
          get: async (defaults) => ({ ...(defaults || {}), ...storageBacking }),
          set: async (values) => { Object.assign(storageBacking, values); },
        },
      },
      runtime: {
        onMessage: { addListener: (fn) => listeners.push(fn) },
        onInstalled: { addListener: () => {} },
        lastError: undefined,
      },
      commands: { onCommand: { addListener: () => {} } },
      scripting: {
        executeScript: async ({ target, files }) => { injected.push({ tabId: target.tabId, files }); return []; },
      },
      tabs: {
        sendMessage: (tabId, message, callback) => {
          tabMessages.push({ tabId, message });
          const handler = (options.tabResponses || {})[message.type];
          if (handler) callback(handler(message));
          else if (message.type === 'EXO_START_PICK') callback({ ok: true });
          else callback({ ok: false, error: 'no fake tab response for ' + message.type });
        },
      },
    },
    importScripts: (...files) => {
      for (const file of files) {
        const source = fs.readFileSync(path.join(EXT, file), 'utf8');
        vm.runInContext(source, context, { filename: file });
      }
    },
  };
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(path.join(EXT, 'background.js'), 'utf8'), context, { filename: 'background.js' });
  const send = (message) => new Promise((resolve) => {
    let responded = false;
    for (const listener of listeners) {
      listener(message, {}, (response) => {
        if (!responded) {
          responded = true;
          resolve(response);
        }
      });
    }
  });
  return { send, injected, tabMessages };
}

function defaultTabResponses(validator) {
  return {
    EXO_START_PICK: () => ({ ok: true }),
    EXO_RUN: (message) => {
      if (message.action === 'extract-basic') {
        return { ok: true, payload: { pageUrl: 'https://example.test/movie/dune-2/', title: 'Dune: Part Two', downloads: [], source: 'exobox-studio-extension' } };
      }
      const validation = validator ? validator(message) : {
        passed: true, checkedAt: Date.now(), url: message.tabUrl || 'https://example.test/movie/dune-2/',
        requiredFields: ['title_fa', 'year'], missingRequired: [], errors: [], samples: 1,
        fields: {
          title_fa: { status: 'OK', value: 'Dune: Part Two', matched: 1 },
          year: { status: 'OK', value: '2024', matched: 1 },
        },
      };
      return { ok: true, validation, proposals: [], brokenFields: [], requiresApproval: false, source: message.source };
    },
  };
}

test('L. bridge token auth: missing and wrong tokens are rejected, correct token sends header', async () => {
  const server = await startBridgeServer();
  try {
    const storage = {};
    const bg = loadBackground(storage);
    // Save endpoint + wrong token.
    await bg.send({ type: 'SAVE_SETTINGS', settings: { endpoint: server.url, token: 'wrong-token' } });
    const denied = await bg.send({ type: 'GET_BRIDGE_CONFIGS' });
    assert.equal(denied.ok, false);
    assert.match(denied.error, /TOKEN_INVALID/);
    const requestCount = server.requests.length;
    // No token at all: rejected locally, no request sent.
    await bg.send({ type: 'SAVE_SETTINGS', settings: { endpoint: server.url, token: '' } });
    const missing = await bg.send({ type: 'GET_BRIDGE_CONFIGS' });
    assert.equal(missing.ok, false);
    assert.match(missing.error, /توکن/);
    assert.equal(server.requests.length, requestCount);
    // Correct token.
    await bg.send({ type: 'SAVE_SETTINGS', settings: { endpoint: server.url, token: TOKEN } });
    const ok = await bg.send({ type: 'GET_BRIDGE_CONFIGS' });
    assert.equal(ok.ok, true);
    const last = server.requests[server.requests.length - 1];
    assert.equal(last.headers['x-cinematec-token'], TOKEN);
    // Health check works without a valid token (no auth required).
    await bg.send({ type: 'SAVE_SETTINGS', settings: { endpoint: server.url, token: 'wrong' } });
    const health = await bg.send({ type: 'TEST_CONNECTION' });
    assert.equal(health.ok, true);
  } finally {
    await server.close();
  }
});

test('Q. drafts and settings persist across service-worker/browser restart', async () => {
  const storage = {};
  const first = loadBackground(storage);
  await first.send({ type: 'SAVE_SETTINGS', settings: { endpoint: 'http://127.0.0.1:47823', token: TOKEN } });
  await first.send({
    type: 'STUDIO_ADD_FIELD',
    siteUrl: 'https://example.test/movie/dune-2/',
    picked: { sem: 'title', selector: '.movie-title', xpath: '//h1', attr: 'text', meta: { tag: 'h1' }, url: 'https://example.test/movie/dune-2/' },
  });
  // New VM context = worker restart, same chrome.storage.local backing store.
  const second = loadBackground(storage);
  const state = await second.send({ type: 'GET_STATE' });
  assert.equal(state.ok, true);
  const key = Object.keys(state.state.drafts)[0];
  assert.ok(key && key.startsWith('site_example_test'));
  assert.equal(state.state.drafts[key].fields.title.selectors[0], '.movie-title');
  const settings = await second.send({ type: 'GET_SETTINGS' });
  assert.equal(settings.settings.token, TOKEN);
});

test('full flow: add fields, validate on page, stage, approve, repair, rollback', async () => {
  const server = await startBridgeServer();
  try {
    const storage = {};
    const responses = defaultTabResponses();
    const bg = loadBackground(storage, { tabResponses: responses });
    await bg.send({ type: 'SAVE_SETTINGS', settings: { endpoint: server.url, token: TOKEN } });

    // Picker injection returns and sends EXO_START_PICK.
    const started = await bg.send({ type: 'STUDIO_START_PICK', tabId: 7 });
    assert.equal(started.ok, true);
    assert.deepEqual(Array.from(bg.injected[0].files), ['lib/selector.js', 'lib/studio-schema.js', 'lib/recovery.js', 'content/studio.js']);
    assert.equal(bg.tabMessages[0].message.type, 'EXO_START_PICK');

    const siteUrl = 'https://example.test/movie/dune-2/';
    await bg.send({ type: 'STUDIO_ADD_FIELD', siteUrl, picked: { sem: 'title', selector: 'h1.movie-title', xpath: '//h1', attr: 'text', meta: { tag: 'h1', classes: ['movie-title'] } } });
    const added = await bg.send({ type: 'STUDIO_ADD_FIELD', siteUrl, picked: { sem: 'release_year', selector: '.release-year', xpath: '//span', attr: 'text', meta: { tag: 'span' } } });
    const key = added.key;
    assert.ok(added.draft.fields.title && added.draft.fields.release_year);

    // A draft from one site must never be validated against another site's page.
    const tabCountBefore = bg.tabMessages.length;
    const wrongSite = await bg.send({ type: 'STUDIO_RUN_ON_ACTIVE', tabId: 7, tabUrl: 'https://other.example/movie/other-film/', action: 'validate' });
    assert.equal(wrongSite.ok, false);
    assert.equal(bg.tabMessages.length, tabCountBefore, 'content script must not run with another site draft');
    // Site key cannot be overwritten through site info; it stays host-based.
    const siteSaved = await bg.send({ type: 'STUDIO_SET_SITE', url: siteUrl, patch: { siteName: 'MovieZone', siteKey: 'site_evil', baseUrl: 'https://example.test', urlPattern: 'example.test/movie/' } });
    assert.equal(siteSaved.ok, true);
    assert.equal(siteSaved.state.drafts[key].siteKey, key);
    assert.equal(siteSaved.state.drafts[key].siteName, 'MovieZone');

    // Cannot stage before validation.
    const draftConfig = windowlessBuildConfig(added.draft);
    const early = await bg.send({ type: 'STUDIO_STAGE', siteKey: key, config: draftConfig, validation: null });
    assert.equal(early.ok, false);
    assert.match(early.error, /اعتبارسنجی/);
    assert.equal(server.requests.filter((r) => r.url.startsWith('/studio')).length, 0);

    // Validate on the active tab: the config built for the content script matches the Python schema.
    const validated = await bg.send({ type: 'STUDIO_RUN_ON_ACTIVE', tabId: 7, tabUrl: siteUrl, action: 'validate' });
    assert.equal(validated.ok, true);
    assert.equal(validated.validation.passed, true);
    const validationMessage = bg.tabMessages.find((m) => m.message.type === 'EXO_RUN' && m.message.action === 'validate');
    assert.ok(validationMessage);
    const sentConfig = validationMessage.message.config;
    assert.equal(sentConfig.key, key);
    assert.equal(sentConfig.detail.title_fa.selectors[0], 'h1.movie-title');
    assert.equal(sentConfig.detail.year.selectors[0], '.release-year');
    assert.equal(sentConfig.studio.requiredFields[0], 'title_fa');

    // Stage then approve (v1).
    const fresh = await bg.send({ type: 'GET_STATE' });
    const validation = fresh.state.lastValidation[key];
    const staged = await bg.send({ type: 'STUDIO_STAGE', siteKey: key, config: windowlessBuildConfig(fresh.state.drafts[key]), validation });
    assert.equal(staged.ok, true, staged.error);
    const stageRequest = server.requests.find((r) => r.url === '/studio/configs/stage');
    assert.equal(stageRequest.headers['x-cinematec-token'], TOKEN);
    assert.equal(stageRequest.body.validation.passed, true);
    const approved = await bg.send({ type: 'STUDIO_APPROVE', key });
    assert.equal(approved.ok, true, approved.error);
    assert.equal(approved.data.version, 1);
    assert.equal(server.active.get(key).detail.title_fa.selectors[0], 'h1.movie-title');

    // Simulate a broken selector detected on the page and apply a human-approved repair to the draft.
    const repaired = await bg.send({
      type: 'STUDIO_APPLY_REPAIR', siteKey: key, field: 'title_fa',
      candidate: { cssSelector: 'h1.film-heading', xpathSelector: '//h1', value: 'Dune: Part Two', score: 0.82, confidence: 'HIGH', meta: { tag: 'h1' } },
    });
    assert.equal(repaired.ok, true);
    assert.equal(repaired.draft.fields.title.selectors[0], 'h1.film-heading');
    assert.equal(repaired.draft.repairHistory.length, 1);
    // Validation was cleared by the change, so staging must fail until revalidation.
    const stale = await bg.send({ type: 'GET_STATE' });
    const blocked = await bg.send({ type: 'STUDIO_STAGE', siteKey: key, config: windowlessBuildConfig(stale.state.drafts[key]), validation: stale.state.lastValidation[key] });
    assert.equal(blocked.ok, false);

    // Re-validate, stage, approve (v2), then rollback to v1.
    const validated2 = await bg.send({ type: 'STUDIO_RUN_ON_ACTIVE', tabId: 7, tabUrl: siteUrl, action: 'validate' });
    assert.equal(validated2.ok, true);
    const state2 = await bg.send({ type: 'GET_STATE' });
    const staged2 = await bg.send({ type: 'STUDIO_STAGE', siteKey: key, config: windowlessBuildConfig(state2.state.drafts[key]), validation: state2.state.lastValidation[key] });
    assert.equal(staged2.ok, true, staged2.error);
    const approved2 = await bg.send({ type: 'STUDIO_APPROVE', key });
    assert.equal(approved2.data.version, 2);
    assert.equal(server.active.get(key).detail.title_fa.selectors[0], 'h1.film-heading');

    // Monitor saves a copy of its proposal through the bridge, separate from the active config.
    const monitored = await bg.send({ type: 'STUDIO_RUN_ON_ACTIVE', tabId: 7, tabUrl: siteUrl, action: 'monitor' });
    assert.equal(monitored.ok, true);
    const proposalRequest = server.requests.find((r) => r.method === 'POST' && r.url === '/studio/proposals');
    assert.ok(proposalRequest, 'proposal must be saved through /studio/proposals');
    assert.equal(proposalRequest.body.key, key);
    assert.equal(proposalRequest.headers['x-cinematec-token'], TOKEN);
    assert.equal(server.active.get(key).detail.title_fa.selectors[0], 'h1.film-heading');
    const proposalState = await bg.send({ type: 'GET_STATE' });
    assert.equal(proposalState.state.lastProposals[key].source, 'approved');

    const history = await bg.send({ type: 'STUDIO_HISTORY', key });
    assert.equal(history.ok, true);
    assert.equal(history.data.versions.length, 2);
    const rolled = await bg.send({ type: 'STUDIO_ROLLBACK', key });
    assert.equal(rolled.ok, true);
    assert.equal(rolled.data.version, 1);
    assert.equal(server.active.get(key).detail.title_fa.selectors[0], 'h1.movie-title');

    // Legacy capture still reaches the existing bridge endpoint.
    const captured = await bg.send({ type: 'STUDIO_CAPTURE_BASIC', tabId: 7 });
    assert.equal(captured.ok, true);
    assert.ok(server.requests.some((r) => r.method === 'POST' && r.url === '/ingest'));
  } finally {
    await server.close();
  }
});

function windowlessBuildConfig(draft) {
  // Use the same schema module the service worker loaded.
  const Schema = require('../lib/studio-schema.js');
  return Schema.buildConfig(draft);
}
