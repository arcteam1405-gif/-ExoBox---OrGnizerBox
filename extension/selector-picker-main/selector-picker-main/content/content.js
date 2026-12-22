/*
 * selector-picker — content script.
 *
 * Runs in the page on demand (injected by the popup or the keyboard shortcut).
 * Responsibilities:
 *   - highlight the element under the cursor with an overlay box + label,
 *   - on click, compute selectors via window.SelectorPicker and show a floating
 *     results panel (isolated in a shadow root so page CSS can't touch it),
 *   - copy any field to the clipboard with one click,
 *   - Esc cancels picking.
 *
 * All UI is torn down cleanly when picking stops so nothing leaks into the page.
 */
(function () {
  'use strict';

  // Guard against re-injection: only wire everything up once.
  if (window.__selectorPickerInjected) {
    return;
  }
  window.__selectorPickerInjected = true;

  var Z = 2147483000; // sit above almost everything
  var picking = false;
  var hovered = null;
  var overlay = null;
  var label = null;
  var panelHost = null; // shadow-DOM host for the results panel

  // ------------------------------------------------------------------ overlay

  function ensureOverlay() {
    if (overlay) {
      return;
    }
    overlay = document.createElement('div');
    overlay.setAttribute('data-selector-picker', 'overlay');
    setStyle(overlay, {
      position: 'fixed',
      zIndex: String(Z),
      pointerEvents: 'none',
      background: 'rgba(37, 99, 235, 0.18)',
      border: '2px solid #2563eb',
      borderRadius: '2px',
      boxShadow: '0 0 0 1px rgba(255,255,255,0.6)',
      transition: 'all 40ms ease-out',
      display: 'none',
      top: '0',
      left: '0',
      width: '0',
      height: '0'
    });

    label = document.createElement('div');
    label.setAttribute('data-selector-picker', 'label');
    setStyle(label, {
      position: 'fixed',
      zIndex: String(Z + 1),
      pointerEvents: 'none',
      background: '#2563eb',
      color: '#fff',
      font: '12px/1.4 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
      padding: '2px 6px',
      borderRadius: '3px',
      whiteSpace: 'nowrap',
      display: 'none',
      maxWidth: '80vw',
      overflow: 'hidden',
      textOverflow: 'ellipsis'
    });

    document.documentElement.appendChild(overlay);
    document.documentElement.appendChild(label);
  }

  function positionOverlay(el) {
    if (!overlay) {
      return;
    }
    var rect = el.getBoundingClientRect();
    setStyle(overlay, {
      display: 'block',
      top: rect.top + 'px',
      left: rect.left + 'px',
      width: Math.max(0, rect.width) + 'px',
      height: Math.max(0, rect.height) + 'px'
    });

    var tag = el.tagName.toLowerCase();
    var cls = el.classList && el.classList.length ? '.' + Array.prototype.slice.call(el.classList).join('.') : '';
    label.textContent = tag + (el.id ? '#' + el.id : '') + cls;
    var top = rect.top - 22;
    if (top < 2) {
      top = rect.top + 2;
    }
    setStyle(label, {
      display: 'block',
      top: top + 'px',
      left: Math.max(2, rect.left) + 'px'
    });
  }

  function hideOverlay() {
    if (overlay) {
      overlay.style.display = 'none';
    }
    if (label) {
      label.style.display = 'none';
    }
  }

  // ------------------------------------------------------------- picking loop

  function onMouseMove(e) {
    if (!picking) {
      return;
    }
    var el = elementFromPoint(e.clientX, e.clientY);
    if (!el || el === hovered) {
      return;
    }
    hovered = el;
    ensureOverlay();
    positionOverlay(el);
  }

  function elementFromPoint(x, y) {
    var el = document.elementFromPoint(x, y);
    if (!el) {
      return null;
    }
    // Never target our own UI.
    if (el.closest && el.closest('[data-selector-picker]')) {
      return null;
    }
    return el;
  }

  function onClick(e) {
    if (!picking) {
      return;
    }
    if (e.target && e.target.closest && e.target.closest('[data-selector-picker]')) {
      return; // clicks inside our panel are handled by the panel
    }
    e.preventDefault();
    e.stopPropagation();
    var el = elementFromPoint(e.clientX, e.clientY) || hovered;
    if (!el) {
      return;
    }
    stopPicking();
    handlePicked(el);
  }

  function onKeyDown(e) {
    if (picking && e.key === 'Escape') {
      e.preventDefault();
      stopPicking();
    }
  }

  function onScrollOrResize() {
    if (picking && hovered) {
      positionOverlay(hovered);
    }
  }

  function startPicking() {
    if (picking) {
      return;
    }
    picking = true;
    hovered = null;
    ensureOverlay();
    document.addEventListener('mousemove', onMouseMove, true);
    document.addEventListener('click', onClick, true);
    document.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('scroll', onScrollOrResize, true);
    window.addEventListener('resize', onScrollOrResize, true);
    document.body && (document.body.style.cursor = 'crosshair');
  }

  function stopPicking() {
    picking = false;
    hovered = null;
    hideOverlay();
    document.removeEventListener('mousemove', onMouseMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKeyDown, true);
    window.removeEventListener('scroll', onScrollOrResize, true);
    window.removeEventListener('resize', onScrollOrResize, true);
    if (document.body) {
      document.body.style.cursor = '';
    }
  }

  // ------------------------------------------------------------------ results

  function handlePicked(el) {
    var SP = window.SelectorPicker;
    if (!SP) {
      return;
    }
    var result = SP.pick(el);
    // Persist so the popup can show the most recent pick when reopened.
    try {
      chrome.storage && chrome.storage.local.set({
        lastPick: { result: result, url: location.href, at: Date.now() }
      });
    } catch (e) {
      // storage may be unavailable; the in-page panel still works.
    }
    showPanel(result);
  }

  function showPanel(result) {
    removePanel();

    panelHost = document.createElement('div');
    panelHost.setAttribute('data-selector-picker', 'panel');
    setStyle(panelHost, {
      position: 'fixed',
      top: '16px',
      right: '16px',
      zIndex: String(Z + 2),
      width: '380px',
      maxWidth: 'calc(100vw - 32px)'
    });

    var shadow = panelHost.attachShadow({ mode: 'open' });
    var style = document.createElement('style');
    style.textContent = PANEL_CSS;
    shadow.appendChild(style);

    var root = document.createElement('div');
    root.className = 'sp-panel';
    root.innerHTML = panelMarkup(result);
    shadow.appendChild(root);

    document.documentElement.appendChild(panelHost);
    wirePanel(shadow, result);
  }

  function removePanel() {
    if (panelHost && panelHost.parentNode) {
      panelHost.parentNode.removeChild(panelHost);
    }
    panelHost = null;
  }

  function panelMarkup(result) {
    var info = result.info || {};
    var attrRows = Object.keys(info.attributes || {})
      .slice(0, 8)
      .map(function (k) {
        return '<tr><td class="sp-attr-key">' + esc(k) + '</td><td>' + esc(info.attributes[k]) + '</td></tr>';
      })
      .join('');

    return [
      '<header class="sp-head">',
      '  <span class="sp-title">selector-picker</span>',
      '  <div class="sp-head-actions">',
      '    <button class="sp-btn-ghost" data-action="repick" title="Pick another element">Pick again</button>',
      '    <button class="sp-btn-ghost sp-close" data-action="close" title="Close">&times;</button>',
      '  </div>',
      '</header>',
      '<div class="sp-body">',
      '  <div class="sp-meta">&lt;' + esc(info.tag || '') + '&gt;' +
        (info.text ? ' <span class="sp-text">“' + esc(info.text) + '”</span>' : '') + '</div>',

      field('CSS selector', 'css', result.css),
      field('XPath (short)', 'xpath', result.xpath),
      field('XPath (absolute)', 'xpathAbsolute', result.xpathAbsolute),

      codeField('BeautifulSoup', 'bs', result.snippets.beautifulsoup),
      codeField('Parsel', 'parsel', result.snippets.parsel),
      codeField('Scrapy', 'scrapy', result.snippets.scrapy),

      attrRows
        ? '<details class="sp-attrs"><summary>Attributes</summary><table>' + attrRows + '</table></details>'
        : '',

      '  <a class="sp-learn" href="https://python-web-scraping.com/the-complete-guide-to-python-web-scraping/parsing-html-with-beautifulsoup/" target="_blank" rel="noopener">How to parse this with BeautifulSoup &rarr;</a>',
      '</div>'
    ].join('');
  }

  function field(labelText, key, value) {
    return [
      '<div class="sp-field">',
      '  <div class="sp-field-head"><span class="sp-label">' + esc(labelText) + '</span>',
      '    <button class="sp-copy" data-copy="' + key + '">Copy</button></div>',
      '  <code class="sp-value">' + esc(value || '') + '</code>',
      '</div>'
    ].join('');
  }

  function codeField(labelText, key, value) {
    return [
      '<div class="sp-field">',
      '  <div class="sp-field-head"><span class="sp-label">' + esc(labelText) + '</span>',
      '    <button class="sp-copy" data-copy="' + key + '">Copy</button></div>',
      '  <pre class="sp-code">' + esc(value || '') + '</pre>',
      '</div>'
    ].join('');
  }

  function wirePanel(shadow, result) {
    var values = {
      css: result.css,
      xpath: result.xpath,
      xpathAbsolute: result.xpathAbsolute,
      bs: result.snippets.beautifulsoup,
      parsel: result.snippets.parsel,
      scrapy: result.snippets.scrapy
    };

    shadow.querySelectorAll('.sp-copy').forEach(function (btn) {
      btn.addEventListener('click', function () {
        var key = btn.getAttribute('data-copy');
        copyText(values[key]).then(function (ok) {
          flash(btn, ok ? 'Copied!' : 'Press Ctrl+C');
        });
      });
    });

    shadow.querySelector('[data-action="close"]').addEventListener('click', removePanel);
    shadow.querySelector('[data-action="repick"]').addEventListener('click', function () {
      removePanel();
      startPicking();
    });
  }

  function flash(btn, text) {
    var original = btn.textContent;
    btn.textContent = text;
    btn.classList.add('sp-copied');
    setTimeout(function () {
      btn.textContent = original;
      btn.classList.remove('sp-copied');
    }, 1100);
  }

  // ------------------------------------------------------------------ helpers

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(
        function () { return true; },
        function () { return legacyCopy(text); }
      );
    }
    return Promise.resolve(legacyCopy(text));
  }

  function legacyCopy(text) {
    try {
      var ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      var ok = document.execCommand('copy');
      document.body.removeChild(ta);
      return ok;
    } catch (e) {
      return false;
    }
  }

  function setStyle(el, styles) {
    for (var k in styles) {
      if (Object.prototype.hasOwnProperty.call(styles, k)) {
        el.style[k] = styles[k];
      }
    }
  }

  function esc(s) {
    return String(s == null ? '' : s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  // ------------------------------------------------------------ message wiring

  chrome.runtime.onMessage.addListener(function (message, _sender, sendResponse) {
    if (!message) {
      return undefined;
    }
    if (message.type === 'SP_START') {
      removePanel();
      startPicking();
      sendResponse && sendResponse({ ok: true });
    } else if (message.type === 'SP_STOP') {
      stopPicking();
      sendResponse && sendResponse({ ok: true });
    }
    return undefined;
  });

  var PANEL_CSS = [
    '.sp-panel{',
    '  font:13px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,Helvetica,Arial,sans-serif;',
    '  color:#0f172a;background:#fff;border:1px solid #cbd5e1;border-radius:10px;',
    '  box-shadow:0 12px 32px rgba(15,23,42,0.28);overflow:hidden;}',
    '.sp-head{display:flex;align-items:center;justify-content:space-between;',
    '  background:#2563eb;color:#fff;padding:8px 10px;}',
    '.sp-title{font-weight:600;letter-spacing:.2px;}',
    '.sp-head-actions{display:flex;gap:6px;align-items:center;}',
    '.sp-btn-ghost{background:rgba(255,255,255,.15);color:#fff;border:0;border-radius:6px;',
    '  padding:3px 8px;font-size:12px;cursor:pointer;}',
    '.sp-btn-ghost:hover{background:rgba(255,255,255,.28);}',
    '.sp-close{font-size:16px;line-height:1;padding:2px 8px;}',
    '.sp-body{padding:10px 12px;max-height:70vh;overflow:auto;}',
    '.sp-meta{color:#475569;margin-bottom:8px;word-break:break-word;}',
    '.sp-text{color:#0f172a;}',
    '.sp-field{margin-bottom:10px;}',
    '.sp-field-head{display:flex;align-items:center;justify-content:space-between;margin-bottom:3px;}',
    '.sp-label{font-size:11px;text-transform:uppercase;letter-spacing:.5px;color:#64748b;font-weight:600;}',
    '.sp-copy{border:1px solid #cbd5e1;background:#f8fafc;border-radius:6px;padding:2px 8px;',
    '  font-size:11px;cursor:pointer;color:#334155;}',
    '.sp-copy:hover{background:#eef2ff;border-color:#a5b4fc;}',
    '.sp-copied{background:#16a34a!important;color:#fff!important;border-color:#16a34a!important;}',
    '.sp-value{display:block;background:#f1f5f9;border-radius:6px;padding:6px 8px;',
    '  font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:12px;',
    '  word-break:break-all;color:#0f172a;}',
    '.sp-code{margin:0;background:#0f172a;color:#e2e8f0;border-radius:6px;padding:8px 10px;',
    '  font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:11.5px;',
    '  white-space:pre-wrap;word-break:break-word;overflow-x:auto;}',
    '.sp-attrs{margin:4px 0 10px;}',
    '.sp-attrs summary{cursor:pointer;color:#64748b;font-size:12px;}',
    '.sp-attrs table{width:100%;border-collapse:collapse;margin-top:6px;font-size:12px;}',
    '.sp-attrs td{border-top:1px solid #e2e8f0;padding:3px 4px;vertical-align:top;word-break:break-all;}',
    '.sp-attr-key{color:#2563eb;font-family:ui-monospace,Menlo,Consolas,monospace;width:35%;}',
    '.sp-learn{display:inline-block;margin-top:4px;color:#2563eb;text-decoration:none;font-size:12px;}',
    '.sp-learn:hover{text-decoration:underline;}'
  ].join('\n');
})();
