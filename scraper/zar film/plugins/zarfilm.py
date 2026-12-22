"""Zarfilm HTML parser for catalog_scraper. Pure functions, no network or disk I/O."""
import json
import re
from urllib.parse import urljoin, urlsplit, unquote

from lxml import html as dom

BASE = "https://zarfilm.com"
VERSION = "1.0.0"
ITEM = r"^/(?:series/[^/?#]+|[^/?#]+-(?:18|19|20)[0-9]{2}(?:-\d+)?)/?$"
SKIP = r"^/(?:account|members?|actor|cast|dashboard|app|pricing|lists|play|playtvshow|wp-.*|genre|seriegenre|page|all-movie|series/page)(?:/|$)"
PLUGIN = {
    "key": "zarfilm", "label": "زرفیلم", "base_url": BASE,
    "aliases": ["www.zarfilm.com"], "requires_login": False, "requires_iran_ip": False,
    "listing_pages": ["/all-movie/", "/series/"], "pagination": "{path}page/{page}/",
    "sitemap_url": "/sitemap_index.xml", "item_path_regex": ITEM, "skip_path_regex": SKIP,
}
DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩يك", "01234567890123456789یک")
ISO = dict(pair.split("=") for pair in (
    "آمریکا=US|ایالات متحده آمریکا=US|ایالات متحده=US|انگلیس=GB|انگلستان=GB|بریتانیا=GB|ایران=IR|"
    "فرانسه=FR|آلمان=DE|ایتالیا=IT|اسپانیا=ES|روسیه=RU|ترکیه=TR|تایلند=TH|هند=IN|پاکستان=PK|"
    "کانادا=CA|ژاپن=JP|کره جنوبی=KR|چین=CN|هنگ کنگ=HK|تایوان=TW|نیوزیلند=NZ|استرالیا=AU|"
    "مکزیک=MX|دانمارک=DK|سوئد=SE|نروژ=NO|فنلاند=FI|ایرلند=IE|هلند=NL|آرژانتین=AR|برزیل=BR|"
    "لهستان=PL|بلژیک=BE|اتریش=AT|اوکراین=UA|سوئیس=CH|پرتغال=PT|اندونزی=ID|فیلیپین=PH|"
    "مالزی=MY|آفریقای جنوبی=ZA|ویتنام=VN|یونان=GR|مصر=EG|چک=CZ|کلمبیا=CO|سنگاپور=SG"
).split("|"))
LANG = dict(pair.split("=") for pair in (
    "english=انگلیسی|turkish=ترکی|thai=تایلندی|french=فرانسوی|german=آلمانی|italian=ایتالیایی|"
    "spanish=اسپانیایی|persian=فارسی|farsi=فارسی|japanese=ژاپنی|korean=کره‌ای|hindi=هندی|"
    "chinese=چینی|russian=روسی|arabic=عربی|portuguese=پرتغالی|mandarin=ماندارین"
).split("|"))


def clean(value):
    return " ".join(str(value or "").translate(DIGITS).replace("\u200e", "").split())


def text(node):
    if node is None:
        return ""
    return clean(" ".join(node.itertext()))


def pick(nodes):
    return next(iter(nodes), None)


def by_class(node, name):
    return pick(node.find_class(name)) if node is not None else None


def get(node, name):
    return text(by_class(node, name))


def attr(node, key):
    return node.get(key, "") if node is not None else ""


def unique(values):
    return list(dict.fromkeys(x for x in values if x))


def match(pattern, value):
    found = re.search(pattern, value or "", re.I)
    return found[1] if found else ""


def number(value):
    raw = match(r"(\d{1,12})", clean(value).replace(",", "").replace("٬", ""))
    return int(raw) if raw else None


def score(value):
    val = match(r"(\d+(?:\.\d+)?)", clean(value).replace("٫", "."))
    return float(val) if val and 0 <= float(val) <= 10 else None


def split(value):
    return unique(clean(part) for part in re.split(r"[,،|/؛;]", value or ""))


def items(value):
    return value if isinstance(value, list) else [value] if value else []


def names(value):
    return unique(clean(v.get("name") if isinstance(v, dict) else v)
                  for v in items(value) if isinstance(v, (str, dict)))


