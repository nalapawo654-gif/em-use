//! Read the current user's group DongDong session. Never modify its installation or store.
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

pub type Failure = (String, String);
const CONFIG: &str = "emc.config.v3.json";
const LIMIT: u64 = 16 * 1024 * 1024;
fn failure(message: &str) -> Failure {
    ("signed-out".into(), message.into())
}
fn format_error() -> Failure {
    failure("当前咚咚版本的登录格式暂不支持，可切换为手动登录")
}

// Deliberately no Debug/Serialize: session material must never reach logs or the frontend.
pub struct Session {
    token: Zeroizing<String>,
    pub(crate) badge: String,
    unique: String,
    pub name: String,
    pub fingerprint: String,
    version: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginInfo {
    #[serde(default)]
    token: String,
    #[serde(default)]
    badge_id: String,
    #[serde(default)]
    unique_key: String,
    #[serde(default)]
    user_name: String,
}
#[derive(Deserialize)]
struct Store {
    #[serde(rename = "loginInfo")]
    login: LoginInfo,
}

fn bounded_read(path: &Path) -> Result<Vec<u8>, Failure> {
    let file =
        fs::File::open(path).map_err(|_| failure("暂时无法读取咚咚登录信息，可重试或手动登录"))?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format_error())?;
    if bytes.len() as u64 > LIMIT {
        return Err(format_error());
    }
    Ok(bytes)
}
fn decrypt(bytes: &[u8], key: &str) -> Result<Zeroizing<Vec<u8>>, Failure> {
    if bytes.len() < 33 || bytes[16] != b':' {
        return Err(format_error());
    }
    let iv = &bytes[..16];
    // conf uses Buffer.toString() on the IV as the PBKDF2 salt, including UTF-8 replacement.
    let salt = String::from_utf8_lossy(iv);
    let mut derived = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<Sha512>(key.as_bytes(), salt.as_bytes(), 10_000, &mut *derived);
    let cipher = cbc::Decryptor::<aes::Aes256>::new_from_slices(&*derived, iv)
        .map_err(|_| format_error())?;
    cipher
        .decrypt_padded_vec_mut::<Pkcs7>(&bytes[17..])
        .map(Zeroizing::new)
        .map_err(|_| format_error())
}

