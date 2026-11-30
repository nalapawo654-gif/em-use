//! Map only the account and model quota controls of Antigravity's desktop Settings
//! window. Readings stay in memory and each sample contains one observed account.
use serde_json::{json, Value};

#[cfg(any(target_os = "macos", test))]
use chrono::{DateTime, SecondsFormat};
#[cfg(any(target_os = "macos", test))]
use regex::Regex;
#[cfg(any(target_os = "macos", test))]
use std::sync::LazyLock;

fn no_sample(reason: &str) -> Value {
    let (reason, status, message) = match reason {
        "closed" => ("closed", "connecting", "请打开 Antigravity 桌面端并登录"),
        "permission" => ("permission", "unavailable", "请在系统设置的「隐私与安全性 → 辅助功能」中允许 EM Use 读取 Antigravity 界面，然后重试"),
        "window-unavailable" => ("window-unavailable", "connecting", "暂时读不到 Antigravity 主窗口，请解锁 Mac 并打开桌面端窗口"),
        "waiting" => ("waiting", "connecting", "等待桌面端显示额度，可点击刷新读取 Antigravity 的模型设置"),
        "sidebar" => ("sidebar", "connecting", "已找到 Antigravity 窗口，将在空闲时读取额度，也可以立即刷新"),
        "settings-in-use" => ("settings-in-use", "connecting", "Antigravity 正在使用其他设置页面，请切到 Models，或关闭设置后刷新"),
        "signed-out" => ("signed-out", "signed-out", "请在 Antigravity 桌面端登录"),
        "busy" => ("busy", "connecting", "Antigravity 的设置窗口正被使用，请稍后刷新"),
        "unsupported" => ("unsupported", "unavailable", "Antigravity 桌面端联动目前支持 macOS"),
        _ => ("unavailable", "unavailable", "暂时无法读取 Antigravity 桌面端的账户与额度，请打开模型设置后重试"),
    };
    json!({"desktopReadResult":reason,"status":status,"syncing":false,"message":message,"account":null,"quota":null})
}

#[cfg(not(target_os = "macos"))]
pub fn read(_mode: i32) -> Value {
    no_sample("unsupported")
}

pub fn cancel() {
    #[cfg(target_os = "macos")]
    unsafe {
        extern "C" {
            fn emuse_antigravity_desktop_cancel();
        }
        emuse_antigravity_desktop_cancel();
    }
}

#[cfg(target_os = "macos")]
pub fn read(mode: i32) -> Value {
    use std::ffi::{c_char, c_void, CStr};
    extern "C" {
        fn emuse_antigravity_desktop_read(interactive: i32) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }
    // The native reader returns a new strdup allocation containing UTF-8 JSON.
    let ptr = unsafe { emuse_antigravity_desktop_read(mode) };
    if ptr.is_null() {
        return no_sample("unavailable");
    }
    let reply = unsafe {
        let result = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes());
        free(ptr.cast());
        result
    };
    match reply {
        Ok(data) => project(&data, chrono::Utc::now().timestamp_millis()),
        Err(_) => no_sample("unavailable"),
    }
}

#[cfg(any(target_os = "macos", test))]
fn plan_name(text: &str) -> Option<&str> {
    let label = text.trim().strip_prefix("Your plan:")?.trim();
    let plan = label.split(" You ").next()?.trim();
    (!plan.is_empty()
        && plan.len() <= 80
        && plan
            .chars()
            .all(|c| c.is_alphanumeric() || " -+()".contains(c)))
    .then_some(plan)
}

