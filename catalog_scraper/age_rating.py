"""Age classifications and independent content warnings.

Design rules (Phase 2):
- Preserve the original source value, normalized label, rating system, country
  and source attribution separately.
- Never invent equivalences between rating systems. Minimum age is stored only
  when the source value itself states a numeric age (for example "+18" or
  "16+"); other systems keep ``min_age = None``.
- Missing, unknown, "Not Rated" and "Unrated" are explicit, distinct states.
  None of them means "safe for children".
- Content warnings are independent from genres and age ratings. Presence,
  explicit absence and unknown are separate states.
"""

from __future__ import annotations

import re
from typing import Any, Iterable

from .utils import clean_text, normalize_digits, unify_persian

WARNING_CATEGORIES = (
    "sexual_content",
    "nudity",
    "violence",
    "gore",
    "strong_language",
    "drugs",
    "alcohol",
    "smoking",
    "frightening_scenes",
    "disturbing_themes",
    "other",
)
WARNING_STATUSES = ("present", "absent", "unknown")
WARNING_SEVERITIES = ("none", "mild", "moderate", "severe", "unknown")

_CATEGORY_ALIASES: tuple[tuple[str, str], ...] = (
    ("sexual content", "sexual_content"), ("sexual_content", "sexual_content"),
    ("محتوای جنسی", "sexual_content"), ("صحنه جنسی", "sexual_content"),
    ("sex", "sexual_content"),
    ("nudity", "nudity"), ("nude", "nudity"), ("برهنگی", "nudity"), ("عریان", "nudity"),
    ("violence", "violence"), ("violent", "violence"), ("خشونت", "violence"),
    ("gore", "gore"), ("blood", "gore"), ("gor", "gore"), ("خون", "gore"), ("خونریزی", "gore"),
    ("strong language", "strong_language"), ("strong_language", "strong_language"),
    ("profanity", "strong_language"), ("فحاشی", "strong_language"),
    ("زبان نامناسب", "strong_language"), ("ناسزا", "strong_language"),
    ("drugs", "drugs"), ("drug", "drugs"), ("مواد مخدر", "drugs"), ("مواد", "drugs"),
    ("alcohol", "alcohol"), ("الکل", "alcohol"), ("مشروبات", "alcohol"),
    ("smoking", "smoking"), ("smoke", "smoking"), ("سیگار", "smoking"), ("دخانیات", "smoking"),
    ("frightening", "frightening_scenes"), ("frightening_scenes", "frightening_scenes"),
    ("صحنه ترسناک", "frightening_scenes"), ("ترسناک", "frightening_scenes"),
    ("disturbing", "disturbing_themes"), ("disturbing_themes", "disturbing_themes"),
    ("آزاردهنده", "disturbing_themes"), ("موضوعات آزاردهنده", "disturbing_themes"),
    ("other", "other"), ("سایر", "other"),
)

_SEVERITY_ALIASES: tuple[tuple[str, str], ...] = (
    ("none", "none"), ("بدون", "none"),
    ("mild", "mild"), ("خفیف", "mild"), ("کم", "mild"),
    ("moderate", "moderate"), ("متوسط", "moderate"),
    ("severe", "severe"), ("شدید", "severe"), ("زیاد", "severe"),
    ("unknown", "unknown"), ("نامشخص", "unknown"),
)

# Canonical labels per system. No cross-system minimum age is inferred except
# where the label itself is a numeric age.
_RATING_TABLE: dict[str, tuple[str, str, int | None, str]] = {
    # label: (system, country, min_age, status)
    "G": ("MPAA", "US", None, "rated"),
    "PG": ("MPAA", "US", None, "rated"),
    "PG-13": ("MPAA", "US", None, "rated"),
    "R": ("MPAA", "US", None, "rated"),
    "NC-17": ("MPAA", "US", None, "rated"),
    "TV-Y": ("TV", "US", None, "rated"),
    "TV-Y7": ("TV", "US", None, "rated"),
    "TV-G": ("TV", "US", None, "rated"),
    "TV-PG": ("TV", "US", None, "rated"),
    "TV-14": ("TV", "US", None, "rated"),
    "TV-MA": ("TV", "US", None, "rated"),
    "U": ("BBFC", "GB", None, "rated"),
    "12": ("BBFC", "GB", 12, "rated"),
    "12A": ("BBFC", "GB", 12, "rated"),
    "15": ("BBFC", "GB", 15, "rated"),
    "NOT RATED": ("MPAA", "US", None, "unrated"),
    "UNRATED": ("MPAA", "US", None, "unrated"),
}