def page(html):
    if isinstance(html, bytes):
        html = html.decode("utf-8-sig", "replace")
    if not html.strip():
        raise ValueError("empty_html")
    doc = dom.document_fromstring(html, parser=dom.HTMLParser(no_network=True, remove_comments=True))
    for node in doc.xpath('//style|//noscript|//script[not(@type="application/ld+json")]'):
        node.drop_tree()
    return doc


def schema(doc):
    for node in doc.xpath('//script[@type="application/ld+json"]'):
        try:
            records = items(json.loads(node.text or ""))
        except (ValueError, RecursionError):
            continue
        for record in records:
            if not isinstance(record, dict):
                continue
            for data in [record, *items(record.get("@graph"))]:
                if isinstance(data, dict) and any(t in ("Movie", "TVSeries", "TVMiniSeries")
                                                  for t in items(data.get("@type"))):
                    return data
    return {}


def absolute(raw, base=BASE + "/"):
    """Never turn a browser's *_files directory into a fictitious website URL."""
    if not raw or "_files/" in unquote(raw) or "\\" in raw or raw.startswith(("#", "?")):
        return ""
    try:
        u = urlsplit(urljoin(base, raw.strip()))
        if u.scheme != "https" or not u.hostname or u.username or u.password or u.port not in (443, None):
            return ""
        if any(c.isspace() for c in u.netloc) or re.search(r"(?i)(?:token|signature|nonce|auth|key|expires|sig|session)=", u.query):
            return ""
        return u._replace(fragment="").geturl()
    except ValueError:
        return ""


def site_url(raw, base=BASE + "/"):
    val = absolute(raw, base)
    u = urlsplit(val)
    if u.hostname not in ("zarfilm.com", "www.zarfilm.com") or u.query:
        return ""
    return BASE + u.path


def title_url(raw, base=BASE + "/", trusted_movie=False):
    val = site_url(raw, base)
    path = urlsplit(val).path
    decoded = unquote(path)
    if not val or re.search(SKIP, decoded, re.I) or "\\" in decoded or ".." in decoded:
        return ""
    if not re.fullmatch(ITEM, decoded) and not (trusted_movie and re.fullmatch(r"/[\w-]+/?", decoded)
                                               and decoded.strip("/") not in {"series", "term", "faq", "contactus", "dmca", "about", "search"}):
        return ""
    return val.rstrip("/") + "/"


def image_url(img, url):
    candidates = []
    for field in ("data-srcset", "srcset"):
        for part in attr(img, field).split(","):
            bits = part.strip().split()
            if bits:
                src = absolute(bits[0], url)
                if src:
                    candidates.append((number(bits[-1]) if len(bits) > 1 else 1, src))
    if candidates:
        return max(candidates, key=lambda x: x[0] or 1)[1]
    return next((v for a in ("data-src", "data-lazy-src", "src") if (v := absolute(attr(img, a), url))), "")


def cards(doc, url):
    for card in doc.find_class("zf-media-card"):
        link = title_url(attr(by_class(card, "zf-card-link"), "href"), url, "zf-card-movie" in card.classes)
        if not link:
            continue
        title = get(card, "zf-card-title")
        genre = by_class(card, "zf-card-genre-chips")
        story = by_class(card, "zf-card-story-panel")
        img = by_class(card, "zf-card-image")
        landscape = "zf-card-landscape" in card.classes
        flags = [attr(t, "title") for t in card.find_class("zf-card-feature")]
        summary = text(story.find(".//p")) if story is not None else ""
        if "خلاصهٔ داستان ثبت نشده" in summary:
            summary = ""
        yield {
            "site": PLUGIN["key"], "url": link, "title_en": title,
            "type": "series" if "/series/" in link else "movie",
            "year": number(get(card, "zf-card-year")), "imdb_rating": score(get(card, "zf-card-rating")),
            "genres_fa": unique(text(t) for t in genre) if genre is not None else [],
            "synopsis_short": summary[:500],
            "features": unique(flags), "installment": get(card, "zf-card-installment"),
            "banner_url" if landscape else "poster_url": image_url(img, url),
        }, img, "banner" if landscape else "poster"


def parse_listing(html, page_url, item_regex=None):
    rx = re.compile(item_regex or ITEM)
    return unique(r["url"] for r, _, _ in cards(page(html), page_url)
                  if rx.search(urlsplit(r["url"]).path))


