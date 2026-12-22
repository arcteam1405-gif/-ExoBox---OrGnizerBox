"""Offline catalog scraper for Film2Media (f2m) and ZardFilm (zard).

Phases: preflight -> login -> discover -> fetch -> media -> export.
See README.md for the full flow and SELECTORS.md for live-verified selectors.
"""

from .config import Settings  # noqa: F401

__version__ = "1.0.0"
