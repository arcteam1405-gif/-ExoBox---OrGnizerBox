/*
 * selector-picker — popup.
 *
 * The popup does two things:
 *   1. starts picking on the active tab (then closes so the page is clickable), and
 *   2. shows the most recent pick, restored from chrome.storage, with copy buttons.
 *
 * The live results panel is drawn in-page by the content script, because the
 * popup closes the moment the user clicks the page to pick an element.
 */
(function () {
  'use strict';

  var PICKER_FILES = ['src/selector.js', 'content/content.js'];
  var currentSnippet = 'beautifulsoup';
  var lastResult = null;

  document.addEventListener('DOMContentLoaded', function () {
    document.getElementById('start').addEventListener('click', onStart);

    document.querySelectorAll('.copy').forEach(function (btn) {
      btn.addEventListener('click', function () {
        var key = btn.getAttribute('data-copy');
        copyText(valueFor(key)).then(function (ok) {
          flash(btn, ok);
        });
      });
    });

    document.querySelectorAll('.tab').forEach(function (tab) {
      tab.addEventListener('click', function () {
        currentSnippet = tab.getAttribute('data-snippet');
        document.querySelectorAll('.tab').forEach(function (t) { t.classList.remove('active'); });
        tab.classList.add('active');
        renderSnippet();
      });
    });

    restoreLastPick();
  });

  async function onStart() {
    var tab = await activeTab();
    if (!tab) {
      return;
    }
    try {
      await chrome.scripting.executeScript({ target: { tabId: tab.id }, files: PICKER_FILES });
      await chrome.tabs.sendMessage(tab.id, { type: 'SP_START' });
      window.close(); // let the user interact with the page
    } catch (e) {
      // Restricted pages (chrome://, the Web Store, PDF viewer) can't be scripted.
      showError('Can’t pick on this page. Try a normal website tab.');
    }
  }

  async function activeTab() {
    var tabs = await chrome.tabs.query({ active: true, currentWindow: true });
    return tabs && tabs[0];
  }

  function restoreLastPick() {
    if (!chrome.storage || !chrome.storage.local) {
      return;
    }
    chrome.storage.local.get('lastPick', function (data) {
      if (data && data.lastPick && data.lastPick.result) {
        lastResult = data.lastPick.result;
        renderLast();
      }
    });
  }

  function renderLast() {
    if (!lastResult) {
      return;
    }
    document.getElementById('empty').classList.add('hidden');
    document.getElementById('last').classList.remove('hidden');

    var info = lastResult.info || {};
    document.getElementById('last-tag').textContent = '<' + (info.tag || '') + '>';
    document.getElementById('v-css').textContent = lastResult.css || '';
    document.getElementById('v-xpath').textContent = lastResult.xpath || '';
    renderSnippet();
  }

  function renderSnippet() {
    if (!lastResult) {
      return;
    }
    var snippets = lastResult.snippets || {};
    document.getElementById('v-snippet').textContent = snippets[currentSnippet] || '';
  }

  function valueFor(key) {
    if (!lastResult) {
      return '';
    }
    if (key === 'snippet') {
      return (lastResult.snippets || {})[currentSnippet] || '';
    }
    return lastResult[key] || '';
  }

  function flash(btn, ok) {
    var original = btn.textContent;
    btn.textContent = ok ? 'Copied!' : 'Copy failed';
    btn.classList.add('copied');
    setTimeout(function () {
      btn.textContent = original;
      btn.classList.remove('copied');
    }, 1100);
  }

  function showError(msg) {
    var empty = document.getElementById('empty');
    empty.textContent = msg;
    empty.classList.remove('hidden');
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(
        function () { return true; },
        function () { return false; }
      );
    }
    return Promise.resolve(false);
  }
})();
