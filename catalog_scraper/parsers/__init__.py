"""M4 - per-site parsers (built-in + plugins)."""

from . import f2m, zard  # noqa: F401

PARSERS = {"f2m": f2m, "zard": zard}
PARSER_VERSION = "2026-12-14"


def register_parser(key: str, module) -> None:
    """Register a plugin parser under its site key."""
    PARSERS[key] = module


__all__ = ["PARSERS", "PARSER_VERSION", "f2m", "zard", "register_parser"]
