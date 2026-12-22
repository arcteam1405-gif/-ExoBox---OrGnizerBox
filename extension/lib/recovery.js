/*
 * EXOBOX Universal Scraper Studio — deterministic extraction validation and
 * adaptive selector recovery.
 *
 * Design notes (inspired by VectorTrace, implemented independently without
 * embeddings or ONNX): recovery uses structural DOM signals (tag, attributes,
 * ancestor context, selector path, depth, leaf shape, semantic labels) plus a
 * small text-shape signal. No model runs and no continuous background work is
 * done. A replacement is only proposed when confidence is HIGH and clearly
 * ahead of the runner-up; otherwise the caller must ask a human to choose.
 */
(function (factory) {
  'use strict';
  var api = factory();
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  }
  var root = typeof globalThis !== 'undefined' ? globalThis : (typeof self !== 'undefined' ? self : (typeof window !== 'undefined' ? window : this));
  root.ExoRecovery = api;
})(function () {
  'use strict';

  var NOISE_RE = /(^|[\s_-])(related|recommend|similar|suggest|advert|ads|comment|comments|sidebar|popular|trending|actor|actors|cast|casts|cast-list|cast-grid|crew|breadcrumb|pagination|menu|navbar|footer|share|social|price|basket|cart)([\s_-]|$)/i;
  var EXCLUDED_TAGS = { SCRIPT: 1, STYLE: 1, NOSCRIPT: 1, TEMPLATE: 1, SVG: 1, HEAD: 1, META: 1, LINK: 1, NAV: 1, HEADER: 1, FOOTER: 1, ASIDE: 1, FORM: 1, BUTTON: 1, SELECT: 1, INPUT: 1, TEXTAREA: 1 };
  var NAV_WORDS = /^(خانه|بلیط|جستجو|ورود|ثبت نام|دانلود|تماس با ما|درباره ما|next|previous|بعدی|قبلی|more|بیشتر)$/i;

  var HINTS = {
    title: /title|name|heading|movie|film|series|original|fa|en/i,
    year: /year|date|release|سال|تاریخ/i,
    image: /poster|cover|thumb|image|img|photo|banner|backdrop/i,
    rating: /imdb|rating|rate|score|امتیاز/i,
    synopsis: /story|synopsis|plot|desc|summary|خلاصه|داستان/i,
    trailer: /trailer|video|پیش.?نمایش|ویدئو/i,
    list: /genre|country|language|director|cast|actor|star|creat|ژانر|کشور|زبان|کارگردان|بازیگر/i,
    runtime: /runtime|duration|time|مدت/i,
    imdb_id: /imdb/i,
    tmdb_id: /tmdb/i,
    download: /download|لینک|دانلود/i,
    link: /next|pagination|page|بعدی|صفحه/i,
    text: /info|meta|detail/i
  };

  var WEIGHTS = {
    tag: 0.18,
    attrs: 0.18,
    ancestor: 0.18,
    selectorSim: 0.10,
    depth: 0.04,
    leaf: 0.04,
    semantic: 0.16,
    textShape: 0.12
  };

  function clean(v) {
    return String(v == null ? '' : v).replace(/\s+/g, ' ').trim();
  }

  function kindOf(fieldKey) {
    var map = {
      title_fa: 'title', title_en: 'title', year: 'year', poster: 'image', banner: 'image',
      imdb_rating: 'rating', imdb_id: 'imdb_id', tmdb_id: 'tmdb_id', synopsis: 'synopsis',
      trailers: 'trailer', genres: 'list', countries: 'list', languages: 'list',
      directors: 'list', cast: 'list', runtime_min: 'runtime', downloads: 'download',
      pagination: 'link', next_page: 'link'
    };
    return map[fieldKey] || 'text';
  }

  function tokensOf(sel) {
    var set = {};
    String(sel || '').split(/[\s>+~]+/).forEach(function (seg) {
      var t = seg.trim().toLowerCase();
      if (!t) return;
      set[t] = true;
      var parts = t.match(/[#.]?[a-zA-Z0-9_-]+|:[a-zA-Z0-9_-]+(?:\([^)]*\))?/g) || [];
      parts.forEach(function (p) { set[p] = true; });
    });
    return set;
  }

  function jaccard(a, b) {
    var ka = Object.keys(a || {});
    var kb = Object.keys(b || {});
    if (!ka.length && !kb.length) return 0.5;
    if (!ka.length || !kb.length) return 0.3;
    var inter = 0;
    ka.forEach(function (k) { if (b[k]) inter++; });
    var union = {};
    ka.concat(kb).forEach(function (k) { union[k] = true; });
    var total = Object.keys(union).length;
    return total ? inter / total : 0.5;
  }

  function tagMatch(stored, current) {
    if (!stored) return 0.5;
    var a = String(stored).toLowerCase();
    var b = String(current).toLowerCase();
    if (a === b) return 1;
    var groups = [['a', 'button', 'summary'], ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'], ['span', 'em', 'strong', 'b', 'i', 'small', 'label'], ['div', 'p', 'section', 'article', 'main', 'li', 'td', 'th']];
    for (var i = 0; i < groups.length; i++) {
      if (groups[i].indexOf(a) !== -1 && groups[i].indexOf(b) !== -1) return 0.7;
    }
    return 0;
  }

  function evaluateXPathNodes(doc, expr) {
    try {
      var view = doc.defaultView || (typeof window !== 'undefined' ? window : null);
      var XPR = (view && view.XPathResult) || (typeof XPathResult !== 'undefined' ? XPathResult : null);
      if (!doc.evaluate || !XPR) return [];
      var snapshot = doc.evaluate(expr, doc, null, XPR.ORDERED_NODE_SNAPSHOT_TYPE, null);
      var out = [];
      for (var i = 0; i < snapshot.snapshotLength; i++) out.push(snapshot.snapshotItem(i));
      return out;
    } catch (e) {
      return [];
    }
  }

  function resolveUrl(value, baseUrl) {
    if (!value) return '';
    var raw = String(value).trim();
    if (!raw || /^(javascript:|data:|mailto:|#)/i.test(raw)) return '';
    try { return new URL(raw, baseUrl || 'https://example.invalid/').toString(); } catch (e) { return raw; }
  }

  function applyRegex(value, pattern) {
    if (!pattern || !value) return value;
    try {
      var match = new RegExp(pattern, 'i').exec(value);
      if (!match) return '';
      return clean(match[1] != null ? match[1] : match[0]);
    } catch (e) {
      return value;
    }
  }

  function nodeValue(el, attr, baseUrl, kind) {
    if (!el) return '';
    var tag = (el.tagName || '').toUpperCase();
    var raw = '';
    if (!attr || attr === 'text') {
      raw = clean(el.textContent || '');
    } else if (attr === 'html') {
      raw = String(el.innerHTML || '').trim();
    } else {
      raw = el.getAttribute ? (el.getAttribute(attr) || '') : '';
      if (!raw && (kind === 'image' || kind === 'trailer')) {
        var altAttrs = kind === 'image'
          ? ['src', 'data-src', 'data-lazy-src', 'data-original', 'poster', 'content']
          : ['src', 'data-src', 'data-video', 'data-url', 'href'];
        for (var i = 0; i < altAttrs.length; i++) {
          raw = el.getAttribute ? (el.getAttribute(altAttrs[i]) || '') : '';
          if (raw) break;
        }
        if (!raw && tag === 'META' && el.getAttribute) raw = el.getAttribute('content') || '';
      }
      if (raw && /^(href|src|poster|content|data-src|data-url|data-video|data-lazy-src|data-original)$/i.test(attr)) {
        raw = resolveUrl(raw, baseUrl);
      } else {
        raw = clean(raw);
      }
    }
    return raw;
  }

  function xpathNodeValue(node, attr, baseUrl) {
    if (node == null) return '';
    if (typeof node === 'string' || typeof node === 'number') {
      var s = clean(node);
      if (attr && attr !== 'text' && /^https?:\/\//i.test(s)) return resolveUrl(s, baseUrl);
      return s;
    }
    if (node.nodeType === 2) return clean(node.nodeValue || '');
    if (node.nodeType === 1) return nodeValue(node, attr, baseUrl);
    return clean(node.textContent || '');
  }

  function extractRule(root, fieldKey, rule, baseUrl) {
    var kind = kindOf(fieldKey);
    var selectors = Array.isArray(rule.selectors) ? rule.selectors : (rule.selector ? [rule.selector] : []);
    var xpaths = Array.isArray(rule.xpath) ? rule.xpath : (rule.xpath ? [rule.xpath] : []);
    var attr = rule.attr || 'text';
    var multiple = Boolean(rule.multiple);
    var values = [];
    var matched = 0;
    var push = function (value) {
      value = applyRegex(clean(value), rule.regex);
      if (value) values.push(value);
    };
    for (var i = 0; i < selectors.length; i++) {
      var nodes;
      try { nodes = root.querySelectorAll(selectors[i]); } catch (e) { nodes = []; }
      if (nodes && nodes.length) {
        for (var j = 0; j < nodes.length; j++) {
          var node = nodes[j];
          // A selector that now matches a related/actor/navigation block is a
          // phantom swap, not a valid extraction. META tags are explicit.
          var tag = (node.tagName || '').toUpperCase();
          if (tag !== 'META' && isNoise(node, kind)) continue;
          matched += 1;
          push(nodeValue(node, attr, baseUrl, kind));
          if (!multiple && values.length) break;
        }
      }
      if (!multiple && values.length) break;
    }
    if (!values.length && xpaths.length && root.evaluate) {
      for (var x = 0; x < xpaths.length; x++) {
        var found = evaluateXPathNodes(root, xpaths[x]);
        if (found.length) {
          matched += found.length;
          for (var k = 0; k < found.length; k++) {
            push(xpathNodeValue(found[k], attr, baseUrl));
            if (!multiple && values.length) break;
          }
        }
        if (!multiple && values.length) break;
      }
    }
    if (multiple) values = values.filter(function (v, idx) { return values.indexOf(v) === idx; });
    var value = multiple ? values : (values[0] || '');
    var empty = multiple ? value.length === 0 : !value;
    return {
      status: matched === 0 ? 'MISSING' : (empty ? 'EMPTY' : 'OK'),
      value: value,
      raw: value,
      matched: matched
    };
  }

  function validateValue(fieldKey, value) {
    var kind = kindOf(fieldKey);
    var text = Array.isArray(value) ? value.join(' ') : String(value || '');
    if (!clean(text)) return { valid: false, reason: 'empty value' };
    if (kind === 'year') {
      var m = /\b(18|19|20)\d{2}\b/.exec(text);
      if (!m) return { valid: false, reason: 'not a release year' };
      var year = Number(m[0]);
      if (year < 1880 || year > 2100) return { valid: false, reason: 'year out of range' };
      return { valid: true, value: m[0] };
    }
    if (kind === 'rating') {
      var n = parseFloat(text.replace(',', '.'));
      if (!isFinite(n) || n < 0 || n > 10) return { valid: false, reason: 'rating outside 0..10' };
      return { valid: true };
    }
    if (kind === 'imdb_id') {
      if (!/^tt\d{7,10}$/i.test(clean(text))) return { valid: false, reason: 'not an IMDb id' };
      return { valid: true };
    }
    if (kind === 'tmdb_id') {
      if (!/^\d{1,10}$/.test(clean(text))) return { valid: false, reason: 'not a TMDB id' };
      return { valid: true };
    }
    if (kind === 'image' || kind === 'trailer' || kind === 'download' || kind === 'link') {
      var first = Array.isArray(value) ? value[0] : value;
      if (!/^https?:\/\//i.test(String(first || ''))) return { valid: false, reason: 'not an absolute http(s) URL' };
      return { valid: true };
    }
    if (fieldKey === 'title_fa' || fieldKey === 'title_en') {
      if (text.length < 2 || text.length > 200) return { valid: false, reason: 'title length out of range' };
    }
    return { valid: true };
  }

  function baseOf(config, fallback) {
    return clean((config && config.base_url) || fallback || 'https://example.invalid');
  }

  /**
   * Extract and validate every field of a declarative EXOBOX config against
   * a DOM document. Returns statuses, values, required-field status and errors.
   */
  function validateConfig(doc, config, options) {
    options = options || {};
    var baseUrl = baseOf(config, options.baseUrl);
    var detail = (config && config.detail) || {};
    var studio = (config && config.studio) || {};
    var required = Array.isArray(studio.requiredFields) && studio.requiredFields.length ? studio.requiredFields : ['title_fa', 'year'];
    var fields = {};
    var errors = [];
    var warnings = [];

    // A site may provide only an original title (title_en). In that case it is
    // the title required for validation, matching the Rust shape validator.
    function runRule(key, rule) {
      if (!rule) return;
      var result = extractRule(doc, key, rule, baseUrl);
      if (result.status === 'OK') {
        var check = validateValue(key, result.value);
        if (!check.valid) {
          result.status = 'INVALID';
          result.reason = check.reason;
        }
      } else {
        result.reason = result.status === 'MISSING' ? 'selector matched no element' : 'extracted value is empty';
      }
      fields[key] = result;
      if (result.status === 'INVALID') errors.push(key + ': ' + result.reason);
    }

    Object.keys(detail).forEach(function (key) { runRule(key, detail[key]); });
    var downloads = (config && config.downloads) || {};
    if (downloads.links) {
      runRule('downloads', {
        selectors: [downloads.links],
        xpath: downloads.xpath || [],
        attr: downloads.link_attr || 'href',
        multiple: true
      });
    }
    var listing = (config && config.listing) || {};
    ['pagination', 'next_page'].forEach(function (key) {
      if (listing[key]) runRule(key, { selectors: [listing[key]], attr: 'href', multiple: false });
    });

    if (!detail.title_fa && detail.title_en) {
      required = required.map(function (key) { return key === 'title_fa' ? 'title_en' : key; });
    }

    var missingRequired = [];
    required.forEach(function (key) {
      var f = fields[key];
      if (!f) {
        fields[key] = { status: 'MISSING', value: '', matched: 0, reason: 'field is not configured' };
        missingRequired.push(key);
      } else if (f.status !== 'OK') {
        missingRequired.push(key);
      }
    });

    // Duplicate non-empty text values across different fields indicate a wrong selector.
    var seen = {};
    Object.keys(fields).forEach(function (key) {
      var f = fields[key];
      if (f.status !== 'OK') return;
      var val = Array.isArray(f.value) ? f.value.join('|') : String(f.value);
      if (!val || val.length < 2) return;
      if (seen[val] && kindOf(seen[val]) !== 'list' && kindOf(key) !== 'list') {
        warnings.push('duplicate value shared by ' + seen[val] + ' and ' + key);
      } else {
        seen[val] = key;
      }
    });

    return {
      passed: missingRequired.length === 0 && errors.length === 0,
      checkedAt: Date.now(),
      url: options.url || '',
      requiredFields: required,
      missingRequired: missingRequired,
      errors: errors,
      warnings: warnings,
      fields: fields,
      samples: options.samples || 1
    };
  }

  function parseFixtureHtml(html, options) {
    options = options || {};
    if (typeof DOMParser !== 'undefined') {
      return new DOMParser().parseFromString(html, 'text/html');
    }
    if (options.documentFactory) return options.documentFactory(html);
    return null;
  }

  /**
   * Run validation against a list of HTML fixtures: [{url, html}].
   * Every fixture must pass for the config to be publishable.
   */
  function validateAgainstFixtures(fixtures, config, options) {
    options = options || {};
    var cases = [];
    var allPassed = fixtures.length > 0;
    fixtures.forEach(function (fixture) {
      var doc = fixture.doc || parseFixtureHtml(fixture.html, options);
      if (!doc) {
        cases.push({ url: fixture.url || '', passed: false, error: 'no DOM parser available', fields: {} });
        allPassed = false;
        return;
      }
      var result = validateConfig(doc, config, Object.assign({}, options, { url: fixture.url || '', baseUrl: fixture.url || undefined }));
      cases.push(result);
      if (!result.passed) allPassed = false;
    });
    return {
      passed: allPassed,
      checkedAt: Date.now(),
      samples: cases.length,
      requiredFields: (config && config.studio && config.studio.requiredFields) || ['title_fa', 'year'],
      cases: cases,
      errors: allPassed ? [] : cases.reduce(function (acc, c) {
        return acc.concat((c.missingRequired || []).map(function (k) { return (c.url || 'fixture') + ': missing ' + k; }), c.errors || []);
      }, [])
    };
  }

  function ancestorTokens(el) {
    var out = [];
    var node = el.parentElement;
    var depth = 0;
    while (node && node.nodeType === 1 && depth < 4) {
      var tag = (node.tagName || '').toLowerCase();
      if (tag === 'html') break;
      var cls = Array.prototype.slice.call(node.classList || []).filter(function (c) { return !/^(css|sc|jsx)-/i.test(c); }).slice(0, 2);
      var id = node.id && !/\d{4,}/.test(node.id) ? '#' + node.id : '';
      out.push(tag + (id || '') + (cls.length ? '.' + cls.join('.') : ''));
      node = node.parentElement;
      depth++;
    }
    return out;
  }

  function ancestorSet(tokens) {
    var set = {};
    (tokens || []).forEach(function (t) {
      String(t).toLowerCase().split(/[.#]/).filter(Boolean).forEach(function (part) { set[part] = true; });
    });
    return set;
  }

  function elementAttrs(el) {
    var out = {};
    if (!el || !el.attributes) return out;
    for (var i = 0; i < el.attributes.length; i++) {
      var a = el.attributes[i];
      if (/^(id|class|itemprop|role|name|title|alt|aria-label|data-[\w-]+)$/i.test(a.name)) {
        if (/^(id|class)$/i.test(a.name) && /\d{4,}/.test(a.value)) continue;
        if (a.value && a.value.length <= 80) out[a.name.toLowerCase()] = a.value;
      }
    }
    return out;
  }

  function attrTokens(el) {
    var attrs = elementAttrs(el);
    var tokens = {};
    Object.keys(attrs).forEach(function (name) {
      if (name === 'class') {
        attrs[name].split(/\s+/).forEach(function (c) { if (c && !/^(css|sc|jsx)-/i.test(c)) tokens[c.toLowerCase()] = true; });
      } else if (name === 'id') {
        tokens[attrs[name].toLowerCase()] = true;
      } else {
        tokens[name.toLowerCase() + '=' + attrs[name].toLowerCase()] = true;
        tokens[name.toLowerCase()] = true;
      }
    });
    return tokens;
  }

  function semanticScore(el, fieldKey, kind) {
    var hintSource = [
      el.className && typeof el.className === 'string' ? el.className : '',
      el.id || '',
      el.getAttribute ? (el.getAttribute('itemprop') || '') : '',
      el.getAttribute ? (el.getAttribute('itemtype') || '') : '',
      el.getAttribute ? (el.getAttribute('property') || '') : '',
      el.getAttribute ? (el.getAttribute('aria-label') || '') : '',
      el.getAttribute ? (el.getAttribute('name') || '') : ''
    ].join(' ');
    if (kind === 'title') {
      // Generic container classes such as "movie-page" must not count as title
      // evidence; require an explicit title/heading/name signal on the element
      // itself, or a title wrapper directly around it.
      if (/title|heading|headline|name|subject/i.test(hintSource)) return 1;
      if (el.getAttribute && /^(og:title|twitter:title)$/i.test(el.getAttribute('property') || '')) return 1;
      var wrap = el.parentElement;
      for (var w = 0; w < 2 && wrap; w++) {
        var wrapLabel = (typeof wrap.className === 'string' ? wrap.className : '') + ' ' + (wrap.id || '');
        if (/(^|[\s_-])(title|heading|headline|title-wrap|title-wrapper)([\s_-]|$)/i.test(wrapLabel)) return 0.8;
        wrap = wrap.parentElement;
      }
      return 0;
    }
    // Look one or two ancestors up: field wrappers often carry the semantic class.
    var parent = el.parentElement;
    for (var i = 0; i < 2 && parent; i++) {
      hintSource += ' ' + (typeof parent.className === 'string' ? parent.className : '') + ' ' + (parent.id || '');
      parent = parent.parentElement;
    }
    var re = HINTS[kind] || HINTS.text;
    return re.test(hintSource) ? 1 : 0;
  }

  function isNoise(el, kind) {
    var node = el;
    var depth = 0;
    while (node && node.nodeType === 1 && depth < 6) {
      if (EXCLUDED_TAGS[(node.tagName || '').toUpperCase()]) return true;
      if (node.getAttribute) {
        if (node.getAttribute('aria-hidden') === 'true') return true;
        if (/^(navigation|banner|contentinfo|complementary)$/i.test(node.getAttribute('role') || '')) return true;
      }
      var label = (typeof node.className === 'string' ? node.className : '') + ' ' + (node.id || '');
      if (NOISE_RE.test(label)) {
        // A cast list is legitimate only while looking for cast/director fields.
        if (!(kind === 'list' && /cast|actor|director|crew/i.test(label))) return true;
      }
      node = node.parentElement;
      depth++;
    }
    return false;
  }

  function candidateMeta(el, selector, xpath, attr, value) {
    var text = clean(typeof value === 'string' ? value : (Array.isArray(value) ? value.join(' ') : value));
    return {
      tag: (el.tagName || '').toLowerCase(),
      attrs: elementAttrs(el),
      classes: Array.prototype.slice.call(el.classList || []).slice(0, 6),
      ancestorContext: ancestorTokens(el),
      depth: (function (n) { var d = 0; while (n && n.parentElement && n.parentElement.nodeType === 1) { d++; n = n.parentElement; } return d; })(el),
      isLeaf: !(el.children && el.children.length),
      textLength: text.length,
      sampleText: text.slice(0, 160),
      attrName: attr || 'text',
      selector: selector || '',
      xpath: xpath || ''
    };
  }

  function imageUrlLooksValid(url) {
    if (!/^https?:\/\//i.test(url || '')) return false;
    if (/\/(icon|logo|avatar|spinner|placeholder|loading|sprite)[^/]*\.(svg|png|gif)(\?|$)/i.test(url)) return false;
    return true;
  }

  function candidateValue(el, spec, kind, fieldKey) {
    var base = spec._baseUrl || 'https://example.invalid';
    var attr = spec.attr || (kind === 'image' ? 'src' : (kind === 'trailer' ? 'src' : 'text'));
    var value = '';
    if (kind === 'image' && el.tagName && /^(IMG|SOURCE)$/i.test(el.tagName)) {
      var imgAttr = attr === 'text' ? 'src' : attr;
      value = nodeValue(el, imgAttr, base, kind);
      if (!value && el.getAttribute) value = nodeValue(el, 'src', base, kind);
    } else if (kind === 'trailer') {
      var src = nodeValue(el, attr === 'text' ? 'src' : attr, base, kind);
      if (!src && el.getAttribute) src = nodeValue(el, 'href', base, kind) || nodeValue(el, 'src', base, kind);
      value = src;
    } else {
      value = nodeValue(el, attr, base, kind);
    }
    return clean(value);
  }

  function candidateAccepted(kind, fieldKey, el, value, fieldSpec) {
    var text = clean(value);
    if (!text) return { ok: false, reason: 'empty' };
    if (kind === 'title') {
      if (text.length < 2 || text.length > 160) return { ok: false, reason: 'title length' };
      if (el.children && el.children.length > 2) return { ok: false, reason: 'container element is not a title' };
      if (el.querySelector && el.querySelector('.cast, [class*="actor" i], [class*="cast" i], .related, .recommend, .sidebar, nav, footer')) {
        return { ok: false, reason: 'container includes cast/related/navigation blocks' };
      }
      if (NAV_WORDS.test(text)) return { ok: false, reason: 'navigation text' };
      if (/^[\d\s$€,.:/-]+$/.test(text)) return { ok: false, reason: 'numeric/price text' };
      if (/^https?:\/\//i.test(text)) return { ok: false, reason: 'URL is not a title' };
      var tag = (el.tagName || '').toLowerCase();
      var semantic = semanticScore(el, fieldKey, kind);
      var structural = tagMatch((fieldSpec && fieldSpec.tag) || '', tag) >= 0.7 ||
        (fieldSpec.attrs && Object.keys(fieldSpec.attrs).length > 0 && jaccard(attrTokens(el), fieldSpec.attrs || {}) > 0.2);
      if (!semantic && !structural && tag !== 'h1' && tag !== 'h2' && tag !== 'h3') {
        return { ok: false, reason: 'no title evidence' };
      }
      return { ok: true };
    }
    if (kind === 'year') {
      var ym = /\b(18|19|20)\d{2}\b/.exec(text);
      if (!ym || text.length > 40) return { ok: false, reason: 'not a year' };
      return { ok: true, value: ym[0] };
    }
    if (kind === 'rating') {
      var rm = /^\s*(?:IMDb|امتیاز)?\s*[:：]?\s*(\d+(?:\.\d+)?)\s*(?:\/\s*10)?\s*$/i.exec(text);
      if (!rm) return { ok: false, reason: 'not a rating' };
      var num = parseFloat(rm[1]);
      if (num < 0 || num > 10) return { ok: false, reason: 'rating range' };
      return { ok: true, value: rm[1] };
    }
    if (kind === 'imdb_id') {
      var im = /(tt\d{7,10})/i.exec(text);
      if (!im) return { ok: false, reason: 'not an IMDb id' };
      return { ok: true, value: im[1] };
    }
    if (kind === 'tmdb_id') {
      var tm = /\b(\d{1,10})\b/.exec(text);
      if (!tm) return { ok: false, reason: 'not a TMDB id' };
      return { ok: true, value: tm[1] };
    }
    if (kind === 'image') {
      if (!imageUrlLooksValid(text)) return { ok: false, reason: 'not a usable image URL' };
      if (el.getAttribute && el.getAttribute('width') && Number(el.getAttribute('width')) < 40) return { ok: false, reason: 'tiny image' };
      return { ok: true };
    }
    if (kind === 'trailer') {
      if (!/^https?:\/\//i.test(text)) return { ok: false, reason: 'not a URL' };
      if (!/(\.(mp4|m3u8|webm|mov)(\?|#|$)|youtube\.com|youtu\.be|aparat|vimeo|trailer|embed|player)/i.test(text)) return { ok: false, reason: 'not a video URL' };
      return { ok: true };
    }
    if (kind === 'synopsis') {
      if (text.length < 40 || text.length > 2500) return { ok: false, reason: 'synopsis length' };
      return { ok: true };
    }
    if (kind === 'download' || kind === 'link') {
      if (!/^https?:\/\//i.test(text)) return { ok: false, reason: 'not a URL' };
      return { ok: true };
    }
    if (kind === 'runtime') {
      if (!/\d/.test(text) || text.length > 40) return { ok: false, reason: 'not a runtime' };
      return { ok: true, text: text };
    }
    if (text.length < 1 || text.length > 120) return { ok: false, reason: 'text length' };
    return { ok: true };
  }

  /**
   * Generate replacement candidates for one broken field. Deterministic only.
   * Returns ranked candidates (with CSS/XPath) and a proposal decision.
   */
  function generateReplacementCandidates(doc, fieldKey, fieldRule, fieldMeta, options) {
    options = options || {};
    var SP = options.selectorPicker || (typeof window !== 'undefined' ? window.SelectorPicker : null);
    if (!SP) throw new Error('selector engine is required');
    var kind = kindOf(fieldKey);
    var baseUrl = options.baseUrl || 'https://example.invalid';
    var stored = fieldMeta || {};
    var storedAttrs = {};
    if (stored.attrs && typeof stored.attrs === 'object') {
      Object.keys(stored.attrs).forEach(function (k) { storedAttrs[k.toLowerCase() + '=' + String(stored.attrs[k]).toLowerCase()] = true; });
    }
    if (Array.isArray(stored.classes)) {
      stored.classes.forEach(function (c) { if (c) storedAttrs[String(c).toLowerCase()] = true; });
    }
    var storedAnc = ancestorSet(stored.ancestorContext || []);
    var storedSelTokens = tokensOf(stored.selector || (fieldRule && fieldRule.selectors && fieldRule.selectors[0]) || '');
    var spec = {
      _baseUrl: baseUrl,
      attr: (fieldRule && fieldRule.attr) || stored.attrName || (kind === 'image' ? 'src' : (kind === 'trailer' ? 'src' : 'text')),
      regex: fieldRule && fieldRule.regex
    };
    if (fieldRule && fieldRule.selectors && fieldRule.selectors.length && !['text', 'href', 'src', 'content'].includes(spec.attr)) {
      // keep the recorded attr
    }
    var all;
    try { all = doc.querySelectorAll('body *'); } catch (e) { all = []; }
    var limit = Math.min(all.length, 5000);
    var rawCandidates = [];
    for (var i = 0; i < limit; i++) {
      var el = all[i];
      if (!el || el.nodeType !== 1) continue;
      if (isNoise(el, kind)) continue;
      var value = candidateValue(el, spec, kind, fieldKey);
      if (!value) continue;
      var accepted = candidateAccepted(kind, fieldKey, el, value, stored);
      if (!accepted.ok) continue;
      value = clean(accepted.value || value);
      var css = '';
      try { css = SP.getCssSelector(el) || ''; } catch (e) { css = ''; }
      if (!css) continue;
      var xpath = '';
      try { xpath = SP.getRelativeXPath(el) || ''; } catch (e) { xpath = ''; }
      var meta = candidateMeta(el, css, xpath, spec.attr, value);

      var tagScore = tagMatch(stored.tag || '', meta.tag);
      var attrScore = jaccard(storedAttrs, attrTokens(el));
      var ancScore = jaccard(storedAnc, ancestorSet(meta.ancestorContext));
      var selScore = Object.keys(storedSelTokens).length ? jaccard(storedSelTokens, tokensOf(css)) : 0.5;
      var depthDiff = typeof stored.depth === 'number' ? Math.abs(stored.depth - meta.depth) : 0;
      var depthScore = 1 / (1 + depthDiff * 0.15);
      var leafScore = stored.isLeaf === undefined ? 0.5 : (stored.isLeaf === meta.isLeaf ? 1 : 0.3);
      var semScore = semanticScore(el, fieldKey, kind);
      var textScore = 0.5;
      if (stored.textLength) {
        var ratio = Math.min(stored.textLength, meta.textLength) / Math.max(stored.textLength, meta.textLength);
        textScore = Math.pow(ratio, 0.5);
      }
      var score = WEIGHTS.tag * tagScore + WEIGHTS.attrs * attrScore + WEIGHTS.ancestor * ancScore +
        WEIGHTS.selectorSim * selScore + WEIGHTS.depth * depthScore + WEIGHTS.leaf * leafScore +
        WEIGHTS.semantic * semScore + WEIGHTS.textShape * textScore;

      // Structural gate: a match with no structural or semantic evidence is not
      // trustworthy, even if its text shape is coincidentally similar.
      var structuralEvidence = Math.max(tagScore === 1 ? 1 : 0, attrScore > 0.25 ? 1 : 0, ancScore > 0.25 ? 1 : 0, semScore);
      if (!structuralEvidence) score = Math.min(score, 0.35);
      // For titles, a candidate inside a link that points away from the page is weak.
      if (kind === 'title' && el.closest && el.closest('a[href]')) {
        var href = el.closest('a[href]').getAttribute('href') || '';
        if (href && !/^#/.test(href)) score -= 0.08;
      }
      rawCandidates.push({
        cssSelector: css,
        xpathSelector: xpath,
        value: value,
        attr: spec.attr,
        regex: spec.regex || '',
        score: Math.max(0, Math.min(1, score)),
        reasons: {
          tag: Number(tagScore.toFixed(2)),
          attrs: Number(attrScore.toFixed(2)),
          ancestor: Number(ancScore.toFixed(2)),
          selector: Number(selScore.toFixed(2)),
          semantic: semScore,
          textShape: Number(textScore.toFixed(2))
        },
        tagName: meta.tag,
        textSample: meta.sampleText,
        meta: meta
      });
    }

    // Deduplicate by selector; keep the strongest.
    var bySelector = {};
    rawCandidates.forEach(function (c) {
      var key = c.cssSelector;
      if (!bySelector[key] || c.score > bySelector[key].score) bySelector[key] = c;
    });
    var ranked = Object.keys(bySelector).map(function (k) { return bySelector[k]; })
      .sort(function (a, b) { return b.score - a.score; })
      .slice(0, 6)
      .map(function (c) {
        c.confidence = c.score >= 0.7 ? 'HIGH' : (c.score >= 0.5 ? 'MEDIUM' : 'LOW');
        return c;
      });

    var top = ranked[0] || null;
    var second = ranked[1] || null;
    var margin = top && second ? top.score - second.score : (top ? 1 : 0);
    var canAutoPropose = Boolean(top && top.confidence === 'HIGH' && margin >= 0.08);
    var proposal = top
      ? {
          field: fieldKey,
          oldSelector: (fieldRule && fieldRule.selectors && fieldRule.selectors[0]) || stored.selector || '',
          candidate: canAutoPropose ? top : null,
          recommended: canAutoPropose ? {
            cssSelector: top.cssSelector,
            xpathSelector: top.xpathSelector,
            value: top.value,
            score: Number(top.score.toFixed(3)),
            confidence: top.confidence
          } : null,
          requiresApproval: !canAutoPropose,
          reason: canAutoPropose ? 'high-confidence replacement' : (second && margin < 0.08 ? 'ambiguous: top candidates are too close (human approval required)' : 'low confidence: human approval required'),
          candidates: ranked.map(function (c) {
            return {
              cssSelector: c.cssSelector,
              xpathSelector: c.xpathSelector,
              value: c.value,
              score: Number(c.score.toFixed(3)),
              confidence: c.confidence,
              tagName: c.tagName,
              textSample: c.textSample,
              reasons: c.reasons,
              attr: c.attr,
              regex: c.regex || '',
              meta: c.meta
            };
          })
        }
      : { field: fieldKey, oldSelector: (fieldRule && fieldRule.selectors && fieldRule.selectors[0]) || '', candidate: null, recommended: null, requiresApproval: true, reason: 'no valid replacement candidate found', candidates: [] };
    return { field: fieldKey, candidates: ranked, proposal: proposal };
  }

  /**
   * Check a config on the current document and propose repairs for broken
   * fields. Proposals are never applied here; the caller/UI must approve.
   */
  function detectAndPropose(doc, config, options) {
    options = options || {};
    var validation = validateConfig(doc, config, options);
    var studio = (config && config.studio) || {};
    var fieldMeta = studio.fieldMeta || {};
    var detail = (config && config.detail) || {};
    var proposals = [];
    Object.keys(detail).forEach(function (key) {
      var status = validation.fields[key] && validation.fields[key].status;
      if (status === 'OK') return;
      var generated = generateReplacementCandidates(doc, key, detail[key], fieldMeta[key], options);
      if (generated.proposal) proposals.push(generated.proposal);
    });
    return {
      validation: validation,
      brokenFields: proposals.map(function (p) { return p.field; }),
      proposals: proposals,
      requiresApproval: proposals.some(function (p) { return p.requiresApproval; })
    };
  }

  function cloneConfig(config) {
    return JSON.parse(JSON.stringify(config));
  }

  /** Detect repeated sibling/list structure for the picker panel and tests. */
  function repeatedInfo(el) {
    var tag = el.tagName.toLowerCase();
    var classes = Array.prototype.slice.call(el.classList || []).slice(0, 2);
    var selector = tag + (classes.length ? '.' + classes.join('.') : '');
    var count = 0;
    try { count = el.ownerDocument.querySelectorAll(selector).length; } catch (e) { count = 0; }
    var parent = el.parentElement;
    var siblings = 0;
    var position = 0;
    if (parent) {
      for (var i = 0; i < parent.children.length; i++) {
        var child = parent.children[i];
        if (child.tagName === el.tagName) {
          siblings++;
          if (child === el) position = siblings;
        }
      }
    }
    var listParent = '';
    if (parent && parent.children && parent.children.length >= 2) {
      var parentClasses = typeof parent.className === 'string' ? parent.className.split(/\s+/).filter(Boolean).slice(0, 2) : [];
      listParent = parent.tagName.toLowerCase() + (parentClasses.length ? '.' + parentClasses.join('.') : '');
    }
    return { selector: selector, count: count, sameTagSiblings: siblings, position: position, listParent: listParent };
  }

  /**
   * Apply an explicitly chosen repair to a config copy. Always records the
   * repair in studio.repairHistory and marks humanApproval metadata.
   */
  function applyRepair(config, fieldKey, candidate, meta) {
    var next = cloneConfig(config);
    if (!next.detail || !next.detail[fieldKey]) throw new Error('unknown field: ' + fieldKey);
    var rule = next.detail[fieldKey];
    var oldSelector = (rule.selectors && rule.selectors[0]) || '';
    rule.selectors = [candidate.cssSelector];
    if (candidate.xpathSelector) rule.xpath = [candidate.xpathSelector];
    if (candidate.attr && candidate.attr !== 'text') rule.attr = candidate.attr;
    if (candidate.regex) rule.regex = candidate.regex;
    next.studio = next.studio || {};
    next.studio.fieldMeta = next.studio.fieldMeta || {};
    if (meta || candidate.meta) next.studio.fieldMeta[fieldKey] = Object.assign({}, next.studio.fieldMeta[fieldKey] || {}, meta || candidate.meta);
    next.studio.repairHistory = (next.studio.repairHistory || []).concat([{
      field: fieldKey,
      oldSelector: oldSelector,
      newSelector: candidate.cssSelector,
      score: candidate.score != null ? Number(Number(candidate.score).toFixed(3)) : null,
      confidence: candidate.confidence || 'HUMAN_APPROVED',
      at: Date.now(),
      approved: Boolean(candidate.humanApproved)
    }]).slice(-30);
    return next;
  }

  return {
    kindOf: kindOf,
    extractRule: extractRule,
    validateValue: validateValue,
    validateConfig: validateConfig,
    validateAgainstFixtures: validateAgainstFixtures,
    parseFixtureHtml: parseFixtureHtml,
    generateReplacementCandidates: generateReplacementCandidates,
    detectAndPropose: detectAndPropose,
    applyRepair: applyRepair,
    repeatedInfo: repeatedInfo,
    applyRegex: applyRegex,
    tokensOf: tokensOf
  };
});
