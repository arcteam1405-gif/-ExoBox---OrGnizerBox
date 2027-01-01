"""Derived metadata for the recommendation engine.

Every title gets canonical, filter-friendly fields:
``media_type`` (movie/series), ``is_animation`` + ``animation_type``
(animation_movie/animation_series), ``is_anime`` + ``anime_type``
(anime_movie/anime_series), normalized ``genres_fa`` and ``countries``,
``plot_fa`` and ``is_iranian``.

The helpers work on a parser result dict *and* on a stored database row, so a
repair pass can enrich old rows without crawling the sites again.
"""

from __future__ import annotations

import json
import re
from functools import lru_cache
from typing import Any
from urllib.parse import urlparse

from .utils import clean_text, country_to_iso, dedupe, unify_persian

# ---------------------------------------------------------------------------
# genre / country normalisation
# ---------------------------------------------------------------------------
GENRE_ALIASES = {
    "علمی تخیلی": "علمی تخیلی", "علمی-تخیلی": "علمی تخیلی", "علمی–تخیلی": "علمی تخیلی",
    "سای فای": "علمی تخیلی", "sci-fi": "علمی تخیلی", "science fiction": "علمی تخیلی",
    "هیجان انگیز": "هیجان‌انگیز", "هیجان‌انگیز": "هیجان‌انگیز", "دلهره آور": "هیجان‌انگیز",
    "دلهره‌آور": "هیجان‌انگیز", "تریلر": "هیجان‌انگیز", "thriller": "هیجان‌انگیز",
    "ترسناک": "ترسناک", "وحشتناک": "ترسناک", "horror": "ترسناک",
    "کمدی": "کمدی", "comedy": "کمدی",
    "درام": "درام", "drama": "درام",
    "اکشن": "اکشن", "action": "اکشن",
    "ماجراجویی": "ماجراجویی", "ماجرایی": "ماجراجویی", "adventure": "ماجراجویی",
    "جنایی": "جنایی", "جرم": "جنایی", "crime": "جنایی",
    "معمایی": "معمایی", "رازآلود": "معمایی", "mystery": "معمایی",
    "فانتزی": "فانتزی", "fantasy": "فانتزی",
    "عاشقانه": "عاشقانه", "رمانتیک": "عاشقانه", "romance": "عاشقانه",
    "خانوادگی": "خانوادگی", "خانواده": "خانوادگی", "family": "خانوادگی",
    "تاریخی": "تاریخی", "history": "تاریخی", "historical": "تاریخی",
    "بیوگرافی": "بیوگرافی", "زندگینامه": "بیوگرافی", "biography": "بیوگرافی",
    "جنگی": "جنگی", "جنگ": "جنگی", "war": "جنگی",
    "وسترن": "وسترن", "western": "وسترن",
    "مستند": "مستند", "documentary": "مستند",
    "موزیکال": "موزیکال", "musical": "موزیکال",
    "ورزشی": "ورزشی", "sport": "ورزشی",
    "انیمیشن": "انیمیشن", "animation": "انیمیشن", "کارتون": "انیمیشن",
    "انیمه": "انیمه", "anime": "انیمه",
    "نوآر": "نوآر", "noir": "نوآر",
    "کوتاه": "کوتاه", "short": "کوتاه",
    "فاجعه": "فاجعه", "disaster": "فاجعه",
    "هنجارشکن": "هنجارشکن",
}

