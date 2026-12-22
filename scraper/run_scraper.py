"""Convenience launcher: ``python run_scraper.py --max-pages 2``.

معادل ``python -m film2media`` از داخل پوشه‌ی scraper.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from film2media.__main__ import main  # noqa: E402

if __name__ == "__main__":
    sys.exit(main())
