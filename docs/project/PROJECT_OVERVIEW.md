# نمای کلی پروژه EXOBOX

## هویت پروژه

- نام کاربری/محصول: **EXOBOX** با نام محصول دسکتاپ **سینماتک مک (Cinematec Organizer)**
- نوع: برنامه دسکتاپ ویندوز برای آرشیو، مرتب‌سازی، جست‌وجو و کاتالوگ فیلم و سریال + موتور کامل کاتالوگ با پایتون
- نسخه‌های ثبت‌شده: `package.json` و `src-tauri/Cargo.toml` نسخه `1.1.7`؛ `catalog_scraper/store.py`
  ثابت `SCRAPER_VERSION = "1.1.3"` و `SCHEMA_VERSION = 5`.
- مسیر پروژه روی رایانه اصلی: `G:\ExoBox\exobox apps 2\orgnizerbox` — دیسک محلی ویندوز، بدون مخزن Git (`VERIFIED`).
- تاریخ این گردآوری: ۲۰۲۶-۱۲-20.

## هدف محصول

1. نگهداری آرشیو آفلاین فیلم/سریال کاربر روی چند هارد و مرتب‌سازی/انتقال ایمن فایل‌ها (`src-tauri`, `src/`).
2. ساخت کاتالوگ کامل و قابل‌جست‌وجو از منابع **Film2Media (f2m)**، **ZardFilm (zard)** و افزونه‌ها
   (از جمله HexDL) در SQLite، شامل متادیتا، لینک‌های ۴۸۰/۷۲۰، فصل/قسمت، پوستر/بنر، تریلر فشرده و زیرنویس.
3. جلوگیری از دانلود فیلم/قسمت کامل: لایه HTTP فقط متادیتا، لینک و رسانه‌های مجاز (پوستر/بنر/تریلر کوتاه)
   را می‌پذیرد (`VERIFIED` با تست‌های `test_guard.py`).
4. ارائه متادیتای ایمن و باکیفیت: رده سنی، هشدارهای مستقل محتوایی، اعتبارسنجی عددی و جلوگیری از انتساب اشتباه
   امتیاز سایت/TMDB به IMDb (`VERIFIED` در پایتون؛ برای Rust به [نتایج](../qa/TEST_RESULTS.md) مراجعه کنید).
5. همگام‌سازی تکرارپذیر (idempotent)، هویت کانونیکال پایدار، ممیزی غیرمخرب تکراری‌ها و جست‌وجوی مدیریتی.

## فناوری‌ها (خلاصه)

| لایه | فناوری | شاهد |
|---|---|---|
| دسکتاپ | Tauri v2، Rust (edition 2021، `rust-version 1.77.2`)، SQLx/SQLite، Tokio | `src-tauri/Cargo.toml` |
| رابط کاربری | React 19، Vite 8، TypeScript 7، Tailwind CSS 4، lucide-react، motion | `package.json` |
| سرور توسعه/وب | Express + tsx در `server.ts` | `package.json` |
| موتور کاتالوگ | Python 3.13.14، SQLite FTS5، requests، BeautifulSoup/lxml، PyYAML، Pillow، jdatetime | `catalog_scraper/requirements.txt`، محیط `VERIFIED` |
| رسانه | ffmpeg/ffprobe 9.0.2، libx264/AAC | محیط `VERIFIED` |
| تست | pytest برای پایتون؛ تست‌های Rust در `src-tauri/src/backend_tests.rs` اما اجرا نشده | `docs/qa/TEST_RESULTS.md` |

## اجزای اصلی

- `catalog_scraper/` — موتور خط فرمان و کتابخانه پایتون: کشف، احراز هویت، پارس، ذخیره، رسانه، TMDB، گزارش.
- `src-tauri/` — بک‌اند Rust/Tauri: فرمان‌های کاتالوگ، کتابخانه/اسکن، درایوها، جابجایی، جست‌وجو، تنظیمات، افزونه.
- `src/` — رابط React؛ `server.ts` — سرور وب/توسعه.
- `scripts/` — ممیزی‌ها، تعمیرهای کنترل‌شده، بنچمارک، مرج کنترل‌شده پایگاه‌داده و ابزارهای کشف.
- `scraper/` — اسکرپر قدیمی دستی Film2Media؛ `extension/` — افزونه مرورگر؛ `installer/` — نصب‌کننده‌های ویندوز.
- پایگاه‌داده تولید: `D:\DOWNBOX\data\catalog.sqlite3` (+WAL) با ۱۶٬۲۱۵ عنوان (`VERIFIED` فقط‌خواندنی).
- پایگاه‌داده pilot داخل پروژه: `catalog/catalog.sqlite3` با ۵ عنوان، اسکیمای ۳ (`VERIFIED` فقط‌خواندنی).

## وضعیت کلی (۲۰۲۶-۱۲-۲۰)

- فازهای مهندسی ۱ تا ۳ در پایتون عمدتاً `VERIFIED` هستند؛ جمع تست‌ها ۲۱۶ پاس (`VERIFIED`).
- اجرای تعاملی کامل رابط هنوز تأیید نشده است.
- تست زنده منابع انجام نشده است (Zard از IP غیرایرانی HTTP 451): `NOT VERIFIED`.
- دیتابیس تولید عمداً تغییر نکرده است: اسکیمای ۴ در برابر کد ۵، آلودگی‌های تاریخی و یافته‌های ممیزی
  نیازمند تصمیم/اجرای کنترل‌شده کاربر هستند.
- گزارش کامل وضعیت: [PROJECT_CURRENT_STATE.md](PROJECT_CURRENT_STATE.md) و
  [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md).