COUNTRY_CANON = {
    "IR": ("ایران", "IR"), "US": ("آمریکا", "US"), "GB": ("انگلستان", "GB"),
    "KR": ("کره جنوبی", "KR"), "JP": ("ژاپن", "JP"), "CN": ("چین", "CN"),
    "HK": ("هنگ کنگ", "HK"), "TW": ("تایوان", "TW"), "IN": ("هند", "IN"),
    "FR": ("فرانسه", "FR"), "DE": ("آلمان", "DE"), "IT": ("ایتالیا", "IT"),
    "ES": ("اسپانیا", "ES"), "CA": ("کانادا", "CA"), "AU": ("استرالیا", "AU"),
    "TR": ("ترکیه", "TR"), "RU": ("روسیه", "RU"), "MX": ("مکزیک", "MX"),
    "BR": ("برزیل", "BR"), "SE": ("سوئد", "SE"), "NO": ("نروژ", "NO"),
    "DK": ("دانمارک", "DK"), "NL": ("هلند", "NL"), "BE": ("بلژیک", "BE"),
    "CH": ("سوئیس", "CH"), "AT": ("اتریش", "AT"), "PL": ("لهستان", "PL"),
    "IE": ("ایرلند", "IE"), "NZ": ("نیوزیلند", "NZ"), "AR": ("آرژانتین", "AR"),
    "TH": ("تایلند", "TH"), "ID": ("اندونزی", "ID"), "PH": ("فیلیپین", "PH"),
    "VN": ("ویتنام", "VN"), "EG": ("مصر", "EG"), "AE": ("امارات", "AE"),
    "IL": ("اسرائیل", "IL"), "PK": ("پاکستان", "PK"), "AF": ("افغانستان", "AF"),
    "IQ": ("عراق", "IQ"), "QA": ("قطر", "QA"), "SA": ("عربستان", "SA"),
    "CZ": ("چک", "CZ"), "HU": ("مجارستان", "HU"), "FI": ("فنلاند", "FI"),
    "PT": ("پرتغال", "PT"), "GR": ("یونان", "GR"), "UA": ("اوکراین", "UA"),
    "RO": ("رومانی", "RO"), "BG": ("بلغارستان", "BG"),
    "MY": ("مالزی", "MY"), "ID": ("اندونزی", "ID"), "KE": ("کنیا", "KE"),
    "ZA": ("آفریقای جنوبی", "ZA"), "CO": ("کلمبیا", "CO"), "SG": ("سنگاپور", "SG"),
    "LU": ("لوکزامبورگ", "LU"), "IS": ("ایسلند", "IS"), "CL": ("شیلی", "CL"),
    "RS": ("صربستان", "RS"), "MA": ("مراکش", "MA"), "LT": ("لیتوانی", "LT"),
    "HR": ("کرواسی", "HR"), "MT": ("مالت", "MT"), "SK": ("اسلواکی", "SK"),
    "CY": ("قبرس", "CY"), "LV": ("لتونی", "LV"), "JO": ("اردن", "JO"),
    "EE": ("استونی", "EE"), "SI": ("اسلوونی", "SI"), "GE": ("گرجستان", "GE"),
    "NG": ("نیجریه", "NG"), "LB": ("لبنان", "LB"), "TN": ("تونس", "TN"),
    "PE": ("پرو", "PE"), "DZ": ("الجزایر", "DZ"), "KZ": ("قزاقستان", "KZ"),
    "BA": ("بوسنی و هرزگوین", "BA"), "DO": ("جمهوری دومینیکن", "DO"),
    "KH": ("کامبوج", "KH"), "SN": ("سنگال", "SN"), "PR": ("پورتوریکو", "PR"),
    "MK": ("مقدونیه شمالی", "MK"), "UY": ("اروگوئه", "UY"), "PS": ("فلسطین", "PS"),
    "PA": ("پاناما", "PA"), "MD": ("مولداوی", "MD"), "EC": ("اکوادور", "EC"),
    "SY": ("سوریه", "SY"), "MN": ("مغولستان", "MN"), "BD": ("بنگلادش", "BD"),
    "BY": ("بلاروس", "BY"), "XK": ("کوسوو", "XK"), "LY": ("لیبی", "LY"),
    "BS": ("باهاما", "BS"), "KP": ("کره شمالی", "KP"),
}

# مسیر URL فقط وقتی نشانه انیمه/انیمیشن است که قطعه کامل باشد، نه بخشی از نام انگلیسی.
_ANIME_PATH_RE = re.compile(r"/(?:anime|animation)(?:/|$)")
_TYPE_LABEL_RE = re.compile(
    r"^\s*(?:دانلود\s+)?(?:فیلم|سریال|انیمیشن|انیمه|کارتون|مستند|مجموعه|برنامه)"
    r"(?:\s+(?:سینمایی|کوتاه|خارجی|ایرانی|تلویزیونی))?\s+"
)
_ANIME_TITLE_RE = re.compile(r"^\s*(?:دانلود\s+)?انیمه(?:\s|$)")
_ANIMATION_TITLE_RE = re.compile(r"^\s*(?:دانلود\s+)?انیمیشن(?:\s|$)")
_SYNTHETIC_GENRES = ("انیمیشن", "انیمه")


