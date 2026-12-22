# DOWNBOX trailer and metadata repair

The Phase 1 report identifies the source checkout under `G:\ExoBox\exobox apps 2\orgnizerbox` and the production catalog under `D:\DOWNBOX\data`. The latter contained 16,225 titles at snapshot time and reported schema 5 in `meta.schema_version`. The task's 16,215-title schema-v4 figures describe an earlier snapshot. No applicable `AGENTS.md` was found in the checkout or its parents.

## Confirmed defects and changes

| File | Before | After |
|---|---|---|
| `catalog_scraper/parsers/common.py` | Trailer URL normalization could re-encode or drop query fields. Escaped URLs could be missed. | Trailer URLs resolve against the detail page and keep their query bytes. Extraction accepts HTML entities and JavaScript slash and ampersand escapes and keeps the existing trailer-context and film guards. |
| `scripts/plugins/hexdl_documentary.py` | Query-bearing JSON-LD media links went to the embed path. Parsing stripped four-digit years from anywhere in the original title and could use a title number as the release year. | Media kind comes from the URL path. Explicit schema dates take priority and a corroborated visible year suffix can be stripped while internal title numbers are preserved. Phase 1 documentary and IMDb rules remain in effect. |
| `catalog_scraper/http.py` | The stream path could write an HTTP error body and discard the response status or final URL. | Public trailer requests use a fresh request without source session cookies. They require a final HTTP 200, preserve explicit HTTP status and redirect destination, reject identifiable film or episode destinations, and check the declared body size for identity responses. |
| `catalog_scraper/media.py` | A playlist reached video-file validation. Existing file validation ran before acquiring the destination lock. | Clear HTTP(S) HLS uses bounded ffmpeg remuxing with the crypto protocol excluded. Both paths use temporary files, ffprobe and a checked compress step before atomic publication. Existing valid files are reused under the lock. Trailer filenames use validated title IDs. |
| `catalog_scraper/store.py`, `catalog_scraper/runner.py` | A candidate could inherit an arbitrary source, repair excluded URLs globally, and validated oversize rows were retried or omitted from availability. | The queue prefers the source attached to the candidate page. Repair checks completed candidates by title and both validated statuses count in the catalog search queries. An unverified row can retry once the tools are available. Parsed title identity now checks conflicting IMDb or TMDB IDs, year, and type before accepting a slug-based merge hint. A hint that conflicts with the parsed title cannot redirect its trailer to the older title. |
| `src-tauri/src/commands/catalog.rs` | Catalog results and local matching considered only `ok` trailers. | Both `ok` and `oversize` count in desktop reads and the health report. |
| `catalog_scraper/tests/test_trailer_repair.py`, `catalog_scraper/tests/test_phase1_hexdl_plugin.py`, `catalog_scraper/tests/test_phase3_regressions.py` | The confirmed cases lacked direct coverage. | Added signed URL and numeric-title cases, source selection and status preservation checks, real localhost MP4, HLS, redirect, reuse and HTTP error cases, and a conflicting-title trailer association check. |

## Isolated public-source results

Thirty distinct titles were sampled across HexDL, ZardFilm and Film2Media. Selection buckets comprised 5 previously problematic titles, 5 with stored trailer URLs attached to the selected source page, 5 without a cataloged trailer URL, 5 series and 10 movies. Pages were requested serially with bounded connect and read timeouts and a delay between requests. The trailer pass attempted 10 distinct cataloged candidates tied to their selected source pages, serially with the checked-in retry setting of up to four total attempts per candidate. HTTP 403 responses stopped immediately on the media path. Cataloged means a URL was present in the snapshot. It provides no evidence that the URL is still offered by the source page.

There were **0 newly downloaded playable public trailers** and **7 existing trailers validated with ffprobe and reused from isolated copies**. The 10 public trailer failures comprised 4 TLS EOF failures at the HexDL CDN, 3 HTTP 403 responses after ZardFilm CDN redirects and 3 HTTP 503 responses after Film2Media CDN redirects. The existing valid file results explain why a failed current CDN request can appear on the same row as a playable local file. No public page provided accessible title markup, so no confirmed genuine trailer absence or live parser failure was observed. No full movies or episodes were downloaded.