def parse_next_page(html, page_url):
    # The published robots policy excludes both paginated archives. Use the sitemap.
    return None


def trailer_kind(url):
    host = urlsplit(url).hostname or ""
    if host in {"youtube.com", "www.youtube.com", "youtu.be", "m.youtube.com"}:
        return "youtube"
    if host in {"aparat.com", "www.aparat.com"}:
        return "aparat"
    return "direct" if urlsplit(url).path.lower().endswith(".mp4") else "embed"


def trailers(hero, data, url):
    sources = []
    if hero is not None:
        for a in hero.xpath(".//a[@href]"):
            href = a.get("href")
            if re.fullmatch(r"/play/\d+/trailer/?", urlsplit(site_url(href, url)).path):
                sources.append(href)
            elif "trailer_btn" in a.classes or a.get("aria-label", "").lower() == "trailer":
                safe = absolute(href, url)
                if trailer_kind(safe) in ("youtube", "aparat") or (
                        trailer_kind(safe) == "direct" and "trailer" in urlsplit(safe).path.lower()):
                    sources.append(href)
    for clip in items(data.get("trailer")):
        if isinstance(clip, dict):
            sources.extend([clip.get("contentUrl"), clip.get("embedUrl"), clip.get("url")])
        elif isinstance(clip, str):
            sources.append(clip)
    result = []
    for link in unique(absolute(s, url) for s in sources if isinstance(s, str)):
        if re.fullmatch(r"/(?:play|playtvshow)/\d+/?", urlsplit(link).path):
            continue
        result.append({"url": link, "kind": trailer_kind(link)})
    return result


def detail_images(doc):
    hero = by_class(doc, "main_single")
    if hero is None:
        return {}
    cover = by_class(hero, "cover_holder")
    return {"poster": [by_class(hero, "mobilebg"), cover.find(".//img") if cover is not None else None],
            "banner": [by_class(hero, "desktopbg")]}


def runtime(raw):
    value = clean(raw)
    if res := re.fullmatch(r"PT(?:(\d+)H)?(?:(\d+)M)?(?:\d+S)?", value, re.I):
        return int(res[1] or 0) * 60 + int(res[2] or 0) or None
    if res := re.search(r"(\d+)\s*(?:ساعت|h|:)\s*(?:و\s*)?(\d+)?", value):
        return int(res[1]) * 60 + int(res[2] or 0)
    return number(value)


def read_fields(doc, hero):
    info = doc.get_element_by_id("moree_details", None)
    box = doc.get_element_by_id("dlbox", None)
    fields = {}
    for t in (info if info is not None else doc).find_class("item_more_de"):
        label = get(t, "right_side").strip(" :：")
        if label:
            fields[label] = get(t, "left_side").strip(" :：")
    for t in hero.find_class("stars"):
        label = get(t, "label").strip(" :：")
        if label:
            fields[label] = "، ".join(unique(text(x) for x in t.xpath(".//a"))) or get(t, "list")
    return fields, info, box


def episode_info(doc, data, hero, url):
    update = get(hero, "value_text") or get(hero, "updates_line")
    series = ("/series/" in url or any(t in ("TVSeries", "TVMiniSeries") for t in items(data.get("@type")))
              or bool(doc.find_class("row_season_n_dl")) or bool(re.search(r"فصل\s*\d+", update)))
    season = number(match(r"فصل\s*(\d+)", update))
    episode = number(match(r"قسمت\s*(\d+)", update))
    seasons = {}
    for group in doc.find_class("row_season_n_dl"):
        idx = number(get(group, "season_name"))
        if idx:
            counts = [number(text(x)) for x in group.find_class("count_item_meta")]
            seasons[idx] = max((x for x in counts if x), default=None)
    if series and not season and seasons:
        season = max(seasons)
    return series, season, episode, seasons, update