def normalize_genre(value: str) -> str:
    text = clean_text(unify_persian(value)).strip(" .،,-")
    if not text:
        return ""
    key = text.lower()
    return GENRE_ALIASES.get(text) or GENRE_ALIASES.get(key) or text


@lru_cache(maxsize=1)
def _genre_keys() -> tuple[tuple[str, str], ...]:
    """Pairs of (label after unify_persian, canonical genre), longest first."""
    pairs: dict[str, str] = {}
    for alias, canonical in GENRE_ALIASES.items():
        label = clean_text(unify_persian(alias)).lower()
        if label:
            pairs.setdefault(label, canonical)
    return tuple(sorted(pairs.items(), key=lambda item: len(item[0]), reverse=True))


def extract_genres_from_text(text: str) -> list[str]:
    """ژانرها را از برچسب ابتدای صفحه (مثل «فیلم اکشن درام ...») برمی‌دارد.

    فقط واژه‌های شناخته‌شدهٔ ژانر از ابتدای متن خوانده می‌شوند و به محض رسیدن به
    عنوان یا هر واژهٔ ناشناخته متوقف می‌شود؛ بنابراین متن کامل صفحه (منو و فوتر)
    هیچ‌وقت باعث تشخیص اشتباه نمی‌شود.
    """
    if not text:
        return []
    label = clean_text(unify_persian(str(text))).lower()
    label = _TYPE_LABEL_RE.sub("", label).strip()
    keys = _genre_keys()
    out: list[str] = []
    while label:
        matched: tuple[str, str] | None = None
        for key, canonical in keys:
            if label == key or label.startswith(key + " "):
                matched = (key, canonical)
                break
        if matched is None:
            break
        key, canonical = matched
        if canonical not in out:
            out.append(canonical)
        label = label[len(key):].lstrip()
    return out


def normalize_genres(values: Any) -> list[str]:
    if isinstance(values, str):
        try:
            loaded = json.loads(values)
            values = loaded if isinstance(loaded, list) else [values]
        except (TypeError, json.JSONDecodeError):
            values = re.split(r"[,،/]", values)
    out: list[str] = []
    for value in values or []:
        if isinstance(value, dict):
            value = value.get("fa") or value.get("name") or ""
        genre = normalize_genre(str(value))
        if genre and genre not in out:
            out.append(genre)
    return out


def is_documentary_genres(values: Any) -> int:
    """Documentary is a genre fact, not a keyword anywhere on the page."""
    return int("مستند" in normalize_genres(values))


def normalize_countries(values: Any) -> list[dict[str, str]]:
    if isinstance(values, str):
        try:
            loaded = json.loads(values)
            values = loaded if isinstance(loaded, list) else [values]
        except (TypeError, json.JSONDecodeError):
            values = re.split(r"[,،/]", values)
    out: list[dict[str, str]] = []
    seen: set[str] = set()
    for value in values or []:
        if isinstance(value, dict):
            name = str(value.get("fa") or value.get("name") or value.get("iso") or "")
            iso = value.get("iso") or country_to_iso(name)
        else:
            name = str(value or "")
            iso = country_to_iso(name)
        name = clean_text(unify_persian(name)).strip()
        if not name and not iso:
            continue
        if iso and iso in COUNTRY_CANON:
            fa, canonical_iso = COUNTRY_CANON[iso]
            name, iso = fa, canonical_iso
        key = iso or name.lower()
        if key in seen:
            continue
        seen.add(key)
        out.append({"fa": name or (iso or ""), "iso": iso or None})
    return out


def is_iranian_countries(countries: list[dict[str, Any]]) -> bool:
    for country in countries:
        iso = (country.get("iso") or "").upper()
        fa = clean_text(unify_persian(str(country.get("fa") or "")))
        if iso == "IR" or fa in {"ایران", "ایرانی"} or "ایران" in fa:
            return True
    return False


_IRAN_MARKER_RE = re.compile(
    r"(?:^|[\s\-،,.(])(?:ایران|ایرانی|Iranian)(?:$|[\s\-،,.)])",
    re.IGNORECASE,
)

