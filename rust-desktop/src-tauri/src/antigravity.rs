//! Input is supplied by Antigravity CLI's documented statusLine callback.
//! Only account and quota fields cross from the CLI session into the pet.
use chrono::{DateTime, SecondsFormat, Utc};
use fs2::FileExt;
use serde_json::{json, Map, Value};
use std::{
    fs::{File, OpenOptions},
    io::{self, ErrorKind, Read, Seek, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const MAX_BYTES: u64 = 256 * 1024;
const STALE_AFTER: i64 = 3 * 60_000;
const EXPIRE_AFTER: i64 = 24 * 60 * 60_000;
type StatusError = (&'static str, &'static str);

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "无效的 Antigravity 状态数据")
}

fn read_json(input: impl Read) -> io::Result<Value> {
    let mut data = Vec::new();
    input.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    serde_json::from_slice(&data).map_err(|_| invalid())
}

fn label(value: &Value, max: usize) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control))
}

fn email(value: &Value) -> Option<&str> {
    label(value, 320).filter(|s| {
        s.split_once('@').is_some_and(|(user, domain)| {
            !user.is_empty() && !domain.is_empty() && !domain.contains('@')
        }) && !s.chars().any(char::is_whitespace)
    })
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}

fn reset_time(bucket: &Value, received: i64) -> Option<String> {
    if let Some(time) = bucket["reset_time"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
    {
        return Some(time.to_utc().to_rfc3339_opts(SecondsFormat::Secs, true));
    }
    let seconds = bucket["reset_in_seconds"].as_i64().filter(|s| *s >= 0)?;
    let millis = received.checked_add(seconds.checked_mul(1000)?)?;
    Some(DateTime::from_timestamp_millis(millis)?.to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn labels(id: &str) -> (&str, &str) {
    let (family, window) = if let Some(prefix) = id.strip_suffix("-5h") {
        (prefix, "5 小时")
    } else if let Some(prefix) = id.strip_suffix("-weekly") {
        (prefix, "每周")
    } else {
        return ("Antigravity", id);
    };
    let group = match family {
        "gemini" => "Gemini",
        "3p" => "Claude / GPT",
        "gemini-argon-wtu" => "Gemini Argon",
        other => other,
    };
    (group, window)
}

fn normalize(report: &Value, received: i64) -> io::Result<Value> {
    if report["product"] != "antigravity" {
        return Err(invalid());
    }
    if report["agent_state"] == "authenticating" {
        return Ok(json!({"email":null, "authenticating":true}));
    }
    let Some(address) = email(&report["email"]) else {
        return Ok(json!({"email":null}));
    };
    let mut quotas = Map::new();
    if let Some(source) = report["quota"].as_object() {
        for (id, bucket) in source {
            if id.is_empty()
                || id.len() > 128
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            {
                continue;
            }
            let percent = number(&bucket["remaining_fraction"])
                .filter(|n| *n <= 1.)
                .map(|n| n * 100.);
            let amount = number(&bucket["remaining_amount"]);
            let disabled = bucket["disabled"] == true;
            if percent.is_none() && amount.is_none() && !disabled {
                continue;
            }
            quotas.insert(
                id.clone(),
                json!({
                    "percent": percent, "remainingAmount": amount, "disabled": disabled,
                    "resetAt": reset_time(bucket, received)
                }),
            );
        }
    }
    Ok(json!({"email":address, "plan":label(&report["plan_tier"], 100), "quotas":quotas}))
}

/// The selected connection directory must already exist. An old CLI process
/// cannot recreate a disconnected connection's deleted snapshot directory.
pub fn capture(input: impl Read, snapshot: &Path) -> io::Result<()> {
    let started = Utc::now().timestamp_micros();
    let report = normalize(&read_json(input)?, started / 1000)?;
    publish(&report, snapshot, started)
}

fn publish(report: &Value, snapshot: &Path, started: i64) -> io::Result<()> {
    let dir = snapshot.parent().ok_or_else(invalid)?;
    // Different CLI sessions can invoke the callback concurrently. Order whole
    // account + quota snapshots by callback start, even when stdin was delayed.
    let mut lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("capture.lock"))?;
    FileExt::lock_exclusive(&lock)?;
    let mut bytes = [0; 8];
    match lock.read_exact(&mut bytes) {
        Ok(()) => {
            let last = i64::from_le_bytes(bytes);
            if last > started && last <= Utc::now().timestamp_micros().saturating_add(60_000_000) {
                return Ok(());
            }
        }
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => (),
        Err(e) => return Err(e),
    }

    let received = started / 1000;
    // Advance the last accepted callback time even for identical events, while
    // avoiding a full atomic snapshot replacement every 300 ms.
    let recently_saved = File::open(snapshot)
        .and_then(read_json)
        .ok()
        .is_some_and(|old| {
            old["report"] == *report
                && old["receivedAt"]
                    .as_i64()
                    .is_some_and(|t| (0..60_000).contains(&received.saturating_sub(t)))
        });
    if !recently_saved {
        let mut temp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            temp.as_file_mut(),
            &json!({"version":1, "receivedAt":received, "report":report}),
        )?;
        temp.persist(snapshot)?;
    }
    lock.rewind()?;
    lock.write_all(&started.to_le_bytes())?;
    Ok(())
}

pub fn is_stale(quota: &Value, now: i64) -> bool {
    quota["receivedAt"]
        .as_i64()
        .is_none_or(|t| now.saturating_sub(t) > STALE_AFTER)
        || quota["buckets"].as_array().is_some_and(|items| {
            items.iter().any(|b| {
                b["disabled"] != true
                    && b["resetAt"]
                        .as_str()
                        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                        .is_some_and(|t| t.timestamp_millis() <= now)
            })
        })
}

pub fn read(snapshot: &Path) -> Result<(Value, Value), StatusError> {
    let unavailable = (
        "unavailable",
        "Antigravity 状态文件无法读取，请在 CLI 中刷新额度",
    );
    let file = File::open(snapshot).map_err(|e| match e.kind() {
        ErrorKind::NotFound => (
            "connecting",
            "等待 Antigravity CLI 上报，请打开已登录的 CLI 并运行 /usage",
        ),
        _ => unavailable,
    })?;
    let snapshot = read_json(file).map_err(|_| unavailable)?;
    project(&snapshot, Utc::now().timestamp_millis())
}

fn project(snapshot: &Value, now: i64) -> Result<(Value, Value), StatusError> {
    let invalid = (
        "unavailable",
        "Antigravity 状态数据无效，请在 CLI 中刷新额度",
    );
    let received = snapshot["receivedAt"]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or(invalid)?;
    if snapshot["version"] != 1 || received > now.saturating_add(60_000) {
        return Err(invalid);
    }
    if now.saturating_sub(received) >= EXPIRE_AFTER {
        return Err((
            "unavailable",
            "Antigravity 数据已过期，请在 CLI 中运行 /usage",
        ));
    }
    let report = &snapshot["report"];
    if report.get("email") == Some(&Value::Null) {
        if report["authenticating"] == true {
            return Err(("connecting", "Antigravity CLI 正在验证账户，等待登录完成"));
        }
        return Err((
            "signed-out",
            "CLI 未提供账户邮箱，请在 Antigravity CLI 确认已登录 Google 账户",
        ));
    }
    let address = email(&report["email"]).ok_or(invalid)?;
    let mut account = json!({"id":address, "name":address});
    if let Some(plan) = label(&report["plan"], 100) {
        account["plan"] = json!(plan);
    }
    let mut buckets = Vec::new();
    let mut minimum: Option<f64> = None;
    for (id, bucket) in report["quotas"].as_object().ok_or(invalid)? {
        let percent = number(&bucket["percent"]).filter(|n| *n <= 100.);
        let amount = number(&bucket["remainingAmount"]);
        let disabled = bucket["disabled"] == true;
        if !disabled {
            if let Some(n) = percent {
                minimum = Some(minimum.map_or(n, |old| old.min(n)));
            } else if amount.is_none() {
                continue;
            }
        }
        let (group, name) = labels(id);
        let reset = bucket["resetAt"]
            .as_str()
            .filter(|s| DateTime::parse_from_rfc3339(s).is_ok());
        buckets.push(
            json!({"id":id, "group":group, "name":name, "percent":percent,
            "remainingAmount":amount, "disabled":disabled, "resetAt":reset}),
        );
    }
    Ok((
        account,
        json!({"source":"antigravity", "buckets":buckets, "percent":minimum, "receivedAt":received}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Value {
        json!({"product":"antigravity","email":"pet@example.com","plan_tier":"Pro",
        "cwd":"/private/work","conversation_title":"private","quota":{
            "gemini-weekly":{"remaining_fraction":0.9378, "reset_time":"2026-07-06T07:50:32Z"},
            "gemini-5h":{"remaining_fraction":0.15},
            "3p-weekly":{"remaining_fraction":0.0,"disabled":true},
            "credits":{"remaining_amount":42},
            "future-family":{"remaining_fraction":1.01}
        }})
    }

    #[test]
    fn saves_only_account_and_quota_replacing_on_switch_and_logout() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("status.json");
        let mut input = report();
        capture(input.to_string().as_bytes(), &path).unwrap();
        let (account, quota) = read(&path).unwrap();
        assert_eq!(account["name"], "pet@example.com");
        assert_eq!(account["plan"], "Pro");
        assert_eq!(quota["percent"], 15.);
        assert_eq!(quota["buckets"].as_array().unwrap().len(), 4);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("private"));

        input["email"] = json!("second@example.com");
        input["quota"] = json!({"future":{"remaining_amount":0}});
        capture(input.to_string().as_bytes(), &path).unwrap();
        let (account, quota) = read(&path).unwrap();
        assert_eq!(account["name"], "second@example.com");
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("pet@example.com"));
        assert!(quota["percent"].is_null());
        assert_eq!(quota["buckets"][0]["remainingAmount"], 0.);
        input["agent_state"] = json!("authenticating");
        capture(input.to_string().as_bytes(), &path).unwrap();
        assert_eq!(read(&path).unwrap_err().0, "connecting");
        assert_eq!(
            read_json(File::open(&path).unwrap()).unwrap()["report"],
            json!({"email":null, "authenticating":true})
        );
        input["agent_state"] = json!("idle");
        input.as_object_mut().unwrap().remove("email");
        capture(input.to_string().as_bytes(), &path).unwrap();
        assert_eq!(read(&path).unwrap_err().0, "signed-out");
        assert_eq!(
            read_json(File::open(&path).unwrap()).unwrap()["report"],
            json!({"email":null})
        );
    }

    #[test]
    fn rejects_wrong_or_oversized_input_and_does_not_recreate_disconnected_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("status.json");
        assert_eq!(read(&path).unwrap_err().0, "connecting");
        assert!(capture(b"{}".as_slice(), &path).is_err());
        assert!(capture(io::repeat(b' '), &path).is_err());
        assert!(!path.exists());
        dir.close().unwrap();
        assert!(capture(report().to_string().as_bytes(), &path).is_err());
    }

    #[test]
    fn delayed_old_account_cannot_overwrite_the_last_observed_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("status.json");
        let now = Utc::now().timestamp_micros();
        let current = normalize(&report(), now / 1000).unwrap();
        publish(&current, &path, now - 1000).unwrap();
        publish(&current, &path, now).unwrap();
        let mut other = current.clone();
        other["email"] = json!("previous@example.com");
        publish(&other, &path, now - 500).unwrap();
        assert_eq!(read(&path).unwrap().0["id"], "pet@example.com");
    }

    #[test]
    fn ages_captured_data_and_never_refills_a_reset_bucket() {
        let received = 1_800_000_000_000i64;
        let mut input = report();
        input["quota"] = json!({"gemini-5h":{"remaining_fraction":0, "reset_in_seconds":2}});
        let snapshot = json!({"version":1, "receivedAt":received, "report":normalize(&input, received).unwrap()});
        let (_, quota) = project(&snapshot, received).unwrap();
        assert!(!is_stale(&quota, received));
        assert!(is_stale(&quota, received + 2000));
        assert_eq!(quota["percent"], 0.);
        assert_eq!(
            project(&snapshot, received + EXPIRE_AFTER).unwrap_err().0,
            "unavailable"
        );
        assert_eq!(
            project(&snapshot, received - 120_000).unwrap_err().0,
            "unavailable"
        );
    }
}
