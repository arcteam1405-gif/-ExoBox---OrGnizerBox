const $ = (id) => document.getElementById(id);

let activeTab = null;
let tabUrl = '';
let siteKey = '';
let studioState = { drafts: {}, activeKey: '', lastValidation: {}, lastProposals: {} };
let stagedKeys = new Set();

function setStatus(id, message, kind) {
  const node = $(id);
  if (!node) return;
  node.textContent = message || '';
  node.className = `status${kind ? ' ' + kind : ''}`;
}

async function send(message) {
  try {
    return await chrome.runtime.sendMessage(message);
  } catch (error) {
    return { ok: false, error: error && error.message ? error.message : String(error) };
  }
}

function currentDraft() {
  if (!tabUrl) {
    return (studioState.activeKey && studioState.drafts[studioState.activeKey]) || null;
  }
  return studioState.drafts[siteKey] || null;
}

function draftKey() {
  const draft = currentDraft();
  return (draft && draft.siteKey) || siteKey;
}

function escapeHtml(value) {
  return String(value == null ? '' : value)
    .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function describeValue(value) {
  if (Array.isArray(value)) return value.slice(0, 4).join(' | ');
  return String(value || '').slice(0, 160);
}

function renderPageInfo() {
  const draft = currentDraft();
  if (!draft) {
    $('pageInfo').textContent = `آدرس: ${tabUrl || 'نامشخص'} — پیش‌نویسی برای این سایت ذخیره نشده است.`;
  } else {
    $('pageInfo').textContent = `آدرس: ${tabUrl || 'نامشخص'} — کلید: ${draft.siteKey} — ${Object.keys(draft.fields || {}).length} فیلد`;
  }
}

function fillSiteInputs() {
  const draft = currentDraft();
  $('siteName').value = (draft && draft.siteName) || '';
  $('siteKey').value = (draft && draft.siteKey) || siteKey;
  $('baseUrl').value = (draft && draft.baseUrl) || '';
  $('urlPattern').value = (draft && draft.urlPattern) || '';
  $('itemPathRegex').value = (draft && draft.itemPathRegex) || '';
}

function renderFields() {
  const draft = currentDraft();
  const container = $('fieldsList');
  const fields = draft ? Object.values(draft.fields || {}) : [];
  $('fieldCount').textContent = String(fields.length);
  if (!fields.length) {
    container.innerHTML = '<div class="hint">هنوز فیلدی انتخاب نشده است. روی «انتخاب بصری عنصر» بزنید و عنصر صفحه را کلیک کنید.</div>';
    return;
  }
  container.innerHTML = '';
  fields.forEach((field) => {
    const item = document.createElement('div');
    item.className = 'field-item';
    const selectors = (field.selectors || []).join(' , ');
    item.innerHTML = `
      <div class="head">
        <div><span class="name">${escapeHtml(field.label || field.field)}</span>
          <span class="tag">${escapeHtml(field.field)} → ${escapeHtml(field.detailKey)}</span></div>
        <button class="small danger" data-remove="${escapeHtml(field.field)}">حذف</button>
      </div>
      <code>${escapeHtml(selectors)}</code>
      <div class="tag">attr=${escapeHtml(field.attr || 'text')}${field.multiple ? ' · multiple' : ''}${field.regex ? ' · regex=' + escapeHtml(field.regex) : ''}</div>
    `;
    item.querySelector('[data-remove]').addEventListener('click', async () => {
      const res = await send({ type: 'STUDIO_REMOVE_FIELD', siteKey: draftKey(), field: field.field });
      if (res && res.ok) {
        studioState = res.state;
        renderAll();
        setStatus('studioStatus', `فیلد «${field.field}» حذف شد. دوباره اعتبارسنجی کنید.`, 'ok');
      } else {
        setStatus('studioStatus', (res && res.error) || 'حذف ناموفق بود.', 'bad');
      }
    });
    container.appendChild(item);
  });
}

function renderValidation(validation, draftUpdatedAtSource) {
  const box = $('validationBox');
  if (!validation) {
    box.innerHTML = '<div class="hint">برای شروع، سلکتورها را روی صفحه فعلی اعتبارسنجی کنید.</div>';
    return;
  }
  const fields = validation.fields || {};
  const rows = Object.keys(fields).map((key) => {
    const f = fields[key];
    const cls = f.status === 'OK' ? 'ok' : 'bad';
    const value = f.status === 'OK' ? ` = ${escapeHtml(describeValue(f.value))}` : ` — ${escapeHtml(f.reason || f.status)}`;
    return `<div class="${cls}">${escapeHtml(key)}: ${escapeHtml(f.status)}${value}</div>`;
  });
  const head = validation.passed
    ? `<div class="ok">اعتبارسنجی موفق بود (${escapeHtml(new Date(validation.checkedAt || Date.now()).toLocaleTimeString('fa-IR'))}).</div>`
    : `<div class="bad">اعتبارسنجی ناموفق بود؛ فیلدهای الزامی ناقص: ${escapeHtml((validation.missingRequired || []).join(', ') || '—')}</div>`;
  const errors = (validation.errors || []).map((e) => `<div class="bad">${escapeHtml(e)}</div>`).join('');
  const warnings = (validation.warnings || []).map((w) => `<div class="miss">هشدار: ${escapeHtml(w)}</div>`).join('');
  box.innerHTML = head + rows.join('') + errors + warnings;
}

function updateApproveButton() {
  const draft = currentDraft();
  const validation = studioState.lastValidation[draftKey()];
  const valid = Boolean(draft && validation && validation.passed &&
    Number(validation.draftUpdatedAt || 0) >= Number(draft.updatedAt || 0));
  $('approveConfig').disabled = !valid;
}

function renderProposals(targetId, data) {
  const container = $(targetId);
  if (!container) return;
  container.innerHTML = '';
  const proposals = (data && (data.proposals || (data.lastProposals && data.lastProposals.proposals))) || [];
  if (!proposals.length) return;
  proposals.forEach((proposal) => {
    const wrap = document.createElement('div');
    wrap.className = 'proposal';
    const flag = proposal.requiresApproval
      ? `<span class="badge warn">نیاز به تأیید انسانی</span>`
      : `<span class="badge ok">اطمینان بالا</span>`;
    wrap.innerHTML = `
      <div class="title"><span>فیلد ${escapeHtml(proposal.field)}</span>${flag}</div>
      <div class="meta">سلکتور قبلی: ${escapeHtml(proposal.oldSelector || '—')}</div>
      <div class="hint">${escapeHtml(proposal.reason || '')}</div>
    `;
    const candidates = proposal.candidates || [];
    if (!candidates.length) {
      const none = document.createElement('div');
      none.className = 'hint';
      none.textContent = 'هیچ نامزد معتبری پیدا نشد؛ سلکتور را دستی با انتخابگر تعیین کنید.';
      wrap.appendChild(none);
    }
    candidates.forEach((candidate, index) => {
      const card = document.createElement('div');
      card.className = 'cand';
      card.innerHTML = `
        <div class="score">#${index + 1} · score ${escapeHtml(candidate.score)} · ${escapeHtml(candidate.confidence)} · <span dir="ltr">${escapeHtml(candidate.tagName || '')}</span></div>
        <code>${escapeHtml(candidate.cssSelector)}</code>
        <div class="sample">${escapeHtml((candidate.textSample || candidate.value || '').slice(0, 110))}</div>
      `;
      const btn = document.createElement('button');
      btn.className = 'small ok';
      btn.textContent = 'اعمال روی پیش‌نویس';
      btn.addEventListener('click', async () => {
        const res = await send({
          type: 'STUDIO_APPLY_REPAIR',
          siteKey: draftKey(),
          field: proposal.field,
          candidate,
        });
        if (!res || !res.ok) {
          setStatus('studioStatus', (res && res.error) || 'اعمال ترمیم ناموفق بود.', 'bad');
          return;
        }
        studioState = (await send({ type: 'GET_STATE' })).state || studioState;
        renderAll();
        setStatus('studioStatus', 'ترمیم روی پیش‌نویس اعمال شد. دوباره اعتبارسنجی کنید و سپس منتشر کنید.', 'warn');
      });
      card.appendChild(btn);
      wrap.appendChild(card);
    });
    container.appendChild(wrap);
  });
}

function renderAll() {
  fillSiteInputs();
  renderFields();
  renderPageInfo();
  const key = draftKey();
  renderValidation(studioState.lastValidation[key] || null);
  updateApproveButton();
  const last = studioState.lastProposals[key];
  if (last && last.proposals && last.proposals.length) renderProposals('studioProposals', last);
  else $('studioProposals').innerHTML = '';
}

async function refreshState() {
  const res = await send({ type: 'GET_STATE' });
  if (res && res.ok) {
    studioState = res.state;
  }
  renderAll();
}

async function saveSiteInfo() {
  if (!tabUrl) {
    setStatus('studioStatus', 'آدرس صفحه فعال در دسترس نیست.', 'bad');
    return;
  }
  const res = await send({
    type: 'STUDIO_SET_SITE',
    url: tabUrl,
    patch: {
      siteName: $('siteName').value.trim(),
      baseUrl: $('baseUrl').value.trim(),
      urlPattern: $('urlPattern').value.trim(),
      itemPathRegex: $('itemPathRegex').value.trim(),
    },
  });
  if (res && res.ok) {
    studioState = res.state;
    renderAll();
    setStatus('studioStatus', 'اطلاعات سایت ذخیره شد.', 'ok');
  } else {
    setStatus('studioStatus', (res && res.error) || 'ذخیره ناموفق بود.', 'bad');
  }
}

async function startPicker() {
  if (!activeTab || activeTab.id == null) {
    setStatus('studioStatus', 'تب فعال پیدا نشد.', 'bad');
    return;
  }
  const res = await send({ type: 'STUDIO_START_PICK', tabId: activeTab.id });
  if (res && res.ok) {
    setStatus('studioStatus', 'حالت انتخاب فعال شد؛ روی عنصر موردنظر در صفحه کلیک کنید.', 'ok');
    window.close();
  } else {
    setStatus('studioStatus', (res && res.error) || 'شروع انتخابگر ممکن نیست.', 'bad');
  }
}

async function runAction(action, statusId, targetId) {
  if (!activeTab || activeTab.id == null) {
    setStatus(statusId, 'تب فعال پیدا نشد.', 'bad');
    return;
  }
  setStatus(statusId, 'در حال اجرا روی صفحه…');
  const res = await send({ type: 'STUDIO_RUN_ON_ACTIVE', tabId: activeTab.id, tabUrl, action });
  if (!res || !res.ok) {
    setStatus(statusId, (res && res.error) || 'عملیات ناموفق بود.', 'bad');
    return;
  }
  if (action === 'validate') {
    const fresh = await send({ type: 'GET_STATE' });
    if (fresh && fresh.ok) studioState = fresh.state;
    renderAll();
    setStatus(statusId, res.validation && res.validation.passed ? 'اعتبارسنجی موفق بود.' : 'اعتبارسنجی ناموفق بود.', res.validation && res.validation.passed ? 'ok' : 'bad');
    return;
  }
  const fresh = await send({ type: 'GET_STATE' });
  if (fresh && fresh.ok) studioState = fresh.state;
  renderValidation(res.validation || null);
  if (action === 'monitor') {
    renderMonitorResult(res);
  } else {
    renderProposals('studioProposals', res);
    setStatus(statusId, (res.proposals || []).length ? 'پیشنهاد ترمیم آماده است؛ یک نامزد را برای اعمال روی پیش‌نویس انتخاب کنید.' : 'همه سلکتورها سالم هستند یا نامزد معتبری پیدا نشد.', (res.proposals || []).length ? 'warn' : 'ok');
  }
}

function renderMonitorResult(res) {
  const validation = res.validation || {};
  const fields = validation.fields || {};
  $('monitorSummary').innerHTML = Object.keys(fields).map((key) => {
    const f = fields[key];
    const cls = f.status === 'OK' ? 'ok' : 'bad';
    return `<div class="${cls}">${escapeHtml(key)}: ${escapeHtml(f.status)}${f.status === 'OK' ? ' = ' + escapeHtml(describeValue(f.value)) : ' — ' + escapeHtml(f.reason || '')}</div>`;
  }).join('');
  renderProposals('monitorProposals', res);
  const broken = res.brokenFields || [];
  setStatus('monitorStatus', broken.length
    ? `تغییر ساختار تشخیص داده شد؛ فیلدهای خراب: ${broken.join(', ')}`
    : 'سلکتورهای تنظیمات تأییدشده روی این صفحه سالم هستند.', broken.length ? 'warn' : 'ok');
}

async function stageConfig() {
  const draft = currentDraft();
  if (!draft) {
    setStatus('publishStatus', 'پیش‌نویس سایت پیدا نشد.', 'bad');
    return;
  }
  const key = draftKey();
  const config = ExoStudioSchema.buildConfig(draft);
  const validation = studioState.lastValidation[key];
  const res = await send({ type: 'STUDIO_STAGE', siteKey: key, config, validation });
  if (res && res.ok) {
    setStatus('publishStatus', `تنظیمات در Staging پل ذخیره شد (کلید ${res.data.key}). حالا می‌توانید پس از تأیید، منتشر کنید.`, 'ok');
  } else {
    setStatus('publishStatus', (res && res.error) || 'ارسال به Staging ناموفق بود.', 'bad');
  }
}

async function approveConfig() {
  const key = draftKey();
  let staged = false;
  const listed = await send({ type: 'GET_BRIDGE_CONFIGS' });
  if (listed && listed.ok) {
    const items = (listed.data && listed.data.staged) || [];
    staged = items.some((item) => item.key === key);
  }
  if (!staged) {
    setStatus('publishStatus', 'ابتدا تنظیمات را به Staging ارسال کنید.', 'bad');
    return;
  }
  const res = await send({ type: 'STUDIO_APPROVE', key });
  if (res && res.ok) {
    setStatus('publishStatus', `تنظیمات «${key}» منتشر شد (نسخه ${res.data.version}). اسکرپر پایتون آن را در اجرای بعدی بارگذاری می‌کند.`, 'ok');
    await refreshConfigs();
  } else {
    setStatus('publishStatus', (res && res.error) || 'انتشار ناموفق بود.', 'bad');
  }
}

async function refreshConfigs() {
  const res = await send({ type: 'GET_BRIDGE_CONFIGS' });
  const container = $('configsList');
  if (!res || !res.ok) {
    container.innerHTML = `<div class="hint">${escapeHtml((res && res.error) || 'دریافت تنظیمات ناموفق بود.')}</div>`;
    return;
  }
  const configs = (res.data && res.data.configs) || [];
  const staged = (res.data && res.data.staged) || [];
  stagedKeys = new Set(staged.map((s) => s.key));
  container.innerHTML = '';
  if (!configs.length && !staged.length) {
    container.innerHTML = '<div class="hint">هنوز تنظیمات تأییدشده‌ای در پل نیست.</div>';
    return;
  }
  staged.forEach((item) => {
    const div = document.createElement('div');
    div.className = 'config-item';
    div.innerHTML = `<div class="head"><b>${escapeHtml(item.key)}</b> <span class="badge warn">Staging</span></div>
      <div class="meta">${escapeHtml(item.label || '')} · نسخه ${escapeHtml(item.version || '—')}</div>`;
    container.appendChild(div);
  });
  configs.forEach((item) => {
    const div = document.createElement('div');
    div.className = 'config-item';
    div.innerHTML = `
      <div class="head"><b>${escapeHtml(item.key)}</b> <span class="badge ok">فعال v${escapeHtml(item.version || '?')}</span></div>
      <div class="meta">${escapeHtml(item.label || '')} · ${escapeHtml(item.file || '')}</div>
      <div class="row">
        <button class="small" data-history="${escapeHtml(item.key)}">تاریخچه</button>
        <button class="small danger" data-rollback="${escapeHtml(item.key)}">بازگردانی به نسخه قبلی</button>
      </div>
    `;
    div.querySelector('[data-history]').addEventListener('click', () => loadHistory(item.key));
    div.querySelector('[data-rollback]').addEventListener('click', () => rollback(item.key));
    container.appendChild(div);
  });
}

async function loadHistory(key) {
  const res = await send({ type: 'STUDIO_HISTORY', key });
  const box = $('historyBox');
  if (!res || !res.ok) {
    box.innerHTML = `<div class="hint">${escapeHtml((res && res.error) || 'دریافت تاریخچه ناموفق بود.')}</div>`;
    return;
  }
  const versions = (res.data && res.data.versions) || [];
  box.innerHTML = versions.length
    ? `<div class="hint">تاریخچه «${escapeHtml(key)}»:</div>` + versions.map((v) => `<div class="meta">v${escapeHtml(v.version)} — ${escapeHtml(v.approvedAt ? new Date(v.approvedAt).toLocaleString('fa-IR') : '')}</div>`).join('')
    : `<div class="hint">برای «${escapeHtml(key)}» هنوز نسخه قبلی ذخیره نشده است.</div>`;
}

async function rollback(key) {
  const res = await send({ type: 'STUDIO_ROLLBACK', key });
  if (res && res.ok) {
    $('bridgeStatus').className = 'status ok';
    $('bridgeStatus').textContent = `تنظیمات «${key}» به نسخه ${res.data.version} بازگردانی شد.`;
    await refreshConfigs();
  } else {
    $('bridgeStatus').className = 'status bad';
    $('bridgeStatus').textContent = (res && res.error) || 'بازگردانی ناموفق بود.';
  }
}

async function loadSettings() {
  const res = await send({ type: 'GET_SETTINGS' });
  if (res && res.ok) {
    $('endpoint').value = res.settings.endpoint;
    $('token').value = res.settings.token;
  }
}

async function saveSettings() {
  const res = await send({ type: 'SAVE_SETTINGS', settings: { endpoint: $('endpoint').value.trim(), token: $('token').value.trim() } });
  setStatus('settingsStatus', res && res.ok ? 'تنظیمات ذخیره شد.' : ((res && res.error) || 'ذخیره ناموفق بود.'), res && res.ok ? 'ok' : 'bad');
  await refreshConfigs();
}

async function testConnection() {
  setStatus('settingsStatus', 'در حال تست…');
  const res = await send({ type: 'TEST_CONNECTION' });
  setStatus('settingsStatus', res && res.ok ? 'ارتباط با پل EXOBOX برقرار است.' : ((res && res.error) || 'ارتباط برقرار نشد.'), res && res.ok ? 'ok' : 'bad');
}

async function captureBasic() {
  if (!activeTab || activeTab.id == null) return;
  setStatus('captureStatus', 'در حال استخراج صفحه…');
  const res = await send({ type: 'STUDIO_CAPTURE_BASIC', tabId: activeTab.id });
  setStatus('captureStatus', res && res.ok ? 'داده صفحه به EXOBOX ارسال شد.' : ((res && res.error) || 'ارسال ناموفق بود.'), res && res.ok ? 'ok' : 'bad');
  if (res && res.ok) await refreshQueue();
}

async function refreshQueue() {
  const res = await send({ type: 'GET_QUEUE' });
  const box = $('queueBox');
  if (!res || !res.ok) {
    box.innerHTML = `<div class="hint">${escapeHtml((res && res.error) || 'دریافت صف ناموفق بود.')}</div>`;
    return;
  }
  const items = res.items || [];
  box.innerHTML = items.length
    ? items.slice(0, 10).map((it) => `<div class="config-item"><b>${escapeHtml(it.title)}</b><div class="meta">${escapeHtml(it.mediaType || '')} · ${escapeHtml(it.year || '')} · ${escapeHtml(it.status || '')}</div></div>`).join('')
    : '<div class="hint">صف خالی است.</div>';
}

function switchTab(which) {
  const map = { studio: 'panelStudio', bridge: 'panelBridge', monitor: 'panelMonitor' };
  const tabs = { studio: 'tabStudio', bridge: 'tabBridge', monitor: 'tabMonitor' };
  Object.keys(map).forEach((key) => {
    $(map[key]).hidden = key !== which;
    $(tabs[key]).classList.toggle('active', key === which);
  });
  if (which === 'bridge') void refreshConfigs();
  if (which === 'monitor') {
    const last = studioState.lastProposals[draftKey()];
    if (last && last.proposals) renderProposals('monitorProposals', last);
  }
}

document.addEventListener('DOMContentLoaded', async () => {
  const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
  activeTab = tabs && tabs[0] ? tabs[0] : null;
  tabUrl = (activeTab && activeTab.url) || '';
  siteKey = ExoStudioSchema.siteKeyFromUrl(tabUrl);

  await loadSettings();
  await refreshState();

  $('tabStudio').addEventListener('click', () => switchTab('studio'));
  $('tabBridge').addEventListener('click', () => switchTab('bridge'));
  $('tabMonitor').addEventListener('click', () => switchTab('monitor'));
  $('refreshState').addEventListener('click', () => void refreshState());
  $('startPick').addEventListener('click', () => void startPicker());
  $('validatePage').addEventListener('click', () => void runAction('validate', 'studioStatus'));
  $('recoverPage').addEventListener('click', () => void runAction('recover', 'studioStatus', 'studioProposals'));
  $('saveSite').addEventListener('click', () => void saveSiteInfo());
  $('stageConfig').addEventListener('click', () => void stageConfig());
  $('approveConfig').addEventListener('click', () => void approveConfig());
  $('saveSettings').addEventListener('click', () => void saveSettings());
  $('testConnection').addEventListener('click', () => void testConnection());
  $('refreshConfigs').addEventListener('click', () => void refreshConfigs());
  $('captureBasic').addEventListener('click', () => void captureBasic());
  $('refreshQueue').addEventListener('click', () => void refreshQueue());
  $('monitorPage').addEventListener('click', () => void runAction('monitor', 'monitorStatus', 'monitorProposals'));
});