_COUNTRY_LABELS = ("کشور سازنده", "محصول کشور", "کشور", "محصول")
_COUNTRY_STOP_WORDS = (
    "کشور سازنده", "محصول کشور", "محصول", "کشور", "زبان", "سال", "مدت",
    "رده سنی", "ژانر", "امتیاز", "IMDb", "بازیگران", "کارگردان", "نویسنده",
    "زیرنویس", "دوبله", "خلاصه",
)
_COUNTRY_STOP_RE = "|".join(
    re.escape(word) for word in sorted(_COUNTRY_STOP_WORDS, key=len, reverse=True)
)


def extract_countries_from_text(text: str) -> list[dict[str, str]]:
    """Read a country label from stored page text, preserving unknown names."""
    if not text:
        return []
    labels = sorted(_COUNTRY_LABELS, key=len, reverse=True)
    for label in labels:
        match = re.search(
            rf"{re.escape(label)}(?![\w\u200c])\s*[:：]\s*(.+?)"
            rf"(?=[\s–—|,·-]*(?:{_COUNTRY_STOP_RE})\s*[:：]|"
            rf"[\s–—|·]+(?:{_COUNTRY_STOP_RE})\b|\s*[|–—·]|$)",
            text,
        )
        if match:
            countries = _parse_country_parts(match.group(1))
            if countries:
                return countries
    for label in labels:
        match = re.search(
            rf"{re.escape(label)}(?![\w\u200c])\s+([^|–—·\n]{{1,60}})\s*[|–—·]",
            text,
        )
        if match:
            countries = _parse_country_parts(match.group(1))
            if countries:
                return countries
    return []


def _parse_country_parts(raw: str) -> list[dict[str, str]]:
    raw = clean_text(raw).strip(" .،,|-–—·")
    if not raw or raw in {"--", "—", "-"}:
        return []
    countries: list[dict[str, str]] = []
    for part in re.split(r"[,،/]| و ", raw):
        name = clean_text(part).strip(" .،,|-–—·")
        if not name or len(name) > 30 or name in {"--", "—", "-"}:
            continue
        if any(ch.isdigit() for ch in name) or len(name.split()) > 3:
            continue
        countries.append({"fa": name, "iso": country_to_iso(name)})
    return countries


def infer_iran_country(
    result: dict[str, Any], countries: list[dict[str, Any]]
) -> tuple[list[dict[str, Any]], int]:
    """Infer Iran only from explicit production-origin evidence.

    Explicit countries always win. Persian display text alone is not proof of
    origin (Iranian sites translate foreign titles), so only explicit Iranian
    markers or a Persian language value trigger the inferred flag.
    """
    if countries:
        return countries, 0
    texts: list[str] = []
    for key in ("title_fa", "title_en", "plot_fa", "synopsis_full", "synopsis_short"):
        value = result.get(key)
        if isinstance(value, str) and value:
            texts.append(value)
    aliases = result.get("aka")
    if isinstance(aliases, str):
        try:
            aliases = json.loads(aliases)
        except (TypeError, json.JSONDecodeError):
            aliases = [aliases]
    if isinstance(aliases, list):
        texts.extend(str(alias) for alias in aliases if alias)
    languages = result.get("languages")
    if isinstance(languages, str):
        try:
            languages = json.loads(languages)
        except (TypeError, json.JSONDecodeError):
            languages = [languages]
    language_text = " ".join(str(item) for item in (languages or []))
    explicit = any(_IRAN_MARKER_RE.search(text) for text in texts)
    persian_language = "فارسی" in language_text or "persian" in language_text.lower()
    if explicit or persian_language:
        return [{"fa": "ایران", "iso": "IR"}], 1
    return countries, 0


# ---------------------------------------------------------------------------
# derivation
# ---------------------------------------------------------------------------
def _type_of(result: dict[str, Any]) -> str:
    kind = str(result.get("type") or result.get("media_type") or "movie").lower()
    return "series" if kind == "series" else "movie"


def _meta_dict(result: dict[str, Any]) -> dict[str, Any]:
    meta = result.get("meta_json")
    if isinstance(meta, str) and meta:
        try:
            meta = json.loads(meta)
        except (TypeError, json.JSONDecodeError):
            meta = {}
    return meta if isinstance(meta, dict) else {}


