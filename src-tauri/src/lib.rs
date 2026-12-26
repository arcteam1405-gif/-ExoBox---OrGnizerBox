//! نقطه اتصال Tauri v2: ثبت State، پلاگین‌ها و تمام Commandهای IPC.

// فهرست بلند Commandها با ماکروی generate_handler تودرتو می‌شود؛ سقف بازگشت را بالا می‌بریم.
#![recursion_limit = "1024"]

mod commands;
mod db;
mod debug_isolation;
mod fsutil;
mod models;
mod state;

#[cfg(test)]
mod backend_tests;
#[cfg(test)]
mod storage_tests;
#[cfg(test)]
mod storage_transfer_tests;

use std::sync::RwLock;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, Runtime, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use state::AppState;

const TRAY_SHOW_ID: &str = "tray-show";
const TRAY_QUIT_ID: &str = "tray-quit";

fn show_main_window<R: Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// نمایش/مخفف‌کردن پنجره اصلی؛ اگر پنجره دیده می‌شود و فوکوس دارد مخفی می‌شود.
fn toggle_main_window<R: Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = window.hide();
        } else {
            show_main_window(app);
        }
    }
}

/// آیکن سینی سیستم با منوی نمایش/خروج؛ بستن پنجره فقط آن را پنهان می‌کند.
fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show_item = MenuItem::with_id(
        app,
        TRAY_SHOW_ID,
        "نمایش پنجره",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, TRAY_QUIT_ID, "خروج کامل", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut tray = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("سینماتک مک — در حال اجرا در پس‌زمینه")
        .on_menu_event(|app, event| match event.id().as_ref() {
            TRAY_SHOW_ID => show_main_window(app),
            TRAY_QUIT_ID => {
                // خروج کامل = توقف موتور ایندکس هم (تا بدون برنامه در پس‌زمینه ادامه ندهد).
                if let Some(state) = app.try_state::<AppState>() {
                    commands::catalog::stop_orphan_engine(&state.app_dir);
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    tray.build(app)?;
    Ok(())
}

fn initialize(app: &mut tauri::App) -> Result<(), String> {
    let default_app_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("مسیر داده برنامه پیدا نشد: {error}"))?;
    // Debug isolation: EXOBOX_DEBUG_ROOT redirects the data root and fails closed.
    let app_dir = debug_isolation::resolve_app_data_dir(&default_app_dir)?;

    std::fs::create_dir_all(&app_dir)
        .map_err(|error| format!("ساخت پوشه داده برنامه ناموفق بود: {error}"))?;

    // فقط پوشه‌ی داده‌ی خود برنامه برای نمایش تصاویر (پوستر و کپچا) باز می‌شود.
    if let Err(error) = app.asset_protocol_scope().allow_directory(&app_dir, true) {
        eprintln!("[asset] دسترسی پوشه داده برنامه ناموفق بود: {error}");
    }

    // اگر از اجرای قبلی برنامه پروسه‌ی موتور کاتالوگ باقی مانده، همین ابتدا متوقف شود
    // تا ایندکس بدون درخواست کاربر در پس‌زمینه ادامه پیدا نکند.
    commands::catalog::stop_orphan_engine(&app_dir);

    let pool = tauri::async_runtime::block_on(db::init(&app_dir))?;

    let settings = commands::settings::load_settings(&app_dir);
    // پوشه‌ی ذخیره‌سازی فعلی کاتالوگ هم باید برای نمایش پوستر/بنر مجاز باشد؛
    // قبلاً فقط پوشه‌ی AppData مجاز بود و بعد از ری‌استارت تصاویر لود نمی‌شدند.
    let catalog_storage = commands::organizer::resolve_catalog_dir(&app_dir, &settings);
    if let Err(error) = app.asset_protocol_scope().allow_directory(&catalog_storage, true) {
        eprintln!("[asset] دسترسی پوشه ذخیره‌سازی کاتالوگ ناموفق بود: {error}");
    }
    let tmdb_key = settings
        .tmdb_api_key
        .filter(|key| !key.trim().is_empty())
        .or_else(commands::settings::env_tmdb_key);

    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .user_agent("CinematecMac/1.0 (+tauri)")
        .build()
        .map_err(|error| format!("ساخت کلاینت HTTP ناموفق بود: {error}"))?;

    // موتور صف واقعی انتقال: ثبت‌کننده نهایی به پایگاه‌داده آرشیو/پوشه جانبی وصل می‌شود.
    let transfer_engine = std::sync::Arc::new(transfer_engine::TransferEngine::new(
        pool.clone(),
        transfer_engine::EngineConfig::default(),
    ));
    let finalizer_app = app.handle().clone();
    let finalizer = move |ctx: transfer_engine::FinalizeContext| -> transfer_engine::FinalizeFuture {
        let app_handle = finalizer_app.clone();
        Box::pin(async move {
            let state = app_handle.state::<AppState>();
            commands::mover::finalize_queue_job(&state, &app_handle, &ctx).await
        })
    };
    transfer_engine.set_finalizer(std::sync::Arc::new(finalizer));

    // سطل بازیافت داخلی: هر فایل مبدأ در حالت Move فقط پس از تأیید مقصد و ثبت
    // نهایی به پوشه محافظت‌شده Trash منتقل می‌شود (حذف دائمی خودکار نداریم).
    let trash_app = app.handle().clone();
    let trash_handler = move |ctx: transfer_engine::TrashContext| -> transfer_engine::TrashFuture {
        let app_handle = trash_app.clone();
        Box::pin(async move {
            let state = app_handle.state::<AppState>();
            let request = commands::trash::TransferTrashRequest {
                job_id: ctx.job_id,
                media_id: ctx.media_id,
                title: ctx.title,
                source_path: ctx.source_path,
                destination_path: ctx.destination_path,
                relative_path: ctx.relative_path,
                size_bytes: ctx.size_bytes,
                sha256: ctx.sha256,
                drive_id: ctx.drive_id,
                reason: "transfer_move".to_string(),
                operation: ctx.kind,
            };
            let result = commands::trash::trash_transfer_source(
                &state.pool,
                &state.app_dir,
                &request,
            )
            .await?;
            Ok(transfer_engine::TrashResult {
                trash_item_id: result.trash_item_id,
                trashed_path: result.trashed_path,
            })
        })
    };
    transfer_engine.set_trash_handler(std::sync::Arc::new(trash_handler));

    // Library Health Phase 1: اجرای نیمه‌کاره قبلی را «interrupted» علامت بزن؛
    // وضعیت تأییدشده رکوردها دست‌نخورده می‌ماند.
    let health_recovery_pool = pool.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) =
            commands::library_health::recover_interrupted_runs(&health_recovery_pool).await
        {
            eprintln!("[library-health] interrupted run recovery failed: {error}");
        }
    });

    app.manage(AppState {
        pool,
        app_dir,
        http,
        tmdb_key: RwLock::new(tmdb_key),
        proxy: std::sync::Mutex::new(commands::proxy::ProxyRuntime::default()),
        extension: std::sync::Mutex::new(None),
        enrich_cache: RwLock::new(std::collections::HashMap::new()),
        f2m_pid: std::sync::Mutex::new(None),
        transfer: transfer_engine.clone(),
    });

    // رویدادهای صف انتقال به رابط کاربری فرستاده می‌شوند.
    let mut transfer_events = transfer_engine.subscribe();
    let event_app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match transfer_events.recv().await {
                Ok(event) => {
                    let _ = event_app.emit("transfer-queue", &event);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });

    // بازیابی کارهای نیمه‌تمام پس از قطع/بسته شدن قبلی برنامه و شروع زمان‌بند.
    let engine_for_start = transfer_engine.clone();
    tauri::async_runtime::spawn(async move {
        match engine_for_start.recover().await {
            Ok(report) => {
                if report.interrupted_jobs > 0 || !report.leftover_temp_files.is_empty() {
                    eprintln!(
                        "[transfer-queue] recovery: {} interrupted jobs, {} verified files kept, {} leftover temp files kept",
                        report.interrupted_jobs,
                        report.verified_files_kept,
                        report.leftover_temp_files.len()
                    );
                }
                let pool = engine_for_start.pool().clone();
                if let Err(error) = commands::transfer_queue::revalidate_recovered_jobs(
                    &pool,
                    &engine_for_start,
                )
                .await
                {
                    eprintln!("[transfer-queue] recovered job revalidation failed: {error}");
                }
            }
            Err(error) => eprintln!("[transfer-queue] recovery failed: {error}"),
        }
        engine_for_start.start();
    });

    // پل افزونه مرورگر همان ابتدا بالا می‌آید تا داده سایت‌ها از دست نرود.
    if let Err(error) = commands::extension_bridge::start_from_app(&app.handle()) {
        eprintln!("[extension] راه‌اندازی پل افزونه ناموفق بود: {error}");
    }

    // اجرای خودکار پروکسی در پس‌زمینه (مدت راه‌اندازی پنجره را تأخیر نمی‌اندازد).
    let proxy_handle = app.handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = proxy_handle.state::<AppState>();
        commands::proxy::auto_start(&state);
    });

    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed
                        && shortcut.matches(Modifiers::CONTROL, Code::Backquote)
                    {
                        toggle_main_window(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::Builder::new().arg("--hidden").build())
        .setup(|app| {
            initialize(app).map_err(|error| {
                Box::<dyn std::error::Error>::from(std::io::Error::other(error))
            })?;
            setup_tray(app)?;

            // Ctrl + ` از هر جای ویندوز پنجره را نمایش/مخفی می‌کند.
            let shortcut = Shortcut::new(Some(Modifiers::CONTROL), Code::Backquote);
            if let Err(error) = app.global_shortcut().register(shortcut) {
                eprintln!("ثبت میان‌بر سراسری Ctrl+` ناموفق بود: {error}");
            }

            // اجرای خودکار با ویندوز این پرچم را می‌فرستد تا برنامه فقط در سینی بالا بیاید.
            if std::env::args().any(|argument| argument == "--hidden") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // بستن پنجره سرویس پس‌زمینه را نمی‌کشد؛ خروج کامل از منوی سینی است.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            // وضعیت کلی
            commands::snapshot::load_app_snapshot,
            // شناسه ساخت/نسخه (نسخه برنامه، شماره ساخت، Commit، کانال انتشار)
            commands::build_info::app_build_info,
            // مسیرها و تشخیص واقعی دیسک
            commands::files::inspect_path,
            commands::files::inspect_paths,
            commands::files::reveal_path,
            commands::files::open_external_url,
            commands::files::reconcile_moved_status,
            // پروکسی محلی VLESS
            commands::proxy::get_proxy_settings,
            commands::proxy::save_proxy_settings,
            commands::proxy::proxy_status,
            commands::proxy::proxy_start,
            commands::proxy::proxy_stop,
            commands::proxy::proxy_download_core,
            // غنی‌سازی فوری TMDb (پوستر/تریلر)
            commands::enrichment::enrich_media_lookup,
            // دانلود تریلر با yt-dlp
            commands::trailers::ytdlp_status,
            commands::trailers::ytdlp_download,
            commands::trailers::download_trailer_for_media,
            commands::trailers::download_trailer_to_path,
            // پل افزونه مرورگر
            commands::extension_bridge::extension_bridge_status,
            commands::extension_bridge::extension_bridge_restart,
            commands::extension_bridge::save_extension_port,
            commands::extension_bridge::list_extractor_scripts,
            commands::extension_bridge::save_extractor_script,
            commands::extension_bridge::delete_extractor_script,
            commands::extension_bridge::list_extension_captures,
            commands::extension_bridge::delete_extension_capture,
            commands::extension_bridge::mark_extension_capture_consumed,
            commands::extension_bridge::list_extension_queue,
            commands::extension_bridge::queue_media_for_extension,
            commands::extension_bridge::remove_extension_queue,
            // اسکرپر فیلم‌۲مدیا و پایگاه‌داده آن
            commands::film2media::f2m_status,
            commands::film2media::f2m_run_update,
            commands::film2media::f2m_cancel,
            commands::film2media::f2m_import,
            commands::film2media::f2m_list_items,
            commands::film2media::f2m_item_detail,
            commands::film2media::f2m_latest_captcha,
            commands::film2media::f2m_submit_captcha,
            // ایندکس کامل کاتالوگ (فیلم‌۲مدیا + زردفیلم)
            commands::catalog::catalog_status,
            commands::catalog::catalog_run,
            commands::catalog::catalog_sync,
            commands::catalog::scraper_plugins_list,
            commands::catalog::scraper_plugin_import,
            commands::catalog::scraper_plugin_delete,
            commands::catalog::catalog_storage_report,
            commands::catalog::catalog_errors,
            commands::catalog::catalog_errors_retry,
            commands::catalog::catalog_set_storage_dir,
            commands::catalog::catalog_pick_storage_dir,
            commands::catalog::catalog_clean_legacy_storage,
            commands::catalog::catalog_repair_run,
            commands::catalog::catalog_fix_metadata,
            commands::catalog::catalog_match_url,
            commands::catalog::catalog_import_url,
            commands::catalog::catalog_title_links,
            commands::catalog::catalog_queue_download,
            commands::catalog::catalog_download_queue_list,
            commands::catalog::get_site_proxy_settings,
            commands::catalog::save_site_proxy_settings,
            commands::catalog::catalog_people_list,
            commands::catalog::catalog_people_merge,
            // آرشیو
            commands::media::load_library,
            commands::media::load_library_archive,
            commands::media::save_library,
            commands::media::upsert_media_item,
            commands::media::delete_media_item,
            commands::media::search_media,
            commands::media::reorder_media,
            // مدیریت داده مرکزی (Phase 1): مسیر معتبر کاتالوگ، هویت درایو، سلامت، پشتیبان
            commands::data_manager::data_manager_status,
            commands::data_manager::data_manager_check_integrity,
            commands::data_manager::data_manager_select_catalog_dir,
            commands::data_manager::data_manager_pick_catalog_dir,
            commands::data_manager::data_manager_bind_volume,
            commands::data_manager::data_manager_backup_catalog,
            // Organizer: شناسایی از کاتالوگ آفلاین اسکرپر (فقط‌خواندنی)
            commands::organizer::organizer_catalog_info,
            commands::organizer::organizer_identify_media,
            commands::organizer::organizer_scan_sources,
            commands::organizer::organizer_scan_cancel,
            // Phase 2: اسکن افزایشی کتابخانه
            commands::library_scanner::library_scan_start,
            commands::library_scanner::library_scan_cancel,
            commands::library_scanner::library_scan_status,
            commands::library_scanner::library_scan_history,
            commands::library_scanner::library_scan_files,
            // Library Health Phase 1: بررسی فقط‌خواندنی سلامت کتابخانه
            commands::library_health::library_health_start,
            commands::library_health::library_health_cancel,
            commands::library_health::library_health_status,
            commands::library_health::library_health_history,
            commands::library_health::library_health_records,
            commands::library_health::library_health_record_detail,
            commands::library_health::library_health_confirm_path,
            commands::organizer::organizer_identify_batch,
            commands::organizer::organizer_catalog_search,
            commands::organizer::organizer_catalog_title,
            commands::organizer::organizer_load_state,
            commands::organizer::organizer_save_state,
            // هاردها و مسیریابی
            commands::drives::detect_system_drives,
            commands::drives::list_drives,
            commands::drives::get_storage_overview,
            commands::drives::compute_storage_plan,
            commands::drives::reserve_storage_job,
            commands::drives::cancel_storage_job,
            commands::drives::list_storage_jobs,
            // صف واقعی انتقال (پایدار، قابل بازیابی، هم‌زمانی بر اساس دیسک فیزیکی)
            commands::transfer_queue::enqueue_transfer_job,
            commands::transfer_queue::list_transfer_jobs,
            commands::transfer_queue::start_transfer_queue,
            commands::transfer_queue::pause_transfer_queue,
            commands::transfer_queue::pause_transfer_job,
            commands::transfer_queue::resume_transfer_job,
            commands::transfer_queue::skip_transfer_current_file,
            commands::transfer_queue::skip_transfer_job,
            commands::transfer_queue::cancel_transfer_job,
            commands::transfer_queue::retry_transfer_job,
            commands::transfer_queue::retry_failed_transfer_files,
            commands::transfer_queue::clear_completed_transfer_jobs,
            commands::transfer_queue::set_transfer_job_priority,
            commands::transfer_queue::open_transfer_destination,
            // سطل بازیافت داخلی (بازیابی/حذف دائمی با تأیید صریح)
            commands::trash::trash_list_items,
            commands::trash::trash_restore_item,
            commands::trash::trash_purge_item,
            commands::trash::trash_purge_items,
            commands::drives::save_drive_config,
            commands::drives::delete_drive,
            commands::drives::compute_routing_plan,
            // اسکن
            commands::scanner::scan_movie_file,
            commands::scanner::scan_series_folder,
            commands::scanner::scan_media_path,
            commands::scanner::pick_media_folder,
            commands::scanner::pick_media_file,
            commands::scanner::pick_directory,
            // انتقال اتمیک
            commands::mover::move_media_to_drive,
            commands::mover::add_new_episodes,
            commands::mover::download_media_assets,
            // پوشه‌های خام / Inbox با اسکن و تأیید کاربر
            commands::inbox::list_inbox_folders,
            commands::inbox::set_inbox_folders,
            commands::inbox::scan_inbox_folders,
            commands::inbox::transfer_inbox_items,
            // پخش تمام‌صفحه فیلم و تریلر
            commands::playback::resolve_playback_sources,
            // بازیگران
            commands::actors::list_actors,
            commands::actors::upsert_actor,
            commands::actors::delete_actor,
            commands::actors::reorder_actors,
            commands::actors::filter_works_by_actor,
            commands::actors::sync_actors_from_library,
            // HTML و TMDB
            commands::html_parser::parse_saved_html,
            commands::html_parser::pick_html_file,
            commands::tmdb::tmdb_status,
            commands::tmdb::tmdb_search,
            commands::tmdb::tmdb_details,
            commands::tmdb::tmdb_person_search,
            commands::tmdb::tmdb_person_details,
            commands::tmdb::tmdb_search_and_fetch,
            // تنظیمات و الگوهای سایت
            commands::settings::set_tmdb_api_key,
            commands::settings::get_app_paths,
            // اجرا در پس‌زمینه و استارت‌آپ ویندوز
            commands::background::get_autostart_enabled,
            commands::background::set_autostart_enabled,
            commands::site_profiles::list_site_profiles,
            commands::site_profiles::save_site_profiles,
            commands::site_profiles::delete_site_profile,
        ])
        .build(tauri::generate_context!())
        .expect("خطا در ساخت برنامه سینماتک مک");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            let _ = commands::proxy::stop(&state);
        }
    });
}
