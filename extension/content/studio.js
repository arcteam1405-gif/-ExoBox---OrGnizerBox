// EXOBOX Universal Scraper Studio — on-demand content script.
// Injected only when the user starts the picker or runs validation/recovery on
// the active tab. It is idle otherwise and keeps no polling loops.
(function () {
  'use strict';
  if (window.__exoboxStudioInjected) return;
  window.__exoboxStudioInjected = true;

  var Z = 2147483000;
  var picking = false;
  var hovered = null;
  var overlay = null;
  var label = null;
  var panelHost = null;
  var lastPick = null;
  var lastSiteKey = null;

  function SP() { return window.SelectorPicker; }
  function schema() { return window.ExoStudioSchema; }
  function recovery() { return window.ExoRecovery; }

  function clean(v) { return String(v == null ? '' : v).replace(/\s+/g, ' ').trim(); }

  function esc(s) {
    return String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }

  function setStyle(el, styles) {
    Object.keys(styles).forEach(function (k) { el.style[k] = styles[k]; });
  }

  // ---------------------------------------------------------------- overlay
  function ensureOverlay() {
    if (overlay) return;
    overlay = document.createElement('div');
    overlay.setAttribute('data-exobox-studio', 'overlay');
    setStyle(overlay, {
      position: 'fixed', zIndex: String(Z), pointerEvents: 'none',
      background: 'rgba(17, 122, 255, 0.18)', border: '2px solid #117aff',
      borderRadius: '3px', boxShadow: '0 0 0 1px rgba(255,255,255,0.7)',
      display: 'none', top: '0', left: '0', width: '0', height: '0'
    });
    label = document.createElement('div');
    label.setAttribute('data-exobox-studio', 'label');
    setStyle(label, {
      position: 'fixed', zIndex: String(Z + 1), pointerEvents: 'none',
      background: '#0b1f3a', color: '#fff',
      font: '12px/1.4 ui-monospace, Consolas, monospace',
      padding: '3px 7px', borderRadius: '4px', whiteSpace: 'nowrap',
      display: 'none', maxWidth: '80vw', overflow: 'hidden', textOverflow: 'ellipsis'
    });
    document.documentElement.appendChild(overlay);
    document.documentElement.appendChild(label);
  }

  function positionOverlay(el) {
    if (!overlay) return;
    var rect = el.getBoundingClientRect();
    setStyle(overlay, {
      display: 'block', top: rect.top + 'px', left: rect.left + 'px',
      width: Math.max(0, rect.width) + 'px', height: Math.max(0, rect.height) + 'px'
    });
    var tag = el.tagName.toLowerCase();
    var cls = el.classList && el.classList.length ? '.' + Array.prototype.slice.call(el.classList).slice(0, 3).join('.') : '';
    var text = clean(el.textContent || '').slice(0, 42);
    label.textContent = '<' + tag + (el.id ? '#' + el.id : '') + cls + '>' + (text ? ' ' + text : '');
    var top = rect.top - 24;
    if (top < 2) top = rect.top + 2;
    setStyle(label, { display: 'block', top: top + 'px', left: Math.max(2, rect.left) + 'px' });
  }

  function hideOverlay() {
    if (overlay) overlay.style.display = 'none';
    if (label) label.style.display = 'none';
  }

  function elementFromPoint(x, y) {
    var el = document.elementFromPoint(x, y);
    if (!el) return null;
    if (el.closest && el.closest('[data-exobox-studio]')) return null;
    return el;
  }

  function onMouseMove(e) {
    if (!picking) return;
    var el = elementFromPoint(e.clientX, e.clientY);
    if (!el || el === hovered) return;
    hovered = el;
    ensureOverlay();
    positionOverlay(el);
  }

  function onClick(e) {
    if (!picking) return;
    if (e.target && e.target.closest && e.target.closest('[data-exobox-studio]')) return;
    e.preventDefault();
    e.stopPropagation();
    var el = elementFromPoint(e.clientX, e.clientY) || hovered;
    if (!el) return;
    stopPicking();
    handlePicked(el);
  }

  function onKeyDown(e) {
    if (picking && e.key === 'Escape') {
      e.preventDefault();
      stopPicking();
    }
  }

  function startPicking() {
    if (picking) return;
    picking = true;
    hovered = null;
    removePanel();
    ensureOverlay();
    document.addEventListener('mousemove', onMouseMove, true);
    document.addEventListener('click', onClick, true);
    document.addEventListener('keydown', onKeyDown, true);
    if (document.body) document.body.style.cursor = 'crosshair';
  }

  function stopPicking() {
    picking = false;
    hovered = null;
    hideOverlay();
    document.removeEventListener('mousemove', onMouseMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKeyDown, true);
    if (document.body) document.body.style.cursor = '';
  }

  // ------------------------------------------------------------- inspection
  function ancestorContext(el) {
    var out = [];
    var node = el.parentElement;
    var depth = 0;
    while (node && node.nodeType === 1 && depth < 4) {
      var tag = node.tagName.toLowerCase();
      if (tag === 'html') break;
      var classes = Array.prototype.slice.call(node.classList || []).filter(function (c) { return !/^(css|sc|jsx)-/i.test(c); }).slice(0, 2);
      out.push(tag + (node.id && !/\d{4,}/.test(node.id) ? '#' + node.id : '') + (classes.length ? '.' + classes.join('.') : ''));
      node = node.parentElement;
      depth++;
    }
    return out;
  }

  function stableAttrs(el) {
    var out = {};
    if (!el.attributes) return out;
    for (var i = 0; i < el.attributes.length; i++) {
      var a = el.attributes[i];
      if (/^(id|class|itemprop|role|name|title|alt|aria-label|data-[\w-]+)$/i.test(a.name)) {
        if (/^(id|class)$/i.test(a.name) && /\d{4,}/.test(a.value)) continue;
        if (a.value && a.value.length <= 80) out[a.name.toLowerCase()] = a.value;
      }
    }
    return out;
  }

  function repeatedInfo(el) {
    var rec = recovery();
    if (rec && rec.repeatedInfo) return rec.repeatedInfo(el);
    var tag = el.tagName.toLowerCase();
    var classes = Array.prototype.slice.call(el.classList || []).slice(0, 2);
    var selector = tag + (classes.length ? '.' + classes.join('.') : '');
    var count = 0;
    try { count = document.querySelectorAll(selector).length; } catch (e) { count = 0; }
    var siblings = [];
    var parent = el.parentElement;
    if (parent) {
      Array.prototype.slice.call(parent.children).forEach(function (child, idx) {
        if (child.tagName === el.tagName) siblings.push(idx + 1);
      });
    }
    var listParent = parent && parent.children && parent.children.length >= 3 ? parent.tagName.toLowerCase() + (parent.className && typeof parent.className === 'string' ? '.' + parent.className.split(/\s+/).slice(0, 2).join('.') : '') : '';
    return {
      selector: selector,
      count: count,
      sameTagSiblings: siblings.length,
      position: siblings.indexOf(Array.prototype.slice.call(parent ? parent.children : []).indexOf(el) + 1),
      listParent: listParent,
    };
  }

  function buildMeta(el, pick, attr) {
    var text = clean(el.textContent || '');
    var attrs = stableAttrs(el);
    var depth = 0;
    var node = el;
    while (node && node.parentElement && node.parentElement.nodeType === 1) { depth++; node = node.parentElement; }
    return {
      tag: el.tagName.toLowerCase(),
      attrs: attrs,
      classes: Array.prototype.slice.call(el.classList || []).slice(0, 6),
      ancestorContext: ancestorContext(el),
      depth: depth,
      isLeaf: !(el.children && el.children.length),
      textLength: text.length,
      sampleText: text.slice(0, 160),
      attrName: attr || 'text',
      selector: pick.css || '',
      xpath: pick.xpath || '',
    };
  }

  // ------------------------------------------------------------------ panel
  function removePanel() {
    if (panelHost && panelHost.parentNode) panelHost.parentNode.removeChild(panelHost);
    panelHost = null;
  }

  function handlePicked(el) {
    var sp = SP();
    if (!sp) return;
    var pick = sp.pick(el);
    var F = schema().FIELDS;
    var sem = 'title';
    lastPick = {
      el: el,
      pick: pick,
      tag: el.tagName.toLowerCase(),
      attrs: stableAttrs(el),
      text: clean(el.textContent || '').slice(0, 220),
      parent: ancestorContext(el).join(' ← '),
      children: el.children ? el.children.length : 0,
      repeats: repeatedInfo(el),
      attr: pick.info && /^(IMG)$/i.test(el.tagName) ? 'src' : (/^(A)$/i.test(el.tagName) ? 'href' : 'text'),
    };
    var options = F.map(function (f) {
      return '<option value="' + esc(f.name) + '"' + (f.name === 'title' ? ' selected' : '') + '>' + esc(f.label) + ' (' + esc(f.name) + ')</option>';
    }).join('') + '<option value="__custom">فیلد سفارشی…</option>';
    var attrRows = Object.keys(lastPick.attrs).slice(0, 10).map(function (k) {
      return '<tr><td class="k">' + esc(k) + '</td><td>' + esc(lastPick.attrs[k]) + '</td></tr>';
    }).join('');

    removePanel();
    panelHost = document.createElement('div');
    panelHost.setAttribute('data-exobox-studio', 'panel');
    setStyle(panelHost, { position: 'fixed', top: '16px', right: '16px', zIndex: String(Z + 2), width: '390px', maxWidth: 'calc(100vw - 32px)' });
    var shadow = panelHost.attachShadow({ mode: 'open' });
    var style = document.createElement('style');
    style.textContent = PANEL_CSS;
    shadow.appendChild(style);
    var root = document.createElement('div');
    root.className = 'panel';
    root.innerHTML = [
      '<header><span>EXOBOX Scraper Studio</span><div><button data-a="repick" class="ghost">انتخاب دوباره</button><button data-a="close" class="ghost">×</button></div></header>',
      '<div class="body">',
      '  <div class="meta"><b>&lt;' + esc(lastPick.tag) + '&gt;</b>' + (lastPick.text ? ' <span class="t">“' + esc(lastPick.text) + '”</span>' : '') + '</div>',
      '  <div class="grid"><div><span>والد</span>' + esc(lastPick.parent || '—') + '</div><div><span>فرزندان</span>' + lastPick.children + ' · <span>تکرار</span>' + lastPick.repeats.count + ' (' + esc(lastPick.repeats.selector) + ')</div></div>',
      '  <div class="field"><label>CSS</label><div class="copyrow"><code>' + esc(pick.css || '') + '</code><button data-a="copycss" class="copy">کپی</button></div></div>',
      '  <div class="field"><label>XPath</label><div class="copyrow"><code>' + esc(pick.xpath || '') + '</code><button data-a="copyxpath" class="copy">کپی</button></div></div>',
      '  <div class="field"><label>معنی فیلد</label><select id="sem">' + options + '</select><input id="custom" placeholder="نام فیلد سفارشی (لاتین)" hidden /></div>',
      '  <div class="field"><label>مقدار (attribute)</label><input id="attr" value="' + esc(lastPick.attr) + '" /></div>',
      '  <label class="check"><input id="multiple" type="checkbox" /> چند مقدار (لیست)</label>',
      '  <div class="row"><button id="add" class="primary">افزودن به پیش‌نویس سایت</button></div>',
      '  <div id="status" class="status"></div>',
      attrRows ? '  <details><summary>ویژگی‌ها</summary><table>' + attrRows + '</table></details>' : '',
      '  <div class="hint">این انتخاب فقط در پیش‌نویس ذخیره می‌شود. انتشار در برنامه و پس از اعتبارسنجی انجام می‌شود.</div>',
      '</div>'
    ].join('');
    shadow.appendChild(root);
    document.documentElement.appendChild(panelHost);

    var $ = function (sel) { return shadow.querySelector(sel); };
    $('#sem').addEventListener('change', function () {
      var custom = $('#sem').value === '__custom';
      $('#custom').hidden = !custom;
      if (!custom) {
        var def = schema().FIELD_BY_NAME[$('#sem').value];
        if (def) {
          if ((lastPick.tag === 'img' || lastPick.tag === 'source') && $('#attr').value === 'text') $('#attr').value = 'src';
          if (lastPick.tag === 'a' && $('#attr').value === 'text') $('#attr').value = 'href';
          $('#multiple').checked = Boolean(def.multiple);
        }
      }
    });
    $('#add').addEventListener('click', function () {
      var sem = $('#sem').value;
      if (sem === '__custom') sem = clean($('#custom').value);
      if (!sem) {
        $('#status').textContent = 'نام فیلد سفارشی را وارد کنید.';
        $('#status').className = 'status bad';
        return;
      }
      if (!clean($('#attr').value)) {
        $('#status').textContent = 'نام attribute را وارد کنید (text یا src یا href …).';
        $('#status').className = 'status bad';
        return;
      }
      var attr = clean($('#attr').value);
      var picked = {
        sem: sem,
        selector: pick.css,
        xpath: pick.xpath,
        attr: attr,
        multiple: $('#multiple').checked,
        meta: buildMeta(el, pick, attr),
        url: location.href,
        at: Date.now()
      };
      chrome.runtime.sendMessage({ type: 'STUDIO_ADD_FIELD', siteUrl: location.href, picked: picked }, function (response) {
        if (chrome.runtime.lastError || !response || !response.ok) {
          $('#status').textContent = (response && response.error) || 'ذخیره در پیش‌نویس ناموفق بود.';
          $('#status').className = 'status bad';
          return;
        }
        $('#status').textContent = 'فیلد «' + sem + '» در پیش‌نویس ذخیره شد. پس از پایان انتخاب، در پنجره افزونه اعتبارسنجی و ارسال کنید.';
        $('#status').className = 'status ok';
      });
    });
    $('[data-a="close"]').addEventListener('click', removePanel);
    $('[data-a="repick"]').addEventListener('click', function () { removePanel(); startPicking(); });
    $('[data-a="copycss"]').addEventListener('click', function () { copyText(pick.css || ''); });
    $('[data-a="copyxpath"]').addEventListener('click', function () { copyText(pick.xpath || ''); });
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).catch(function () {});
    }
  }

  // ------------------------------------------------------------- extraction
  function basicPayload() {
    var data = {
      pageUrl: location.href,
      title: clean(document.title),
      originalTitle: '',
      year: null,
      mediaType: /\/(series|tv|serial)\b/i.test(location.pathname) ? 'series' : 'movie',
      posterUrl: '',
      overview: '',
      trailerUrl: '',
      downloads: [],
      source: 'exobox-studio-extension',
      capturedAt: Date.now(),
    };
    var metaTitle = document.querySelector('meta[property="og:title"]');
    if (metaTitle) data.title = clean(metaTitle.getAttribute('content') || data.title);
    var metaImage = document.querySelector('meta[property="og:image"]');
    if (metaImage && metaImage.getAttribute('content')) {
      try { data.posterUrl = new URL(metaImage.getAttribute('content'), location.href).toString(); } catch (e) {}
    }
    var metaDesc = document.querySelector('meta[property="og:description"], meta[name="description"]');
    if (metaDesc) data.overview = clean(metaDesc.getAttribute('content') || '');
    Array.prototype.slice.call(document.querySelectorAll('script[type="application/ld+json"]')).forEach(function (script) {
      if (data.overview && data.year) return;
      try {
        var parsed = JSON.parse(script.textContent || '{}');
        var items = Array.isArray(parsed) ? parsed : [parsed];
        items.forEach(function (item) {
          if (!item || typeof item !== 'object') return;
          var type = String(item['@type'] || '');
          if (!/Movie|TVSeries|VideoObject|CreativeWork/i.test(type)) return;
          if (item.name && !data.originalTitle) data.originalTitle = clean(item.name);
          if (item.datePublished && !data.year) {
            var m = /(19|20)\d{2}/.exec(String(item.datePublished));
            if (m) data.year = Number(m[0]);
          }
          if (item.description && !data.overview) data.overview = clean(item.description);
          if (item.trailer && !data.trailerUrl) {
            var t = typeof item.trailer === 'string' ? item.trailer : (item.trailer.contentUrl || item.trailer.url);
            if (t) { try { data.trailerUrl = new URL(t, location.href).toString(); } catch (e) {} }
          }
        });
      } catch (e) {}
    });
    var seen = {};
    Array.prototype.slice.call(document.querySelectorAll('a[href]')).forEach(function (a) {
      var href = a.getAttribute('href') || '';
      if (!/\.(mkv|mp4|avi|mov|m4v|webm)(\?|#|$)/i.test(href)) return;
      var full;
      try { full = new URL(href, location.href).toString(); } catch (e) { return; }
      if (seen[full]) return;
      seen[full] = true;
      if (data.downloads.length < 25) data.downloads.push({ url: full, label: clean(a.textContent || '').slice(0, 120) });
    });
    if (!data.trailerUrl) {
      var video = document.querySelector('video[src], video source[src]');
      if (video) {
        try { data.trailerUrl = new URL(video.getAttribute('src') || '', location.href).toString(); } catch (e) {}
      }
    }
    return data;
  }

  function runAction(message) {
    var action = message.action || 'validate';
    if (action === 'extract-basic') {
      return { ok: true, payload: basicPayload() };
    }
    var config = message.config;
    var rec = recovery();
    var sp = SP();
    if (!config || !rec) return { ok: false, error: 'موتور اعتبارسنجی یا تنظیمات در دسترس نیست.' };
    var options = { selectorPicker: sp, baseUrl: location.href, url: location.href };
    if (action === 'validate') {
      var validation = rec.validateConfig(document, config, options);
      return { ok: true, validation: validation };
    }
    if (action === 'recover' || action === 'monitor') {
      var result = rec.detectAndPropose(document, config, options);
      return {
        ok: true,
        validation: result.validation,
        proposals: result.proposals,
        brokenFields: result.brokenFields,
        requiresApproval: result.requiresApproval,
        source: message.source || 'draft',
      };
    }
    return { ok: false, error: 'عملیات ناشناخته: ' + action };
  }

  chrome.runtime.onMessage.addListener(function (message, _sender, sendResponse) {
    if (!message || typeof message.type !== 'string') return undefined;
    if (message.type === 'EXO_START_PICK') {
      startPicking();
      sendResponse({ ok: true });
      return undefined;
    }
    if (message.type === 'EXO_STOP_PICK') {
      stopPicking();
      sendResponse({ ok: true });
      return undefined;
    }
    if (message.type === 'EXO_RUN') {
      try {
        sendResponse(runAction(message));
      } catch (error) {
        sendResponse({ ok: false, error: error && error.message ? error.message : String(error) });
      }
      return undefined;
    }
    return undefined;
  });

  var PANEL_CSS = [
    '.panel{font:13px/1.55 "Segoe UI",Tahoma,sans-serif;color:#eef3fb;background:#0f1624;border:1px solid #26364f;border-radius:12px;box-shadow:0 16px 40px rgba(0,0,0,.42);overflow:hidden;direction:rtl}',
    'header{display:flex;align-items:center;justify-content:space-between;background:#123c6b;padding:8px 12px;font-weight:600}',
    'header button.ghost{background:rgba(255,255,255,.14);border:0;color:#fff;border-radius:6px;padding:3px 8px;margin-right:4px;cursor:pointer;font-family:inherit;font-size:12px}',
    '.body{padding:10px 12px;max-height:72vh;overflow:auto;display:grid;gap:8px}',
    '.meta{color:#c9d6ea;word-break:break-word}.meta .t{color:#fff}',
    '.grid{display:grid;gap:4px;font-size:11.5px;color:#9fb2cd}.grid span{color:#6f86a6;margin-left:4px}',
    '.field{display:grid;gap:3px}.field label,.check{font-size:11px;color:#8fa4c1;font-weight:600}',
    'code{display:block;background:#0a101c;border-radius:6px;padding:6px 8px;font:11.5px/1.5 ui-monospace,Consolas,monospace;word-break:break-all;color:#dbe7f7;direction:ltr;text-align:left}',
    '.copyrow{display:flex;gap:6px}.copyrow code{flex:1}.copy{background:#22344e;border:1px solid #31496b;color:#dce8f8;border-radius:6px;padding:2px 8px;cursor:pointer;font-family:inherit;font-size:11px}',
    'select,input[type=text],input:not([type]){width:100%;box-sizing:border-box;background:#0a101c;border:1px solid #2a3d59;color:#eef3fb;border-radius:7px;padding:6px 8px;font-family:inherit;font-size:12px}',
    'input[dir=ltr],#custom{direction:ltr}',
    '.check{display:flex;align-items:center;gap:6px}.check input{accent-color:#117aff}',
    '.row{display:flex;gap:6px}.primary{flex:1;background:#117aff;border:0;color:#fff;border-radius:8px;padding:8px 10px;font-family:inherit;font-size:12px;font-weight:600;cursor:pointer}',
    '.status{min-height:16px;font-size:11.5px;color:#9fb2cd;line-height:1.6}.status.ok{color:#4ade80}.status.bad{color:#fb7185}',
    'details{font-size:11.5px;color:#9fb2cd}summary{cursor:pointer}table{width:100%;border-collapse:collapse;margin-top:5px}td{border-top:1px solid #22344e;padding:3px 4px;word-break:break-all;direction:ltr;text-align:left}td.k{color:#7fb4ff;width:35%}',
    '.hint{font-size:11px;color:#7187a4;border-top:1px solid #22344e;padding-top:6px}'
  ].join('\n');
})();