def parse_age_rating(
    raw: str | None,
    *,
    system: str = "",
    country: str = "",
    source: str = "",
    source_url: str = "",
    evidence: str = "",
    manual: bool = False,
) -> dict[str, Any]:
    """Return a normalized, lossless age-rating record for one source value."""
    original = clean_text(str(raw or ""))
    normalized_input = clean_text(unify_persian(normalize_digits(str(raw or ""))))
    base = {
        "raw_value": original,
        "normalized": "",
        "system": clean_text(system),
        "country": clean_text(country),
        "min_age": None,
        "status": "missing",
        "source_site": clean_text(source),
        "source_url": clean_text(source_url),
        "evidence": clean_text(evidence)[:500],
        "manual": int(bool(manual)),
    }
    if not normalized_input:
        return base

    text = normalized_input
    text = re.sub(r"^رده\s*سنی\s*[:：]?\s*", "", text).strip()
    upper = re.sub(r"\s*-\s*", "-", text.upper())
    upper = re.sub(r"\s+", " ", upper).strip()

    if upper in _RATING_TABLE:
        sys_name, ctry, age, status = _RATING_TABLE[upper]
        return {**base, "normalized": upper, "system": base["system"] or sys_name,
                "country": base["country"] or ctry, "min_age": age, "status": status}

    if re.search(r"^(?:NOT\s*RATED|UNRATED|NR)$", upper):
        normalized = "UNRATED" if upper.startswith("UNRATED") or upper == "NR" else "NOT RATED"
        return {**base, "normalized": normalized, "system": base["system"] or "MPAA",
                "country": base["country"] or "US", "status": "unrated"}

    numeric = re.search(r"^(?:\+?\s*(\d{1,2})\s*\+?)$", text)
    if numeric:
        age = int(numeric.group(1))
        if 1 <= age <= 21:
            return {**base, "normalized": f"{age}+", "system": base["system"] or "numeric",
                    "min_age": age, "status": "rated"}

    persian_age = re.search(r"بالای\s*(\d{1,2})\s*سال", text)
    if persian_age:
        age = int(persian_age.group(1))
        return {**base, "normalized": f"{age}+", "system": base["system"] or "numeric",
                "min_age": age, "status": "rated"}

    if re.search(r"مناسب\s*همه\s*سن|همه\s*سنین|همهٔ\s*سن", text):
        return {**base, "normalized": "ALL", "system": base["system"] or "site_label",
                "min_age": None, "status": "rated"}

    # Unknown non-empty source value: preserve the raw text and mark unknown.
    return {**base, "normalized": "UNKNOWN",
            "system": base["system"] or "unknown", "status": "unknown"}


def resolve_age_rating(evidence: Iterable[dict[str, Any]]) -> dict[str, Any]:
    """Pick the effective classification while preserving source conflicts.

    Manual rows win. Otherwise the first rated/non-unknown source row in the
    given order is used. ``conflict`` is true when sources disagree.
    """
    rows = [row for row in evidence if row]
    if not rows:
        return {"record": None, "conflict": 0, "sources": 0}
    distinct: set[tuple[str, str]] = set()
    for row in rows:
        normalized = str(row.get("normalized") or "")
        if normalized and row.get("status") != "missing":
            distinct.add((str(row.get("system") or ""), normalized))
    conflict = int(len(distinct) > 1)
    ordered = sorted(
        rows,
        key=lambda row: (
            0 if int(row.get("manual") or 0) else 1,
            0 if row.get("status") in ("rated", "unrated") else 1,
            0 if row.get("normalized") not in ("", "UNKNOWN") else 1,
            str(row.get("source_site") or ""),
            str(row.get("raw_value") or ""),
        ),
    )
    return {"record": ordered[0], "conflict": conflict, "sources": len(rows)}


