use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;

// The CLI supplies the same JSON to both hooks. Only occupy a previously unused slot.
const SLOTS: [&str; 2] = ["statusLine", "title"];
static SETUP_LOCK: Mutex<()> = Mutex::new(());

pub fn install(snapshot: &Path) -> Result<(), String> {
    let _lock = SETUP_LOCK.lock().map_err(|_| "请重新打开 EM Use 后重试")?;
    let executable = env::current_exe().map_err(|_| "找不到 EM Use 可执行文件")?;
    configure(&settings_path()?, snapshot, Some(&executable))
}

pub fn uninstall(snapshot: &Path) -> Result<(), String> {
    let _lock = SETUP_LOCK.lock().map_err(|_| "请重新打开 EM Use 后重试")?;
    configure(&settings_path()?, snapshot, None)
}

fn settings_path() -> Result<PathBuf, String> {
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("找不到 Antigravity CLI 的用户目录")?;
    Ok(home.join(".gemini/antigravity-cli/settings.json"))
}

fn hook_command(executable: &Path, snapshot: &Path, slot: &str) -> Result<String, String> {
    if !executable.is_absolute() || !snapshot.is_absolute() {
        return Err("Antigravity 联动需要绝对路径".into());
    }
    let quote = |path: &Path| -> Result<String, String> {
        let value = path.to_str().ok_or("Antigravity 联动路径无法编码")?;
        if value.chars().any(char::is_control) {
            return Err("Antigravity 联动路径包含控制字符".into());
        }
        #[cfg(windows)]
        {
            // cmd expands environment variables even in double quotes.
            if value.contains(['%', '!', '"']) {
                return Err("Antigravity 联动路径不能包含 %、! 或双引号".into());
            }
            let value = if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
                format!(r"\\{unc}")
            } else {
                value.trim_start_matches(r"\\?\").to_owned()
            };
            Ok(format!("\"{value}\""))
        }
        #[cfg(not(windows))]
        {
            Ok(format!("'{}'", value.replace('\'', "'\\''")))
        }
    };
    // A leading @ avoids cmd /c stripping the first/last path quotes.
    let prefix = if cfg!(windows) { "@" } else { "" };
    let flag = if slot == "title" {
        "--antigravity-title"
    } else {
        "--antigravity-statusline"
    };
    Ok(format!(
        "{prefix}{} {flag} {}",
        quote(executable)?,
        quote(snapshot)?
    ))
}

