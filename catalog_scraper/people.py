"""M5 - people normalisation: one row (and one photo) per real person."""

from __future__ import annotations

from typing import Any, Iterable

from .utils import title_norm, unify_persian


def person_name_norm(name: str) -> str:
    """lowercase, no punctuation, unify ي/ك - the people table key."""
    return title_norm(unify_persian(name))


def person_row(name: str, *, name_fa: str = "", role: str = "actor",
               character: str = "", order: int | None = None) -> dict[str, Any]:
    return {
        "name_en": name.strip(),
        "name_en_norm": person_name_norm(name),
        "name_fa": name_fa.strip(),
        "role_type": role,
        "character_name": character,
        "billing_order": order,
        "aliases": [],
    }


def from_cast(names: Iterable[str]) -> list[dict[str, Any]]:
    rows = []
    for index, name in enumerate(names, start=1):
        clean = (name or "").strip()
        if 2 < len(clean) < 60:
            rows.append(person_row(clean, order=index))
    return rows


def merge_people(*groups: Iterable[dict[str, Any]]) -> list[dict[str, Any]]:
    """Merge actor/director/writer lists from both sites, keep the first rich row."""
    merged: dict[tuple[str, str], dict[str, Any]] = {}
    for group in groups:
        for person in group or []:
            key = (person.get("name_en_norm") or person_name_norm(person.get("name_en", "")),
                   person.get("role_type", "actor"))
            if not key[0]:
                continue
            if key in merged:
                existing = merged[key]
                for field in ("name_fa", "character_name"):
                    if not existing.get(field) and person.get(field):
                        existing[field] = person[field]
                aliases = list(existing.get("aliases") or [])
                for alias in person.get("aliases") or []:
                    if alias and alias not in aliases:
                        aliases.append(alias)
                existing["aliases"] = aliases
                if not existing.get("billing_order") and person.get("billing_order"):
                    existing["billing_order"] = person["billing_order"]
            else:
                merged[key] = dict(person)
    return list(merged.values())
