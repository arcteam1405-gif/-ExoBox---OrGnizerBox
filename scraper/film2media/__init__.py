"""Film2Media scraper package.

A modular, resumable scraper that extracts movie/series metadata,
downloads images and trailers, compresses trailers with ffmpeg and
writes a structured JSON library.

See ``README.md`` in the ``scraper`` folder for usage.
"""

__version__ = "1.0.0"

from .config import Settings  # noqa: F401

__all__ = ["Settings", "__version__"]
