# Organizer data map · 1.2.1

| Source | Ownership and access |
|---|---|
| Application data / cinematec.db | Library schema 6. Media, cast, seasons, storage and transfer state. Use the existing migration and backup facilities. |
| Application data / settings.json | `storage_dir` and `storage_volume_id` select the catalog. Keep settings private. |
| Catalog root / catalog.sqlite3 | Independent scraper database. Organizer and metadata repair use read-only connections. The scraper owns catalog writes. |
| Catalog root / media | `posters/`, `banners/`, `people/` and `trailers/`. A title can have several sources. Use the linked asset row and check the canonical path. |
| Application data / metadata-cache-v1 | Typed movie and series details, short-lived negative markers and validated provider images. No API key, library database or video download belongs here. |
| WebView local storage | `organizer.pendingMetadata.v1` holds pending library IDs. `organizer.provider` stores the fallback preference. Transfer jobs live separately in SQLite. |

Use Data Manager to select a populated catalog and run its integrity check. The desktop resolver is `data_manager::resolve_catalog`. Its status includes the effective directory and reason for failure. A configured location must be on the expected volume. On a drive-letter change the resolver can match the saved stable identity. An offline, unverified or mismatched drive requires reconnecting or explicitly selecting the correct directory. Never create an empty catalog to mask that failure.

The desktop scraper receives the resolved directory via `--catalog-dir`. When running Python independently, supply that same option. It takes precedence over `CATALOG_DIR` and the Python project default. Python cannot read the desktop volume binding on its own.

For missing art check the status and volume first, then the title ID, `assets.status`, kind and linked path, image contents and Tauri asset scope. A banner may use a backdrop. Check the trailers table separately. Registered catalog clips must remain under the selected trailers directory. Playback checks the protected feature and episode paths, video stream and duration. Provider trailer URLs are online links.