def normalize_category(value: str) -> str:
    text = clean_text(unify_persian(normalize_digits(str(value or "")))).lower()
    if not text:
        return ""
    for alias, canonical in sorted(_CATEGORY_ALIASES, key=lambda item: len(item[0]), reverse=True):
        if re.search(r"(?:^|[\s،,:_-])" + re.escape(alias) + r"(?:$|[\s،,:_-])", text):
            return canonical
    return ""


def normalize_severity(value: str | None) -> str:
    text = clean_text(unify_persian(normalize_digits(str(value or "")))).lower()
    if not text:
        return "unknown"
    for alias, canonical in sorted(_SEVERITY_ALIASES, key=lambda item: len(item[0]), reverse=True):
        if text == alias or text.startswith(alias + " "):
            return canonical
    return "unknown"


def parse_warning_item(raw: str, *, status: str = "present") -> dict[str, Any] | None:
    """Parse one warning phrase into a canonical category and severity."""
    text = clean_text(unify_persian(normalize_digits(str(raw or ""))))
    if not text:
        return None
    low = text.lower()
    severity = "unknown"
    for alias, canonical in sorted(_SEVERITY_ALIASES, key=lambda item: len(item[0]), reverse=True):
        if re.search(r"(?:^|[\s(،,:-])" + re.escape(alias) + r"(?:$|[\s)])", low):
            severity = canonical
            low = re.sub(r"(?:^|[\s(،,:-])" + re.escape(alias) + r"(?:$|[\s)])", " ", low)
            break
    category = normalize_category(low)
    if not category:
        return None
    if status == "present" and re.search(r"^\s*(?:بدون|none\b|no\s+)", low):
        status = "absent"
        if severity == "unknown":
            severity = "none"
    return {"category": category, "status": status, "severity": severity,
            "evidence": text, "raw_label": text}


def extract_content_warnings(soup: Any, text: str = "") -> list[dict[str, Any]]:
    """Extract only explicit warning markup/labels; never infer from genre."""
    found: list[dict[str, Any]] = []
    seen: set[tuple[str, str, str]] = set()

    def add(item: dict[str, Any] | None, status: str = "present") -> None:
        if not item:
            return
        key = (item["category"], item["status"], item["severity"])
        if key not in seen:
            seen.add(key)
            found.append(item)

    if soup is not None:
        for node in soup.select(
            ".content-warning, .content-warnings, .entry-warnings, .zf-warning, "
            "[data-content-warning], [data-warning]"
        ):
            raw_attr = node.get("data-content-warning") or node.get("data-warning") or ""
            raw_status = str(node.get("data-status") or "present").lower()
            status = raw_status if raw_status in WARNING_STATUSES else "present"
            values = [raw_attr] if raw_attr else re.split(r"[,،/\n]+", node.get_text(" "))
            for value in values:
                add(parse_warning_item(value, status=status))
        for tag in soup.select("[data-content-warning-category], [data-warning-category]"):
            category = normalize_category(tag.get("data-content-warning-category")
                                          or tag.get("data-warning-category") or "")
            status = str(tag.get("data-status") or "present").lower()
            severity = normalize_severity(tag.get("data-severity") or tag.get("data-warning-severity"))
            if category:
                add({"category": category,
                     "status": status if status in WARNING_STATUSES else "present",
                     "severity": severity,
                     "evidence": clean_text(tag.get_text(" ")) or category,
                     "raw_label": category})
    combined = clean_text(text or "")
    for match in re.finditer(
        r"(?:هشدار\s*محتوا|هشدارهای\s*محتوا|Content\s+warning|Parental\s+guidance)"
        r"\s*[:：]\s*([^\n\r|]+)",
        combined,
        re.I,
    ):
        for part in re.split(r"[,،/;؛]+", match.group(1)):
            add(parse_warning_item(part))
    return found
