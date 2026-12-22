/*
 * selector-picker — background service worker.
 *
 * Keeps the extension lightweight: nothing runs on a page until the user asks
 * for it. Its only jobs are to honour the keyboard shortcut and to expose a
 * single `startPicking` helper the popup can reuse via messaging.
 */

// Files that make up the in-page picker, injected on demand. selector.js must
// come first so `window.SelectorPicker` exists before content.js runs.
const PICKER_FILES = ['src/selector.js', 'content/content.js'];

async function startPicking(tabId) {
  await chrome.scripting.executeScript({
    target: { tabId },
    files: PICKER_FILES
  });
  // content.js guards against double-injection, so it is safe to call again.
  try {
    await chrome.tabs.sendMessage(tabId, { type: 'SP_START' });
  } catch (e) {
    // The tab may not accept messages (e.g. a chrome:// page); ignore.
  }
}

// Keyboard shortcut (Alt+Shift+S by default) — start picking without opening
// the popup first.
if (chrome.commands && chrome.commands.onCommand) {
  chrome.commands.onCommand.addListener(async (command) => {
    if (command !== 'toggle-picker') {
      return;
    }
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab && tab.id != null) {
      await startPicking(tab.id);
    }
  });
}

// Let the popup delegate injection to the worker.
chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (message && message.type === 'SP_START_ON_TAB' && message.tabId != null) {
    startPicking(message.tabId).then(
      () => sendResponse({ ok: true }),
      (err) => sendResponse({ ok: false, error: String(err) })
    );
    return true; // keep the message channel open for the async response
  }
  return undefined;
});