def language_flags(doc, hero, fields, update, dl):
    feature = " ".join(t.get("title", "") for t in hero.find_class("zf-card-feature"))
    labels = " ".join(text(t) for t in doc.find_class("label_row_q_n") + doc.find_class("label_dl_row"))
    evidence = clean(feature + " " + labels + " " + update)
    positive = re.sub(r"(?:بدون\s+(?:دوبله|زیرنویس)(?:\s+فارسی)?|(?:دوبله|زیرنویس)(?:\s+فارسی)?\s+ندارد)", "", evidence)
    dub = "دوبله" in positive or fields.get("دوبله") == "دارد"
    has_sub = "زیرنویس" in positive or fields.get("زیرنویس") == "دارد"
    soft = has_sub and bool(re.search(r"\bsoft(?:sub)?\b", dl, re.I))
    hard = has_sub and (bool(re.search(r"\bhard(?:sub)?\b", dl, re.I))
                        or (not soft and bool(re.search(r"زیرنویس(?: فارسی)? چسبیده", dl))))
    return feature, evidence, dub, has_sub, soft, hard


def artwork(doc, data, url):
    images = detail_images(doc)
    picture = pick(items(data.get("image")))
    if isinstance(picture, dict):
        picture = picture.get("url")
    poster = (absolute(picture, url) if isinstance(picture, str) else "") or absolute(
        pick(doc.xpath('//meta[@property="og:image"]/@content')), url)
    poster = poster or next((p for t in images.get("poster", []) if (p := image_url(t, url))), "")
    banner = image_url(pick(images.get("banner", [])), url)
    if banner == poster:
        banner = ""
    return poster, banner


