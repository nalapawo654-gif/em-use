#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod account;
mod antigravity;
mod antigravity_desktop;
mod antigravity_setup;
mod quota_link;
mod auto_reply;
mod calendar;
mod codex;
mod desktop_world;
mod dongdong;
mod message_panel_focus;
mod message_popup;
mod message_reading;
mod message_source;
mod messages;
mod model;
mod codex_intro;
mod storage;
mod updates;
mod windows;
use model::now;
use serde_json::{json, Value};
use std::{collections::HashSet, sync::Mutex, time::Duration};
use tauri::{Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
const CODEX_INTRO_MIGRATION: &str = "codex-intro-default-on.json";
const PORTAL: &str = "https://aihub.eastmoney.com/personal";
const RELEASES: &str = "http://172.27.12.77:5500/em-use/";
struct Runtime {
    antigravity_link: Option<uuid::Uuid>,
    desktop_poll: quota_link::DesktopPoll,
    state: Value,
    auth: Option<Value>,
    login_mode: account::LoginMode,
    login_id: String,
    dong_fingerprint: Option<String>,
    generation: u64,
    last_refresh: i64,
    next_attempt: i64,
    failures: u32,
    gesture: Option<windows::Gesture>,
    counter: u64,
    notified: HashSet<String>,
}
struct Shared {
    codex: Mutex<codex::Hub>,
    inner: Mutex<Runtime>,
    settings_gate: tokio::sync::Mutex<()>,
    http: reqwest::Client,
    update: tokio::sync::Mutex<Option<tauri_plugin_updater::Update>>,
    #[cfg(not(target_os = "macos"))]
    update_notified: Mutex<HashSet<String>>,
    messages: Mutex<messages::Hub>,
    auto_reply: Mutex<auto_reply::Engine>,
    reading: Mutex<message_reading::Cache>,
    calendar: Mutex<calendar::Hub>,
    message_toast: Mutex<Option<Value>>,
}
fn shared(app: &tauri::AppHandle) -> tauri::State<'_, Shared> {
    app.state::<Shared>()
}
fn snapshot(app: &tauri::AppHandle) -> Value {
    let mut state = shared(app).inner.lock().unwrap().state.clone();
    state["codex"] = codex::view(&shared(app).codex.lock().unwrap());
    state["calendar"] = shared(app)
        .calendar
        .lock()
        .unwrap()
        .view(state["settings"]["calendarPreview"] != false);
    state["messages"] = shared(app).messages.lock().unwrap().view(
        state["settings"]["messagePreview"] != false,
        state["settings"]["messagePausedUntil"]
            .as_i64()
            .unwrap_or(0),
    );
    state["autoReply"] = shared(app)
        .auto_reply
        .lock()
        .unwrap()
        .view(state["settings"]["messagePreview"] != false);
    state["messageToast"] = shared(app)
        .message_toast
        .lock()
        .unwrap()
        .clone()
        .unwrap_or(Value::Null);
    state
}
fn publish(app: &tauri::AppHandle) {
    let s = snapshot(app);
    for label in [
        "widget",
        "settings",
        "messages",
        "message-toast",
        "calendar",
        "calendar-toast",
    ] {
        let _ = app.emit_to(label, "state:changed", &s);
    }
}
fn trusted(w: &WebviewWindow) -> Result<(), String> {
    let url = w.url().map_err(|e| e.to_string())?;
    let local = matches!(url.scheme(), "tauri" | "https" | "http")
        && (url.host_str() == Some("tauri.localhost")
            || url.scheme() == "tauri"
            || (cfg!(debug_assertions)
                && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
                && url.port() == Some(5174)));
    if matches!(
        w.label(),
        "widget" | "settings" | "messages" | "message-toast" | "calendar" | "calendar-toast"
    ) && local
    {
        Ok(())
    } else {
        Err("Untrusted window".into())
    }
}
#[tauri::command]
async fn desktop(
    window: WebviewWindow,
    app: tauri::AppHandle,
    action: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    trusted(&window)?;
    if window.label() == "messages"
        && !matches!(
            action.as_str(),
            "getState"
                | "ackMessages"
                | "clearMessages"
                | "messageConversations"
                | "messageHistory"
                | "messageImage"
                | "readMessages"
                | "openDongdong"
                | "hide"
        )
    {
        return Err("Message panel action unavailable".into());
    }
    if window.label() == "message-toast"
        && !matches!(action.as_str(), "getState" | "openMessagePanel" | "hide")
    {
        return Err("Message toast action unavailable".into());
    }
    if matches!(window.label(), "calendar" | "calendar-toast")
        && !matches!(
            action.as_str(),
            "getState"
                | "refreshCalendar"
                | "respondCalendar"
                | "openCalendar"
                | "hide"
                | "openDongdong"
        )
    {
        return Err("Calendar window action unavailable".into());
    }
    let p = payload.unwrap_or(Value::Null);
    match action.as_str() {
        "worldFeed" | "worldRetry" => {
            if !matches!(window.label(), "widget" | "settings") {
                return Err("请在设置中操作桌面世界".into());
            }
            desktop_world::command(&app, &action).await?;
        }
        "getState" => return Ok(snapshot(&app)),
        "searchReplyUsers" => {
            if window.label() != "settings" {
                return Err("请在消息设置中搜索联系人".into());
            }
            return auto_reply::search(&app, &p).await;
        }
        "configureAutoReply" => {
            if window.label() != "settings" {
                return Err("请在消息设置中配置自动回复".into());
            }
            auto_reply::configure(&app, &p)?;
        }
        "refreshCalendar" => calendar::refresh(&app),
        "calendarUi" => calendar::ui(&app, p["blocked"] == true),
        "respondCalendar" => calendar::respond(&app, &p)?,
        "openCalendar" => {
            windows::calendar_popup(&app, true)?;
            calendar::dismiss(&app);
        }
        "calendarNotificationPermission" => {
            use tauri_plugin_notification::NotificationExt;
            let _ = app
                .notification()
                .request_permission()
                .map_err(|_| "无法申请通知权限")?;
        }
        "login" => {
            if p.is_null() && snapshot(&app)["settings"]["quotaSource"] != "eastmoney" {
                windows::open_accounts(&app)?;
            } else {
                account::login(&app, p.as_str()).await?;
            }
        }
        "refresh" => refresh_selected(app.clone()).await,
        "refreshCodex" => codex::refresh(app.clone(), true).await,
        "logout" => account::logout(&app)?,
        "settings" => windows::apply_settings(&app, p).await?,
        "openSettings" => windows::open_settings(&app)?,
        "openUpdates" => windows::open_updates(&app)?,
        "openMessagePanel" => {
            if let Some(w) = app.get_webview_window("calendar") {
                let _ = w.close();
            }
            calendar::dismiss(&app);
            windows::message_panel(&app).await?;
        }
        "showMessageToast" => windows::message_toast(&app, &p).await?,
        "hideMessageToast" => windows::hide_message_toast(&app, false),
        "openMessages" => windows::open_messages(&app)?,
        "openDongdong" => messages::open_dongdong(&app, &p)?,
        "messageConversations" | "messageHistory" | "messageImage" | "readMessages" => {
            if !matches!(window.label(), "messages" | "settings") {
                return Err("请在消息窗口查看正文".into());
            }
            if action == "readMessages"
                && (!window.is_visible().unwrap_or(false)
                    || !windows::message_panel_is_focused(&window).unwrap_or(false))
            {
                return Err("请在前台阅读消息后同步已读".into());
            }
            return match action.as_str() {
                "messageConversations" => message_reading::conversations(&app, &p),
                "messageHistory" => message_reading::history(&app, &p).await,
                "messageImage" => message_reading::image(&app, &p).await,
                _ => message_reading::read(&app, &p).await,
            };
        }
        "ackMessages" => messages::acknowledge(&app, &p)?,
        "clearMessages" => messages::clear_reminders(&app, &p)?,
        "hide" => {
            if window.label() == "calendar-toast" {
                calendar::dismiss(&app);
            } else if window.label() == "calendar" {
                window.close().map_err(|e| e.to_string())?;
            } else if window.label() == "message-toast" {
                windows::hide_message_toast(&app, true);
            } else if window.label() == "messages" {
                window.close().map_err(|e| e.to_string())?;
            } else if window.label() == "widget" {
                windows::on_ui_thread(&app, windows::hide_widget).await?;
            } else {
                windows::hide_message_toast(&app, true);
                calendar::dismiss(&app);
                if let Some(w) = app.get_webview_window("calendar") {
                    let _ = w.close();
                }
                window.hide().map_err(|e| e.to_string())?;
            }
        }
        "quit" => app.exit(0),
        "openPortal" => {
            if snapshot(&app)["settings"]["quotaSource"] != "eastmoney" {
                windows::open_accounts(&app)?;
            } else {
                account::open_login(&app)?;
            }
        }
        "openCloudPortal" => account::open_login(&app)?,
        "openReleases" => app
            .opener()
            .open_url(RELEASES, None::<&str>)
            .map_err(|e| e.to_string())?,
        "beginGesture" | "moveGesture" | "endGesture" => {
            return windows::gesture_command(&app, &window, &action, p)
        }
        "screenshot" => {
            use base64::Engine;
            let encoded = p
                .as_str()
                .filter(|s| s.len() < 32 * 1024 * 1024)
                .ok_or("Invalid screenshot")?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| "Invalid PNG")?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Invalid PNG".into());
            }
            let file = app
                .dialog()
                .file()
                .set_file_name("EM-Use.png")
                .add_filter("PNG", &["png"])
                .blocking_save_file();
            if let Some(file) = file {
                let path = file.into_path().map_err(|e| e.to_string())?;
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                return Ok(json!(path.to_string_lossy()));
            }
        }
        _ => return Err("Unknown desktop action".into()),
    }
    Ok(Value::Null)
}
async fn refresh_selected(app: tauri::AppHandle) {
    let source = shared(&app).inner.lock().unwrap().state["settings"]["quotaSource"].clone();
    match source.as_str() {
        Some("codex") => codex::refresh(app, true).await,
        Some("antigravity" | "antigravity-desktop") => quota_link::refresh(&app, true).await,
        _ => account::refresh(app, true).await,
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if matches!(
        mode.as_ref().and_then(|v| v.to_str()),
        Some("--antigravity-statusline" | "--antigravity-title")
    ) {
        // The CLI pipes JSON here. Exit before creating windows, plugins or the single-instance lock.
        let path = args.next().map(std::path::PathBuf::from);
        let ok = path.is_some_and(|path| quota_link::capture_from_cli(&path));
        if mode.as_deref() == Some(std::ffi::OsStr::new("--antigravity-title")) {
            println!("Antigravity");
        }
        std::process::exit(if ok { 0 } else { 1 });
    }
    let state = json!({"status":"signed-out","quota":null,"message":"登录后，让小伙伴陪你看额度","syncing":false,"settings":model::contract()["defaults"],"version":env!("CARGO_PKG_VERSION"),"persistentLogin":false,"loginOpen":false,"updateMode":if cfg!(target_os = "macos") { "manual" } else { "automatic" },"update":{"status":"idle","message":"尚未检查更新"}});
    let mut state = state;
    state["desktopWorld"] = desktop_world::initial_state();
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            windows::show(app)
        }))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .manage(codex_intro::State::default())
        .manage(message_popup::MessagePopupGate::default())
        .manage(Shared {
            codex: Mutex::new(codex::Hub::default()),
            inner: Mutex::new(Runtime {
                state,
                antigravity_link: None,
                desktop_poll: Default::default(),
                auth: None,
                login_mode: account::LoginMode::SignedOut,
                login_id: String::new(),
                dong_fingerprint: None,
                generation: 0,
                last_refresh: 0,
                next_attempt: 0,
                failures: 0,
                gesture: None,
                counter: 0,
                notified: HashSet::new(),
            }),
            settings_gate: tokio::sync::Mutex::new(()),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            update: tokio::sync::Mutex::new(None),
            #[cfg(not(target_os = "macos"))]
            update_notified: Mutex::new(HashSet::new()),
            messages: Mutex::new(messages::Hub::default()),
            auto_reply: Mutex::new(auto_reply::Engine::default()),
            reading: Mutex::new(message_reading::Cache::default()),
            calendar: Mutex::new(calendar::Hub::default()),
            message_toast: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            desktop,
            desktop_world::world_event,
            account::auth_candidate,
            updates::check_update,
            updates::install_update,
            updates::dismiss_update
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            {
                let sh = shared(&handle);
                let mut r = sh.inner.lock().unwrap();
                if let Some(saved) = storage::read(&handle, "preferences.json") {
                    let mut valid = model::validate(&saved);
                    model::migrate_codex_intro(&mut valid, storage::read(&handle, CODEX_INTRO_MIGRATION).is_some());
                    if valid.get("windowWidth").is_none() {
                        if let Some(size) = valid["size"].as_str() {
                            r.state["settings"]["windowWidth"] =
                                model::contract()["presets"][size].clone();
                        }
                    }
                    model::merge(&mut r.state["settings"], &valid);
                    r.antigravity_link = quota_link::saved_link(&saved);
                }
                r.state["antigravity"] = quota_link::empty_state(&r.state["settings"]["quotaSource"]);
                r.state["settings"]["clickThrough"] = json!(false);
            }
            let _ = storage::write(&handle, CODEX_INTRO_MIGRATION, &json!(true));
            updates::restore_notice(&handle);
            account::restore(&handle);
            codex::start(handle.clone());
            windows::setup(app)?;
            codex_intro::configure(&handle);
            desktop_world::start(&handle);
            messages::start(handle.clone());
            calendar::start(handle.clone());
            #[cfg(not(target_os = "macos"))]
            tauri::async_runtime::spawn(updates::watch_updates(handle.clone()));
            tauri::async_runtime::spawn(async move {
                tokio::join!(account::refresh(handle.clone(), true), quota_link::startup(&handle));
                let mut last = now();
                loop {
                    tokio::time::sleep(Duration::from_secs(15)).await;
                    {
                        let sh = shared(&handle);
                        let mut r = sh.inner.lock().unwrap();
                        if now() - last > 45_000 || model::day(now()) != model::day(last) {
                            r.next_attempt = 0;
                        }
                        account::reconcile(&mut r);
                    }
                    last = now();
                    publish(&handle);
                    windows::maintain(&handle);
                    tokio::join!(account::refresh(handle.clone(), false), quota_link::refresh(&handle, false));
                }
            });
            Ok(())
        })
        .on_window_event(|w, event| {
            let app = w.app_handle();
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } if w.label() == "widget" => {
                    api.prevent_close();
                    let _ = windows::hide_widget(app);
                }
                tauri::WindowEvent::Focused(false) if w.label() == "widget" => {
                    let _ = windows::end_gesture(app, None);
                }
                tauri::WindowEvent::Destroyed if w.label() == "calendar" => {
                    let _ = app.emit_to("widget", "calendar:closed", ());
                }
                tauri::WindowEvent::Destroyed if w.label() == "messages" => {
                    let _ = app.emit_to("widget", "messages:closed", ());
                }
                tauri::WindowEvent::Destroyed if w.label() == "login" => {
                    account::login_closed(app);
                }
                _ => (),
            }
        })
        .build(tauri::generate_context!())
        .expect("EM Use 启动失败")
        .run(|_app, _event| {
            if matches!(_event, tauri::RunEvent::Exit) {
                codex_intro::shutdown(_app);
            }
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                windows::show(_app);
            }
        });
}
