"""HTML parsing for Film2Media: listing pages and item details.

پارس صفحه‌ی لیست و صفحه‌ی جزئیات. انتخابگرها به‌صورت «حدسی + قابل
تنظیم» نوشته شده‌اند تا با تغییر قالب سایت هم کار کنند: اول
ساختارهای معنایی (og:meta، itemprop) و بعد کلاس‌های رایج.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from urllib.parse import urlparse

from bs4 import BeautifulSoup

from .utils import (
    clean_text,
    dedupe,
    normalize_digits,
    normalize_url,
    same_site,
    slugify,
)

# مسیرهایی که صفحه‌ی محتوا هستند (فیلم/سریال/انیمیشن)
# به‌نگر (behnegar.top) آدرس آیتم را به شکل «/<id>/<slug>/» می‌سازد.
_ITEM_PATH = re.compile(
    r"/(movies?|films?|series|serials?|animation|animations|documentary|"
    r"cartoon|korean|foreign|iranian|cinema)/[^?#]+/?$"
    r"|/\d+/[^/?#]+/?$",
    re.IGNORECASE,
)
# مسیرهایی که محتوا نیستند
_SKIP_PATH = re.compile(
    r"/(login|logout|register|profile|user|users|search|tag|tags|genre|genres|"
    r"category|categories|page|about|contact|dmca|terms|privacy|feed|rss|"
    r"download|cart|payment|subscribe|request)(/|$)",
    re.IGNORECASE,
)
_IMAGE_EXT = re.compile(r"\.(jpe?g|png|webp|gif)(\?|#|$)", re.IGNORECASE)
_VIDEO_EXT = re.compile(r"\.(mp4|mkv|webm|mov|flv|m4v)(\?|#|$)", re.IGNORECASE)
_HLS_EXT = re.compile(r"\.m3u8(\?|#|$)", re.IGNORECASE)
_YEAR = re.compile(r"\b(13\d{2}|14\d{2}|18\d{2}|19\d{2}|20\d{2})\b")
_IMDB = re.compile(r"(\d{1,2}(?:\.\d)?)\s*(?:/|از)\s*10")
_RATING = re.compile(r"(\d{1,2}(?:\.\d{1,2})?)")
_EMBED_HOSTS = (
    "youtube.com",
    "youtu.be",
    "aparat.com",
    "vimeo.com",
    "dailymotion.com",
    "player.",
    "stream.",
)
_SUBSCRIPTION_WORDS = (
    "فقط کاربران ویژه",
    "اشتراک ویژه",
    "خرید اشتراک",
    "کاربران vip",
    "ویژه‌ی کاربران",
    "نیاز به اشتراک",
    "subscription required",
    "premium only",
)
_LOGIN_WORDS = (
    "برای دانلود وارد شوید",
    "ورود به حساب",
    "ابتدا وارد شوید",
    "login required",
    "برای مشاهده وارد شوید",
)


def _soup(html: str) -> BeautifulSoup:
    for parser in ("lxml", "html.parser"):
        try:
            return BeautifulSoup(html, parser)
        except Exception:
            continue
    return BeautifulSoup(html, "html.parser")


def _meta(soup: BeautifulSoup, *names: str) -> str:
    for name in names:
        node = soup.find("meta", attrs={"property": name}) or soup.find(
            "meta", attrs={"name": name}
        )
        if node and node.get("content"):
            return clean_text(node["content"])
    return ""


@dataclass
class ItemLink:
    url: str
    title: str = ""
    page: int = 0


@dataclass
class Detail:
    """Parsed detail-page data (media not downloaded yet)."""

    url: str
    title: str = ""
    original_title: str = ""
    kind: str = "movie"
    year: int | None = None
    imdb_rating: float | None = None
    duration: str = ""
    quality: list[str] = field(default_factory=list)
    genres: list[str] = field(default_factory=list)
    directors: list[str] = field(default_factory=list)
    cast: list[str] = field(default_factory=list)
    countries: list[str] = field(default_factory=list)
    languages: list[str] = field(default_factory=list)
    story: str = ""
    poster_url: str = ""
    banner_url: str = ""
    gallery_urls: list[str] = field(default_factory=list)
    trailers: list[dict] = field(default_factory=list)
    download_links: list[dict] = field(default_factory=list)
    episodes: list[dict] = field(default_factory=list)
    requires_subscription: bool = False
    login_required: bool = False
    raw_meta: dict = field(default_factory=dict)

    def to_dict(self) -> dict:
        data = {key: value for key, value in self.__dict__.items()}
        return data


# ---------------------------------------------------------------------------
# listing
# ---------------------------------------------------------------------------
def parse_listing(html: str, page_url: str, base_url: str) -> list[ItemLink]:
    """Collect movie/series links from a listing page."""
    soup = _soup(html)
    found: dict[str, ItemLink] = {}

    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        if href.startswith(("#", "javascript:", "mailto:", "tel:")):
            continue
        url = normalize_url(page_url, href)
        if not url or not same_site(url, base_url):
            continue
        path = urlparse(url).path
        if not _ITEM_PATH.search(path) or _SKIP_PATH.search(path):
            continue
        # لینک‌های دانلود/تیزر/پخش را به‌عنوان آیتم نگیر.
        if re.search(r"/(download|dl|watch|play|trailer|teaser)(/|$)", path, re.IGNORECASE):
            continue
        title = clean_text(anchor.get("title") or anchor.get_text(" "))
        if url not in found or (not found[url].title and title):
            found[url] = ItemLink(url=url, title=title)

    # اگر الگوی مسیر سایت متفاوت بود: لینک‌های کارت‌های محتوا.
    if not found:
        for card in soup.select("article, .movie-item, .post-item, .card, .item"):
            anchor = card.find("a", href=True)
            if not anchor:
                continue
            url = normalize_url(page_url, anchor["href"])
            if url and same_site(url, base_url):
                found[url] = ItemLink(url=url, title=clean_text(card.get_text(" "))[:200])

    return list(found.values())


def parse_next_page(html: str, page_url: str, base_url: str) -> str | None:
    """Find the next listing page (rel=next, pagination links, page=N+1)."""
    soup = _soup(html)
    for anchor in soup.find_all("a", href=True):
        rel = " ".join(anchor.get("rel") or [])
        text = clean_text(anchor.get_text(" "))
        classes = " ".join(anchor.get("class") or []).lower()
        if "next" in rel or "بعدی" in text or "next" in classes or text in {"»", ">"}:
            url = normalize_url(page_url, anchor["href"])
            if url and same_site(url, base_url):
                return url
    return None


# ---------------------------------------------------------------------------
# detail
# ---------------------------------------------------------------------------
def parse_detail(html: str, url: str, base_url: str) -> Detail:
    soup = _soup(html)
    page_url = url
    detail = Detail(url=url)
    # اسکریپت‌ها و استایل‌ها متن صفحه را آلوده می‌کنند (JSON-LD، متغیرهای JS).
    for tag in soup(["script", "style", "noscript"]):
        tag.decompose()
    page_text = clean_text(soup.get_text(" "))

    # --- عنوان ---
    # قالب واقعی: og:title یک جمله‌ی بلند فارسی است و h1.entry-title نام لاتین.
    h1 = soup.select_one("h1.entry-title") or soup.find("h1")
    h1_text = clean_text(h1.get_text(" ")) if h1 else ""
    og_title = _meta(soup, "og:title", "twitter:title")
    persian_title = _persian_title(og_title)

    if h1_text and re.search(r"[A-Za-z]{3,}", h1_text):
        detail.original_title = h1_text[:200]
        detail.title = persian_title or h1_text
    else:
        detail.title = persian_title or h1_text or og_title
        if og_title and og_title != detail.title:
            detail.original_title = _latin_part(og_title)

    if not detail.title and soup.title:
        detail.title = clean_text(soup.title.get_text(" "))
    detail.title = re.sub(r"^دانلود\s+(فیلم|سریال|انیمیشن)\s+", "", detail.title).strip()
    # اگر نام لاتین انتهای عنوان فارسی تکرار شده باشد، فقط یک‌بار بماند.
    if detail.original_title:
        latin = re.escape(detail.original_title)
        detail.title = re.sub(rf"\s*{latin}$", "", detail.title).strip() or detail.title

    # --- نوع محتوا ---
    path = urlparse(url).path.lower()
    if re.search(r"/(series|serials|serial)", path):
        detail.kind = "series"
    elif "animation" in path or "cartoon" in path:
        detail.kind = "animation"
    elif "documentary" in path:
        detail.kind = "documentary"
    else:
        detail.kind = "movie"

    # --- سال ---
    for source in (
        _meta(soup, "og:title"),
        page_text[:4000],
    ):
        match = _YEAR.search(normalize_digits(source))
        if match:
            detail.year = int(match.group(1))
            break

    # --- امتیاز IMDb ---
    for selector in (
        '[itemprop="ratingValue"]',
        ".imdb",
        ".imdb-rating",
        ".imdb-rating-value",
    ):
        node = soup.select_one(selector)
        if node:
            match = _RATING.search(normalize_digits(node.get_text(" ")))
            if match:
                try:
                    value = float(match.group(1))
                except ValueError:
                    value = 0.0
                if 0 < value <= 10:
                    detail.imdb_rating = value
                    break
    if detail.imdb_rating is None:
        match = re.search(
            r"IMDb[^\d]{0,12}(\d{1,2}(?:\.\d{1,2})?)", page_text, re.IGNORECASE)
        if match:
            try:
                value = float(match.group(1))
            except ValueError:
                value = 0.0
            if 0 < value <= 10:
                detail.imdb_rating = value

    # --- ژانر / کارگردان / بازیگر / کشور / زبان ---
    # اول بلوک ژانر خودِ آیتم؛ اگر نبود، همه‌ی لینک‌های ژانر صفحه (منوی سایت).
    detail.genres = dedupe(
        clean_text(anchor.get_text(" "))
        for anchor in soup.select(".entry-genres a, #post-intro .entry-genres a")
    )[:10]
    if not detail.genres:
        detail.genres = _linked_names(soup, ("/genre/", "/genres/", "category"))
    detail.directors = _labelled_list(soup, page_text, ("کارگردان", "Director"))
    detail.cast = _labelled_list(soup, page_text, ("بازیگران", "ستارگان", "Cast", "Actors"))
    detail.countries = _labelled_list(soup, page_text, ("کشور", "محصول", "Country"))
    detail.languages = _labelled_list(soup, page_text, ("زبان", "Language"))

    # --- مدت / کیفیت ---
    # فقط وقتی مدت کنار برچسب «مدت» آمده باشد؛ وگرنه عددهای پراکنده‌ی صفحه گمراه‌کننده‌اند.
    hours = re.search(r"مدت[^\d]{0,25}(\d{1,2})\s*ساعت(?:\s*و\s*(\d{1,3}))?", page_text)
    if hours:
        total = int(hours.group(1)) * 60 + (int(hours.group(2)) if hours.group(2) else 0)
        detail.duration = f"{total} دقیقه"
    else:
        minutes = re.search(r"مدت[^\d]{0,25}(\d{1,3})\s*دقیقه", page_text)
        if minutes:
            detail.duration = f"{minutes.group(1)} دقیقه"
    detail.quality = dedupe(
        quality.upper()
        for quality in re.findall(
            r"\b(480p|720p|1080p|2160p|4K|BluRay|WEB-?DL|WEBRip|HDRip|HDTV|DVDRip)\b",
            page_text,
            re.IGNORECASE,
        )
    )

    # --- داستان ---
    # خلاصه‌ی واقعی در .entry-excerpt است؛ og:description متن تبلیغاتی سایت است.
    story = ""
    node = soup.select_one(".entry-excerpt, .story, .plot, #story, .movie-story")
    if node:
        story = clean_text(node.get_text(" "))
    if not story:
        story = _meta(soup, "og:description", "description")
    detail.story = story[:4000]

    # --- پوستر ---
    poster = ""
    poster_node = soup.select_one("figure.entry-poster img, #post-intro .entry-poster img")
    if poster_node:
        poster = poster_node.get("src") or poster_node.get("data-src") or ""
    if not poster:
        poster = _meta(soup, "og:image", "twitter:image")
    if not poster:
        for img in soup.find_all("img"):
            ident = f"{img.get('class', '')} {img.get('id', '')} {img.get('alt', '')}".lower()
            src = img.get("data-src") or img.get("src") or ""
            if ("poster" in ident or "cover" in ident) and _IMAGE_EXT.search(src):
                poster = src
                break
    if not poster:
        for img in soup.select(".poster img, .single-poster img, article img, .movie-poster img"):
            src = img.get("data-src") or img.get("src") or ""
            if _IMAGE_EXT.search(src):
                poster = src
                break
    detail.poster_url = _full_image_url(normalize_url(page_url, poster) or "")
    # بنر (تصویر پس‌زمینه‌ی سربرگ صفحه).
    banner_node = soup.select_one("img.coverimg, img.mb-coverimg, .coverimg img")
    if banner_node:
        banner = banner_node.get("src") or banner_node.get("data-src") or ""
        detail.banner_url = _full_image_url(normalize_url(page_url, banner) or "")

    # --- گالری / تصاویر اضافه ---
    gallery: list[str] = []
    for scope in soup.select(
        ".gallery, .screenshots, .screenshot, .images, .movie-images, .poster-gallery"
    ):
        for img in scope.find_all("img"):
            src = img.get("data-src") or img.get("src") or ""
            url_img = normalize_url(page_url, src)
            if url_img and _IMAGE_EXT.search(url_img):
                gallery.append(url_img)
    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        if _IMAGE_EXT.search(href) and "captcha" not in href.lower():
            url_img = normalize_url(page_url, href)
            if url_img:
                gallery.append(url_img)
    detail.gallery_urls = [
        item for item in dedupe(gallery) if item != detail.poster_url
    ][:24]

    # --- تریلرها ---
    detail.trailers = _parse_trailers(soup, page_url, page_text)

    # --- لینک‌های دانلود ---
    detail.download_links = _parse_downloads(soup, page_url)

    # --- قسمت‌ها (سریال) ---
    detail.episodes = _parse_episodes(soup, page_url, base_url)

    # --- پرچم‌های دسترسی ---
    low = page_text.lower()
    detail.requires_subscription = any(word in low for word in _SUBSCRIPTION_WORDS)
    detail.login_required = any(word in low for word in _LOGIN_WORDS)

    # --- متادیتای خام مفید ---
    detail.raw_meta = {
        "description": _meta(soup, "og:description"),
        "site_name": _meta(soup, "og:site_name"),
        "canonical": normalize_url(page_url, (soup.find("link", rel="canonical") or {}).get("href"))
        if soup.find("link", rel="canonical")
        else None,
        "keywords": _meta(soup, "keywords"),
    }
    return detail


# ---------------------------------------------------------------------------
# internal parsers
# ---------------------------------------------------------------------------
def _persian_title(raw: str) -> str:
    """«دانلود فیلم رزیدنت ایول 2026 ... بدون سانسور» -> «رزیدنت ایول 2026»."""
    text = clean_text(raw or "")
    if not text:
        return ""
    text = re.sub(r"^دانلود\s+(فیلم|سریال|انیمیشن|مستند)\s+", "", text)
    text = re.split(r"بدون سانسور|با زیرنویس|زیرنویس چسبیده|دانلود", text)[0]
    text = re.sub(r"\s+", " ", text).strip(" -–|")
    return text[:200]


def _latin_part(raw: str) -> str:
    """بخش لاتین متن (نام اصلی اثر) اگر وجود داشته باشد."""
    match = re.search(r"[A-Za-z][A-Za-z0-9:'\-&!,.\s]{2,}", raw or "")
    return clean_text(match.group(0))[:200] if match else ""


def _full_image_url(url: str) -> str:
    """آدرس بندانگشتی وردپرس (-360x480) را به تصویر کامل تبدیل کن."""
    return re.sub(r"-(\d{2,4})x(\d{2,4})(\.(?:jpe?g|png|webp|gif))$", r"\3", url or "")


def _linked_names(soup: BeautifulSoup, path_parts: tuple[str, ...]) -> list[str]:
    names = [
        clean_text(anchor.get_text(" "))
        for anchor in soup.find_all("a", href=True)
        if any(part in anchor["href"].lower() for part in path_parts)
    ]
    return dedupe(name for name in names if 1 < len(name) < 40)[:10]


def _labelled_list(
    soup: BeautifulSoup, page_text: str, labels: tuple[str, ...]
) -> list[str]:
    for label in labels:
        node = soup.find(string=re.compile(label, re.IGNORECASE))
        if node:
            parent = node.parent
            for _ in range(3):
                if parent is None:
                    break
                text = clean_text(parent.get_text(" "))
                if label in text and len(text) > len(label) + 2:
                    values = re.split(r"[,،/|]", text.split(label, 1)[-1])
                    values = [clean_text(value) for value in values if clean_text(value)]
                    # مقدارهای تزئینی مثل «سازنده :» یا «دانلود زیرنویس» را دور بریز.
                    values = [
                        value
                        for value in values
                        if 2 < len(value) <= 40
                        and not value.endswith(":")
                        and not value.startswith(":")
                        and "دانلود" not in value
                        and value not in {"مدت", "زبان", "کیفیت"}
                    ]
                    if values:
                        return dedupe(values)[:10]
                parent = parent.parent
    return []


def _parse_trailers(soup: BeautifulSoup, page_url: str, page_text: str) -> list[dict]:
    trailers: list[dict] = []
    seen: set[str] = set()

    def add(raw_url: str, label: str = "") -> None:
        url = normalize_url(page_url, raw_url)
        if not url or url in seen:
            return
        if _HLS_EXT.search(url):
            kind = "hls"
        elif _VIDEO_EXT.search(url):
            kind = "direct"
        else:
            kind = "embed"
        seen.add(url)
        trailers.append({"url": url, "kind": kind, "label": clean_text(label)[:120]})

    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        context = f"{anchor.get('class', '')} {anchor.get('title', '')} {anchor.get_text(' ')}".lower()
        is_trailer_link = (
            "trailer" in href.lower()
            or "teaser" in href.lower()
            or "trailer" in context
            or "تریلر" in context
            or "تیزر" in context
            or any(host in href.lower() for host in _EMBED_HOSTS)
        )
        if is_trailer_link:
            add(href, anchor.get_text(" "))

    for frame in soup.find_all(["iframe", "embed", "source"]):
        src = frame.get("src") or frame.get("data-src") or ""
        if not src:
            continue
        low = src.lower()
        if any(host in low for host in _EMBED_HOSTS):
            add(src, frame.get("title") or "")
        elif _VIDEO_EXT.search(low) or _HLS_EXT.search(low):
            if "trailer" in low or "تیزر" in low or frame.name != "iframe":
                add(src, frame.get("title") or "")

    for video in soup.find_all("video"):
        if video.get("src"):
            add(video["src"], "video")
        for source in video.find_all("source"):
            if source.get("src"):
                add(source["src"], "video")

    # اگر صفحه فقط متن «تریلر» دارد ولی لینک مستقیم پیدا نشد، خالی بماند.
    if not trailers and "تریلر" in page_text:
        return []
    return trailers[:5]


def _parse_downloads(soup: BeautifulSoup, page_url: str) -> list[dict]:
    links: list[dict] = []
    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        context = f"{anchor.get('class', '')} {anchor.get_text(' ')}".lower()
        if "download" not in href.lower() and "دانلود" not in context and "download" not in context:
            continue
        url = normalize_url(page_url, href)
        if not url:
            continue
        size_match = re.search(r"(\d+(?:\.\d+)?)\s*(GB|MB|مگابایت|گیگابایت)", context)
        links.append(
            {
                "url": url,
                "label": clean_text(anchor.get_text(" "))[:120],
                "size": size_match.group(0) if size_match else "",
                "requires_subscription": any(word in context for word in ("ویژه", "vip", "اشتراک")),
            }
        )
    # حذف تکرار
    unique: dict[str, dict] = {}
    for link in links:
        unique.setdefault(link["url"], link)
    return list(unique.values())[:40]


def _parse_episodes(soup: BeautifulSoup, page_url: str, base_url: str) -> list[dict]:
    episodes: list[dict] = []
    seen: set[str] = set()
    for anchor in soup.find_all("a", href=True):
        text = clean_text(anchor.get_text(" "))
        href = anchor["href"]
        if not re.search(r"(قسمت|episode|ep\s*\d+)", text + " " + href, re.IGNORECASE):
            continue
        url = normalize_url(page_url, href)
        if not url or url in seen or not same_site(url, base_url):
            continue
        seen.add(url)
        episodes.append(
            {
                "title": text[:160] or slugify(urlparse(url).path),
                "url": url,
                "requires_subscription": any(
                    word in text.lower() for word in ("ویژه", "vip", "اشتراک")
                ),
            }
        )
    return episodes[:200]