def parse_detail(html: str, url: str, base_url: str = BASE) -> dict:
    doc = page(html)
    data = schema(doc)
    hero = by_class(doc, "main_single")
    if hero is None and not data:
        raise ValueError("not_a_title_page")
    if hero is None:
        hero = dom.fromstring("<div></div>")
    canonical = pick(doc.xpath('//link[@rel="canonical"]/@href'))
    url = title_url(canonical, url, True) or title_url(url, base_url, True)
    if not url:
        raise ValueError("invalid_title_url")
    fields, info, box = read_fields(doc, hero)

    def field(*keys):
        return next((fields[k] for k in keys if fields.get(k)), "")

    heading = get(hero, "inner_title_single") or text(hero.find(".//h1"))
    en = clean(data.get("name")) or re.sub(r"^(?:دانلود\s+)?(?:(?:سریال|انیمیشن|انیمه|فیلم|مستند)\s+)+", "", heading)
    fa = get(hero, "fa_second_title")
    year = number(field("سال تولید", "سال ساخت", "سال انتشار")) or number(match(r"((?:18|19|20)\d{2})/?$", url))
    if not year:
        year = number(match(r"\s((?:18|19|20)\d{2})$", heading))
    if year and not 1880 <= year <= 2100:
        year = None
    if year:
        en = re.sub(rf"\s+\(?{year}\)?$", "", en)
    if not fa and re.search(r"[\u0621-\u06ff]", en) and not re.search("[a-zA-Z]", en):
        fa, en = en, ""
    if not (fa or en):
        raise ValueError("no_title")
    series, season, episode, seasons, update = episode_info(doc, data, hero, url)
    genres_node = by_class(hero, "genres_links")
    tags = genres_node.xpath(".//a") if genres_node is not None else []
    genres = unique(text(t) for t in tags) or names(data.get("genre"))
    genre_slugs = unique(unquote(urlsplit(t.get("href", "")).path.rstrip("/").split("/")[-1]) for t in tags)
    documentary = "مستند" in genres or "دانلود مستند" in heading
    anime = "انیمه" in genres or "دانلود انیمه" in heading
    animation = anime or "انیمیشن" in genres or "دانلود انیمیشن" in heading
    countries = split(field("کشور", "محصول", "کشور سازنده")) or names(data.get("countryOfOrigin"))
    languages = split(field("زبان", "زبان اصلی")) or names(data.get("inLanguage"))
    directors = split(field("کارگردان", "کارگردانان")) or names(data.get("director"))
    cast = names(data.get("actor")) or split(field("ستارگان", "بازیگران"))
    writers = split(field("نویسنده", "نویسندگان")) or names(data.get("author"))
    studios = split(field("استودیو", "شرکت تولید")) or names(data.get("productionCompany"))
    imdb = by_class(hero, "zf-imdb-score")
    refs = " ".join(hero.xpath(".//a/@href") + [t for t in items(data.get("sameAs")) if isinstance(t, str)])
    imdb_id = match(r"imdb\.com/title/(tt\d{5,12})", refs)
    tmdb_id = match(r"themoviedb\.org/(?:tv|movie)/(\d+)", refs)
    synopsis = get(hero, "plot") or clean(data.get("description"))
    age = field("رده سنی", "رده بندی سنی") or clean(data.get("contentRating"))
    status = field("وضعیت", "وضعیت پخش")
    state = ("airing" if "در حال پخش" in status else
             "upcoming" if re.search(r"به.زودی|به زودی|بزودی", status + " " + update) else
             "completed" if not series or re.search(r"پایان سریال|پایان یافته|اتمام سریال", status) else None)
    dl = text(box)
    feature, evidence, dub, has_sub, soft, hard = language_flags(doc, hero, fields, update, dl)
    poster, banner = artwork(doc, data, url)
    clips = trailers(hero, data, url)
    warnings = [f"missing_{k}" for k, v in (("poster_url", poster), ("banner_url", banner),
                ("trailer", clips), ("year", year), ("imdb_id", imdb_id)) if not v]
    if "پایان فصل" in status:
        warnings.append("season_end_series_status_unknown")
    if soft:
        warnings.append("soft_subtitle_not_a_separate_file")
    details = {
        "site": PLUGIN["key"], "parser_version": VERSION, "url": url,
        "slug": url.rstrip("/").split("/")[-1], "type": "series" if series else "movie",
        "title_fa": fa, "title_en": en, "year": year, "aka": names(data.get("alternateName")),
        "is_animation": int(animation), "animation_kind": "anime" if anime else "cartoon" if animation else None,
        "is_documentary": int(documentary), "countries": [{"fa": c, "iso": ISO.get(c, "")} for c in countries],
        "languages": unique(LANG.get(l.lower(), l) for l in languages), "genres_fa": genres,
        "genres_slug": genre_slugs, "imdb_id": imdb_id or None, "tmdb_id": tmdb_id or None,
        "imdb_rating": score(get(imdb, "zf-score-number") or text(imdb)),
        "runtime_min": runtime(field("مدت زمان", "مدت", "زمان") or data.get("duration")),
        "age_badge_site": age, "mpaa_rating": age if age in {"PG-13", "PG", "G", "R", "NC-17"} else "",
        "synopsis_full": synopsis, "synopsis_short": synopsis[:500], "directors": directors,
        "writers": writers, "studios": studios, "status": state,
        "latest_season": season if series else None, "latest_episode": episode if series else None,
        "has_dub": int(dub), "has_sub": int(has_sub), "has_hardsub": int(hard),
        "dual_audio": int(bool(re.search(r"دو[ ‌]?زبانه|dual audio", dl, re.I))),
        "uncut": int(bool(re.search(r"بدون (?:حذف|سانسور)", evidence + " " + dl))),
        "has_1080": int(bool(re.search(r"\b1080\s*p\b", dl, re.I))),
        "audio_langs": (["fa-dub"] if dub else []) + (["fa-sub"] if has_sub else []),
        "subtitle_langs": ["fa"] if has_sub else [],
        "like_pct": number(text(doc.get_element_by_id("post_percent_like", None))),
        "votes": number(text(doc.get_element_by_id("post_like_total", None))),
        "release_dates": {}, "site_published_at": clean(data.get("datePublished")),
        "site_updated_note": update, "poster_url": poster, "banner_url": banner,
        "trailers": clips, "subtitles": [], "versions": [],
        "cast": [{"name_en": name, "billing_order": idx} for idx, name in enumerate(cast, 1)],
        "warnings": warnings,
    }
    meta = {key: details[key] for key in ("title_fa", "title_en", "year", "countries", "languages",
            "directors", "writers", "studios", "cast", "aka", "imdb_rating", "runtime_min", "release_dates")}
    meta.update({"genres": genres, "synopsis": synopsis, "update_note": update,
                 "details": fields, "imdb_votes": number(get(by_class(hero, "imdb"), "votes")),
                 "network": field("شبکه"), "status_raw": status, "season_counts": seasons,
                 "soft_subtitle": soft, "features": clean(feature), "creators": names(data.get("creator")),
                 "qualities": unique(re.findall(r"\b(\d{3,4}p)\b", dl.lower()))})
    details["meta_json"] = {"fields": meta, "info_text": text(info)[:4000],
                            "page_text": clean(text(hero) + " " + text(info))[:8000]}
    return details