#[cfg(any(target_os = "macos", test))]
fn group_label(label: &str) -> Option<(&'static str, &'static str)> {
    match label.to_ascii_lowercase().as_str() {
        "gemini models" => Some(("gemini", "Gemini")),
        "claude and gpt models" => Some(("3p", "Claude / GPT")),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", test))]
fn reset_estimate(detail: &str, now: i64) -> Option<String> {
    let (_, duration) = detail.split_once("fully refresh in ")?;
    let duration = duration.trim_end_matches('.').replace(" and ", ", ");
    let mut seconds: i64 = 0;
    for part in duration.split(',') {
        let (number, unit) = part.trim().split_once(' ')?;
        let n: i64 = number.parse().ok().filter(|n| *n >= 0)?;
        let multiplier = match unit.trim().trim_end_matches('s') {
            "day" => 86_400,
            "hour" => 3_600,
            "minute" => 60,
            "second" => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(n.checked_mul(multiplier)?)?;
    }
    let timestamp = now.checked_add(seconds.checked_mul(1000)?)?;
    Some(DateTime::from_timestamp_millis(timestamp)?.to_rfc3339_opts(SecondsFormat::Secs, true))
}

#[cfg(any(target_os = "macos", test))]
fn project(reply: &Value, now: i64) -> Value {
    let result = reply["status"].as_str().unwrap_or("unavailable");
    if result != "sample" {
        return no_sample(result);
    }
    let Some(email) = reply["email"].as_str().map(str::trim).filter(|s| {
        s.len() <= 320
            && !s.chars().any(|c| c.is_control() || c.is_whitespace())
            && s.split_once('@').is_some_and(|(user, domain)| {
                !user.is_empty() && !domain.is_empty() && !domain.contains('@')
            })
    }) else {
        return no_sample("unavailable");
    };
    let mut account = json!({"id":email,"name":email});
    if let Some(plan) = reply["planText"].as_str().and_then(plan_name) {
        account["plan"] = json!(plan);
    }
    // Only accept a stand-alone percentage of a "Limit Remaining" control.
    // A description may mention consumed quota. Its percentages are never converted.
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(Weekly|Five Hour|5 Hour) Limit Remaining\s+(?:([^%]*\.)\s+)?([0-9]+(?:\.[0-9]+)?)\s*%$"
    ).unwrap()
    });
    let mut buckets = std::collections::BTreeMap::new();
    for group in reply["groups"].as_array().into_iter().flatten() {
        let Some((family, label)) = group["label"].as_str().and_then(|s| group_label(s.trim()))
        else {
            continue;
        };
        for row in group["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if row.len() > 2048 {
                continue;
            }
            let row = row.split_whitespace().collect::<Vec<_>>().join(" ");
            let Some(c) = ROW.captures(&row) else {
                continue;
            };
            let Some(pct) = c[3]
                .parse::<f64>()
                .ok()
                .filter(|p| (0.0..=100.0).contains(p))
            else {
                continue;
            };
            let (window, name) = if c[1].eq_ignore_ascii_case("weekly") {
                ("weekly", "每周")
            } else {
                ("5h", "5 小时")
            };
            let reset = c.get(2).and_then(|m| reset_estimate(m.as_str(), now));
            let id = format!("{family}-{window}");
            let bucket = json!({"id":id,"group":label,"name":name,"percent":pct,"disabled":false,"resetAt":reset,"resetApproximate":reset.is_some()});
            buckets.insert(id, bucket);
        }
    }
    let buckets = buckets.into_values().collect::<Vec<_>>();
    let percent = buckets
        .iter()
        .filter_map(|b| b["percent"].as_f64())
        .reduce(f64::min);
    let (read_result, status, message) = if percent.is_some() {
        ("sample", "ready", "已读取 Antigravity 桌面端的模型额度")
    } else {
        (
            "quota-pending",
            "connecting",
            "已识别桌面端账户，等待模型页显示剩余额度",
        )
    };
    json!({"desktopReadResult":read_result,"status":status,"syncing":false,"message":message,"account":account,
        "quota":{"source":"antigravity-desktop","receivedAt":now,"percent":percent,"buckets":buckets}})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(rows: &[&str]) -> Value {
        json!({"status":"sample","email":"pet@example.test","planText":"Your plan:  Google AI Pro You can upgrade to a Google AI Ultra plan to receive higher rate limits.","groups":[{"label":"Gemini Models","rows":rows}]})
    }

    #[test]
    fn reads_four_remaining_windows_and_relative_reset_estimates() {
        let mut report = sample(&[
            "Weekly Limit Remaining You have used some of your weekly limit, it will fully refresh in 6 days, 19 hours. 84%",
            "Five Hour Limit Remaining You have used some of your 5-hour limit, it will fully refresh in 40 minutes. 36%"
        ]);
        report["groups"]
            .as_array_mut()
            .unwrap()
            .push(json!({"label":"Claude and GPT models","rows":[
            "Weekly Limit Remaining 0%", "5 Hour Limit Remaining 100%"]}));
        let state = project(&report, 0);
        assert_eq!(state["status"], "ready");
        assert_eq!(state["account"]["plan"], "Google AI Pro");
        assert_eq!(state["quota"]["percent"], 0.);
        let buckets = state["quota"]["buckets"].as_array().unwrap();
        assert_eq!(buckets.len(), 4);
        let bucket = |id: &str| buckets.iter().find(|b| b["id"] == id).unwrap();
        assert_eq!(bucket("gemini-weekly")["percent"], 84.);
        assert_eq!(bucket("gemini-weekly")["resetAt"], "1970-01-07T19:00:00Z");
        assert_eq!(bucket("gemini-5h")["resetAt"], "1970-01-01T00:40:00Z");
        assert_eq!(bucket("3p-5h")["percent"], 100.);
        assert!(bucket("3p-5h")["resetAt"].is_null());
    }

    #[test]
    fn rejects_usage_unknown_and_invalid_percentages() {
        let mut report = sample(&[
            "Weekly Limit Remaining 15.5%",
            "Weekly Limit Used 33%",
            "Five Hour Limit Remaining You have used 23%",
            "Five Hour Limit Remaining -15%",
            "Five Hour Limit Remaining 101%",
        ]);
        let state = project(&report, 0);
        assert_eq!(state["quota"]["percent"], 15.5);
        assert_eq!(state["quota"]["buckets"].as_array().unwrap().len(), 1);
        report["groups"][0]["rows"] = json!(["Weekly Limit Used 100%"]);
        let state = project(&report, 0);
        assert_eq!(state["desktopReadResult"], "quota-pending");
        assert_eq!(state["status"], "connecting");
        assert!(state["quota"]["percent"].is_null());
        assert_eq!(state["account"]["id"], "pet@example.test");
    }

    #[test]
    fn requires_identity_from_the_same_sample_and_clears_errors() {
        let mut report = sample(&["Five Hour Limit Remaining 15%"]);
        report["email"] = Value::Null;
        assert!(project(&report, 0)["quota"].is_null());
        report["email"] = json!("changed@example.test");
        assert_eq!(project(&report, 0)["account"]["id"], "changed@example.test");
        for reason in [
            "permission",
            "window-unavailable",
            "closed",
            "waiting",
            "sidebar",
            "settings-in-use",
            "busy",
            "unavailable",
            "signed-out",
        ] {
            report["status"] = json!(reason);
            let state = project(&report, 0);
            assert_eq!(state["desktopReadResult"], reason);
            assert!(state["account"].is_null());
            assert!(state["quota"].is_null());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Requires an authorized local macOS process and Antigravity Settings → Models already open"]
    fn real_desktop_models_passive_read() {
        assert_real_sample(&read(0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Requires an authorized local macOS process and Antigravity open on a conversation"]
    fn real_desktop_refresh_from_conversation() {
        assert_real_round_trip(1);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Requires an authorized local macOS process and Antigravity on a background conversation"]
    fn real_desktop_automatic_background_read() {
        assert_real_round_trip(2);
    }

    #[cfg(target_os = "macos")]
    fn assert_real_round_trip(mode: i32) {
        assert_eq!(read(0)["desktopReadResult"], "sidebar");
        let sample = read(mode);
        let mut after = read(0);
        for _ in 0..5 {
            if after["desktopReadResult"] == "sidebar" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            after = read(0);
        }
        assert_eq!(
            after["desktopReadResult"], "sidebar",
            "Settings stayed open"
        );
        assert_real_sample(&sample);
    }

    #[cfg(target_os = "macos")]
    fn assert_real_sample(state: &Value) {
        assert_eq!(
            state["desktopReadResult"].as_str(),
            Some("sample"),
            "No readable Models sample"
        );
        assert_eq!(state["status"].as_str(), Some("ready"));
        assert!(
            state["account"]["id"]
                .as_str()
                .is_some_and(|id| id.contains('@')),
            "Missing account identity"
        );
        assert!(
            state["quota"]["percent"]
                .as_f64()
                .is_some_and(|pct| (0.0..=100.0).contains(&pct)),
            "Missing remaining percentage"
        );
        if let Some(plan) = state["account"]["plan"].as_str() {
            eprintln!("Account confirmed, plan: {plan}");
        }
        for bucket in state["quota"]["buckets"].as_array().unwrap() {
            eprintln!("{} {}%", bucket["id"], bucket["percent"]);
        }
    }
}