fn optional_read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Keep the command we installed in the connection's own directory. This lets an app
// moved to a different path repair or remove its previous hook without guessing ownership.
fn configure(settings: &Path, snapshot: &Path, executable: Option<&Path>) -> Result<(), String> {
    let receipt = snapshot.with_file_name("statusline-owner.json");
    let receipt_bytes = optional_read(&receipt).map_err(|_| "无法读取联动记录")?;
    let owned: Vec<String> = match receipt_bytes.as_deref() {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|_| "联动记录损坏，请重新连接")?,
        None => Vec::new(),
    };
    if executable.is_none() && owned.is_empty() {
        return Ok(());
    }
    // Follow a user's symlink and replace its target, leaving the link itself intact.
    let settings = match fs::symlink_metadata(settings) {
        Ok(meta) if meta.is_symlink() => {
            fs::canonicalize(settings).map_err(|_| "Antigravity CLI 设置链接不可用")?
        }
        Ok(_) => settings.to_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => settings.to_owned(),
        Err(_) => return Err("无法访问 Antigravity CLI 设置".into()),
    };
    let original = optional_read(&settings).map_err(|_| "无法读取 Antigravity CLI 设置")?;
    let mut config: Value = match &original {
        Some(bytes) => serde_json::from_slice(bytes)
            .map_err(|_| "Antigravity CLI 设置不是有效 JSON，请修复后重试")?,
        None => json!({}),
    };
    let config = config
        .as_object_mut()
        .ok_or("Antigravity CLI 设置应为 JSON 对象")?;
    let owned_slot = SLOTS.into_iter().find(|slot| {
        config
            .get(*slot)
            .and_then(|s| s["command"].as_str())
            .is_some_and(|value| owned.iter().any(|cmd| cmd == value))
    });
    if let Some(executable) = executable {
        let slot = owned_slot
            .or_else(|| SLOTS.into_iter().find(|k| !config.contains_key(*k)))
            .ok_or("Antigravity CLI 的状态栏和标题均已配置。请腾出其中一个入口后重新连接")?;
        let command = hook_command(executable, snapshot, slot)?;
        let command = command.as_str();
        let entry = config.entry(slot).or_insert_with(|| {
            if slot == "statusLine" {
                json!({"type":"command","stack_with_default":true})
            } else {
                json!({"type":"command"})
            }
        });
        if entry["enabled"] == false {
            return Err("Antigravity CLI 已停用联动命令，请在 CLI 设置中启用后重试".into());
        }
        if entry["command"].as_str() == Some(command) {
            return Ok(());
        }
        // Publish the receipt first. A crash before the settings commit then leaves
        // a harmless receipt; the old and new commands are both recognizable on retry.
        let mut commands = vec![command];
        if let Some(old) = entry["command"].as_str() {
            commands.push(old);
        }
        write_receipt(&receipt, &commands)?;
        entry["command"] = json!(command);
    } else if let Some(slot) = owned_slot {
        let entry = config.get_mut(slot).and_then(Value::as_object_mut).unwrap();
        entry.remove("command");
        if entry.get("type") == Some(&json!("command")) {
            entry.remove("type");
        }
        if slot == "statusLine" && entry.get("stack_with_default") == Some(&Value::Bool(true)) {
            entry.remove("stack_with_default");
        }
        if entry.is_empty() {
            config.remove(slot);
        }
    } else {
        // Another tool or the user replaced our command after installation.
        return Ok(());
    }
    save_config(&settings, original.as_deref(), config)
}

fn write_receipt(receipt: &Path, commands: &[&str]) -> Result<(), String> {
    let dir = receipt.parent().ok_or("找不到联动目录")?;
    fs::create_dir_all(dir).map_err(|_| "无法创建联动目录")?;
    let mut temp = NamedTempFile::new_in(dir).map_err(|_| "无法创建联动记录")?;
    serde_json::to_writer(&mut temp, commands).map_err(|_| "无法保存联动记录")?;
    temp.as_file().sync_all().map_err(|_| "无法保存联动记录")?;
    temp.persist(receipt).map_err(|_| "无法保存联动记录")?;
    Ok(())
}

