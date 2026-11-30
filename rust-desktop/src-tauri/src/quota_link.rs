use crate::{
    antigravity, antigravity_desktop, antigravity_setup, now, publish, shared, storage,
    Runtime,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::AppHandle;
use uuid::Uuid;

const SOURCE: &str = "antigravity";
pub const DESKTOP_SOURCE: &str = "antigravity-desktop";
const IDENTIFIER: &str = "com.wantwant123.emuse.rust";

#[derive(Default)]
pub struct DesktopPoll {
    generation: u64,
    running: bool,
    next_read: i64,
}

pub fn empty_state(source: &Value) -> Value {
    if source == DESKTOP_SOURCE {
        json!({"status":"connecting","syncing":false,"message":"正在连接本机 Antigravity 桌面端","account":null,"quota":null})
    } else {
        json!({"status":"signed-out","syncing":false,"message":"尚未连接 Antigravity CLI","account":null,"quota":null})
    }
}

pub fn saved_link(prefs: &Value) -> Option<Uuid> {
    if prefs["quotaSource"] != SOURCE {
        return None;
    }
    prefs["antigravityLinkId"].as_str()?.parse().ok()
}

fn snapshot_path(dir: &Path, id: Uuid) -> PathBuf {
    dir.join(SOURCE).join(id.to_string()).join("quota.json")
}

pub fn capture_from_cli(path: &Path) -> bool {
    let Some(dir) = dirs::data_dir().map(|p| p.join(IDENTIFIER)) else {
        return false;
    };
    capture_if_selected(&dir, path, std::io::stdin().lock()).is_ok()
}

fn capture_if_selected(
    dir: &Path,
    path: &Path,
    input: impl std::io::Read,
) -> std::io::Result<bool> {
    // A disconnected CLI may keep invoking its old hook until it exits. Ignore it
    // successfully so the CLI does not report repeated callback failures.
    let file = match fs::File::open(dir.join("preferences.json")) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let settings: Value = serde_json::from_reader(file)?;
    if saved_link(&settings).is_none_or(|id| path != snapshot_path(dir, id)) {
        return Ok(false);
    }
    antigravity::capture(input, path)?;
    Ok(true)
}

fn preferences(settings: &Value, link: Option<Uuid>) -> Value {
    let mut saved = settings.clone();
    if let Some(id) = link {
        saved["antigravityLinkId"] = json!(id.to_string());
    }
    saved
}

pub fn save_preferences(app: &AppHandle, r: &Runtime) -> Result<(), String> {
    storage::write(
        app,
        "preferences.json",
        &preferences(&r.state["settings"], r.antigravity_link),
    )
}

fn remove_snapshot(path: &Path) {
    // Retire the private, per-connection directory as a unit. A callback which
    // already passed the preferences check cannot publish into a reused path.
    if let Some(parent) = path.parent() {
        let retired = parent.with_extension("disconnected");
        if fs::rename(parent, &retired).is_ok() {
            let _ = fs::remove_dir_all(retired);
            return;
        }
    }
    let _ = fs::remove_file(path);
    if let Some(parent) = path.parent() {
        let _ = fs::remove_file(parent.join("capture.lock"));
        let _ = fs::remove_file(parent.join("statusline-owner.json"));
        let _ = fs::remove_dir(parent);
    }
}

/// Called with the runtime locked. A source selection, its callback destination
/// and the preference written by window resizing always describe the same link.
pub fn apply(app: &AppHandle, r: &mut Runtime, settings: Value) -> Result<(), String> {
    let dir = storage::dir(app)?;
    let changed = r.state["settings"]["quotaSource"] != settings["quotaSource"];
    let old = r.antigravity_link;
    let new = (settings["quotaSource"] == SOURCE).then(|| old.unwrap_or_else(Uuid::new_v4));
    if new == old {
        storage::write(app, "preferences.json", &preferences(&settings, new))?;
    } else if let Some(id) = new {
        let path = snapshot_path(&dir, id);
        fs::create_dir_all(path.parent().unwrap()).map_err(|_| "无法创建 Antigravity 额度目录")?;
        // Persist the destination before exposing a hook. On an interrupted install
        // startup can complete the same connection without orphaning a CLI command.
        if let Err(e) = storage::write(app, "preferences.json", &preferences(&settings, new)) {
            remove_snapshot(&path);
            return Err(e);
        }
        if let Err(e) = antigravity_setup::install(&path) {
            save_preferences(app, r)?;
            remove_snapshot(&path);
            return Err(e);
        }
    } else if let Some(id) = old {
        let path = snapshot_path(&dir, id);
        antigravity_setup::uninstall(&path)?;
        if let Err(e) = storage::write(app, "preferences.json", &preferences(&settings, None)) {
            antigravity_setup::install(&path)?;
            return Err(e);
        }
        remove_snapshot(&path);
    }
    if changed && r.state["settings"]["quotaSource"] == DESKTOP_SOURCE {
        antigravity_desktop::cancel();
    }
    r.antigravity_link = new;
    r.state["settings"] = settings;
    if changed || old != new {
        r.desktop_poll = DesktopPoll {
            generation: r.desktop_poll.generation + 1,
            ..Default::default()
        };
        r.state["antigravity"] = match new {
            Some(id) => local_state(&snapshot_path(&dir, id)),
            None => empty_state(&r.state["settings"]["quotaSource"]),
        };
    }
    Ok(())
}

fn local_state(path: &Path) -> Value {
    match antigravity::read(path) {
        Ok((account, quota)) => {
            let any_quota = quota["buckets"].as_array().is_some_and(|buckets| {
                buckets.iter().any(|b| {
                    b["disabled"] != true
                        && (b["percent"].is_number() || b["remainingAmount"].is_number())
                })
            });
            let (status, message) = if !any_quota {
                ("unavailable", "已连接账户，CLI 暂无可用额度窗口")
            } else if antigravity::is_stale(&quota, now()) {
                (
                    "stale",
                    "上次上报的数据待更新，请在 Antigravity CLI 中运行 /usage",
                )
            } else {
                ("ready", "已读取 Antigravity CLI 的额度")
            };
            json!({"status":status,"message":message,"syncing":false,"account":account,"quota":quota})
        }
        Err((status, message)) => {
            json!({"status":status,"message":message,"syncing":false,"account":null,"quota":null})
        }
    }
}

fn desktop_result(mut result: Value, last: &Value, time: i64) -> Value {
    let idle = matches!(
        result["desktopReadResult"].as_str(),
        Some("busy" | "sidebar")
    );
    let same_account = last["account"]["id"].as_str().is_some()
        && last["account"]["id"] == result["account"]["id"];
    let pending = result["desktopReadResult"] == "quota-pending" && same_account;
    let recent = last["quota"]["source"] == DESKTOP_SOURCE
        && last["quota"]["receivedAt"]
            .as_i64()
            .is_some_and(|at| (0..600_000).contains(&time.saturating_sub(at)));
    if !recent || !(pending || idle && (result["account"].is_null() || same_account)) {
        return result;
    }
    if last["quota"]["percent"].is_number() {
        result["status"] = json!("stale");
        result["message"] = json!("显示最近一次读到的额度，等待桌面端更新");
        result["account"] = last["account"].clone();
        result["quota"] = last["quota"].clone();
    } else if idle {
        // No percentage has ever been observed for this account. Retain the
        // pending explanation without turning an empty reading into stale data.
        for key in ["status", "message", "account", "quota"] {
            result[key] = last[key].clone();
        }
    }
    result
}

async fn read_desktop(app: &AppHandle, user_request: bool) {
    let (ticket, mode) = {
        let sh = shared(app);
        let mut r = sh.inner.lock().unwrap();
        if r.state["settings"]["quotaSource"] != DESKTOP_SOURCE || r.desktop_poll.running {
            return;
        }
        r.desktop_poll.running = true;
        if user_request {
            r.state["antigravity"]["syncing"] = json!(true);
        }
        let mode = if user_request {
            1
        } else if now() >= r.desktop_poll.next_read {
            2
        } else {
            0
        };
        (r.desktop_poll.generation, mode)
    };
    if user_request {
        publish(app);
    }
    let result = tauri::async_runtime::spawn_blocking(move || antigravity_desktop::read(mode))
        .await.unwrap_or_else(|_| json!({"desktopReadResult":"unavailable","status":"unavailable",
        "message":"无法读取 Antigravity 桌面窗口，请稍后重试","syncing":false,"account":null,"quota":null}));
    {
        let sh = shared(app);
        let mut r = sh.inner.lock().unwrap();
        if r.state["settings"]["quotaSource"] != DESKTOP_SOURCE
            || r.desktop_poll.generation != ticket
        {
            return;
        }
        r.desktop_poll.running = false;
        let time = now();
        if mode != 0 {
            r.desktop_poll.next_read = time
                + if result["desktopReadResult"] == "sample" {
                    120_000
                } else {
                    15_000
                };
        }
        r.state["antigravity"] = desktop_result(result, &r.state["antigravity"], time);
    }
    publish(app);
}

pub async fn startup(app: &AppHandle) {
    let desktop =
        shared(app).inner.lock().unwrap().state["settings"]["quotaSource"] == DESKTOP_SOURCE;
    refresh(app, !desktop).await;
}

pub async fn refresh(app: &AppHandle, force: bool) {
    if shared(app).inner.lock().unwrap().state["settings"]["quotaSource"] == DESKTOP_SOURCE {
        read_desktop(app, force).await;
        return;
    }
    let local = {
        let sh = shared(app);
        let mut r = sh.inner.lock().unwrap();
        if r.state["settings"]["quotaSource"] == SOURCE {
            r.state["antigravity"] = match (storage::dir(app), r.antigravity_link) {
                (Ok(dir), Some(id)) => {
                    let path = snapshot_path(&dir, id);
                    // At startup and on an explicit retry, repair a moved app or an
                    // interrupted install. Ordinary polling only reads local snapshots.
                    if force {
                        match antigravity_setup::install(&path) {
                            Ok(()) => local_state(&path),
                            Err(message) => json!({"status":"unavailable","message":message,
                                "setupFailed":true,"syncing":false,"account":null,"quota":null}),
                        }
                    } else if r.state["antigravity"]["setupFailed"] == true {
                        return;
                    } else {
                        local_state(&path)
                    }
                }
                _ => {
                    json!({"status":"unavailable","message":"请重新选择 Antigravity 以恢复联动","syncing":false,"account":null,"quota":null})
                }
            };
            true
        } else {
            false
        }
    };
    if local {
        publish(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busy_desktop_keeps_only_a_recent_sample_and_lost_identity_clears_it() {
        let sample = json!({"status":"ready","account":{"id":"first@example.test"},
            "quota":{"source":DESKTOP_SOURCE,"receivedAt":1_000_000,"percent":36}});
        let busy =
            json!({"desktopReadResult":"busy","account":null,"quota":null,"status":"connecting"});
        assert_eq!(
            desktop_result(busy.clone(), &sample, 1_060_000)["quota"]["percent"],
            36
        );
        assert_eq!(
            desktop_result(busy.clone(), &sample, 1_250_000)["status"],
            "stale"
        );
        assert!(desktop_result(busy.clone(), &sample, 1_600_000)["quota"].is_null());
        for reason in [
            "permission",
            "window-unavailable",
            "closed",
            "waiting",
            "settings-in-use",
            "signed-out",
            "unavailable",
        ] {
            let mut result = busy.clone();
            result["desktopReadResult"] = json!(reason);
            assert!(desktop_result(result, &sample, 1_000_005)["account"].is_null());
        }
        let mut switched = busy;
        switched["account"] = json!({"id":"second@example.test"});
        assert!(desktop_result(switched, &sample, 1_000_005)["quota"].is_null());
    }

    #[test]
    fn pending_quota_retries_without_erasing_a_recent_reading_for_the_same_account() {
        let pending = json!({"desktopReadResult":"quota-pending","status":"connecting","message":"等待模型额度",
            "account":{"id":"current@example.test"},"quota":{"source":DESKTOP_SOURCE,"receivedAt":2000,"percent":null,"buckets":[]}});
        let mut last = pending.clone();
        last["quota"]["receivedAt"] = json!(1000);
        last["quota"]["percent"] = json!(0);
        let cached = desktop_result(pending.clone(), &last, 2000);
        assert_eq!(cached["status"], "stale");
        assert_eq!(cached["quota"]["percent"], 0);
        assert_eq!(cached["quota"]["receivedAt"], 1000);
        assert_eq!(cached["desktopReadResult"], "quota-pending");
        let idle = json!({"desktopReadResult":"sidebar","account":null,"quota":null});
        let first = desktop_result(idle, &pending, 3000);
        assert_eq!(first["status"], "connecting");
        assert_eq!(first["message"], "等待模型额度");
        assert!(first["quota"]["percent"].is_null());
        last["account"]["id"] = json!("other@example.test");
        assert_eq!(desktop_result(pending.clone(), &last, 2000), pending);
    }

    #[test]
    fn only_the_selected_connection_survives_a_preferences_round_trip() {
        let id = Uuid::new_v4();
        let settings = json!({"quotaSource":"antigravity","windowWidth":410});
        assert_eq!(saved_link(&preferences(&settings, Some(id))), Some(id));
        assert_eq!(
            saved_link(&preferences(&json!({"quotaSource":"eastmoney"}), Some(id))),
            None
        );
        assert_eq!(
            saved_link(&json!({"quotaSource":"antigravity","antigravityLinkId":"../elsewhere"})),
            None
        );
        assert_eq!(saved_link(&json!({"windowWidth":300})), None);
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], IDENTIFIER);
    }

    #[test]
    fn new_account_without_quota_supersedes_previous_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quota.json");
        assert_eq!(local_state(&path)["status"], "connecting");
        for (email, quotas, status) in [
            (
                "first@example.test",
                json!({"gemini-5h":{"remaining_fraction":0}}),
                "ready",
            ),
            ("second@example.test", json!({}), "unavailable"),
        ] {
            let input = json!({"product":"antigravity","email":email,"quota":quotas});
            antigravity::capture(input.to_string().as_bytes(), &path).unwrap();
            let state = local_state(&path);
            assert_eq!(state["account"]["id"], email);
            assert_eq!(state["status"], status);
        }
        assert!(local_state(&path)["quota"]["percent"].is_null());
    }

    #[test]
    fn old_cli_callbacks_cannot_write_after_disconnect_or_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let id = Uuid::new_v4();
        let old = snapshot_path(root, id);
        let prefs = root.join("preferences.json");
        let input = br#"{"product":"antigravity","email":"pet@example.test","quota":{"gemini-5h":{"remaining_fraction":0.15}}}"#;
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(
            &prefs,
            preferences(&json!({"quotaSource":SOURCE}), Some(id)).to_string(),
        )
        .unwrap();
        assert!(capture_if_selected(root, &old, input.as_slice()).unwrap());
        assert_eq!(local_state(&old)["quota"]["percent"], 15.0);
        fs::write(&prefs, r#"{"quotaSource":"eastmoney"}"#).unwrap();
        remove_snapshot(&old);
        assert!(!capture_if_selected(root, &old, input.as_slice()).unwrap());
        let new_id = Uuid::new_v4();
        fs::write(
            &prefs,
            preferences(&json!({"quotaSource":SOURCE}), Some(new_id)).to_string(),
        )
        .unwrap();
        assert!(!capture_if_selected(root, &old, input.as_slice()).unwrap());
        assert!(!old.parent().unwrap().exists());
    }
}
