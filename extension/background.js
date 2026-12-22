// EXOBOX Universal Scraper Studio — service worker.
// Event-driven only. It talks to the existing local EXOBOX bridge on 127.0.0.1
// with the user's token and stores drafts in chrome.storage.local.

importScripts('lib/studio-schema.js');

const DEFAULTS = {
  endpoint: 'http://127.0.0.1:47823',
  token: '',
};

const INJECT_FILES = [
  'lib/selector.js',
  'lib/studio-schema.js',
  'lib/recovery.js',
  'content/studio.js',
];

async function getSettings() {
  const stored = await chrome.storage.local.get(DEFAULTS);
  return {
    endpoint: String(stored.endpoint || DEFAULTS.endpoint).replace(/\/+$/, ''),
    token: String(stored.token || ''),
  };
}

async function apiFetch(path, options = {}) {
  const { endpoint, token } = await getSettings();
  if (path !== '/health' && !token) {
    return { ok: false, error: 'توکن افزونه تنظیم نشده است. آن را از «شبکه و افزونه» در برنامه کپی کنید.' };
  }
  try {
    const response = await fetch(`${endpoint}${path}`, {
      ...options,
      headers: {
        'Content-Type': 'application/json',
        ...(token ? { 'X-Cinematec-Token': token } : {}),
        ...(options.headers || {}),
      },
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) {
      return { ok: false, error: data.error || `HTTP ${response.status}`, status: response.status };
    }
    return { ok: true, data };
  } catch (error) {
    return {
      ok: false,
      error: `ارتباط با برنامه برقرار نشد (${error.message}). مطمئن شوید EXOBOX باز است و پورت درست است.`,
    };
  }
}

async function getState() {
  const stored = await chrome.storage.local.get({
    studioState: { drafts: {}, activeKey: '', lastValidation: {}, lastProposals: {}, repairHistory: [] },
  });
  const state = stored.studioState || {};
  state.drafts = state.drafts || {};
  state.lastValidation = state.lastValidation || {};
  state.lastProposals = state.lastProposals || {};
  state.repairHistory = state.repairHistory || [];
  return state;
}

async function saveState(state) {
  await chrome.storage.local.set({ studioState: state });
}

function siteKeyForUrl(url) {
  return ExoStudioSchema.siteKeyFromUrl(url || '');
}

function buildConfigFromDraft(draft) {
  return ExoStudioSchema.buildConfig(draft);
}

async function ensureDraftForUrl(url) {
  const state = await getState();
  const key = siteKeyForUrl(url);
  if (!state.drafts[key]) {
    let baseUrl = '';
    try { baseUrl = new URL(url).origin; } catch (e) { baseUrl = ''; }
    state.drafts[key] = ExoStudioSchema.emptyDraft({ siteKey: key, baseUrl, urlPattern: baseUrl || url, url: url });
    state.drafts[key].siteName = key;
    await saveState(state);
  }
  state.activeKey = key;
  await saveState(state);
  return { state, key, draft: state.drafts[key] };
}

async function injectStudio(tabId) {
  await chrome.scripting.executeScript({ target: { tabId }, files: INJECT_FILES });
}

async function sendToTab(tabId, message) {
  return new Promise((resolve) => {
    chrome.tabs.sendMessage(tabId, message, (response) => {
      if (chrome.runtime.lastError) {
        resolve({ ok: false, error: chrome.runtime.lastError.message || 'ارسال پیام به صفحه ناموفق بود.' });
        return;
      }
      resolve(response || { ok: false, error: 'پاسخی از صفحه دریافت نشد.' });
    });
  });
}

async function startPickerOnTab(tabId) {
  await injectStudio(tabId);
  return sendToTab(tabId, { type: 'EXO_START_PICK' });
}

async function runOnActiveTab(tabId, tabUrl, action) {
  const state = await getState();
  const siteKey = siteKeyForUrl(tabUrl);
  // Never validate or recover a draft that belongs to a different site.
  const draft = (tabUrl ? state.drafts[siteKey] : (state.activeKey && state.drafts[state.activeKey])) || null;
  const draftConfig = draft ? buildConfigFromDraft(draft) : null;

  let config = draftConfig;
  let source = 'draft';
  if (action === 'monitor') {
    const listed = await apiFetch('/studio/configs');
    if (listed.ok) {
      const entries = (listed.data && listed.data.configs) || [];
      const match = entries.find((item) => item.config && (
        (item.config.studio && item.config.studio.urlPattern && ExoStudioSchema.matchesUrlPattern(item.config.studio.urlPattern, tabUrl)) ||
        item.key === siteKey
      ));
      if (match && match.config) {
        config = match.config;
        source = 'approved';
      }
    }
  }
  if (!config) {
    return { ok: false, error: 'برای این سایت هنوز پیش‌نویس یا تنظیمات تأییدشده‌ای وجود ندارد.' };
  }
  await injectStudio(tabId);
  const response = await sendToTab(tabId, {
    type: 'EXO_RUN',
    action,
    config,
    source,
    siteKey,
    tabUrl,
  });
  if (response && response.ok) {
    if (action === 'validate') {
      state.lastValidation[siteKey] = {
        ...(response.validation || {}),
        draftUpdatedAt: draft ? draft.updatedAt : 0,
        source,
      };
      await saveState(state);
    }
    if (action === 'recover' || action === 'monitor') {
      const record = {
        at: Date.now(),
        source,
        validation: response.validation || null,
        proposals: response.proposals || [],
      };
      state.lastProposals[siteKey] = record;
      await saveState(state);
      // Keep a copy next to the versions on disk under _studio/proposals.
      // Proposals stay separate from active configs and never change them.
      if (siteKey) {
        try {
          await apiFetch('/studio/proposals', {
            method: 'POST',
            body: JSON.stringify({ key: siteKey, siteKey, proposal: record }),
          });
        } catch (e) {
          // The bridge may be offline; the local copy in chrome.storage remains.
        }
      }
    }
  }
  return response;
}

async function applyRepairToDraft(payload) {
  const { siteKey, field, candidate } = payload || {};
  const state = await getState();
  const draft = state.drafts[siteKey];
  if (!draft) return { ok: false, error: 'پیش‌نویس سایت پیدا نشد.' };
  if (!candidate || !candidate.cssSelector) return { ok: false, error: 'نامزد ترمیم معتبر نیست.' };
  const entry = Object.values(draft.fields || {}).find((f) => f.detailKey === field || f.field === field);
  if (!entry) return { ok: false, error: 'فیلد در پیش‌نویس پیدا نشد.' };
  const oldSelector = (entry.selectors || [])[0] || '';
  entry.selectors = [candidate.cssSelector];
  entry.xpaths = candidate.xpathSelector ? [candidate.xpathSelector] : [];
  if (candidate.attr) entry.attr = candidate.attr;
  if (candidate.regex) entry.regex = candidate.regex;
  if (candidate.meta) entry.meta = candidate.meta;
  entry.updatedAt = Date.now();
  draft.updatedAt = Date.now();
  draft.repairHistory = (draft.repairHistory || []).concat([{
    field,
    oldSelector,
    newSelector: candidate.cssSelector,
    score: candidate.score != null ? Number(candidate.score) : null,
    confidence: candidate.confidence || 'HUMAN_APPROVED',
    at: Date.now(),
    approved: true,
  }]).slice(-30);
  state.repairHistory = (state.repairHistory || []).concat([{ siteKey, field, at: Date.now() }]).slice(-100);
  delete state.lastValidation[siteKey];
  await saveState(state);
  return { ok: true, draft };
}

async function stageDraft(payload) {
  const { siteKey, config, validation } = payload || {};
  const state = await getState();
  const draft = state.drafts[siteKey];
  if (!draft) return { ok: false, error: 'پیش‌نویس سایت پیدا نشد.' };
  if (!config) return { ok: false, error: 'تنظیمات ساخته نشد.' };
  const shape = ExoStudioSchema.validateConfigShape(config);
  if (!shape.ok) return { ok: false, error: 'تنظیمات ناقص است: ' + shape.errors.join('; ') };
  const last = state.lastValidation[siteKey];
  if (!last || !last.passed) return { ok: false, error: 'قبل از ارسال، تنظیمات باید با موفقیت اعتبارسنجی شود.' };
  if (Number(last.draftUpdatedAt || 0) < Number(draft.updatedAt || 0)) {
    return { ok: false, error: 'پس از آخرین تغییر، اعتبارسنجی دوباره اجرا نشده است.' };
  }
  const safeValidation = {
    passed: Boolean(validation && validation.passed),
    checkedAt: (validation && validation.checkedAt) || Date.now(),
    url: (validation && validation.url) || '',
    samples: (validation && validation.samples) || 1,
    requiredFields: (validation && validation.requiredFields) || [],
    missingRequired: (validation && validation.missingRequired) || [],
    errors: (validation && validation.errors) || [],
  };
  if (!safeValidation.passed) return { ok: false, error: 'اعتبارسنجی ناموفق است؛ انتشار مجاز نیست.' };
  return apiFetch('/studio/configs/stage', {
    method: 'POST',
    body: JSON.stringify({ config, validation: safeValidation }),
  });
}

async function captureBasicOnTab(tabId) {
  await injectStudio(tabId);
  const res = await sendToTab(tabId, { type: 'EXO_RUN', action: 'extract-basic' });
  if (!res || !res.ok) return res;
  return apiFetch('/ingest', { method: 'POST', body: JSON.stringify(res.payload) });
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message.type !== 'string') return false;
  const handle = async () => {
    switch (message.type) {
      case 'GET_SETTINGS':
        return { ok: true, settings: await getSettings() };
      case 'SAVE_SETTINGS':
        await chrome.storage.local.set({
          endpoint: String(message.settings.endpoint || DEFAULTS.endpoint).replace(/\/+$/, ''),
          token: String(message.settings.token || ''),
        });
        return { ok: true };
      case 'TEST_CONNECTION':
        return apiFetch('/health');
      case 'GET_STATE': {
        const state = await getState();
        return { ok: true, state };
      }
      case 'STUDIO_SET_SITE': {
        const url = message.url || '';
        const { state, key, draft } = await ensureDraftForUrl(url);
        const patch = message.patch || {};
        ['siteName', 'baseUrl', 'urlPattern', 'itemPathRegex'].forEach((prop) => {
          if (patch[prop] != null) draft[prop] = String(patch[prop]);
        });
        if (patch.listingPages) draft.listingPages = patch.listingPages;
        // The site key stays tied to the page host so draft and approved
        // configurations cannot silently point at a different site.
        draft.siteKey = key;
        draft.updatedAt = Date.now();
        state.drafts[key] = draft;
        state.activeKey = key;
        await saveState(state);
        return { ok: true, state };
      }
      case 'STUDIO_ADD_FIELD': {
        const { state, key, draft } = await ensureDraftForUrl(message.siteUrl || '');
        const picked = message.picked || {};
        state.drafts[key] = ExoStudioSchema.addFieldToDraft(draft, picked, message.siteUrl || '');
        state.activeKey = key;
        delete state.lastValidation[key];
        await saveState(state);
        return { ok: true, state, key, draft: state.drafts[key] };
      }
      case 'STUDIO_REMOVE_FIELD': {
        const state = await getState();
        const draft = state.drafts[message.siteKey];
        if (!draft) return { ok: false, error: 'پیش‌نویس پیدا نشد.' };
        state.drafts[message.siteKey] = ExoStudioSchema.removeFieldFromDraft(draft, message.field);
        delete state.lastValidation[message.siteKey];
        await saveState(state);
        return { ok: true, state };
      }
      case 'STUDIO_APPLY_REPAIR':
        return applyRepairToDraft(message);
      case 'STUDIO_STAGE':
        return stageDraft(message);
      case 'STUDIO_APPROVE':
        return apiFetch('/studio/configs/approve', { method: 'POST', body: JSON.stringify({ key: message.key, note: message.note || '' }) });
      case 'STUDIO_ROLLBACK':
        return apiFetch('/studio/configs/rollback', { method: 'POST', body: JSON.stringify({ key: message.key, version: message.version }) });
      case 'STUDIO_HISTORY':
        return apiFetch('/studio/configs/history?key=' + encodeURIComponent(message.key || ''));
      case 'STUDIO_PROPOSALS_SAVE': {
        const state = await getState();
        state.lastProposals[message.siteKey] = message.payload;
        await saveState(state);
        return { ok: true };
      }
      case 'GET_BRIDGE_CONFIGS':
        return apiFetch('/studio/configs');
      case 'STUDIO_START_PICK':
        try {
          return await startPickerOnTab(message.tabId);
        } catch (error) {
          return { ok: false, error: 'تزریق انتخابگر در این صفحه ممکن نیست: ' + error.message };
        }
      case 'STUDIO_RUN_ON_ACTIVE':
        try {
          return await runOnActiveTab(message.tabId, message.tabUrl || '', message.action || 'validate');
        } catch (error) {
          return { ok: false, error: 'اجرای عملیات در این صفحه ممکن نیست: ' + error.message };
        }
      case 'STUDIO_CAPTURE_BASIC':
        try {
          return await captureBasicOnTab(message.tabId);
        } catch (error) {
          return { ok: false, error: 'استخراج صفحه ناموفق بود: ' + error.message };
        }
      case 'GET_SCRIPTS': {
        const res = await apiFetch('/scripts');
        return res.ok ? { ok: true, scripts: (res.data && res.data.scripts) || [] } : res;
      }
      case 'GET_QUEUE': {
        const res = await apiFetch('/queue');
        return res.ok ? { ok: true, items: (res.data && res.data.items) || [] } : res;
      }
      case 'SAVE_SCRIPT':
        return apiFetch('/scripts', { method: 'POST', body: JSON.stringify({ script: message.script }) });
      default:
        return { ok: false, error: 'پیام ناشناخته: ' + message.type };
    }
  };
  handle().then(sendResponse, (error) => sendResponse({ ok: false, error: error && error.message ? error.message : String(error) }));
  return true;
});

chrome.commands?.onCommand?.addListener(async (command) => {
  if (command !== 'start-picker') return;
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (tab && tab.id != null) {
    try { await startPickerOnTab(tab.id); } catch (e) { /* restricted page */ }
  }
});

chrome.runtime.onInstalled.addListener(async () => {
  const existing = await chrome.storage.local.get(DEFAULTS);
  await chrome.storage.local.set({ ...DEFAULTS, ...existing });
});