pub(crate) struct Archive {
    file: fs::File,
    header: Value,
    start: u64,
}
impl Archive {
    pub(crate) fn open(path: &Path) -> Result<Self, Failure> {
        let mut file = fs::File::open(path).map_err(|_| format_error())?;
        let mut prefix = [0u8; 16];
        file.read_exact(&mut prefix).map_err(|_| format_error())?;
        let header_size = u32::from_le_bytes(prefix[4..8].try_into().unwrap()) as u64;
        let json_size = u32::from_le_bytes(prefix[12..16].try_into().unwrap()) as u64;
        if json_size > LIMIT || header_size > LIMIT || header_size < json_size + 8 {
            return Err(format_error());
        }
        let mut bytes = vec![0; json_size as usize];
        file.read_exact(&mut bytes).map_err(|_| format_error())?;
        let header = serde_json::from_slice(&bytes).map_err(|_| format_error())?;
        Ok(Self {
            file,
            header,
            start: 8 + header_size,
        })
    }
    pub(crate) fn bytes(&mut self, path: &str) -> Result<Vec<u8>, Failure> {
        let mut entry = &self.header;
        for part in path.trim_start_matches("./").split('/') {
            if part.is_empty() || part == ".." {
                return Err(format_error());
            }
            entry = &entry["files"][part];
        }
        let size = entry["size"]
            .as_u64()
            .filter(|n| *n <= LIMIT)
            .ok_or_else(format_error)?;
        let offset = entry["offset"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(format_error)?;
        if entry["unpacked"] == true {
            return Err(format_error());
        }
        let start = self.start.checked_add(offset).ok_or_else(format_error)?;
        let end = start.checked_add(size).ok_or_else(format_error)?;
        if end > self.file.metadata().map_err(|_| format_error())?.len() {
            return Err(format_error());
        }
        self.file
            .seek(SeekFrom::Start(start))
            .map_err(|_| format_error())?;
        let mut bytes = vec![0; size as usize];
        self.file
            .read_exact(&mut bytes)
            .map_err(|_| format_error())?;
        Ok(bytes)
    }
    pub(crate) fn text(&mut self, path: &str) -> Result<String, Failure> {
        String::from_utf8(self.bytes(path)?).map_err(|_| format_error())
    }
    pub(crate) fn entries(&self, path: &str) -> Vec<String> {
        let mut node = &self.header;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            node = &node["files"][part];
        }
        node["files"]
            .as_object()
            .map(|x| x.keys().cloned().collect())
            .unwrap_or_default()
    }
}
fn extract_config_key(source: &str) -> Option<Zeroizing<String>> {
    let pattern = regex::Regex::new(r#"encryptionKey\s*:\s*["']([^"'\\\r\n]{1,256})["']"#).ok()?;
    let mut offset = 0;
    while let Some(pos) = source[offset..].find(".config.v3") {
        let at = offset + pos;
        let tail = &source[at..];
        let constructor = tail.split('}').next().unwrap_or(tail);
        if let Some(key) = pattern.captures(constructor).and_then(|c| c.get(1)) {
            return Some(Zeroizing::new(key.as_str().to_owned()));
        }
        offset = at + ".config.v3".len();
    }
    None
}
fn installed_key(path: &Path) -> Result<(Zeroizing<String>, String), Failure> {
    let mut archive = Archive::open(path)?;
    let package: Value =
        serde_json::from_str(&archive.text("package.json")?).map_err(|_| format_error())?;
    if package["name"] != "emc" {
        return Err(format_error());
    }
    let version = package["version"]
        .as_str()
        .filter(|s| s.starts_with("3."))
        .ok_or_else(format_error)?
        .to_owned();
    let main_entry = package["main"]
        .as_str()
        .ok_or_else(format_error)?
        .trim_start_matches("./");
    let main = archive.text(main_entry)?;
    if let Some(key) = extract_config_key(&main) {
        return Ok((key, version));
    }
    // DongDong 3.4.4+ splits the main entrypoint into a small loader and sibling chunks (e.g. application.cjs).
    let dir = main_entry.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut siblings: Vec<String> = archive
        .entries(dir)
        .into_iter()
        .filter(|name| name.ends_with(".cjs") || name.ends_with(".js") || name.ends_with(".mjs"))
        .collect();
    siblings.sort_by(|a, b| {
        let rank = |s: &str| match s {
            "application.cjs" | "application.js" => 0,
            _ => 1,
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
    for name in siblings {
        let candidate = if dir.is_empty() {
            name
        } else {
            format!("{dir}/{name}")
        };
        if candidate == main_entry {
            continue;
        }
        if let Ok(text) = archive.text(&candidate) {
            if let Some(key) = extract_config_key(&text) {
                return Ok((key, version));
            }
        }
    }
    Err(format_error())
}
pub fn config_path() -> Result<PathBuf, Failure> {
    #[cfg(target_os = "macos")]
    let root =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let root = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root: Option<PathBuf> = None;
    root.map(|p| p.join("emc").join(CONFIG))
        .ok_or_else(|| failure("当前系统暂不支持连接咚咚，可使用手动登录"))
}
fn is_client_executable(path: &Path) -> bool {
    matches!(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str(),
        "咚咚" | "咚咚.exe" | "emc.exe" | "dongdong.exe" | "emdongdong.exe"
    )
}
/// Shared by session discovery, message process checks and explicit client activation.
pub(crate) fn running_processes() -> Vec<(u32, PathBuf)> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let mut processes: Vec<_> = system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            process
                .exe()
                .filter(|path| is_client_executable(path))
                .map(|path| (pid.as_u32(), path.to_owned()))
        })
        .collect();
    processes.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    processes
}
#[cfg(any(windows, test))]
fn archives_from_processes(processes: &[(u32, PathBuf)], out: &mut Vec<PathBuf>) {
    let mut roots = std::collections::HashSet::new();
    for (_, executable) in processes {
        // Never infer a root from cwd or a bare process name. A custom drive, spaces and
        // Unicode need no special treatment when using the OS-reported executable path.
        if !executable.is_absolute() || !is_client_executable(executable) {
            continue;
        }
        if let Some(root) = executable
            .parent()
            .filter(|root| roots.insert(root.to_path_buf()))
        {
            archives_in(root, out);
        }
    }
}
#[cfg(any(windows, test))]
fn archives_in(root: &Path, out: &mut Vec<PathBuf>) {
    out.push(root.join("resources/app.asar"));
    out.push(root.join("app.asar"));
    if let Ok(entries) = fs::read_dir(root) {
        let mut versions: Vec<_> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
            .map(|e| e.path())
            .collect();
        versions.sort_by_key(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .trim_start_matches("app-")
                .split('.')
                .map(|s| s.parse::<u64>().unwrap_or(0))
                .collect::<Vec<_>>()
        });
        for version in versions.into_iter().rev() {
            out.push(version.join("resources/app.asar"));
        }
    }
}
pub(crate) fn archive_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(target_os = "macos")]
    {
        out.push(PathBuf::from(
            "/Applications/咚咚.app/Contents/Resources/app.asar",
        ));
        if let Some(home) = std::env::var_os("HOME") {
            out.push(PathBuf::from(home).join("Applications/咚咚.app/Contents/Resources/app.asar"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        use winreg::{enums::*, RegKey};
        // Prefer the installation that is actually running, before possibly stale
        // uninstall records and default C-drive locations. No whole-disk search.
        archives_from_processes(&running_processes(), &mut out);
        // Read only matching uninstall entries, including custom installation locations.
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
                if let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                    r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                    KEY_READ | view,
                ) {
                    for name in uninstall.enum_keys().flatten() {
                        if let Ok(entry) = uninstall.open_subkey_with_flags(name, KEY_READ | view) {
                            let display: String =
                                entry.get_value("DisplayName").unwrap_or_default();
                            if !matches!(
                                display.as_str(),
                                "咚咚" | "DongDong" | "EmDongDong" | "emc"
                            ) {
                                continue;
                            }
                            let location: String =
                                entry.get_value("InstallLocation").unwrap_or_default();
                            if !location.is_empty() {
                                archives_in(Path::new(location.trim_matches('"')), &mut out);
                            }
                            let icon: String = entry.get_value("DisplayIcon").unwrap_or_default();
                            let icon = icon.trim_end_matches(",0").trim_matches('"');
                            if let Some(parent) = Path::new(icon).parent() {
                                archives_in(parent, &mut out);
                            }
                        }
                    }
                }
            }
        }
        for variable in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(variable) {
                for name in ["emc", "咚咚", "DongDong", "EmDongDong"] {
                    archives_in(&PathBuf::from(&base).join(name), &mut out);
                    if variable == "LOCALAPPDATA" {
                        archives_in(&PathBuf::from(&base).join("Programs").join(name), &mut out);
                    }
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|path| seen.insert(path.clone()));
    out
}
fn parse_session(plain: &[u8], version: String) -> Result<Session, Failure> {
    let Store { login } = serde_json::from_slice(plain).map_err(|_| format_error())?;
    let token = Zeroizing::new(login.token);
    if token.is_empty() {
        return Err(failure("咚咚尚未登录，请先登录咚咚，或手动登录其他账户"));
    }
    if [&*token, &login.badge_id, &login.unique_key]
        .iter()
        .any(|s| s.trim().is_empty() || s.len() > 16384 || s.contains(['\r', '\n']))
    {
        return Err(format_error());
    }
    let mut hash = Sha256::new();
    for value in [&login.badge_id, &login.unique_key, &*token] {
        hash.update(value.len().to_le_bytes());
        hash.update(value.as_bytes());
    }
    Ok(Session {
        token,
        badge: login.badge_id,
        unique: login.unique_key,
        name: login
            .user_name
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect(),
        fingerprint: format!("{:x}", hash.finalize()),
        version,
    })
}
pub fn read_session() -> Result<Session, Failure> {
    let path = config_path()?;
    if !path.exists() {
        return Err(failure(
            "未找到本机咚咚登录信息，可先登录咚咚或选择手动登录",
        ));
    }
    let bytes = bounded_read(&path)?;
    session_from_archives(&bytes, archive_candidates())
}
fn session_from_archives(bytes: &[u8], archives: Vec<PathBuf>) -> Result<Session, Failure> {
    let mut found = false;
    for archive in archives.into_iter().filter(|p| p.is_file()) {
        found = true;
        if let Ok((key, version)) = installed_key(&archive) {
            if let Ok(plain) = decrypt(bytes, &key) {
                return parse_session(&plain, version);
            }
        }
    }
    Err(if found {
        format_error()
    } else {
        failure("未找到咚咚安装目录，可使用手动登录；自定义安装请反馈路径")
    })
}
impl Session {
    pub(crate) fn calendar_identity(&self) -> String {
        format!("{}:{}", self.unique, self.badge)
    }
}
/// Only a read request to the installed client's calendar endpoint; never exchange quota auth.
pub async fn calendar_day(
    http: &reqwest::Client,
    source: &Session,
    day: &str,
) -> Result<Value, String> {
    let os = if cfg!(windows) { "win32" } else { "darwin" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let mut response = http.get("https://dongdong-api.eastmoney.com/chatserver/app/api/calendars/v2/personalCalendar")
        .query(&[("startTime", format!("{day} 00:00:00")), ("endTime", format!("{day} 23:59:59")), ("userIds", source.badge.clone()), ("excludeCalendarIds", String::new())])
        .header("token", source.token.as_str()).header("X-Job-Number", &source.badge).header("X-Unique-Key", &source.unique)
        .header("Device-Info", json!({"sessionType":"PC","deviceSystem":format!("{os} {arch}"),"productVersion":source.version,"version":source.version}).to_string())
        .send().await.map_err(|_| "暂时连接不上咚咚日程，保留上次安排")?;
    if matches!(response.status().as_u16(), 401 | 403) {
        return Err("咚咚日程登录已失效或无权限，请重新登录咚咚".into());
    }
    if !response.status().is_success() {
        return Err("咚咚日程暂不可用，请稍后重试".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response.chunk().await.map_err(|_| "日程读取中断")? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err("日程数据超过安全读取范围".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "日程数据格式暂不支持".into())
}
pub struct PlatformSession {
    pub auth: Value,
    pub profile: Value,
}
fn network_error() -> Failure {
    (
        "stale".into(),
        "暂时连接不上咚咚或平台，恢复网络后自动重试".into(),
    )
}
fn temporary_token(bytes: &[u8]) -> Result<Zeroizing<String>, Failure> {
    #[derive(Deserialize)]
    struct Temp {
        #[serde(rename = "tempToken")]
        token: String,
    }
    #[derive(Deserialize)]
    struct Envelope {
        code: Value,
        data: Option<Temp>,
    }
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| network_error())?;
    let code = envelope
        .code
        .as_u64()
        .or_else(|| envelope.code.as_str()?.parse().ok());
    if matches!(code, Some(401 | 403)) {
        return Err((
            "expired".into(),
            "咚咚会话暂不可用，请在咚咚重新登录，或手动登录其他账户".into(),
        ));
    }
    if code != Some(200) {
        return Err(network_error());
    }
    let token = Zeroizing::new(envelope.data.map(|d| d.token).unwrap_or_default());
    if token.is_empty() {
        return Err((
            "unavailable".into(),
            "咚咚暂未返回有效授权，请重试或手动登录".into(),
        ));
    }
    Ok(token)
}
pub async fn exchange(
    http: &reqwest::Client,
    source: &Session,
) -> Result<PlatformSession, Failure> {
    let os = if cfg!(windows) { "win32" } else { "darwin" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let response = http.post("https://dongdong-api.eastmoney.com/chatserver/app/api/tokenAuth/newTempToken")
        .header("token", source.token.as_str()).header("X-Job-Number", &source.badge).header("X-Unique-Key", &source.unique)
        .header("Device-Info", json!({"sessionType":"PC","deviceSystem":format!("{os} {arch}"),"productVersion":source.version,"version":source.version}).to_string())
        .send().await.map_err(|_| network_error())?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err((
            "expired".into(),
            "咚咚登录已失效，请在咚咚重新登录，或手动登录其他账户".into(),
        ));
    }
    if status != 200 {
        return Err(network_error());
    }
    let bytes = Zeroizing::new(
        response
            .bytes()
            .await
            .map_err(|_| network_error())?
            .to_vec(),
    );
    let token = temporary_token(&bytes)?;
    let client = format!("WEB-{}", uuid::Uuid::new_v4());
    let response = http
        .get("https://aihub.eastmoney.com/ai-cloud-hub/api/v1/auth/dongdong-token")
        .query(&[
            ("ddSource", "group"),
            ("sessionType", "PC"),
            ("oa_token", token.as_str()),
        ])
        .header("X-Dong-Client", &client)
        .send()
        .await
        .map_err(|_| network_error())?;
    if response.status().as_u16() == 403 {
        return Err((
            "forbidden".into(),
            "当前咚咚账户暂无 AI 云平台访问权限，可手动登录其他账户".into(),
        ));
    }
    if response.status().as_u16() == 401 {
        return Err(("expired".into(), "咚咚授权已失效，请重试或手动登录".into()));
    }
    if !response.status().is_success() {
        return Err(network_error());
    }
    let body: Value = response.json().await.map_err(|_| network_error())?;
    let body = if body["token"].is_string() {
        &body
    } else {
        &body["data"]
    };
    let auth =
        json!({"x-dong-auth":body["token"],"x-dong-user":body["userId"],"x-dong-client":client});
    if !crate::account::valid_auth(&auth) {
        return Err((
            "unavailable".into(),
            "平台未返回有效登录信息，可重试或手动登录".into(),
        ));
    }
    Ok(PlatformSession {
        profile: json!({"id":body["userId"],"name":source.name}),
        auth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../tests/fixtures/dongdong-store.json")).unwrap()
    }
    #[test]
    fn decrypts_node_conf_fixture_with_non_utf8_iv() {
        let fixture = fixture();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(fixture["encrypted"].as_str().unwrap())
            .unwrap();
        let plain = decrypt(&bytes, fixture["key"].as_str().unwrap()).unwrap();
        let session = parse_session(&plain, "3.4.0".into()).unwrap();
        assert_eq!(session.name, "测试账户");
        assert_eq!(session.badge, "fixture-user");
        assert!(decrypt(&bytes, "wrong-key").is_err());
        assert!(decrypt(&bytes[..bytes.len() - 1], fixture["key"].as_str().unwrap()).is_err());
    }
    #[test]
    fn extracts_only_group_client_key_and_validates_archive_bounds() {
        let fixture = fixture();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(fixture["asar"].as_str().unwrap())
            .unwrap();
        let path = std::env::temp_dir().join(format!("em-use-test-{}.asar", uuid::Uuid::new_v4()));
        fs::write(&path, &bytes).unwrap();
        let (key, version) = installed_key(&path).unwrap();
        assert_eq!(*key, fixture["key"].as_str().unwrap());
        assert_eq!(version, "3.4.0");
        let mut archive = Archive::open(&path).unwrap();
        assert!(archive.text("../main.cjs").is_err());
        fs::write(&path, &bytes[..bytes.len() - 3]).unwrap();
        assert!(installed_key(&path).is_err());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn extracts_key_from_split_main_bundle_and_image_salt_variants() {
        let pkg = br#"{"name":"emc","version":"3.4.4","main":"seagull/main/dist/index.cjs"}"#;
        let idx = br#"require("./application.cjs");"#;
        let app = br#"new Conf({configName:"emc.config.v3",encryptionKey:"split-bundle-key-344"});"#;
        let header = json!({
            "files": {
                "package.json": { "size": pkg.len(), "offset": "0" },
                "seagull": {
                    "files": {
                        "main": {
                            "files": {
                                "dist": {
                                    "files": {
                                        "index.cjs": { "size": idx.len(), "offset": pkg.len().to_string() },
                                        "application.cjs": { "size": app.len(), "offset": (pkg.len() + idx.len()).to_string() }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        let header_json = serde_json::to_vec(&header).unwrap();
        let header_size = header_json.len() as u32 + 8;
        let mut asar = Vec::new();
        asar.extend_from_slice(&4u32.to_le_bytes());
        asar.extend_from_slice(&header_size.to_le_bytes());
        asar.extend_from_slice(&(header_json.len() as u32 + 4).to_le_bytes());
        asar.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
        asar.extend_from_slice(&header_json);
        asar.extend_from_slice(pkg);
        asar.extend_from_slice(idx);
        asar.extend_from_slice(app);

        let path = std::env::temp_dir().join(format!("em-use-split-{}.asar", uuid::Uuid::new_v4()));
        fs::write(&path, &asar).unwrap();
        let (key, version) = installed_key(&path).unwrap();
        assert_eq!(*key, "split-bundle-key-344");
        assert_eq!(version, "3.4.4");
        fs::remove_file(path).unwrap();

        let legacy_js = r#"const S="legacy-salt";const f=id=>hashStr(`${dayjs().format("YYYY-MM-DD")}||${id}||${S}`);"#;
        assert_eq!(extract_image_salt(legacy_js).as_deref().map(String::as_str), Some("legacy-salt"));
        let split_js = r#"const HA="split-salt-344",li=()=>"2026-11-30",Xn=(o,t=li())=>Yt.hashStr(`${t}||${o}||${HA}`),yi=o=>{const t=li();return{deviceDate:t,sign:Xn(o,t)}};"#;
        assert_eq!(extract_image_salt(split_js).as_deref().map(String::as_str), Some("split-salt-344"));
        assert!(extract_image_salt(r#"const X="nope";hashStr(`${a}||${b}||${X}`);"#).is_none());
    }
    #[test]
    fn discovers_squirrel_installations_in_numeric_version_order() {
        let root = std::env::temp_dir().join(format!("em-use-test-{}", uuid::Uuid::new_v4()));
        for name in ["app-3.9.0", "app-3.10.0"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        let mut paths = vec![];
        archives_in(&root, &mut paths);
        assert!(paths[2].ends_with("app-3.10.0/resources/app.asar"));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn running_custom_installation_resolves_session_without_registry_or_default_paths() {
        let root = std::env::temp_dir().join(format!("em-use-path-test-{}", uuid::Uuid::new_v4()));
        let install = root.join("自定义 软件/咚咚/app-3.4.0");
        fs::create_dir_all(install.join("resources")).unwrap();
        let fixture = fixture();
        let decode = |field: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(fixture[field].as_str().unwrap())
                .unwrap()
        };
        fs::write(install.join("resources/app.asar"), decode("asar")).unwrap();
        let executable = install.join("EmDongDong.EXE");
        let mut paths = Vec::new();
        archives_from_processes(&[(1, executable.clone()), (2, executable)], &mut paths);
        assert_eq!(paths[0], install.join("resources/app.asar"));
        assert_eq!(
            paths.len(),
            2,
            "Electron child processes must not duplicate archive reads"
        );
        // An obsolete default installation must come after the active installation.
        archives_in(&root.join("old-installation"), &mut paths);
        let session = session_from_archives(&decode("encrypted"), paths).unwrap();
        assert_eq!(session.badge, "fixture-user");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn process_discovery_ignores_relative_paths_and_unrelated_executables() {
        let mut paths = Vec::new();
        archives_from_processes(
            &[
                (1, PathBuf::from("emc.exe")),
                (2, std::env::temp_dir().join("not-dongdong.exe")),
            ],
            &mut paths,
        );
        assert!(paths.is_empty());
        assert!(is_client_executable(Path::new("DongDong.EXE")));
        assert!(is_client_executable(Path::new("咚咚.exe")));
        assert!(!is_client_executable(Path::new("DongDong Helper.exe")));
    }
    #[cfg(windows)]
    #[test]
    fn windows_installations_on_d_and_e_drives_preserve_the_actual_root() {
        for root in [r"D:\软件\咚咚", r"E:\Work Apps\DongDong\app-3.4.0"] {
            let root = Path::new(root);
            let mut paths = Vec::new();
            archives_from_processes(&[(1, root.join("咚咚.exe"))], &mut paths);
            assert_eq!(paths[0], root.join("resources/app.asar"));
        }
    }
    #[test]
    fn empty_session_and_header_injection_are_rejected() {
        assert_eq!(
            parse_session(br#"{"loginInfo":{"token":""}}"#, "3.4.0".into())
                .err()
                .unwrap()
                .0,
            "signed-out"
        );
        assert!(parse_session(
            br#"{"loginInfo":{"token":"x\r\ny","badgeId":"u","uniqueKey":"G-u"}}"#,
            "3.4.0".into()
        )
        .is_err());
    }
    #[test]
    fn identity_or_session_change_invalidates_fingerprint() {
        let session = |badge, token| {
            parse_session(json!({"loginInfo":{"token":token,"badgeId":badge,"uniqueKey":"g","password":"ignored"}}).to_string().as_bytes(), "3.4.0".into()).unwrap().fingerprint
        };
        assert_ne!(session("alice", "one"), session("bob", "one"));
        assert_ne!(session("alice", "one"), session("alice", "two"));
        assert_eq!(session("alice", "one"), session("alice", "one"));
    }
    #[test]
    fn bad_ciphertext_is_rejected() {
        assert!(decrypt(b"not-an-encrypted-store", "test").is_err());
    }
    #[test]
    fn temporary_ticket_distinguishes_rejection_from_service_failure() {
        assert_eq!(
            temporary_token(br#"{"code":"401","data":null}"#)
                .err()
                .unwrap()
                .0,
            "expired"
        );
        assert_eq!(
            temporary_token(br#"{"code":"500","data":null}"#)
                .err()
                .unwrap()
                .0,
            "stale"
        );
        assert_eq!(
            temporary_token(br#"{"code":200,"data":{"tempToken":""}}"#)
                .err()
                .unwrap()
                .0,
            "unavailable"
        );
        assert_eq!(
            temporary_token(br#"{"code":"200","data":{"tempToken":"fixture"}}"#)
                .unwrap()
                .as_str(),
            "fixture"
        );
    }
    #[test]
    #[ignore = "Explicit local account verification only; no credentials are saved or printed"]
    fn live_dongdong_exchange_and_quota() {
        let source = read_session().unwrap_or_else(|e| panic!("{}", e.1));
        tauri::async_runtime::block_on(async {
            let http = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let platform = exchange(&http, &source)
                .await
                .unwrap_or_else(|e| panic!("{}", e.1));
            let mut req = http.get("https://aihub.eastmoney.com/ai-cloud-hub/coding-plan/usage");
            for k in ["x-dong-auth", "x-dong-user", "x-dong-client"] {
                req = req.header(k, platform.auth[k].as_str().unwrap());
            }
            let response = req
                .send()
                .await
                .unwrap_or_else(|_| panic!("Quota request failed"));
            assert_eq!(response.status().as_u16(), 200);
            let body = response
                .json()
                .await
                .unwrap_or_else(|_| panic!("Invalid quota response"));
            assert!(crate::model::normalize(body, crate::now()).is_ok());
        });
    }
}

/// Private-only transport. Group targets and arbitrary renderer payloads are never accepted.
pub(crate) async fn send_private_text(
    http: &reqwest::Client,
    source: &Session,
    peer: &str,
    text: &str,
) -> Result<String, String> {
    if peer.is_empty()
        || peer == source.badge
        || !peer.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || text.chars().count() > 320
        || text.is_empty()
    {
        return Err("私聊回复参数无效，未发送".into());
    }
    let os = if cfg!(windows) { "win32" } else { "darwin" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let body = private_text_payload(peer, text);
    let mut response = http.post("https://dongdong-api.eastmoney.com/chatserver/app/api/message/send/")
        .timeout(std::time::Duration::from_secs(10))
        .header("token", source.token.as_str()).header("X-Job-Number", &source.badge).header("X-Unique-Key", &source.unique)
        .header("deviceDate", chrono::Local::now().format("%Y-%m-%d").to_string())
        .header("Device-Info", json!({"sessionType":"PC","deviceSystem":format!("{os} {arch}"),"productVersion":source.version,"version":source.version}).to_string())
        .json(&body).send().await.map_err(|_| "发送结果未知，请在咚咚核对；不会自动重试")?;
    if !response.status().is_success() {
        return Err("咚咚未确认发送，请在咚咚核对；不会自动重试".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "发送结果未知，请在咚咚核对；不会自动重试")?
    {
        if bytes.len() + chunk.len() > 256 * 1024 {
            return Err("发送回执异常，请在咚咚核对；不会自动重试".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let v: Value =
        serde_json::from_slice(&bytes).map_err(|_| "发送回执异常，请在咚咚核对；不会自动重试")?;
    if confirmed_private_reply(&v, peer) {
        Ok(v["data"]["msgId"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| v["data"]["msgId"].to_string()))
    } else {
        Err("未取得有效发送回执，请在咚咚核对；不会自动重试".into())
    }
}
fn private_text_payload(peer: &str, text: &str) -> Value {
    json!({"chatType":1,"toUserId":peer,"toGroupId":null,"msgType":"text","content":text,"fromClientId":uuid::Uuid::new_v4().to_string(),"createdAt":crate::now(),"atEmpIds":""})
}
fn confirmed_private_reply(v: &Value, peer: &str) -> bool {
    let code = v["code"]
        .as_i64()
        .or_else(|| v["code"].as_str()?.parse().ok());
    let d = &v["data"];
    code == Some(200)
        && (d["msgId"].as_i64().is_some_and(|id| id > 0)
            || d["msgId"].as_str().is_some_and(|id| !id.is_empty()))
        && d["chatType"] == 1
        && (d["toUserId"].as_str() == Some(peer) || d["toUser"]["badgeId"].as_str() == Some(peer))
        && d["toGroupId"].is_null()
}

#[cfg(test)]
mod reply_tests {
    use super::*;
    #[test]
    fn transport_is_private_only_and_requires_a_matching_receipt() {
        let payload = private_text_payload("alice", "test");
        assert_eq!(payload["chatType"], 1);
        assert!(payload["toGroupId"].is_null());
        assert_eq!(payload["toUserId"], "alice");
        let good = json!({"code":200,"data":{"msgId":"123","chatType":1,"toUserId":"alice","toGroupId":null}});
        assert!(confirmed_private_reply(&good, "alice"));
        assert!(!confirmed_private_reply(&good, "bob"));
        for bad in [
            json!({"code":200}),
            json!({"code":500,"data":good["data"]}),
            json!({"code":200,"data":{"msgId":"123","chatType":2,"toUserId":"alice","toGroupId":"group"}}),
        ] {
            assert!(!confirmed_private_reply(&bad, "alice"));
        }
    }
}

#[derive(Clone)]
pub(crate) struct DirectoryUser {
    pub id: String,
    pub name: String,
    pub department: String,
}
pub(crate) async fn search_users(
    http: &reqwest::Client,
    source: &Session,
    keyword: &str,
    page: u32,
) -> Result<(Vec<DirectoryUser>, bool), String> {
    if keyword.trim().is_empty()
        || keyword.chars().count() > 80
        || keyword.chars().any(char::is_control)
        || !(1..=20).contains(&page)
    {
        return Err("请输入 1–80 字姓名或账号".into());
    }
    let os = if cfg!(windows) { "win32" } else { "darwin" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    // CONTACT_V2 is the installed client's people-only directory search. No chat creation.
    let mut response = http.post("https://dongdong-api.eastmoney.com/chatserver/app/api/search/")
        .query(&[("searchType", "CONTACT_V2")]).timeout(std::time::Duration::from_secs(10))
        .header("token", source.token.as_str()).header("X-Job-Number", &source.badge).header("X-Unique-Key", &source.unique)
        .header("Device-Info", json!({"sessionType":"PC","deviceSystem":format!("{os} {arch}"),"productVersion":source.version,"version":source.version}).to_string())
        .json(&json!({"type":"CONTACT_V2","content":keyword.trim(),"params":{"pageNum":page,"pageSize":20}}))
        .send().await.map_err(|_| "暂时无法搜索咚咚用户，请重试")?;
    if !response.status().is_success() {
        return Err("咚咚用户查询失败，请检查登录或稍后重试".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response.chunk().await.map_err(|_| "用户查询中断，请重试")? {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err("用户查询结果过大，请缩小搜索范围".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let body: Value = serde_json::from_slice(&bytes).map_err(|_| "用户查询格式暂不支持")?;
    let more = body["data"]["searchResult"]
        .as_array()
        .is_some_and(|groups| {
            groups.iter().any(|g| {
                g["searchType"] == "CONTACT_V2"
                    && g["result"].as_array().is_some_and(|rows| rows.len() >= 20)
            })
        })
        && page < 20;
    Ok((parse_directory(&body, &source.badge)?, more))
}
fn parse_directory(v: &Value, self_id: &str) -> Result<Vec<DirectoryUser>, String> {
    let code = v["code"]
        .as_i64()
        .or_else(|| v["code"].as_str()?.parse().ok());
    if code != Some(200) {
        return Err("咚咚用户查询未成功，请重新登录或重试".into());
    }
    let groups = v["data"]["searchResult"]
        .as_array()
        .ok_or("用户查询格式暂不支持")?;
    let mut users = Vec::new();
    for group in groups.iter().filter(|g| g["searchType"] == "CONTACT_V2") {
        let Some(rows) = group["result"].as_array() else {
            continue;
        };
        for r in rows.iter().take(20) {
            let id = r["jobNumber"].as_str().unwrap_or("");
            let name = crate::message_source::clean(r["name"].as_str().unwrap_or(""), 80);
            if id.is_empty()
                || id.len() > 128
                || id == self_id
                || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                || name.is_empty()
                || users.iter().any(|u: &DirectoryUser| u.id == id)
            {
                continue;
            }
            users.push(DirectoryUser {
                id: id.into(),
                name,
                department: crate::message_source::clean(
                    r["departmentFullName"].as_str().unwrap_or(""),
                    160,
                ),
            });
        }
    }
    Ok(users)
}
#[cfg(test)]
mod directory_tests {
    use super::*;
    #[test]
    fn only_people_with_stable_ids_are_returned() {
        let v = json!({"code":200,"data":{"searchResult":[{"searchType":"GROUP","result":[{"jobNumber":"group","name":"群"}]},{"searchType":"CONTACT_V2","result":[{"jobNumber":"alice","name":"<em>同名</em>","departmentFullName":"部门 A"},{"jobNumber":"bob","name":"同名"},{"jobNumber":"alice","name":"重复"},{"jobNumber":"self","name":"本人"},{"name":"无账号"}]}]}});
        let users = parse_directory(&v, "self").unwrap();
        assert_eq!(users.len(), 2);
        assert_eq!(users[0].name, "同名");
        assert_eq!(users[0].department, "部门 A");
        assert!(parse_directory(&json!({"code":401}), "self").is_err());
        assert!(parse_directory(&json!({"code":200,"data":{}}), "self").is_err());
    }
    #[test]
    #[ignore = "Explicit read-only directory query; never sends a message or logs identities"]
    fn live_directory_lookup() {
        let query = std::env::var("EM_USE_DIRECTORY_QUERY").expect("explicit query required");
        let source = read_session().unwrap_or_else(|_| panic!("No local session"));
        tauri::async_runtime::block_on(async {
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let (users, _) = search_users(&http, &source, &query, 1)
                .await
                .unwrap_or_else(|e| panic!("{e}"));
            println!(
                "directory_count={} exact_name_found={}",
                users.len(),
                users.iter().any(|u| u.name == query)
            );
        });
    }
}

pub(crate) fn message_request(
    http: &reqwest::Client,
    s: &Session,
    path: &str,
) -> reqwest::RequestBuilder {
    http.get(format!("https://dongdong-api.eastmoney.com/chatserver/app/api/{path}"))
      .timeout(std::time::Duration::from_secs(15)).header("token",s.token.as_str()).header("X-Job-Number",&s.badge).header("X-Unique-Key",&s.unique)
      .header("Device-Info",json!({"sessionType":"PC","deviceSystem":if cfg!(windows){"win32"}else{"darwin"},"productVersion":s.version,"version":s.version}).to_string())
}

fn extract_image_salt(js: &str) -> Option<Zeroizing<String>> {
    let legacy = regex::Regex::new(
        r#"hashStr\(`\$\{[^}]+\.format\("YYYY-MM-DD"\)\}\|\|\$\{\w+\}\|\|\$\{(\w+)\}`\)"#,
    )
    .ok()?;
    let split = regex::Regex::new(
        r#"hashStr\(`\$\{\w+\}\|\|\$\{\w+\}\|\|\$\{(\w+)\}`\)(?s:.{0,200})\bdeviceDate\s*:"#,
    )
    .ok()?;
    let var = legacy
        .captures(js)
        .or_else(|| split.captures(js))
        .and_then(|c| c.get(1))?
        .as_str();
    let assign = regex::Regex::new(&format!(
        r#"\b{}=("[^"\r\n]{{1,128}}")"#,
        regex::escape(var)
    ))
    .ok()?;
    let literal = assign.captures(js)?.get(1)?.as_str();
    let s = serde_json::from_str::<String>(literal).ok()?;
    Some(Zeroizing::new(s))
}

// Reuse the installed client's media signing convention; do not persist session data.
pub(crate) fn image_request(
    http: &reqwest::Client,
    s: &Session,
    id: &str,
) -> Result<reqwest::RequestBuilder, String> {
    static SALT: std::sync::OnceLock<Option<Zeroizing<String>>> = std::sync::OnceLock::new();
    let salt = SALT
        .get_or_init(|| {
            for path in archive_candidates() {
                let Ok(mut archive) = Archive::open(&path) else {
                    continue;
                };
                for name in archive
                    .entries("seagull/renderer/dist/assets")
                    .into_iter()
                    .filter(|n| n.starts_with("index-") && n.ends_with(".js"))
                {
                    let Ok(js) = archive.text(&format!("seagull/renderer/dist/assets/{name}"))
                    else {
                        continue;
                    };
                    if let Some(salt) = extract_image_salt(&js) {
                        return Some(salt);
                    }
                }
            }
            None
        })
        .as_ref()
        .ok_or("当前咚咚版本的图片加载方式暂不兼容")?;
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let sign = format!(
        "{:x}",
        md5::compute(format!("{date}||{id}||{}", salt.as_str()))
    );
    Ok(message_request(http, s, "chat-file/downloadFile").query(&[
        ("id", id),
        ("sign", sign.as_str()),
        ("deviceDate", date.as_str()),
    ]))
}
