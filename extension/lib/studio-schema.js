/*
 * EXOBOX Universal Scraper Studio — configuration schema and serialization.
 *
 * Produces configurations that catalog_scraper/plugins.py already consumes:
 * a declarative EXOBOX plugin spec (detail/listing/downloads CSS rules).
 * XPath fallbacks and picker metadata are additive keys ignored by older code.
 */
(function (factory) {
  'use strict';
  var api = factory();
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  }
  var root = typeof globalThis !== 'undefined' ? globalThis : (typeof self !== 'undefined' ? self : (typeof window !== 'undefined' ? window : this));
  root.ExoStudioSchema = api;
})(function () {
  'use strict';

  var SCHEMA_VERSION = 1;
  var SITE_KEY_RE = /^[a-z][a-z0-9_]{1,30}$/;
  var MAX_SELECTOR_LENGTH = 1000;

  // Semantic fields the picker can assign. detailKey maps to the existing
  // EXOBOX declarative plugin field names. Custom fields are also allowed.
  var FIELDS = [
    { name: 'title', label: 'عنوان (فارسی)', detailKey: 'title_fa', kind: 'title', attr: 'text', multiple: false },
    { name: 'original_title', label: 'عنوان اصلی', detailKey: 'title_en', kind: 'title', attr: 'text', multiple: false },
    { name: 'release_year', label: 'سال انتشار', detailKey: 'year', kind: 'year', attr: 'text', multiple: false, regex: '((?:18|19|20)\\d{2})' },
    { name: 'poster', label: 'پوستر', detailKey: 'poster', kind: 'image', attr: 'src', multiple: false },
    { name: 'backdrop', label: 'بنر / تصویر پس‌زمینه', detailKey: 'banner', kind: 'image', attr: 'content', multiple: false },
    { name: 'synopsis', label: 'خلاصه داستان', detailKey: 'synopsis', kind: 'synopsis', attr: 'text', multiple: false },
    { name: 'rating', label: 'امتیاز IMDb', detailKey: 'imdb_rating', kind: 'rating', attr: 'text', multiple: false, regex: '(\\d+(?:\\.\\d+)?)' },
    { name: 'imdb_id', label: 'شناسه IMDb', detailKey: 'imdb_id', kind: 'imdb_id', attr: 'text', multiple: false, regex: '(tt\\d{7,10})' },
    { name: 'tmdb_id', label: 'شناسه TMDB', detailKey: 'tmdb_id', kind: 'tmdb_id', attr: 'text', multiple: false, regex: '(\\d+)' },
    { name: 'genres', label: 'ژانرها', detailKey: 'genres', kind: 'list', attr: 'text', multiple: true },
    { name: 'countries', label: 'کشورها', detailKey: 'countries', kind: 'list', attr: 'text', multiple: true },
    { name: 'languages', label: 'زبان‌ها', detailKey: 'languages', kind: 'list', attr: 'text', multiple: true },
    { name: 'runtime', label: 'مدت زمان', detailKey: 'runtime_min', kind: 'runtime', attr: 'text', multiple: false, regex: '(\\d+)' },
    { name: 'director', label: 'کارگردان', detailKey: 'directors', kind: 'list', attr: 'text', multiple: true },
    { name: 'cast', label: 'بازیگران', detailKey: 'cast', kind: 'list', attr: 'text', multiple: true },
    { name: 'trailer', label: 'تریلر', detailKey: 'trailers', kind: 'trailer', attr: 'src', multiple: true },
    { name: 'download_links', label: 'لینک‌های دانلود', detailKey: 'downloads', kind: 'download', attr: 'href', multiple: true },
    { name: 'pagination', label: 'صفحه‌بندی', detailKey: 'pagination', kind: 'link', attr: 'href', multiple: false },
    { name: 'next_page', label: 'صفحه بعد', detailKey: 'next_page', kind: 'link', attr: 'href', multiple: false }
  ];

  var FIELD_BY_NAME = {};
  FIELDS.forEach(function (item) { FIELD_BY_NAME[item.name] = item; });
  var DETAIL_KEYS = FIELDS.filter(function (f) { return f.kind !== 'link' && f.detailKey !== 'downloads'; }).map(function (f) { return f.detailKey; });
  var DEFAULT_REQUIRED = ['title_fa', 'year'];

  function clean(value) {
    return String(value == null ? '' : value).replace(/\s+/g, ' ').trim();
  }

  function defaultFieldFor(semanticName) {
    if (FIELD_BY_NAME[semanticName]) return FIELD_BY_NAME[semanticName];
    return null;
  }

  function customDetailKey(rawName) {
    var key = clean(rawName).toLowerCase().replace(/[^a-z0-9_]+/g, '_').replace(/^_+|_+$/g, '');
    if (!key) key = 'field';
    if (!/^[a-z]/.test(key)) key = 'x_' + key;
    return key.slice(0, 30);
  }

  function siteKeyFromUrl(url) {
    var host = '';
    try { host = new URL(url).hostname.toLowerCase(); } catch (e) { host = ''; }
    host = host.replace(/^www\./, '');
    var key = host.replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '');
    if (!key) key = 'site';
    if (!/^[a-z]/.test(key)) key = 'site_' + key;
    return ('site_' + key).slice(0, 31);
  }

  function matchesUrlPattern(pattern, url) {
    if (!pattern) return false;
    var trimmed = String(pattern).trim();
    if (!trimmed) return false;
    try {
      if (trimmed.charAt(0) === '/' && trimmed.lastIndexOf('/') > 0) {
        var end = trimmed.lastIndexOf('/');
        return new RegExp(trimmed.slice(1, end), trimmed.slice(end + 1) || 'i').test(url);
      }
      if (trimmed.indexOf('*') === -1) return url.toLowerCase().indexOf(trimmed.toLowerCase()) !== -1;
      var body = trimmed.split('*').map(function (part) {
        return part.replace(/[.+?^${}()|[\]\\]/g, '\\$&');
      }).join('.*');
      return new RegExp('^' + body + '$', 'i').test(url);
    } catch (e) {
      return false;
    }
  }

  /**
   * Convert one picked element into the draft field entry.
   * Picked: { sem, selector, xpath, attr, regex?, multiple? }
   */
  function normalizePicked(picked, siteUrl) {
    var sem = clean(picked.sem || picked.field || 'title');
    var def = defaultFieldFor(sem) || null;
    var selector = clean(picked.selector || '');
    var xpath = clean(picked.xpath || '');
    var attr = clean(picked.attr || (def && def.attr) || 'text');
    if (selector.length > MAX_SELECTOR_LENGTH) selector = selector.slice(0, MAX_SELECTOR_LENGTH);
    if (xpath.length > MAX_SELECTOR_LENGTH) xpath = xpath.slice(0, MAX_SELECTOR_LENGTH);
    return {
      field: sem,
      detailKey: def ? def.detailKey : customDetailKey(sem),
      kind: def ? def.kind : 'text',
      label: def ? def.label : sem,
      attr: attr,
      selector: selector,
      xpath: xpath,
      regex: picked.regex != null ? picked.regex : (def && def.regex) || '',
      multiple: picked.multiple != null ? Boolean(picked.multiple) : Boolean(def && def.multiple),
      meta: picked.meta || {},
      url: picked.url || siteUrl || '',
      at: picked.at || Date.now()
    };
  }

  function emptyDraft(site) {
    return {
      siteKey: clean(site.siteKey) || siteKeyFromUrl(site.url),
      siteName: clean(site.siteName || ''),
      baseUrl: clean(site.baseUrl || ''),
      urlPattern: clean(site.urlPattern || ''),
      itemPathRegex: clean(site.itemPathRegex || ''),
      listingPages: Array.isArray(site.listingPages) ? site.listingPages : [],
      fields: {},
      configVersion: 0,
      updatedAt: Date.now()
    };
  }

  function addFieldToDraft(draft, picked, siteUrl) {
    var next = JSON.parse(JSON.stringify(draft || emptyDraft({ url: siteUrl })));
    if (!next.fields) next.fields = {};
    var entry = normalizePicked(picked, siteUrl);
    if (!entry.selector) return next;
    var existing = next.fields[entry.field];
    if (existing) {
      var selectors = (existing.selectors || []).slice();
      if (selectors.indexOf(entry.selector) === -1) selectors.push(entry.selector);
      existing.selectors = selectors.slice(0, 10);
      var xpaths = (existing.xpaths || []).slice();
      if (entry.xpath && xpaths.indexOf(entry.xpath) === -1) xpaths.push(entry.xpath);
      existing.xpaths = xpaths.slice(0, 10);
      existing.meta = entry.meta || existing.meta;
      existing.updatedAt = entry.at;
    } else {
      next.fields[entry.field] = {
        field: entry.field,
        detailKey: entry.detailKey,
        kind: entry.kind,
        label: entry.label,
        attr: entry.attr,
        selectors: [entry.selector],
        xpaths: entry.xpath ? [entry.xpath] : [],
        regex: entry.regex,
        multiple: entry.multiple,
        meta: entry.meta,
        updatedAt: entry.at
      };
    }
    next.updatedAt = Date.now();
    return next;
  }

  function removeFieldFromDraft(draft, semanticField) {
    var next = JSON.parse(JSON.stringify(draft || {}));
    if (next.fields) delete next.fields[semanticField];
    next.updatedAt = Date.now();
    return next;
  }

  function selectorRule(field) {
    var rule = { selectors: (field.selectors || []).filter(Boolean) };
    if (rule.selectors.length === 0) return null;
    if (field.xpaths && field.xpaths.length) rule.xpath = field.xpaths.filter(Boolean);
    rule.attr = field.attr || 'text';
    if (field.regex) rule.regex = field.regex;
    if (field.multiple) rule.multiple = true;
    return rule;
  }

  function sanitizeRule(rule) {
    if (!rule) return null;
    var out = {};
    if (Array.isArray(rule.selectors)) out.selectors = rule.selectors.map(clean).filter(Boolean);
    else if (typeof rule.selector === 'string') out.selectors = [clean(rule.selector)].filter(Boolean);
    if (Array.isArray(rule.xpath)) out.xpath = rule.xpath.map(clean).filter(Boolean);
    else if (typeof rule.xpath === 'string' && rule.xpath) out.xpath = [clean(rule.xpath)];
    if (rule.attr) out.attr = clean(rule.attr);
    if (rule.regex) out.regex = String(rule.regex);
    if (rule.multiple) out.multiple = true;
    if (!out.selectors && !out.xpath) return null;
    return out;
  }

  /**
   * Build an EXOBOX declarative plugin spec from a studio draft.
   * The result can be written as <key>.json into the scraper plugin folder.
   */
  function buildConfig(draft) {
    var d = draft || {};
    var key = clean(d.siteKey);
    var config = {
      key: key,
      label: clean(d.siteName || key),
      base_url: clean(d.baseUrl).replace(/\/+$/, ''),
      aliases: [],
      requires_login: false,
      requires_iran_ip: false,
      listing_pages: Array.isArray(d.listingPages) ? d.listingPages.slice(0, 40) : [],
      item_path_regex: clean(d.itemPathRegex || '^/[^/]+/?$'),
      detail: {},
      listing: {},
      downloads: {},
      studio: {
        schemaVersion: SCHEMA_VERSION,
        urlPattern: clean(d.urlPattern || ''),
        configVersion: Number(d.configVersion || 0),
        updatedAt: Date.now(),
        requiredFields: DEFAULT_REQUIRED.slice(),
        fieldMeta: {},
        repairHistory: Array.isArray(d.repairHistory) ? d.repairHistory.slice(-30) : []
      }
    };

    var fields = d.fields || {};
    Object.keys(fields).forEach(function (semantic) {
      var field = fields[semantic];
      var rule = sanitizeRule(selectorRule(field));
      if (!rule) return;
      var detailKey = field.detailKey || (defaultFieldFor(semantic) || {}).detailKey || customDetailKey(semantic);
      if (detailKey === 'downloads') {
        config.downloads = { links: rule.selectors[0] || 'a[href]', link_attr: rule.attr || 'href' };
        if (rule.xpath) config.downloads.xpath = rule.xpath;
        config.studio.fieldMeta[detailKey] = Object.assign({ semantic: semantic }, field.meta || {});
        return;
      }
      if (detailKey === 'pagination' || detailKey === 'next_page') {
        var sel = rule.selectors[0];
        if (sel) config.listing[detailKey === 'next_page' ? 'next_page' : 'pagination'] = sel;
        config.studio.fieldMeta[detailKey] = Object.assign({ semantic: semantic }, field.meta || {});
        return;
      }
      var cleanRule = {};
      if (rule.selectors) cleanRule.selectors = rule.selectors;
      if (rule.xpath) cleanRule.xpath = rule.xpath;
      if (rule.attr && rule.attr !== 'text') cleanRule.attr = rule.attr;
      if (rule.regex) cleanRule.regex = rule.regex;
      if (rule.multiple) cleanRule.multiple = true;
      config.detail[detailKey] = cleanRule;
      config.studio.fieldMeta[detailKey] = Object.assign({ semantic: semantic }, field.meta || {});
    });

    return config;
  }

  function validateConfigShape(config) {
    var errors = [];
    if (!config || typeof config !== 'object') return { ok: false, errors: ['config must be an object'] };
    var key = clean(config.key);
    if (!SITE_KEY_RE.test(key)) errors.push('key must be 2-31 lowercase latin letters, digits or _ (start with a letter)');
    if (!/^https?:\/\//.test(clean(config.base_url))) errors.push('base_url must start with http:// or https://');
    var detail = config.detail && typeof config.detail === 'object' ? config.detail : {};
    var keys = Object.keys(detail);
    if (!keys.length) errors.push('detail must contain at least one field rule');
    var hasRule = function (k) {
      var r = detail[k];
      return Boolean(r && typeof r === 'object' && ((Array.isArray(r.selectors) && r.selectors.length) || (Array.isArray(r.xpath) && r.xpath.length)));
    };
    var hasTitle = hasRule('title_fa') || hasRule('title_en');
    if (!hasTitle) errors.push('a title selector (title_fa or title_en) is required');
    if (!hasRule('year')) errors.push('a release year rule with a selector or xpath is required');
    keys.forEach(function (k) {
      var rule = detail[k];
      if (!rule || typeof rule !== 'object') {
        errors.push(k + ' must be a rule object');
        return;
      }
      if (!hasRule(k)) errors.push(k + ' needs at least one non-empty selector or xpath');
      ['selectors', 'xpath'].forEach(function (prop) {
        var list = rule[prop];
        if (list == null) return;
        if (!Array.isArray(list)) {
          errors.push(k + '.' + prop + ' must be an array');
          return;
        }
        list.forEach(function (sel) {
          if (typeof sel !== 'string' || !sel.trim()) errors.push(k + '.' + prop + ' has an empty selector');
          else if (sel.length > MAX_SELECTOR_LENGTH) errors.push(k + '.' + prop + ' selector is too long');
          else if (/<\s*script/i.test(sel)) errors.push(k + '.' + prop + ' contains a script tag');
        });
      });
    });
    var serialized = '';
    try { serialized = JSON.stringify(config); } catch (e) { errors.push('config is not JSON serializable'); }
    if (serialized.length > 200000) errors.push('config is larger than 200 KB');
    return { ok: errors.length === 0, errors: errors };
  }

  return {
    SCHEMA_VERSION: SCHEMA_VERSION,
    SITE_KEY_RE: SITE_KEY_RE,
    FIELDS: FIELDS,
    FIELD_BY_NAME: FIELD_BY_NAME,
    DETAIL_KEYS: DETAIL_KEYS,
    DEFAULT_REQUIRED: DEFAULT_REQUIRED,
    defaultFieldFor: defaultFieldFor,
    customDetailKey: customDetailKey,
    siteKeyFromUrl: siteKeyFromUrl,
    matchesUrlPattern: matchesUrlPattern,
    normalizePicked: normalizePicked,
    emptyDraft: emptyDraft,
    addFieldToDraft: addFieldToDraft,
    removeFieldFromDraft: removeFieldFromDraft,
    buildConfig: buildConfig,
    validateConfigShape: validateConfigShape
  };
});
