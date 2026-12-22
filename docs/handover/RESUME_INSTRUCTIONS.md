# دستورالعمل ادامه کار (RESUME INSTRUCTIONS)

برای هر توسعه‌دهنده یا عامل هوش مصنوعی که کار را از سر می‌گیرد. این مراحل را به ترتیب انجام دهید.

## گام ۰ — مطالعه حداقلی

1. [AI_HANDOVER.md](AI_HANDOVER.md) را کامل بخوانید (بهینه برای زمینه).
2. [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md)، [KNOWN_ISSUES.md](../qa/KNOWN_ISSUES.md)
   و [NEXT_ACTIONS.md](NEXT_ACTIONS.md) را ببینید.
3. فقط برای تسک خود: مستند فنی مرتبط در `docs/` (نقشه: `docs/README.md`) و کد ماژول مربوط.

## گام ۱ — بررسی محیط (فقط‌خواندنی)

```bash
pwd
python --version
node --version
ffmpeg -version | head -1
cargo --version || echo "Rust not installed"
git status 2>&1 | head -1   # انتظار: not a git repository
python -m pytest catalog_scraper/tests -q
```

- نتیجه مورد انتظار خط پایه: ۲۱۶ پاس (با ffmpeg/ffprobe). اگر خطا/تعداد متفاوت بود، ابتدا علت را
  بررسی و در `TEST_RESULTS.md` ثبت کنید.
- در صورت پیدا نشدن Rust ابتدا [مسیر ابزارهای GNU](../development/WINDOWS_ENVIRONMENT.md) را بررسی کنید.

## گام ۲ — قواعد ایمنی را یادآوری کنید

- **تولید فقط‌خواندنی:** `D:\DOWNBOX\data\catalog.sqlite3` و `catalog/catalog.sqlite3`.
  برای هر تست/آزمایش، `CATALOG_DIR`/`STATE_DIR` را به پوشه موقت ست کنید.
- هر نوشتن/مهاجرت/تعمیر/ادغام روی داده واقعی: بکاپ بومی + آزمون کپی + تأیید صریح کاربر.
- اسرار را نخوانید/چاپ نکنید: `state/cookies_*.json`، `.env`، مقادیر `config.py`/`.env.example`،
  کوکی‌ها. در مستندات/لاگ فقط نام متغیر را بنویسید.

## گام ۳ — انتخاب کار از صف

- `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` را باز کنید.
- وظایف `BLOCKED` را بدون رفع وابستگی/تأیید شروع نکنید.
- برای وظایف `PENDING` (مثل بهینه‌سازی/تحلیل فقط‌خواندنی/مستندسازی) می‌توانید مستقیم شروع کنید.
- تسک را در ذهن به کوچک‌ترین تغییر قابل‌آزمون بشکنید و قبل از تغییر، تست/شاهد خط پایه را ثبت کنید.

## گام ۴ — چرخه تغییر

1. تست رگرسیون/تست جدید بنویسید که رفتار مورد انتظار را نشان دهد (قبل از اصلاح شکست بخورد).
2. تغییر حداقلی در ماژول مربوط اعمال کنید (رهنمود ماژول‌ها: `MODULE_REFERENCE.md`).
3. بررسی‌ها را اجرا کنید:
   ```bash
   python -m pytest catalog_scraper/tests -q
   npx tsc --noEmit          # اگر تغییر فرانت‌اند/تایپ داشتید
   python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
   python scripts/validate_docs.py
   ```
4. اگر تغییر داده/اسکیما بود: فقط روی کپی/موقت با بکاپ؛ نتیجه و rollback را ثبت کنید.
5. مستندات را به‌روز کنید (BUG_REGISTER در صورت باگ، CHANGELOG، TEST_RESULTS، CURRENT_STATE،
   TASK_QUEUE، NEXT_ACTIONS، اسناد فنی مرتبط) و `validate_docs.py` را دوباره اجرا کنید.
6. هیچ فایل مستند بدون تغییر را بازنویسی نکنید؛ شواهد تاریخی را حفظ کنید.

## گام ۵ — اگر کار روی داده تولید لازم است

- ابتدا از کاربر تأیید صریح بگیرید و پنجره توقف نویسنده‌ها را مشخص کنید.
- ترتیب: بکاپ بومی (`docs/qa/backups/...` با نام زمان‌دار) → `integrity_check`/`foreign_key_check`
  روی بکاپ → آزمون روی کپی با کد فعلی → گزارش قبل/بعد → اعمال با تأیید → بررسی و ثبت شواهد.
- در صورت خطا/نتیجه نامطلوب: rollback تراکنش یا بازیابی از بکاپ طبق
  [DATABASE_BACKUP_AND_RESTORE.md](../database/DATABASE_BACKUP_AND_RESTORE.md). بکاپ/فایل‌های
  شکست‌خورده را حذف نکنید.

## گام ۶ — گزارش پایان کار

پاسخ پایانی کوتاه و دقیق: چه چیزی تغییر کرد، چه بررسی‌هایی واقعاً اجرا شد و نتیجه چه بود، چه چیزی
اجرا/تأیید نشد و چه اقدام بعدی لازم است. برای تغییرات UI که مشاهده نشده‌اند صریح بگویید «مشاهده
نشده/تأیید نشده». وضعیت نهایی مستندات باید با `DOCUMENTATION_AUDIT.md`/گزارش فاز ۴ هم‌خوان باشد.

## مسیرهای مرجع سریع

- نقشه مستندات: `docs/README.md`
- باگ‌ها: `docs/qa/BUG_REGISTER.md` | صف: `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md`
- معماری: `docs/architecture/SYSTEM_ARCHITECTURE.md` | اسکیما: `docs/database/DATABASE_SCHEMA.md`
- تست: `docs/qa/TESTING_GUIDE.md` | نتایج: `docs/qa/TEST_RESULTS.md`
- تحویل کامل: `docs/handover/AI_HANDOVER.md` و `DEVELOPER_HANDOVER.md`