| Title | Source | Trailer Found | Downloaded | Validated | File Size | Failure Reason |
|---|---|---|---|---|---:|---|
| 1. Avengers: Doomsday | hexdl_doc | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 200 Bot Verification). Download network failure (TLS unexpected EOF at h3x.ir) |
| 2. Sukma | zard | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 451). Download HTTP 403 after redirect to s3-arvan2.boxera.tech |
| 3. Last Night in Soho | f2m | Cataloged | Failed | Existing valid file | 18,653,206 B | Title page unavailable (HTTP 403). Download HTTP 503 after redirect to sjdcbjhdbscjhbsdjcbjsd.linkaccess.top |
| 4. Kingdom | zard | Cataloged | N/A | Existing valid file | 23,641,830 B | Title page unavailable (HTTP 451) |
| 5. Fences | zard | Cataloged | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 6. Blade Runner | hexdl_doc | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 200 Bot Verification). Download network failure (TLS unexpected EOF at h3x.ir) |
| 7. Ebenezer | zard | Cataloged | Failed | Existing valid file | 5,344,119 B | Title page unavailable (HTTP 451). Download HTTP 403 after redirect to s3-arvan2.boxera.tech |
| 8. Baby Daddy | f2m | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 403). Download HTTP 503 after redirect to sjdcbjhdbscjhbsdjcbjsd.linkaccess.top |
| 9. Percy Jackson and the Olympians | hexdl_doc | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 200 Bot Verification). Download network failure (TLS unexpected EOF at h3x.ir) |
| 10. Love You to Debt | zard | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 451). Download HTTP 403 after redirect to s3-arvan.boxera.tech |
| 11. Unholy Night | hexdl_doc | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 200 Bot Verification) |
| 12. Twin Daggers | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 13. Catholic Answers Live | f2m | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 403) |
| 14. The Runner | hexdl_doc | No catalog URL | N/A | N/A | N/A | Page network failure (proxy disconnected before response) |
| 15. Ride Your Dream | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 16. Carrie | hexdl_doc | Cataloged | Failed | N/A | N/A | Page network failure (TLS unexpected EOF). Download network failure (TLS unexpected EOF at h3x.ir) |
| 17. El Candidato | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 18. Lost | f2m | Cataloged | Failed | N/A | N/A | Title page unavailable (HTTP 403). Download HTTP 503 after redirect to sjdcbjhdbscjhbsdjcbjsd.linkaccess.top |
| 19. Kill Jackie | hexdl_doc | Cataloged | N/A | N/A | N/A | Page network failure (TLS unexpected EOF) |
| 20. Inside Pixar | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 21. Recep Ivedik 8 | hexdl_doc | Cataloged | N/A | Existing valid file | 2,748,102 B | Page network failure (TLS unexpected EOF) |
| 22. The Weight of Gold | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 23. Once Upon a Time in Harlem | f2m | Cataloged | N/A | N/A | N/A | Title page unavailable (HTTP 403) |
| 24. Godzilla Minus Zero | hexdl_doc | Cataloged | N/A | Existing valid file | 3,770,686 B | Page network failure (TLS unexpected EOF) |
| 25. Flat Girls | zard | No catalog URL | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 26. Soul Patrol | f2m | Cataloged | N/A | N/A | N/A | Title page unavailable (HTTP 403) |
| 27. Zootopia 2 | hexdl_doc | Cataloged | N/A | Existing valid file | 8,366,418 B | Page network failure (TLS unexpected EOF) |
| 28. Dark Night of the Soul | zard | Cataloged | N/A | N/A | N/A | Title page unavailable (HTTP 451) |
| 29. Tender Loving Care | f2m | Cataloged | N/A | N/A | N/A | Title page unavailable (HTTP 403) |
| 30. Fall 2: Deadpoint | hexdl_doc | Cataloged | N/A | Existing valid file | 1,463,477 B | Page network failure (TLS unexpected EOF) |

## Verification and remaining work

- The isolated database passed `PRAGMA integrity_check` and `PRAGMA foreign_key_check` after the attempt results were written. Production was opened with SQLite `mode=ro` for the backup. Existing media checks used temporary copies. No production database, production schema or production media writes were issued.
- The Python suite and compile results are recorded below. Parser tests cover the existing IMDb, rating and documentary behavior and the HexDL original-title and release-year regression. Live field-by-field comparison remains blocked by the page responses.
- Localhost verification uses generated video and real FFmpeg and ffprobe. It covers redirect handling, MP4 and clear HLS, existing-file reuse and failure on a 404 containing otherwise valid video. Public HLS, expired-token refresh and embed-provider playback remain unverified. The existing pre-fetch skip for already complete slug matches still operates before a page can supply explicit identity evidence. Embed candidates continue to use the existing optional provider policy.
- TypeScript was unaffected. Desktop playback and availability were not tested interactively. Rust check results are recorded below. The stored completeness view retains its existing status rules.
- Recommended next step is to repeat the bounded public acceptance run when the title pages and CDN endpoints are accessible through ordinary public requests, then exercise an oversize trailer through the desktop against a disposable catalog.

## Regression checks

- Python full suite including the new trailer tests and the HexDL and ZardFilm parser tests passed with 250 tests.
- Python compilation passed for the catalog scraper and deployed plugin directories.
- Rust passed the locked Cargo check for the x86_64-pc-windows-gnu target in 11m 31s.

**PARTIALLY VERIFIED**