fn save_config(
    settings: &Path,
    original: Option<&[u8]>,
    config: &serde_json::Map<String, Value>,
) -> Result<(), String> {
    let parent = settings.parent().ok_or("找不到 Antigravity CLI 设置目录")?;
    fs::create_dir_all(parent).map_err(|_| "无法创建 Antigravity CLI 设置目录")?;
    let mut temp = NamedTempFile::new_in(parent).map_err(|_| "无法创建临时 CLI 设置")?;
    serde_json::to_writer_pretty(&mut temp, config).map_err(|_| "无法写入 CLI 设置")?;
    temp.write_all(b"\n").map_err(|_| "无法写入 CLI 设置")?;
    if let Ok(meta) = fs::metadata(settings) {
        temp.as_file()
            .set_permissions(meta.permissions())
            .map_err(|_| "无法保留 CLI 设置权限")?;
    }
    temp.as_file().sync_all().map_err(|_| "无法保存 CLI 设置")?;
    if optional_read(settings)
        .map_err(|_| "无法检查 CLI 设置是否有改动")?
        .as_deref()
        != original
    {
        return Err("Antigravity CLI 设置刚被修改，请重试".into());
    }
    if original.is_none() {
        temp.persist_noclobber(settings)
            .map_err(|_| "无法新建 CLI 设置，请重试")?;
    } else {
        temp.persist(settings)
            .map_err(|_| "无法保存 Antigravity CLI 设置，请重试")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn fresh_profile_and_app_relocation() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("cli/settings.json");
        let snapshot = dir.path().join("connection/snapshot.json");
        let old = dir.path().join("old path");
        let new = dir.path().join("new path");
        configure(&settings, &snapshot, Some(&old)).unwrap();
        assert_eq!(
            read(&settings)["statusLine"],
            json!({"type":"command","command":hook_command(&old,&snapshot,"statusLine").unwrap(),"stack_with_default":true})
        );
        configure(&settings, &snapshot, Some(&new)).unwrap();
        configure(&settings, &snapshot, Some(&new)).unwrap();
        assert_eq!(
            read(&settings)["statusLine"]["command"],
            hook_command(&new, &snapshot, "statusLine").unwrap()
        );
        configure(&settings, &snapshot, None).unwrap();
        configure(&settings, &snapshot, None).unwrap();
        assert_eq!(read(&settings), json!({}));
    }

    #[test]
    fn user_hooks_and_later_edits_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let snapshot = dir.path().join("connection/snapshot.json");
        let executable = dir.path().join("EM Use");
        let original = json!({"statusLine":{"command":"custom","enabled":false},"other":["keep"]});
        fs::write(&settings, original.to_string()).unwrap();
        configure(&settings, &snapshot, Some(&executable)).unwrap();
        let mut changed = read(&settings);
        assert_eq!(changed["statusLine"], original["statusLine"]);
        assert!(changed["title"]["command"]
            .as_str()
            .unwrap()
            .contains(" --antigravity-title "));
        changed["title"]["padding"] = json!(4);
        changed["colorScheme"] = json!("dark");
        fs::write(&settings, changed.to_string()).unwrap();
        configure(&settings, &snapshot, None).unwrap();
        assert_eq!(
            read(&settings),
            json!({"statusLine":original["statusLine"],"other":["keep"],"title":{"padding":4},"colorScheme":"dark"})
        );
        changed["title"]["command"] = json!("my-replacement");
        let bytes = changed.to_string();
        fs::write(&settings, &bytes).unwrap();
        configure(&settings, &snapshot, None).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), bytes);
        assert!(configure(&settings, &snapshot, Some(&executable)).is_err());
        assert_eq!(fs::read_to_string(&settings).unwrap(), bytes);
    }

    #[test]
    fn malformed_and_concurrently_modified_config_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let snapshot = dir.path().join("connection/snapshot.json");
        for invalid in ["", "{ pending changes", "[]"] {
            fs::write(&settings, invalid).unwrap();
            assert!(configure(&settings, &snapshot, Some(&dir.path().join("EM Use"))).is_err());
            assert_eq!(fs::read_to_string(&settings).unwrap(), invalid);
        }
        fs::write(&settings, r#"{"notifications":true}"#).unwrap();
        assert!(save_config(&settings, Some(b"{}"), &serde_json::Map::new()).is_err());
        assert_eq!(read(&settings), json!({"notifications":true}));
    }

    #[cfg(unix)]
    #[test]
    fn hook_reaches_absolute_paths_with_shell_characters_literally() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("EM Use's $app");
        let snapshot = dir.path().join("Quota's & (data)");
        fs::write(&executable, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let command = hook_command(&executable, &snapshot, "statusLine").unwrap();
        let run = std::process::Command::new("sh")
            .args(["-c", &command])
            .output()
            .unwrap();
        assert!(run.status.success());
        assert_eq!(
            String::from_utf8(run.stdout).unwrap(),
            format!("--antigravity-statusline\n{}\n", snapshot.display())
        );

        let target = dir.path().join("user-managed.json");
        let settings = dir.path().join("settings.json");
        fs::write(&target, "{}").unwrap();
        symlink(&target, &settings).unwrap();
        configure(&settings, &snapshot, Some(&executable)).unwrap();
        assert!(settings.is_symlink());
        assert_eq!(read(&target)["statusLine"]["command"], command);
    }
}