def _raw_genres(result: dict[str, Any]) -> list[str]:
    """ژانرهای واقعی منبع را پیدا می‌کند؛ ژانرهای ساختگی قبلی (انیمه/انیمیشن) را دور می‌ریزد."""
    if "genres_fa" in result:
        return normalize_genres(result.get("genres_fa"))
    meta = _meta_dict(result)
    fields = meta.get("fields") if isinstance(meta.get("fields"), dict) else {}
    raw = fields.get("genres")
    if raw:
        return normalize_genres(raw)
    stored = [g for g in normalize_genres(result.get("genres"))
              if g not in _SYNTHETIC_GENRES]
    if stored:
        return stored
    # صفحات زردفیلم ژانر را فقط در متن اطلاعات دارند: «فیلم اکشن درام <عنوان> ...»
    info = str(meta.get("info_text") or meta.get("page_text") or "")
    return extract_genres_from_text(info)


def derive_fields(result: dict[str, Any]) -> dict[str, Any]:
    """Return canonical derived fields for a parser result or a DB row."""
    kind = _type_of(result)
    genres = _raw_genres(result)
    countries = normalize_countries(result.get("countries"))
    if not countries:
        stored_meta = _meta_dict(result)
        for key in ("info_text", "page_text"):
            countries = normalize_countries(
                extract_countries_from_text(str(stored_meta.get(key) or ""))
            )
            if countries:
                break
    countries, country_inferred = infer_iran_country(result, countries)
    # تشخیص انیمه/انیمیشن فقط از نشانه‌های مطمئن: ژانر منبع، مسیر URL یا عنوان.
    # متن کامل صفحه شامل منوی سایت است و هرگز نباید ملاک باشد.
    url = str(result.get("url") or "")
    url_path = urlparse(url).path.lower() if url else ""
    url_animated = bool(_ANIME_PATH_RE.search(url_path))
    title_fa = str(result.get("title_fa") or "")
    is_anime = ("انیمه" in genres or url_animated
                or bool(_ANIME_TITLE_RE.match(title_fa)))
    is_animation = (is_anime or "انیمیشن" in genres
                    or bool(_ANIMATION_TITLE_RE.match(title_fa)))
    suffix = "series" if kind == "series" else "movie"
    animation_type = f"animation_{suffix}" if is_animation else None
    anime_type = f"anime_{suffix}" if is_anime else None
    if is_anime and "انیمه" not in genres:
        genres = [*genres, "انیمه"]
    elif is_animation and "انیمیشن" not in genres:
        genres = [*genres, "انیمیشن"]
    plot = result.get("plot_fa") or result.get("synopsis_full") or result.get("synopsis_short") or ""
    return {
        "media_type": kind,
        "type": kind,
        "is_animation": int(is_animation),
        "animation_kind": "anime" if is_anime else (
            "cartoon" if is_animation else None),
        "animation_type": animation_type,
        "is_anime": int(is_anime),
        "anime_type": anime_type,
        "genres_fa": genres,
        "genres": genres,
        "countries": countries,
        "country_inferred": country_inferred,
        "plot_fa": plot,
        "is_iranian": int(is_iranian_countries(countries)),
    }


def enrich_result(result: dict[str, Any]) -> dict[str, Any]:
    """Mutate a parser result with canonical derived fields."""
    derived = derive_fields(result)
    result["type"] = derived["type"]
    result["media_type"] = derived["media_type"]
    result["is_animation"] = derived["is_animation"]
    result["animation_kind"] = derived["animation_kind"]
    result["animation_type"] = derived["animation_type"]
    result["is_anime"] = derived["is_anime"]
    result["anime_type"] = derived["anime_type"]
    result["is_iranian"] = derived["is_iranian"]
    result["genres_fa"] = derived["genres_fa"]
    result["countries"] = derived["countries"]
    result["country_inferred"] = derived["country_inferred"]
    if "synopsis_full" in result or "plot_fa" in result:
        result["plot_fa"] = derived["plot_fa"]
        if not result.get("synopsis_full"):
            result["synopsis_full"] = derived["plot_fa"]
    return result


def row_payload(row: Any) -> dict[str, Any]:
    """Build a dict from a sqlite Row (or mapping)."""
    try:
        data = dict(row)
    except (TypeError, ValueError):
        data = row
    return data
