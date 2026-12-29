//! Native Lunar Client / Badlion Client launcher and current-session discovery.
//!
//! No PowerShell, batch file or generated launcher script participates in this path. The launcher
//! discovers Lunar's installed runtime, refreshes the selected Minecraft session when necessary,
//! builds the 1.8.9 OptiFine JVM command line, and creates the child process directly. Badlion
//! uses Lunar's Electron-as-Node runtime to call the installed `launcher.node` API directly, which
//! keeps its launcher UI out of the launch path while preserving the native KeepAlive channel.
//!
//! Child stdout/stderr go to a log file rather than inherited pipes. That detail is what keeps the
//! IPC reply immediate: an inherited pipe ties the parent's wait to the lifetime of the game JVM.
//!
//! 原生 Lunar Client / Badlion Client 启动与当前会话发现。
//!
//! 这条路径不使用 PowerShell、批处理或外部启动脚本。启动器在本机发现 Lunar 运行时、必要时刷新
//! Minecraft 会话、构造 1.8.9 OptiFine JVM 命令行，然后直接创建子进程。Badlion 使用 Lunar 的
//! Electron-as-Node 运行时直接调用内置 `launcher.node`，不启动可视化启动壳，同时保留原生保活通道。
//!
//! 子进程 stdout/stderr 写入日志文件而不是继承管道。正是这一点让 IPC 立刻返回：继承管道会让父进程
//! 的等待一直绑定到游戏 JVM 的生命周期。

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER,
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
};

use crate::{net, sys};

const LUNAR_VERSION: &str = "1.8.9";
const ASSET_INDEX: &str = "1.8";
const MAPPING_TOKEN: &str = "v1_8";
const DEFAULT_LAUNCHER_VERSION: &str = "3.8.9-ow";
const DEFAULT_OAUTH_CLIENT_ID: &str = "4358653d-21f6-4697-96bb-7963ff974196";
const MEMORY_FALLBACK_MB: u64 = 3072;
const TOKEN_REFRESH_LEAD_SECONDS: u64 = 300;
const USER_AGENT: &str = concat!("XelunLauncher/", env!("CARGO_PKG_VERSION"));
const LUNAR_ELECTRON_EXE: &str = "Lunar Client.exe";
const BADLION_VERSION: &str = "1.8.9";
const BADLION_MEMORY_MB: u64 = 3072;
const BADLION_WIDTH: u64 = 1280;
const BADLION_HEIGHT: u64 = 720;
const BADLION_HEADLESS_HOST: &str = include_str!("badlion_headless_host.js");
const BADLION_PROGRESS_PREFIX: &str = "__XELUN_PROGRESS__";
const CLIENT_LAUNCH_LOG: &str = "client-launch.log";

const DEFAULT_ENABLED_FLAGS: [&str; 20] = [
    "ServersCTA",
    "LoaderVersionSetting",
    "SocialMessaging",
    "LunarOAuthApp",
    "SelectModpack",
    "SatelliteAdOverwolf",
    "EmbeddedBrowserOpens",
    "ExternalLinkSSO",
    "HomeAdOverwolf",
    "MissionControlAdOverwolf",
    "AMDDriverFix",
    "ExploreModsAdOverwolf",
    "MissionControlTopAdOverwolf",
    "OverwolfCRN",
    "HomeTopAdOverwolf",
    "VersionsCreateProfile",
    "ProfileSharing",
    "EmbeddedStore",
    "OverwolfOverlay",
    "Speedrunning",
];

const DEFAULT_DISABLED_FLAGS: [&str; 3] = [
    "ProfileModsExploreCTA",
    "InstallVCRedistributable",
    "TopbarOutplayedPromotion",
];

static LAUNCHING: AtomicBool = AtomicBool::new(false);
static BADLION_PENDING: AtomicBool = AtomicBool::new(false);
static UUID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Progress event emitted while a Badlion headless launch is running.
/// Badlion headless 启动期间发出的进度事件。
pub type LaunchProgress = Arc<dyn Fn(Value) + Send + Sync>;

struct LaunchGuard;

impl Drop for LaunchGuard {
    fn drop(&mut self) {
        LAUNCHING.store(false, Ordering::SeqCst);
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

fn home_dir() -> Option<PathBuf> {
    env_path("USERPROFILE")
}

fn lunar_root() -> Option<PathBuf> {
    if let Some(root) = env_path("MCL_LUNAR_ROOT") {
        if root.is_dir() {
            return Some(root);
        }
    }
    let root = home_dir()?.join(".lunarclient");
    root.is_dir().then_some(root)
}

/// Resolve the game directory from Lunar Electron's launcher settings.
///
/// <p>The canonical location is `.lunarclient/settings/launcher.json`, with `settings.gameDirectory`
/// holding the directory that contains `servers.dat`. A manually selected executable may sit beside
/// a settings folder, so its directory is also checked before giving up.
///
/// <p>规范位置是 `.lunarclient/settings/launcher.json`，其中 `settings.gameDirectory` 指向包含
/// `servers.dat` 的游戏目录。手动选择的可执行文件旁也可能有 settings 目录，因此找不到规范位置时会
/// 检查其所在目录。
pub fn lunar_game_directory(local: &Path) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = lunar_root() {
        roots.push(root);
    }
    if let Some(executable) = load_cached_lunar_electron(local) {
        if let Some(parent) = executable.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    roots.into_iter().find_map(|root| {
        let settings = read_json(&root.join("settings").join("launcher.json")).ok()?;
        let configured = string_at(&settings, "/settings/gameDirectory")?;
        let path = PathBuf::from(configured);
        Some(if path.is_absolute() { path } else { root.join(path) })
    })
}

fn normalize_lunar_electron_candidate(path: &Path) -> Option<PathBuf> {
    if path
        .file_name()
        .and_then(|value| value.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(LUNAR_ELECTRON_EXE))
        && path.is_file()
    {
        return Some(path.to_path_buf());
    }
    if path.is_file() {
        if let Some(parent) = path.parent() {
            let sibling = parent.join(LUNAR_ELECTRON_EXE);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
        return None;
    }
    let executable = path.join(LUNAR_ELECTRON_EXE);
    executable.is_file().then_some(executable)
}

fn command_path_hint(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        return rest.find('"').map(|end| PathBuf::from(&rest[..end]));
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(index) = lower.find(".exe") {
        return Some(PathBuf::from(&trimmed[..index + 4]));
    }
    trimmed
        .split_whitespace()
        .next()
        .map(PathBuf::from)
}

#[cfg(windows)]
fn registry_string(key: HKEY, name: &str) -> Option<String> {
    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut kind = 0u32;
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            PWSTR(wide_name.as_ptr() as *mut u16),
            None,
            Some(&mut kind as *mut _ as *mut _),
            None,
            Some(&mut size),
        )
    };
    if status.is_err() || size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            PWSTR(wide_name.as_ptr() as *mut u16),
            None,
            Some(&mut kind as *mut _ as *mut _),
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let utf16: Vec<u16> = buffer[..size as usize]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(String::from_utf16_lossy(&utf16).trim_end_matches('\0').to_string())
}

#[cfg(windows)]
fn registry_lunar_electron_candidates() -> Vec<PathBuf> {
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let roots = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
    let views = [KEY_READ, KEY_READ | KEY_WOW64_32KEY];
    let mut candidates = Vec::new();
    for root in roots {
        for access in views {
            let subkey: Vec<u16> = UNINSTALL.encode_utf16().chain(std::iter::once(0)).collect();
            let mut uninstall_key = HKEY::default();
            let status = unsafe {
                RegOpenKeyExW(
                    root,
                    PWSTR(subkey.as_ptr() as *mut u16),
                    None,
                    access,
                    &mut uninstall_key,
                )
            };
            if status.is_err() {
                continue;
            }
            let mut index = 0u32;
            loop {
                let mut name_buffer = [0u16; 256];
                let mut length = name_buffer.len() as u32;
                let status = unsafe {
                    RegEnumKeyExW(
                        uninstall_key,
                        index,
                        Some(PWSTR(name_buffer.as_mut_ptr())),
                        &mut length,
                        None,
                        None,
                        None,
                        None,
                    )
                };
                if status.is_err() {
                    break;
                }
                index += 1;
                let entry_name = String::from_utf16_lossy(&name_buffer[..length as usize]);
                let entry_subkey: Vec<u16> = format!("{UNINSTALL}\\{entry_name}")
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let mut entry_key = HKEY::default();
                let status = unsafe {
                    RegOpenKeyExW(
                        root,
                        PWSTR(entry_subkey.as_ptr() as *mut u16),
                        None,
                        access,
                        &mut entry_key,
                    )
                };
                if status.is_err() {
                    continue;
                }
                let display_name = registry_string(entry_key, "DisplayName").unwrap_or_default();
                if display_name.to_ascii_lowercase().contains("lunar client") {
                    if let Some(location) = registry_string(entry_key, "InstallLocation") {
                        candidates.push(PathBuf::from(location));
                    }
                    if let Some(icon) = registry_string(entry_key, "DisplayIcon") {
                        if let Some(path) = command_path_hint(&icon) {
                            candidates.push(path);
                        }
                    }
                    if let Some(command) = registry_string(entry_key, "UninstallString") {
                        if let Some(path) = command_path_hint(&command) {
                            candidates.push(path);
                        }
                    }
                }
                unsafe {
                    let _ = RegCloseKey(entry_key);
                }
            }
            unsafe {
                let _ = RegCloseKey(uninstall_key);
            }
        }
    }
    candidates
}

#[cfg(not(windows))]
fn registry_lunar_electron_candidates() -> Vec<PathBuf> {
    Vec::new()
}

fn discover_lunar_electron() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(root) = env_path("MCL_LAUNCHER_INSTALL_DIR") {
        candidates.push(root);
    }
    if let Some(local) = env_path("LOCALAPPDATA") {
        candidates.push(local.join("Programs").join("Lunar Client"));
        candidates.push(local.join("Lunar Client"));
    }
    candidates.extend(registry_lunar_electron_candidates());
    if let Some(profile) = env_path("ProgramFiles") {
        candidates.push(profile.join("Lunar Client"));
    }
    if let Some(profile) = env_path("ProgramFiles(x86)") {
        candidates.push(profile.join("Lunar Client"));
    }
    candidates
        .iter()
        .find_map(|candidate| normalize_lunar_electron_candidate(candidate))
}

fn launcher_cache_path(local: &Path) -> PathBuf {
    local.join("client-launch.json")
}

fn read_launcher_config(local: &Path) -> Value {
    read_json(&launcher_cache_path(local)).unwrap_or_else(|_| {
        json!({
            "schema": 2,
            "selectedClient": "",
            "lunarElectron": ""
        })
    })
}

fn update_launcher_config(local: &Path, patch: Value) -> Result<Value, String> {
    let mut config = read_launcher_config(local);
    let Some(target) = config.as_object_mut() else {
        return Err("cache-write-failed".into());
    };
    target.insert("schema".into(), json!(2));
    if let Some(values) = patch.as_object() {
        for (key, value) in values {
            target.insert(key.clone(), value.clone());
        }
    }
    atomic_write(
        &launcher_cache_path(local),
        &serde_json::to_string_pretty(&config)
            .map_err(|_| "cache-write-failed".to_string())?,
    )?;
    Ok(config)
}

fn load_cached_lunar_electron(local: &Path) -> Option<PathBuf> {
    string_at(&read_launcher_config(local), "/lunarElectron")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

fn save_cached_lunar_electron(local: &Path, executable: &Path) -> Result<(), String> {
    update_launcher_config(
        local,
        json!({ "lunarElectron": executable.to_string_lossy() }),
    )
    .map(|_| ())
}

fn selected_launch_target(local: &Path) -> String {
    match string_at(&read_launcher_config(local), "/selectedClient") {
        Some("badlion") => "badlion".into(),
        Some("lunar") => "lunar".into(),
        _ => String::new(),
    }
}

fn set_selected_launch_target(local: &Path, target: &str) -> Result<(), String> {
    if target != "lunar" && target != "badlion" {
        return Err("unsupported-target".into());
    }
    update_launcher_config(local, json!({ "selectedClient": target })).map(|_| ())
}

fn detect_installed_clients(local: &Path) -> (Vec<Value>, Option<PathBuf>) {
    let mut clients = Vec::new();
    if let Some(root) = lunar_root() {
        if let Ok(runtime) = load_runtime(&root) {
            let java = runtime.java.to_string_lossy().into_owned();
            clients.push(json!({
                "id": "lunar",
                "name": "Lunar Client",
                "subtitle": "1.8.9 OptiFine",
                "path": java,
                "root": root.to_string_lossy(),
                "installed": true
            }));
        }
    }

    let electron = load_cached_lunar_electron(local).filter(|path| path.is_file());
    if let Some(executable) = electron.as_ref() {
        clients.push(json!({
            "id": "badlion",
            "name": "Badlion Client",
            "subtitle": "1.8.9 OptiFine · Lunar Electron",
            "path": executable.to_string_lossy(),
            "root": executable.parent().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            "installed": true
        }));
    }
    (clients, electron)
}

fn client_setup_payload(local: &Path, force_electron_scan: bool) -> Value {
    let mut electron = load_cached_lunar_electron(local);
    if force_electron_scan || electron.is_none() {
        electron = discover_lunar_electron();
        let _ = save_cached_lunar_electron(
            local,
            electron.as_deref().unwrap_or_else(|| Path::new("")),
        );
    }
    electron = electron.filter(|path| path.is_file());

    let (clients, _) = detect_installed_clients(local);
    let mut selected = selected_launch_target(local);
    let selected_exists = clients
        .iter()
        .any(|client| client["id"].as_str() == Some(selected.as_str()));
    if !selected_exists {
        selected = clients
            .first()
            .and_then(|client| client["id"].as_str())
            .unwrap_or("")
            .to_string();
        if !selected.is_empty() {
            let _ = set_selected_launch_target(local, &selected);
        }
    }
    json!({
        "ok": true,
        "selected": selected,
        "lunarElectron": electron.as_ref().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
        "clients": clients
    })
}

/// Scan local installations for client settings. `force_electron_scan` is used only by the explicit
/// rescan action; opening the page reuses the persisted Lunar Electron path as required.
/// 为客户端设置扫描本机安装。`force_electron_scan` 只供显式“重新扫描”使用；打开页面时按既有要求复用
/// 已持久化的 Lunar Electron 路径。
pub fn client_setup(local: &Path, force_electron_scan: bool) -> Value {
    client_setup_payload(local, force_electron_scan)
}

pub fn select_launch_target(local: &Path, target: &str) -> Value {
    if target != "lunar" && target != "badlion" {
        return json!({ "ok": false, "code": "unsupported-target" });
    }
    let (clients, _) = detect_installed_clients(local);
    if !clients.iter().any(|client| client["id"].as_str() == Some(target)) {
        return json!({ "ok": false, "code": "client-missing" });
    }
    match set_selected_launch_target(local, target) {
        Ok(()) => json!({ "ok": true, "setup": client_setup_payload(local, false) }),
        Err(code) => json!({ "ok": false, "code": code }),
    }
}

pub fn set_lunar_electron_path(local: &Path, executable: &Path) -> Value {
    let valid = executable.is_file()
        && executable
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(LUNAR_ELECTRON_EXE));
    if !valid {
        return json!({ "ok": false, "code": "client-missing" });
    }
    match save_cached_lunar_electron(local, executable) {
        Ok(()) => json!({ "ok": true, "setup": client_setup_payload(local, false) }),
        Err(code) => json!({ "ok": false, "code": code }),
    }
}

fn string_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn modified_rank(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(UNIX_EPOCH)
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|_| "file-unreadable".to_string())?;
    serde_json::from_str(&text).map_err(|_| "file-invalid".to_string())
}

fn read_tail(path: &Path, limit: u64) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    let mut file = File::open(path).ok()?;
    let length = metadata.len().min(limit);
    if length == 0 {
        return Some(String::new());
    }
    file.seek(SeekFrom::End(-(length as i64))).ok()?;
    let mut bytes = Vec::with_capacity(length as usize);
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn newest_matching_file(
    directory: &Path,
    predicate: impl Fn(&str) -> bool,
) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(directory).ok()?.flatten() {
        let path = entry.path();
        if !entry.file_type().ok()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !predicate(&name) {
            continue;
        }
        let modified = modified_rank(&path);
        if best.as_ref().map(|(time, _)| modified > *time).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, path)| path)
}

fn newest_file_recursive(
    directory: &Path,
    predicate: &impl Fn(&str) -> bool,
    best: &mut Option<(SystemTime, PathBuf)>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            newest_file_recursive(&path, predicate, best);
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if predicate(&name) {
                let modified = modified_rank(&path);
                if best.as_ref().map(|(time, _)| modified > *time).unwrap_or(true) {
                    *best = Some((modified, path));
                }
            }
        }
    }
}

fn find_newest_file(directory: &Path, predicate: impl Fn(&str) -> bool) -> Option<PathBuf> {
    let mut best = None;
    newest_file_recursive(directory, &predicate, &mut best);
    best.map(|(_, path)| path)
}

fn newest_dir_with_marker(directory: &Path, marker: &str) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(directory).ok()?.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let path = entry.path();
        if !path.join(marker).is_file() {
            continue;
        }
        let modified = modified_rank(&path);
        if best.as_ref().map(|(time, _)| modified > *time).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, path)| path)
}

fn collect_json_files(root: &Path, directory: &Path, output: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_json_files(root, &path, output);
        } else if file_type.is_file()
            && path.extension().and_then(|value| value.to_str()) == Some("json")
        {
            output.push(path);
        }
    }
}

fn feature_flags_from(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .rev()
        .find_map(|line| {
            line.find(prefix).map(|index| {
                line[index + prefix.len()..]
                    .split(',')
                    .map(str::trim)
                    .filter(|flag| !flag.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default()
}

fn launcher_version_from(text: &str) -> Option<String> {
    const MARKER: &str = "System info: Lunar Client Launcher ";
    text.lines().rev().find_map(|line| {
        line.find(MARKER)
            .and_then(|index| line[index + MARKER.len()..].split_whitespace().next())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn oauth_client_id_from(text: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let start = line.find("client_id=")? + "client_id=".len();
        let tail = &line[start..];
        let end = tail
            .find(|ch: char| !ch.is_ascii_hexdigit() && ch != '-')
            .unwrap_or(tail.len());
        let candidate = &tail[..end];
        (candidate.len() == 36).then(|| candidate.to_string())
    })
}

fn combined_launcher_log(root: &Path) -> String {
    let logs = root.join("logs").join("launcher");
    let old = read_tail(&logs.join("main.old.log"), 8 * 1024 * 1024).unwrap_or_default();
    let current = read_tail(&logs.join("main.log"), 8 * 1024 * 1024).unwrap_or_default();
    format!("{old}\n{current}")
}

struct LunarRuntime {
    root: PathBuf,
    multiver: PathBuf,
    java: PathBuf,
    natives: PathBuf,
    ui: PathBuf,
    mods: PathBuf,
    logs: PathBuf,
    assets: PathBuf,
    textures: PathBuf,
    accounts_file: PathBuf,
    game_dir: PathBuf,
    memory_mb: u64,
    installation_id: String,
    classpath: Vec<PathBuf>,
    external_files: Vec<String>,
    feature_flags: Value,
    launcher_version: String,
    oauth_client_id: String,
}

fn push_classpath(
    classpath: &mut Vec<PathBuf>,
    multiver: &Path,
    predicate: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let path = newest_matching_file(multiver, predicate).ok_or_else(|| "client-missing".to_string())?;
    classpath.push(path);
    Ok(())
}

fn load_runtime(root: &Path) -> Result<LunarRuntime, String> {
    let multiver = root.join("offline").join("multiver");
    if !multiver.is_dir() {
        return Err("client-missing".into());
    }
    let java = find_newest_file(&root.join("jre"), |name| {
        name.eq_ignore_ascii_case("javaw.exe")
    })
    .ok_or_else(|| "client-missing".to_string())?;
    let natives = newest_dir_with_marker(&multiver.join("natives"), "lwjgl64.dll")
        .ok_or_else(|| "client-missing".to_string())?;
    let ui = newest_dir_with_marker(&root.join("ui"), "index.html")
        .ok_or_else(|| "client-missing".to_string())?;

    let launcher_settings = read_json(&root.join("settings").join("launcher.json")).ok();
    let game_dir = launcher_settings
        .as_ref()
        .and_then(|value| string_at(value, "/settings/gameDirectory"))
        .map(PathBuf::from)
        .or_else(|| env_path("APPDATA").map(|path| path.join(".minecraft")))
        .ok_or_else(|| "client-missing".to_string())?;
    let memory_mb = launcher_settings
        .as_ref()
        .and_then(|value| value.pointer("/settings/allocatedMemory").and_then(Value::as_u64))
        .filter(|value| *value > 0)
        .unwrap_or(MEMORY_FALLBACK_MB);
    let installation_id = fs::read_to_string(root.join("launcher-cache").join("installation-id"))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "not specified".into());

    let mut classpath = Vec::new();
    push_classpath(&mut classpath, &multiver, |name| {
        name.starts_with("common-") && name.ends_with("-all-nomappings.jar")
    })?;
    let mappings = multiver.join(format!("lunar-platform-mappings-{MAPPING_TOKEN}.jar"));
    if !mappings.is_file() {
        return Err("client-missing".into());
    }
    classpath.push(mappings);
    push_classpath(&mut classpath, &multiver, |name| {
        name.starts_with("optifine-") && name.ends_with("-all.jar")
    })?;
    push_classpath(&mut classpath, &multiver, |name| {
        name.starts_with("genesis-") && name.ends_with("-all.jar")
    })?;
    push_classpath(&mut classpath, &multiver, |name| {
        name.starts_with("legacy-") && name.ends_with("-all-nomappings.jar")
    })?;
    for exact in ["lunar-lang.jar", "lunar.jar"] {
        let path = multiver.join(exact);
        if !path.is_file() {
            return Err("client-missing".into());
        }
        classpath.push(path);
    }

    let preferred_optifine = multiver.join("OptiFine_v1_8.jar");
    let optifine = if preferred_optifine.is_file() {
        preferred_optifine
    } else {
        newest_matching_file(&multiver, |name| {
            name.starts_with("OptiFine_v") && name.ends_with(".jar")
        })
        .ok_or_else(|| "client-missing".to_string())?
    };
    let optifine_jar = optifine
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "client-missing".to_string())?
        .to_string();

    let mut external_paths = Vec::new();
    collect_json_files(&multiver, &multiver, &mut external_paths);
    external_paths.sort_by_key(|path| {
        path.strip_prefix(&multiver)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase()
    });
    let mut external_files = vec![optifine_jar.clone()];
    for path in external_paths {
        if let Ok(relative) = path.strip_prefix(&multiver) {
            external_files.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }

    let log_text = combined_launcher_log(root);
    let mut enabled = feature_flags_from(&log_text, "[Metadata] Feature Flags enabled: ");
    let mut disabled = feature_flags_from(&log_text, "[Metadata] Feature Flags disabled: ");
    if enabled.is_empty() {
        enabled = DEFAULT_ENABLED_FLAGS.iter().map(|flag| (*flag).to_string()).collect();
    }
    if disabled.is_empty() {
        disabled = DEFAULT_DISABLED_FLAGS.iter().map(|flag| (*flag).to_string()).collect();
    }
    let launcher_version =
        launcher_version_from(&log_text).unwrap_or_else(|| DEFAULT_LAUNCHER_VERSION.to_string());
    let auth_log = read_tail(&root.join("logs").join("launcher").join("auth.log"), 4 * 1024 * 1024)
        .unwrap_or_default();
    let oauth_client_id =
        oauth_client_id_from(&auth_log).unwrap_or_else(|| DEFAULT_OAUTH_CLIENT_ID.to_string());

    Ok(LunarRuntime {
        root: root.to_path_buf(),
        multiver,
        java,
        natives,
        ui,
        mods: root.join("profiles").join("1.8").join("mods"),
        logs: root.join("profiles").join("1.8").join("logs"),
        assets: root.join("shared").join("assets"),
        textures: root.join("textures"),
        accounts_file: root.join("settings").join("game").join("accounts.json"),
        game_dir,
        memory_mb,
        installation_id,
        classpath,
        external_files,
        feature_flags: json!({ "enabled": enabled, "disabled": disabled }),
        launcher_version,
        oauth_client_id,
    })
}

/// Pick the same active account Lunar uses: activeAccountLocalId, then a matching username,
/// then the first entry as the previous launcher's last-resort fallback.
/// 选择与 Lunar 相同的当前账号：activeAccountLocalId、匹配的用户名，最后退回第一项。
#[derive(Debug, Clone, PartialEq, Eq)]
enum AccountLocator {
    Object(String),
    Array(usize),
}

fn locate_active_account(accounts_file: &Value) -> Option<(AccountLocator, &Value)> {
    let selected = accounts_file["activeAccountLocalId"].as_str();
    match accounts_file.get("accounts")? {
        Value::Object(map) => {
            let key = selected
                .and_then(|id| {
                    map.contains_key(id).then(|| id.to_string()).or_else(|| {
                        map.iter()
                            .find(|(_, entry)| string_at(entry, "/username") == Some(id))
                            .map(|(key, _)| key.clone())
                    })
                })
                .or_else(|| map.keys().next().cloned())?;
            let entry = map.get(&key)?;
            Some((AccountLocator::Object(key), entry))
        }
        Value::Array(items) => {
            let index = selected
                .and_then(|id| {
                    items.iter().position(|entry| {
                        string_at(entry, "/localId") == Some(id)
                            || string_at(entry, "/username") == Some(id)
                    })
                })
                .unwrap_or(0);
            items
                .get(index)
                .map(|entry| (AccountLocator::Array(index), entry))
        }
        _ => None,
    }
}

fn session_uuid(entry: &Value) -> Option<String> {
    string_at(entry, "/minecraftProfile/id")
        .or_else(|| string_at(entry, "/minecraftProfile/uuid"))
        .or_else(|| string_at(entry, "/uuid"))
        .map(|value| value.chars().filter(|ch| ch.is_ascii_hexdigit()).collect::<String>())
        .filter(|value| value.len() == 32)
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct Session {
    username: String,
    uuid: Option<String>,
}

#[cfg(test)]
fn parse_session(accounts_file: &Value) -> Option<Session> {
    let (_, entry) = locate_active_account(accounts_file)?;
    let username = string_at(entry, "/username")?.to_string();
    Some(Session {
        username,
        uuid: session_uuid(entry),
    })
}

fn account_locator_id(locator: &AccountLocator, entry: &Value) -> String {
    match locator {
        AccountLocator::Object(key) => key.clone(),
        AccountLocator::Array(_) => string_at(entry, "/localId")
            .or_else(|| string_at(entry, "/username"))
            .unwrap_or("")
            .to_string(),
    }
}

fn account_available(entry: &Value) -> bool {
    string_at(entry, "/username").is_some()
        && session_uuid(entry).is_some()
        && (string_at(entry, "/accessToken").is_some()
            || string_at(entry, "/refreshToken").is_some())
}

fn enumerate_accounts(document: &Value) -> Vec<(AccountLocator, &Value)> {
    match document.get("accounts") {
        Some(Value::Object(map)) => map
            .iter()
            .map(|(key, entry)| (AccountLocator::Object(key.clone()), entry))
            .collect(),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, entry)| (AccountLocator::Array(index), entry))
            .collect(),
        _ => Vec::new(),
    }
}

fn find_account_by_id<'a>(
    document: &'a Value,
    account_id: &str,
) -> Option<(AccountLocator, &'a Value)> {
    enumerate_accounts(document)
        .into_iter()
        .find(|(locator, entry)| account_locator_id(locator, entry) == account_id)
}

fn avatar_payload(uuid: Option<&str>) -> (Value, Value) {
    match uuid {
        Some(uuid) => (
            json!(format!("https://mc-heads.net/avatar/{uuid}/96")),
            json!(format!("https://crafthead.net/avatar/{uuid}/96")),
        ),
        None => (Value::Null, Value::Null),
    }
}

fn unauthenticated_session() -> Value {
    json!({
        "authenticated": false,
        "activeAccountId": "",
        "username": "",
        "uuid": "",
        "avatar": Value::Null,
        "avatarFallback": Value::Null,
        "accounts": []
    })
}

fn session_payload(document: &Value) -> Value {
    let Some((active_locator, active_entry)) = locate_active_account(document) else {
        return unauthenticated_session();
    };
    let username = string_at(active_entry, "/username").unwrap_or("").to_string();
    let uuid = session_uuid(active_entry);
    let (avatar, avatar_fallback) = avatar_payload(uuid.as_deref());
    let active_id = account_locator_id(&active_locator, active_entry);
    let accounts: Vec<Value> = enumerate_accounts(document)
        .into_iter()
        .map(|(locator, entry)| {
            let account_uuid = session_uuid(entry);
            let (account_avatar, account_avatar_fallback) =
                avatar_payload(account_uuid.as_deref());
            let id = account_locator_id(&locator, entry);
            json!({
                "id": id,
                "username": string_at(entry, "/username").unwrap_or(""),
                "uuid": account_uuid.unwrap_or_default(),
                "avatar": account_avatar,
                "avatarFallback": account_avatar_fallback,
                "active": locator == active_locator,
                "available": account_available(entry)
            })
        })
        .collect();
    json!({
        "authenticated": true,
        "activeAccountId": active_id,
        "username": username,
        "uuid": uuid.unwrap_or_default(),
        "avatar": avatar,
        "avatarFallback": avatar_fallback,
        "accounts": accounts
    })
}

/// The active Lunar gameplay account plus every signed-in account, reduced to display-safe fields.
/// Lunar 当前游戏账号以及全部已登录账号，只返回可安全展示的字段。
pub fn session() -> Value {
    let Some(root) = lunar_root() else {
        return unauthenticated_session();
    };
    let path = root.join("settings").join("game").join("accounts.json");
    read_json(&path)
        .map(|document| session_payload(&document))
        .unwrap_or_else(|_| unauthenticated_session())
}

fn select_account_at(path: &Path, account_id: &str) -> Value {
    let mut document = match read_json(path) {
        Ok(document) => document,
        Err(_) => return json!({ "ok": false, "code": "no-session" }),
    };
    let Some((_, entry)) = find_account_by_id(&document, account_id) else {
        return json!({ "ok": false, "code": "account-not-found" });
    };
    if !account_available(entry) {
        return json!({ "ok": false, "code": "account-unavailable" });
    }
    let Some(object) = document.as_object_mut() else {
        return json!({ "ok": false, "code": "accounts-invalid" });
    };
    object.insert("activeAccountLocalId".into(), json!(account_id));
    let backup = path.with_extension("json.bak");
    let _ = fs::copy(path, backup);
    let serialized = match serde_json::to_string_pretty(&document) {
        Ok(serialized) => serialized,
        Err(_) => return json!({ "ok": false, "code": "accounts-invalid" }),
    };
    if atomic_write(path, &serialized).is_err() {
        return json!({ "ok": false, "code": "account-write-failed" });
    }
    json!({ "ok": true, "session": session_payload(&document) })
}

/// Replace Lunar's active account with one of the accounts already signed in there.
/// 用 Lunar 中已登录的另一个账号替换当前有效账号。
pub fn select_account(account_id: &str) -> Value {
    if account_id.trim().is_empty() {
        return json!({ "ok": false, "code": "account-not-found" });
    }
    let Some(root) = lunar_root() else {
        return json!({ "ok": false, "code": "no-session" });
    };
    let path = root.join("settings").join("game").join("accounts.json");
    select_account_at(&path, account_id)
}

struct AccountContext {
    document: Value,
    path: PathBuf,
    locator: AccountLocator,
    username: String,
    uuid: String,
    access_token: String,
    refresh_token: String,
}

fn account_entry_mut<'a>(
    document: &'a mut Value,
    locator: &AccountLocator,
) -> Option<&'a mut Value> {
    match locator {
        AccountLocator::Object(key) => document.get_mut("accounts")?.get_mut(key),
        AccountLocator::Array(index) => document.get_mut("accounts")?.get_mut(*index),
    }
}

fn load_account(path: &Path) -> Result<AccountContext, String> {
    let document = read_json(path).map_err(|_| "no-session".to_string())?;
    let (locator, entry) =
        locate_active_account(&document).ok_or_else(|| "no-session".to_string())?;
    let username = string_at(entry, "/username")
        .ok_or_else(|| "no-session".to_string())?
        .to_string();
    let uuid = session_uuid(entry).ok_or_else(|| "no-session".to_string())?;
    let access_token = string_at(entry, "/accessToken")
        .unwrap_or("")
        .to_string();
    let refresh_token = string_at(entry, "/refreshToken")
        .unwrap_or("")
        .to_string();
    if access_token.is_empty() && refresh_token.is_empty() {
        return Err("no-session".into());
    }
    Ok(AccountContext {
        document,
        path: path.to_path_buf(),
        locator,
        username,
        uuid,
        access_token,
        refresh_token,
    })
}

fn jwt_payload(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| URL_SAFE.decode(payload))
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn jwt_expiry(token: &str) -> Option<u64> {
    let value = jwt_payload(token)?;
    value["exp"].as_u64()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn form_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Value, String> {
    let body = fields
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    let agent = net::agent(
        &net::host_of(url),
        Duration::from_secs(10),
        Duration::from_secs(30),
        USER_AGENT,
    );
    agent
        .post(url)
        .set("Accept", "application/json")
        .set("Content-Type", "application/x-www-form-urlencoded")
        .send_string(&body)
        .map_err(|_| "auth-failed".to_string())?
        .into_json::<Value>()
        .map_err(|_| "auth-failed".to_string())
}

fn post_json(url: &str, body: &Value) -> Result<Value, String> {
    let agent = net::agent(
        &net::host_of(url),
        Duration::from_secs(10),
        Duration::from_secs(30),
        USER_AGENT,
    );
    agent
        .post(url)
        .set("Accept", "application/json")
        .set("Content-Type", "application/json")
        .send_string(&serde_json::to_string(body).map_err(|_| "auth-failed".to_string())?)
        .map_err(|_| "auth-failed".to_string())?
        .into_json::<Value>()
        .map_err(|_| "auth-failed".to_string())
}

struct RefreshedToken {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

#[derive(Clone, Copy)]
struct OAuthRefreshFlow {
    token_url: &'static str,
    client_id: &'static str,
    scope: &'static str,
    xbox_ticket_prefix: &'static str,
}

fn oauth_refresh_flow(access_token: &str, fallback_client_id: &str) -> OAuthRefreshFlow {
    let aid = jwt_payload(access_token)
        .and_then(|payload| payload["aid"].as_str().map(str::to_string))
        .unwrap_or_default();
    if aid == "00000000402b5328"
        || aid == "00000000-0000-0000-0000-0000402b5328"
    {
        // Lunar's legacy device-code accounts use the public Xbox Live client and the "t=" RPS
        // ticket prefix. This is the path selected by launcher's own hU/fU strategy.
        return OAuthRefreshFlow {
            token_url: "https://login.live.com/oauth20_token.srf",
            client_id: "00000000402b5328",
            scope: "service::user.auth.xboxlive.com::MBI_SSL",
            xbox_ticket_prefix: "t",
        };
    }
    // Lunar OAuth accounts use Microsoft identity platform v2 and the "d=" RPS ticket prefix.
    // An unknown aid used to be refreshed with the same v2 client, which is also the least
    // surprising compatibility fallback for older account records.
    let client_id = if aid == "4358653d-21f6-4697-96bb-7963ff974196"
        || fallback_client_id.is_empty()
    {
        "4358653d-21f6-4697-96bb-7963ff974196"
    } else {
        // The runtime value can only be one of the known public launcher clients. Keep the static
        // lifetime expected by OAuthRefreshFlow.
        if fallback_client_id == "00000000402b5328" {
            "00000000402b5328"
        } else {
            "4358653d-21f6-4697-96bb-7963ff974196"
        }
    };
    OAuthRefreshFlow {
        token_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
        client_id,
        scope: "XboxLive.signin offline_access",
        xbox_ticket_prefix: "d",
    }
}

fn refresh_minecraft_token(
    client_id: &str,
    access_token: &str,
    refresh_token: &str,
) -> Result<RefreshedToken, String> {
    if refresh_token.is_empty() {
        return Err("auth-failed".into());
    }
    let flow = oauth_refresh_flow(access_token, client_id);
    let msa = post_form(
        flow.token_url,
        &[
            ("client_id", flow.client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", flow.scope),
        ],
    )?;
    let msa_access = string_at(&msa, "/access_token").ok_or_else(|| "auth-failed".to_string())?;
    let xbl = post_json(
        "https://user.auth.xboxlive.com/user/authenticate",
        &json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("{}={msa_access}", flow.xbox_ticket_prefix)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
    )?;
    let xbl_token = string_at(&xbl, "/Token").ok_or_else(|| "auth-failed".to_string())?;
    let xsts = post_json(
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        &json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
    )?;
    let xsts_token = string_at(&xsts, "/Token").ok_or_else(|| "auth-failed".to_string())?;
    let uhs = string_at(&xsts, "/DisplayClaims/xui/0/uhs")
        .ok_or_else(|| "auth-failed".to_string())?;
    let minecraft = post_json(
        "https://api.minecraftservices.com/authentication/login_with_xbox",
        &json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }),
    )?;
    let next_refresh = string_at(&msa, "/refresh_token")
        .unwrap_or(refresh_token)
        .to_string();
    parse_minecraft_refresh_response(&minecraft, next_refresh)
}

fn parse_minecraft_refresh_response(
    minecraft: &Value,
    refresh_token: String,
) -> Result<RefreshedToken, String> {
    // Mojang's login_with_xbox endpoint returns snake_case here, unlike the camelCase accessToken
    // returned by several other authentication helpers. Accept both spellings so API wrappers and
    // older responses remain compatible.
    let access_token = string_at(minecraft, "/access_token")
        .or_else(|| string_at(minecraft, "/accessToken"))
        .ok_or_else(|| "auth-failed".to_string())?
        .to_string();
    let expires_in = minecraft["expires_in"].as_u64().unwrap_or(0);
    Ok(RefreshedToken {
        access_token,
        refresh_token,
        expires_in,
    })
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

fn unix_to_rfc3339(seconds: u64) -> String {
    let seconds = seconds as i64;
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = of_day / 3600;
    let minute = (of_day % 3600) / 60;
    let second = of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "file-write-failed".to_string())?;
    }
    let temporary = path.with_extension(format!(
        "{}.tmp.{}",
        path.extension().and_then(|value| value.to_str()).unwrap_or("json"),
        std::process::id()
    ));
    fs::write(&temporary, content).map_err(|_| "file-write-failed".to_string())?;
    if fs::rename(&temporary, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&temporary, path).map_err(|_| "file-write-failed".to_string())?;
    }
    Ok(())
}

fn persist_accounts(context: &mut AccountContext) -> Result<(), String> {
    let serialized =
        serde_json::to_string_pretty(&context.document).map_err(|_| "auth-failed".to_string())?;
    let backup = context.path.with_extension("json.bak");
    let _ = fs::copy(&context.path, backup);
    atomic_write(&context.path, &serialized).map_err(|_| "auth-failed".to_string())
}

fn account_needs_refresh(context: &AccountContext) -> bool {
    jwt_expiry(&context.access_token)
        .map(|expiry| expiry <= unix_now().saturating_add(TOKEN_REFRESH_LEAD_SECONDS))
        .unwrap_or(true)
}

fn store_access_token(
    context: &mut AccountContext,
    access_token: String,
    expires_at: u64,
) -> Result<(), String> {
    context.access_token = access_token.clone();
    let entry = account_entry_mut(&mut context.document, &context.locator)
        .ok_or_else(|| "auth-failed".to_string())?;
    if !entry.is_object() {
        return Err("auth-failed".into());
    }
    let object = entry.as_object_mut().unwrap();
    object.insert("accessToken".into(), json!(access_token));
    if expires_at > 0 {
        object.insert(
            "accessTokenExpiresAt".into(),
            json!(unix_to_rfc3339(expires_at)),
        );
    }
    persist_accounts(context)
}

fn ensure_fresh_account(context: &mut AccountContext, client_id: &str) -> Result<(), String> {
    if !account_needs_refresh(context) {
        return Ok(());
    }
    let refreshed =
        refresh_minecraft_token(client_id, &context.access_token, &context.refresh_token)?;
    context.access_token = refreshed.access_token.clone();
    context.refresh_token = refreshed.refresh_token.clone();
    let expires_at = unix_now().saturating_add(refreshed.expires_in);
    let entry = account_entry_mut(&mut context.document, &context.locator)
        .ok_or_else(|| "auth-failed".to_string())?;
    if let Some(object) = entry.as_object_mut() {
        object.insert("refreshToken".into(), json!(refreshed.refresh_token));
    } else {
        return Err("auth-failed".into());
    }
    store_access_token(context, refreshed.access_token, expires_at)
}

fn ensure_lunar_account_fresh(
    _local: &Path,
    accounts_path: &Path,
    client_id: &str,
) -> Result<(), String> {
    let mut context = load_account(accounts_path)?;
    ensure_fresh_account(&mut context, client_id)
}

fn pseudo_uuid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let counter = UUID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut hasher = Sha256::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(counter.to_le_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

fn append_server_argument(arguments: &mut Vec<String>, server: Option<&str>) {
    if let Some(address) = server {
        arguments.push("--server".into());
        arguments.push(address.to_string());
    }
}

fn lunar_arguments(
    runtime: &LunarRuntime,
    account: &AccountContext,
    server: Option<&str>,
) -> Vec<String> {
    let classpath_text = runtime
        .classpath
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(";");
    let ichor_classpath = runtime
        .classpath
        .iter()
        .filter_map(|path| path.file_name().and_then(|value| value.to_str()))
        .collect::<Vec<_>>()
        .join(",");
    let external_files = runtime.external_files.join(",");
    let feature_flags = runtime.feature_flags.to_string();
    let mods = runtime.mods.to_string_lossy();
    let logs = runtime.logs.to_string_lossy();
    let natives = runtime.natives.to_string_lossy();
    let game_dir = runtime.game_dir.to_string_lossy();
    let assets = runtime.assets.to_string_lossy();
    let textures = runtime.textures.to_string_lossy();
    let ui = runtime.ui.to_string_lossy();
    let multiver = runtime.multiver.to_string_lossy();
    let root = runtime.root.to_string_lossy();

    let mut arguments = vec![
        "--add-modules".into(),
        "jdk.naming.dns".into(),
        "--add-exports".into(),
        "jdk.naming.dns/com.sun.jndi.dns=java.naming".into(),
        "-Dlog4j2.formatMsgNoLookups=true".into(),
        "--add-opens".into(),
        "java.base/java.io=ALL-UNNAMED".into(),
        "-XX:+UseStringDeduplication".into(),
        "-XX:FlightRecorderOptions=repository=jfr".into(),
        "-XX:+UnlockDiagnosticVMOptions".into(),
        "-XX:-UseBASE64Intrinsics".into(),
        "-Dichor.filteredGenesisSentries=.*lcqt.*|.*Some of your mods are incompatible with the game or each other.*".into(),
        "-Dlunar.webosr.url=file:index.html".into(),
        format!("-Xmx{}m", runtime.memory_mb),
        format!("-Dlunar.dataDir={root}"),
        format!("-Dichor.fabric.localModPath={mods}"),
        format!("-Djava.library.path={natives}"),
        format!("-Dlog4j.configurationFile={logs}\\config.xml"),
        format!("-Dichor.logsFile={logs}\\ichor-boot.log"),
        "-Dichor.usingIsolatedProfiles=true".into(),
        "-XX:+DisableAttachMechanism".into(),
        "-XX:-CreateCoredumpOnCrash".into(),
        "-XX:-CreateMinidumpOnCrash".into(),
        "-cp".into(),
        classpath_text,
        "com.moonsworth.lunar.genesis.Genesis".into(),
        "--version".into(),
        LUNAR_VERSION.into(),
        "--launcherVersion".into(),
        runtime.launcher_version.clone(),
        "--launcherFeatureFlags".into(),
        feature_flags,
        "--installationId".into(),
        runtime.installation_id.clone(),
        "--launchId".into(),
        pseudo_uuid(),
        "--username".into(),
        account.username.clone(),
        "--uuid".into(),
        account.uuid.clone(),
        "--accessToken".into(),
        account.access_token.clone(),
        "--userProperties".into(),
        "{}".into(),
        "--assetIndex".into(),
        ASSET_INDEX.into(),
        "--gameDir".into(),
        game_dir.into_owned(),
        "--assetsDir".into(),
        assets.into_owned(),
        "--texturesDir".into(),
        textures.into_owned(),
        "--uiDir".into(),
        ui.into_owned(),
        "--webosrDir".into(),
        natives.into_owned(),
        "--workingDirectory".into(),
        ".".into(),
        "--classpathDir".into(),
        multiver.into_owned(),
        "--width".into(),
        "1280".into(),
        "--height".into(),
        "720".into(),
        "--ichorClassPath".into(),
        ichor_classpath,
        "--ichorExternalFiles".into(),
        external_files,
    ];
    append_server_argument(&mut arguments, server);
    arguments
}

fn launch_stdio(local: &Path, label: &str, program: &Path) -> (Stdio, Stdio) {
    let logs = local.join("logs");
    let _ = fs::create_dir_all(&logs);
    let path = logs.join("client-launch.log");
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return (Stdio::null(), Stdio::null());
    };
    let _ = writeln!(
        file,
        "[Xelun] launching {label}: {}",
        program.to_string_lossy()
    );
    let stderr = file.try_clone().map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    (Stdio::from(file), stderr)
}

fn spawn_game_process(
    local: &Path,
    label: &str,
    program: &Path,
    arguments: &[String],
    working_directory: Option<&Path>,
) -> Result<u32, String> {
    let (stdout, stderr) = launch_stdio(local, label, program);
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    if let Some(directory) = working_directory {
        command.current_dir(directory);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Detach the game from the launcher's process group so closing Xelun never cascades into it.
        // 把游戏与启动器进程组分开，关闭 Xelun 不会级联关掉游戏。
        command.creation_flags(0x0000_0200);
    }
    let child = command.spawn().map_err(|_| "launch-failed".to_string())?;
    Ok(child.id())
}

fn already_running(target: &str) -> bool {
    let wanted = if target == "lunar" { "Lunar" } else { "Badlion" };
    crate::inject::scan()
        .iter()
        .any(|entry| entry["client"].as_str() == Some(wanted))
}

fn launch_lunar(local: &Path, server: Option<&str>) -> Result<u32, String> {
    let root = lunar_root().ok_or_else(|| "no-session".to_string())?;
    let runtime = load_runtime(&root)?;
    ensure_lunar_account_fresh(
        local,
        &runtime.accounts_file,
        &runtime.oauth_client_id,
    )?;
    let account = load_account(&runtime.accounts_file)?;
    let arguments = lunar_arguments(&runtime, &account, server);
    spawn_game_process(
        local,
        "Lunar Client 1.8.9 OptiFine",
        &runtime.java,
        &arguments,
        Some(&runtime.multiver),
    )
}

fn badlion_accounts_path() -> Option<PathBuf> {
    let path = lunar_root()?
        .join("settings")
        .join("game")
        .join("accounts.json");
    path.is_file().then_some(path)
}

fn usable_badlion_java_bin(path: &Path) -> bool {
    path.join("javaw.exe").is_file() || path.join("java.exe").is_file()
}

fn normalise_badlion_java_dir(path: &Path) -> Option<PathBuf> {
    if usable_badlion_java_bin(path) {
        return Some(path.to_path_buf());
    }
    let nested = path.join("bin");
    usable_badlion_java_bin(&nested).then_some(nested)
}

fn badlion_java_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("jdk-17") {
        4
    } else if lower.starts_with("jdk-") {
        3
    } else if lower.starts_with("jre1.8") {
        2
    } else if lower.starts_with("jre") {
        1
    } else {
        0
    }
}

fn discover_badlion_java_dir_in(data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for entry in fs::read_dir(data_dir).ok()?.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let bin = entry.path().join("bin");
        if !usable_badlion_java_bin(&bin) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        candidates.push((badlion_java_rank(&name), modified_rank(&bin), bin));
    }
    candidates
        .into_iter()
        .max_by_key(|(rank, modified, _)| (*rank, *modified))
        .map(|(_, _, path)| path)
}

fn discover_badlion_java_dir() -> Option<PathBuf> {
    for name in ["XELUN_BADLION_JAVA_DIR", "BADLION_JAVA_DIR"] {
        if let Some(path) = env_path(name).and_then(|path| normalise_badlion_java_dir(&path)) {
            return Some(path);
        }
    }
    let data_dir = env_path("APPDATA")?
        .join("Badlion Client")
        .join("Data");
    discover_badlion_java_dir_in(&data_dir)
}

fn badlion_headless_host_path(local: &Path) -> PathBuf {
    local
        .join("runtime")
        .join("badlion-headless-host.js")
}

fn materialize_badlion_headless_host(local: &Path) -> Result<PathBuf, String> {
    let path = badlion_headless_host_path(local);
    if fs::read_to_string(&path).ok().as_deref() == Some(BADLION_HEADLESS_HOST) {
        return Ok(path);
    }
    atomic_write(&path, BADLION_HEADLESS_HOST)
        .map_err(|_| "launch-failed".to_string())?;
    Ok(path)
}

struct BadlionPendingGuard {
    keep: bool,
}

impl BadlionPendingGuard {
    fn acquire() -> Result<Self, String> {
        if BADLION_PENDING.swap(true, Ordering::SeqCst) {
            return Err("already-launching".into());
        }
        Ok(Self { keep: false })
    }

    fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for BadlionPendingGuard {
    fn drop(&mut self) {
        if !self.keep {
            BADLION_PENDING.store(false, Ordering::SeqCst);
        }
    }
}

fn send_launch_progress(progress: &Option<LaunchProgress>, payload: Value) {
    if let Some(callback) = progress {
        callback(payload);
    }
}

fn handle_badlion_progress_line(
    line: &str,
    progress: &Option<LaunchProgress>,
    terminal: &mut bool,
) {
    let Some(raw) = line.trim().strip_prefix(BADLION_PROGRESS_PREFIX) else {
        return;
    };
    let Ok(payload) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    match payload.get("stage").and_then(Value::as_str) {
        Some("success" | "failed") => {
            *terminal = true;
            BADLION_PENDING.store(false, Ordering::SeqCst);
        }
        _ => {}
    }
    send_launch_progress(progress, payload);
}

const BADLION_PROCESS_SCAN_INTERVAL_MS: u64 = 750;
const BADLION_PROCESS_MISS_LIMIT: u8 = 3;

/// Parent-side lifecycle state for the Electron-as-Node Badlion host.
///
/// <p>The host script is allowed to attempt a clean Node exit, but it cannot be the only exit path:
/// `messageBroker` callbacks originate in `launcher.node`, and that callback can remain inside native
/// code after logging `minecraft_stop`. Timers and `process.exit()` then never run. The Rust parent
/// therefore watches the same log and the visible Badlion process and terminates the exact host child
/// it spawned once the game is gone.
#[derive(Default)]
struct BadlionHostWatch {
    game_active: bool,
    game_process_seen: bool,
    missed_process_scans: u8,
}

impl BadlionHostWatch {
    fn observe_log_line(&mut self, line: &str) -> Option<&'static str> {
        let trimmed = line.trim();
        if trimmed.contains("BROKER event=minecraft_start") {
            self.game_active = true;
        }
        if let Some(raw) = trimmed.strip_prefix(BADLION_PROGRESS_PREFIX) {
            if let Ok(payload) = serde_json::from_str::<Value>(raw) {
                match payload.get("stage").and_then(Value::as_str) {
                    Some("success") => self.game_active = true,
                    Some("failed") => return Some("launch-failed"),
                    _ => {}
                }
            }
        }
        if trimmed.contains("BROKER event=minecraft_stop") {
            return Some("minecraft-stop");
        }
        None
    }

    fn observe_badlion_process(&mut self, present: bool) -> Option<&'static str> {
        if !self.game_active {
            return None;
        }
        if present {
            self.game_process_seen = true;
            self.missed_process_scans = 0;
            return None;
        }
        if !self.game_process_seen {
            return None;
        }
        self.missed_process_scans = self.missed_process_scans.saturating_add(1);
        (self.missed_process_scans >= BADLION_PROCESS_MISS_LIMIT)
            .then_some("badlion-process-exited")
    }
}

fn drain_launch_progress_file(
    file: &mut File,
    buffer: &mut Vec<u8>,
    progress: &Option<LaunchProgress>,
    terminal: &mut bool,
    watch: &mut BadlionHostWatch,
) -> Option<&'static str> {
    let mut chunk = [0u8; 4096];
    loop {
        let Ok(count) = file.read(&mut chunk) else {
            break;
        };
        if count == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..count]);
        while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = buffer.drain(..=newline).collect();
            let text = String::from_utf8_lossy(&line);
            handle_badlion_progress_line(&text, progress, terminal);
            if let Some(reason) = watch.observe_log_line(&text) {
                return Some(reason);
            }
        }
    }
    None
}

fn report_badlion_progress_failure(progress: &Option<LaunchProgress>, code: &str) {
    BADLION_PENDING.store(false, Ordering::SeqCst);
    send_launch_progress(
        progress,
        json!({ "target": "badlion", "stage": "failed", "code": code }),
    );
}

fn terminate_badlion_headless_host(child: &mut Child, log_path: &Path, reason: &str) {
    let _ = child.kill();
    let _ = child.wait();
    if let Ok(mut log) = OpenOptions::new().append(true).open(log_path) {
        let _ = writeln!(
            log,
            "[Xelun] terminated Lunar Client host after {reason}"
        );
    }
}

fn follow_badlion_progress(
    log_path: PathBuf,
    start: u64,
    mut child: Child,
    progress: Option<LaunchProgress>,
) {
    std::thread::spawn(move || {
        let Ok(mut file) = File::open(&log_path) else {
            report_badlion_progress_failure(&progress, "launch-failed");
            return;
        };
        if file.seek(SeekFrom::Start(start)).is_err() {
            report_badlion_progress_failure(&progress, "launch-failed");
            return;
        }

        let mut buffer = Vec::new();
        let mut terminal = false;
        let mut watch = BadlionHostWatch::default();
        let mut next_process_scan = Instant::now();
        loop {
            if let Some(reason) = drain_launch_progress_file(
                &mut file,
                &mut buffer,
                &progress,
                &mut terminal,
                &mut watch,
            ) {
                terminate_badlion_headless_host(&mut child, &log_path, reason);
                if !terminal {
                    report_badlion_progress_failure(&progress, "host-exited");
                }
                return;
            }
            if matches!(child.try_wait(), Ok(Some(_))) {
                // Give Windows a moment to flush the final writes before one last drain.
                std::thread::sleep(Duration::from_millis(60));
                let _ = drain_launch_progress_file(
                    &mut file,
                    &mut buffer,
                    &progress,
                    &mut terminal,
                    &mut watch,
                );
                if !terminal {
                    report_badlion_progress_failure(&progress, "host-exited");
                }
                return;
            }
            if Instant::now() >= next_process_scan {
                let badlion_running = crate::inject::scan()
                    .iter()
                    .any(|target| target["client"].as_str() == Some("Badlion"));
                if let Some(reason) = watch.observe_badlion_process(badlion_running) {
                    terminate_badlion_headless_host(&mut child, &log_path, reason);
                    if !terminal {
                        report_badlion_progress_failure(&progress, "host-exited");
                    }
                    return;
                }
                next_process_scan = Instant::now()
                    + Duration::from_millis(BADLION_PROCESS_SCAN_INTERVAL_MS);
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    });
}

struct BadlionHeadlessConfig {
    accounts_path: PathBuf,
    java_dir: PathBuf,
    quick_join: Option<String>,
}

fn badlion_host_working_directory(local: &Path) -> PathBuf {
    let temporary = std::env::temp_dir();
    if !temporary.starts_with(local) {
        return temporary;
    }
    env_path("USERPROFILE")
        .filter(|profile| !profile.starts_with(local))
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn spawn_badlion_headless(
    local: &Path,
    launcher: &Path,
    host_script: &Path,
    config: &BadlionHeadlessConfig,
    progress: Option<LaunchProgress>,
) -> Result<u32, String> {
    if !launcher.is_file() {
        return Err("client-missing".into());
    }
    let install = launcher.parent().ok_or_else(|| "client-missing".to_string())?;
    let native_module = install.join("native-modules").join("launcher.node");
    if !native_module.is_file() {
        return Err("client-missing".into());
    }

    let logs = local.join("logs");
    fs::create_dir_all(&logs).map_err(|_| "launch-failed".to_string())?;
    let log_path = logs.join(CLIENT_LAUNCH_LOG);
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|_| "launch-failed".to_string())?;
    let _ = writeln!(
        log,
        "[Xelun] launching Badlion Client 1.8.9 OptiFine (headless host): {}",
        launcher.to_string_lossy()
    );
    let start = log.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    let stderr = log
        .try_clone()
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut command = Command::new(launcher);
    command
        .arg(host_script)
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env("BADLION_NATIVE_PATH", &native_module)
        .env("BADLION_ACCOUNTS_PATH", &config.accounts_path)
        .env_remove("BADLION_ACCOUNT")
        .env("BADLION_JAVA_DIR", &config.java_dir)
        .env("BADLION_VERSION", BADLION_VERSION)
        .env("BADLION_OPTI_FINE", "1")
        .env("BADLION_MEMORY_MB", BADLION_MEMORY_MB.to_string())
        .env("BADLION_WIDTH", BADLION_WIDTH.to_string())
        .env("BADLION_HEIGHT", BADLION_HEIGHT.to_string())
        .env(
            "BADLION_QUICK_JOIN",
            config.quick_join.as_deref().unwrap_or(""),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(stderr);
    // Never make the long-lived Electron-as-Node host inherit or enter `%LOCALAPPDATA%\Xelun`.
    // A process working directory pins its tree on Windows and prevents updates/removal even after
    // every explicit file handle has been closed.
    command.current_dir(badlion_host_working_directory(local));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The Electron runtime is only a Node host here: no BrowserWindow and no console window.
        // 此处的 Electron 只作为 Node 宿主使用：不创建 BrowserWindow，也不显示控制台窗口。
        command.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    let child = command.spawn().map_err(|_| "launch-failed".to_string())?;
    let pid = child.id();
    follow_badlion_progress(log_path, start, child, progress);
    Ok(pid)
}

fn launch_badlion(
    local: &Path,
    server: Option<&str>,
    progress: Option<LaunchProgress>,
) -> Result<u32, String> {
    let pending = BadlionPendingGuard::acquire()?;
    if session()["authenticated"].as_bool() != Some(true) {
        return Err("no-session".into());
    }
    let root = lunar_root().ok_or_else(|| "no-session".to_string())?;
    let runtime = load_runtime(&root)?;
    let accounts_path = badlion_accounts_path().ok_or_else(|| "no-session".to_string())?;
    ensure_lunar_account_fresh(local, &accounts_path, &runtime.oauth_client_id)?;
    let _active_account = load_account(&accounts_path)?;
    let java_dir = discover_badlion_java_dir().ok_or_else(|| "client-missing".to_string())?;
    let host_script = materialize_badlion_headless_host(local)?;
    let config = BadlionHeadlessConfig {
        accounts_path,
        java_dir,
        quick_join: server.map(str::to_string),
    };

    let pid = launch_lunar_electron_cached(
        local,
        &[],
        |launcher, _| {
            spawn_badlion_headless(
                local,
                launcher,
                &host_script,
                &config,
                progress.clone(),
            )
        },
        discover_lunar_electron,
    )?;
    pending.keep();
    Ok(pid)
}

fn launch_lunar_electron_cached(
    local: &Path,
    arguments: &[String],
    mut spawn: impl FnMut(&Path, &[String]) -> Result<u32, String>,
    mut discover: impl FnMut() -> Option<PathBuf>,
) -> Result<u32, String> {
    if let Some(launcher) = load_cached_lunar_electron(local) {
        match spawn(&launcher, arguments) {
            Ok(pid) => {
                sys::log(&format!(
                    "client-launch: lunar-electron cached={}",
                    launcher.display()
                ));
                return Ok(pid);
            }
            Err(_) => {
                sys::log(&format!(
                    "client-launch: cached Lunar Electron failed, rediscovering: {}",
                    launcher.display()
                ));
            }
        }
    }

    let Some(launcher) = discover() else {
        // A rediscovery triggered by a failed cached path must not leave that stale path in place.
        // 因缓存路径启动失败而触发的查找如果仍无结果，不能把那条失效路径继续留在缓存里。
        let _ = save_cached_lunar_electron(local, Path::new(""));
        return Err("client-missing".into());
    };
    if let Err(error) = save_cached_lunar_electron(local, &launcher) {
        sys::log(&format!(
            "client-launch: cannot persist Lunar Electron path ({error})"
        ));
    }
    spawn(&launcher, arguments)
}

fn launch_result(target: &str, result: Result<u32, String>, server: Option<&str>) -> Value {
    match result {
        Ok(pid) => {
            let code = if target == "badlion" {
                "starting"
            } else {
                "launched"
            };
            sys::log(&format!("client-launch: target={target} code={code} pid={pid}"));
            let mut payload = json!({
                "ok": true,
                "code": code,
                "target": target,
                "pid": pid,
                "client": if target == "lunar" { "Lunar Client" } else { "Badlion Client" }
            });
            if let Some(server) = server {
                payload["server"] = json!(server);
            }
            payload
        }
        Err(code) => {
            sys::log(&format!("client-launch: target={target} code={code}"));
            json!({ "ok": false, "code": code, "target": target })
        }
    }
}

fn normalise_server_address(raw: &str) -> Result<String, String> {
    let address = raw.trim();
    if address.is_empty()
        || address.len() > 255
        || address.starts_with('-')
        || address.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("server-invalid".into());
    }
    Ok(address.to_string())
}

/// Remove script/config files left by the retired PowerShell implementation. Only exact files
/// created by that implementation are touched; unrelated local data is left alone.
/// 清理由已移除 PowerShell 实现留下的脚本与配置。只删除该实现创建的确切文件，不碰其它本地数据。
fn remove_legacy_script_files(local: &Path) {
    let base = local.join("client-launch");
    for relative in [
        "mcl.ps1",
        "config/defaults.json",
        "config/profiles/lunar.json",
        "config/profiles/badlion.json",
    ] {
        let _ = fs::remove_file(base.join(relative));
    }
    let _ = fs::remove_dir(base.join("config").join("profiles"));
    let _ = fs::remove_dir(base.join("config"));
    let _ = fs::remove_dir(&base);
}

fn launch_internal(
    local: &Path,
    target: &str,
    server: Option<&str>,
    progress: Option<LaunchProgress>,
) -> Value {
    if target != "lunar" && target != "badlion" {
        return json!({ "ok": false, "code": "unsupported-target", "target": target });
    }
    if LAUNCHING.swap(true, Ordering::SeqCst) {
        return json!({ "ok": false, "code": "already-launching", "target": target });
    }
    let _guard = LaunchGuard;
    if target == "badlion" && BADLION_PENDING.load(Ordering::SeqCst) {
        return json!({ "ok": false, "code": "already-launching", "target": target });
    }
    remove_legacy_script_files(local);

    if already_running(target) {
        let mut payload = json!({
            "ok": true,
            "code": "already-running",
            "target": target,
            "client": if target == "lunar" { "Lunar Client" } else { "Badlion Client" }
        });
        if let Some(server) = server {
            payload["server"] = json!(server);
        }
        return payload;
    }
    let result = if target == "lunar" {
        launch_lunar(local, server)
    } else {
        launch_badlion(local, server, progress)
    };
    launch_result(target, result, server)
}

/// Launch with phase events. Badlion continues reporting until authentication and game startup finish.
/// 带阶段事件启动。Badlion 会持续报告，直到认证和游戏启动完成。
pub fn launch_observed(local: &Path, target: &str, progress: LaunchProgress) -> Value {
    launch_internal(local, target, None, Some(progress))
}

fn launch_selected_internal(local: &Path, progress: Option<LaunchProgress>) -> Value {
    let target = selected_launch_target(local);
    if target.is_empty() {
        return json!({ "ok": false, "code": "client-missing" });
    }
    launch_internal(local, &target, None, progress)
}

pub fn launch_selected_observed(local: &Path, progress: LaunchProgress) -> Value {
    launch_selected_internal(local, Some(progress))
}

fn launch_selected_server_internal(
    local: &Path,
    address: &str,
    progress: Option<LaunchProgress>,
) -> Value {
    let server = match normalise_server_address(address) {
        Ok(server) => server,
        Err(code) => return json!({ "ok": false, "code": code }),
    };
    let target = selected_launch_target(local);
    if target.is_empty() {
        return json!({ "ok": false, "code": "client-missing" });
    }
    launch_internal(local, &target, Some(&server), progress)
}

pub fn launch_selected_server_observed(
    local: &Path,
    address: &str,
    progress: LaunchProgress,
) -> Value {
    launch_selected_server_internal(local, address, Some(progress))
}

#[cfg(test)]
mod tests {
    use super::{
        discover_badlion_java_dir_in, discover_lunar_electron, feature_flags_from,
        launch_lunar_electron_cached, load_cached_lunar_electron,
        materialize_badlion_headless_host, normalise_badlion_java_dir, parse_session,
        oauth_refresh_flow, parse_minecraft_refresh_response, save_cached_lunar_electron,
        select_account_at, selected_launch_target, session_payload,
        set_selected_launch_target, unix_to_rfc3339, AccountContext, AccountLocator, Session,
        BADLION_HEADLESS_HOST,
    };
    use serde_json::json;
    use std::fs;

    #[test]
    fn active_account_comes_from_active_id_without_secrets() {
        let file = json!({
            "activeAccountLocalId": "second",
            "accounts": {
                "first": { "username": "First", "minecraftProfile": { "id": "11111111111111111111111111111111" } },
                "second": {
                    "username": "PlayerTwo",
                    "accessToken": "must-not-leave",
                    "minecraftProfile": { "id": "22222222-2222-4222-8222-222222222222" }
                }
            }
        });
        assert_eq!(
            parse_session(&file),
            Some(Session {
                username: "PlayerTwo".into(),
                uuid: Some("22222222222242228222222222222222".into())
            })
        );
    }

    #[test]
    fn array_accounts_fall_back_to_the_first_visible_player() {
        let file = json!({
            "accounts": [
                { "username": "Astra", "uuid": "0dec49d437f74684b2a68d47df21e8c4" }
            ]
        });
        assert_eq!(parse_session(&file).unwrap().username, "Astra");
    }

    #[test]
    fn account_list_exposes_multiple_players_without_tokens_and_switches_active_id() {
        let root = std::env::temp_dir().join(format!(
            "xelun-account-switch-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("accounts.json");
        let document = json!({
            "activeAccountLocalId": "first",
            "accounts": {
                "first": {
                    "localId": "first",
                    "username": "FirstPlayer",
                    "accessToken": "first-secret",
                    "minecraftProfile": { "id": "11111111-1111-4111-8111-111111111111" }
                },
                "second": {
                    "localId": "second",
                    "username": "SecondPlayer",
                    "refreshToken": "second-secret",
                    "minecraftProfile": { "id": "22222222-2222-4222-8222-222222222222" }
                }
            }
        });
        fs::write(&path, serde_json::to_string_pretty(&document).unwrap()).unwrap();

        let listed = session_payload(&document);
        assert_eq!(listed["accounts"].as_array().unwrap().len(), 2);
        assert!(!listed.to_string().contains("first-secret"));
        assert!(!listed.to_string().contains("second-secret"));

        let switched = select_account_at(&path, "second");
        assert_eq!(switched["ok"], json!(true));
        assert_eq!(switched["session"]["username"], json!("SecondPlayer"));
        assert!(!switched.to_string().contains("second-secret"));
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["activeAccountLocalId"], json!("second"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lunar_electron_path_cache_round_trips() {
        let root = std::env::temp_dir().join(format!(
            "xelun-launcher-cache-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let executable = root.join("Lunar Client").join("Lunar Client.exe");
        save_cached_lunar_electron(&root, &executable).unwrap();
        assert_eq!(load_cached_lunar_electron(&root).as_deref(), Some(executable.as_path()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn selected_launch_target_survives_other_path_updates() {
        let root = std::env::temp_dir().join(format!(
            "xelun-launch-target-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        set_selected_launch_target(&root, "badlion").unwrap();
        save_cached_lunar_electron(&root, std::path::Path::new(r"C:\Lunar\Lunar Client.exe"))
            .unwrap();
        assert_eq!(selected_launch_target(&root), "badlion");
        save_cached_lunar_electron(&root, std::path::Path::new("")).unwrap();
        assert_eq!(selected_launch_target(&root), "badlion");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cached_launcher_is_reused_and_only_failed_launch_rediscovers() {
        let root = std::env::temp_dir().join(format!(
            "xelun-launcher-cache-flow-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cached = std::path::PathBuf::from(r"C:\cached\Lunar Client.exe");
        let replacement = std::path::PathBuf::from(r"D:\found\Lunar Client.exe");
        save_cached_lunar_electron(&root, &cached).unwrap();

        let mut spawned = Vec::new();
        let mut discoveries = 0;
        let pid = launch_lunar_electron_cached(
            &root,
            &[],
            |launcher, _| {
                spawned.push(launcher.to_path_buf());
                Ok(77)
            },
            || {
                discoveries += 1;
                None
            },
        )
        .unwrap();
        assert_eq!(pid, 77);
        assert_eq!(spawned, vec![cached.clone()]);
        assert_eq!(discoveries, 0);

        let mut spawned = Vec::new();
        let pid = launch_lunar_electron_cached(
            &root,
            &[],
            |launcher, _| {
                spawned.push(launcher.to_path_buf());
                if launcher == cached {
                    Err("launch-failed".into())
                } else {
                    Ok(88)
                }
            },
            || Some(replacement.clone()),
        )
        .unwrap();
        assert_eq!(pid, 88);
        assert_eq!(spawned, vec![cached.clone(), replacement.clone()]);
        assert_eq!(load_cached_lunar_electron(&root), Some(replacement));

        save_cached_lunar_electron(&root, &cached).unwrap();
        let error = launch_lunar_electron_cached(
            &root,
            &[],
            |_, _| Err("launch-failed".into()),
            || None,
        )
        .unwrap_err();
        assert_eq!(error, "client-missing");
        assert_eq!(load_cached_lunar_electron(&root), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn registry_sibling_hint_resolves_to_lunar_client_exe() {
        let root = std::env::temp_dir().join(format!(
            "xelun-launcher-hint-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let executable = root.join("Lunar Client.exe");
        let uninstaller = root.join("Uninstall Lunar Client.exe");
        fs::write(&executable, b"test").unwrap();
        fs::write(&uninstaller, b"test").unwrap();
        assert_eq!(
            super::normalize_lunar_electron_candidate(&uninstaller).as_deref(),
            Some(executable.as_path())
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn current_machine_lunar_electron_is_discoverable_when_installed() {
        if let Some(executable) = discover_lunar_electron() {
            assert_eq!(
                executable.file_name().and_then(|value| value.to_str()),
                Some("Lunar Client.exe")
            );
        }
    }

    #[test]
    fn feature_flags_use_the_latest_metadata_line() {
        let log = "[Metadata] Feature Flags enabled: Old\n\
                   [Metadata] Feature Flags enabled: One, Two\n\
                   [Metadata] Feature Flags disabled: Three, Four";
        assert_eq!(
            feature_flags_from(log, "[Metadata] Feature Flags enabled: "),
            vec!["One", "Two"]
        );
    }

    #[test]
    fn badlion_java_discovery_prefers_jdk17_and_accepts_a_bin_directory() {
        let root = std::env::temp_dir().join(format!(
            "xelun-badlion-java-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for (folder, executable) in [
            ("jdk-21.0.2", "javaw.exe"),
            ("jdk-17.0.13-jre", "java.exe"),
            ("jre1.8.0_202", "javaw.exe"),
        ] {
            let bin = root.join(folder).join("bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join(executable), b"test").unwrap();
        }
        let selected = discover_badlion_java_dir_in(&root).unwrap();
        assert_eq!(selected, root.join("jdk-17.0.13-jre").join("bin"));
        assert_eq!(
            normalise_badlion_java_dir(&root.join("jdk-17.0.13-jre")).as_deref(),
            Some(selected.as_path())
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn badlion_headless_host_is_embedded_and_refreshed_before_launch() {
        let root = std::env::temp_dir().join(format!(
            "xelun-badlion-host-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = materialize_badlion_headless_host(&root).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), BADLION_HEADLESS_HOST);
        assert!(BADLION_HEADLESS_HOST.contains("native.newMicrosoftOAuth"));
        assert!(BADLION_HEADLESS_HOST.contains("native.setJWT"));
        assert!(BADLION_HEADLESS_HOST.contains(
            "wss://authenticator.lunarclientprod.com/launcher-v3"
        ));
        assert!(BADLION_HEADLESS_HOST.contains("'sendScreenshot'"));
        assert!(BADLION_HEADLESS_HOST.contains("native.launchClient"));
        assert!(BADLION_HEADLESS_HOST.contains("native.isClientOpen"));
        assert!(!BADLION_HEADLESS_HOST.contains("payload.ticket"));
        assert!(BADLION_HEADLESS_HOST.contains("payload.usingLunarClient !== true"));
        assert!(BADLION_HEADLESS_HOST.contains(
            "payload.username !== entry.minecraftProfile.name"
        ));
        assert!(BADLION_HEADLESS_HOST.contains("sessionUuid !== accountUuid"));
        assert!(BADLION_HEADLESS_HOST.contains("const CLIENT_CLOSE_POLL_MS = 1000"));
        assert!(BADLION_HEADLESS_HOST.contains("const CLIENT_CLOSE_MISSED_LIMIT = 3"));
        assert!(BADLION_HEADLESS_HOST.contains("function forceHostExit(reason)"));
        assert!(BADLION_HEADLESS_HOST.contains("process.kill(process.pid, 'SIGKILL')"));
        assert!(BADLION_HEADLESS_HOST.contains("forceHostExit('minecraft_stop')"));
        assert!(BADLION_HEADLESS_HOST.contains("forceHostExit('client-closed')"));
        assert!(BADLION_HEADLESS_HOST.contains("forceHostExit('client-never-opened')"));
        assert!(!BADLION_HEADLESS_HOST.contains("scheduleHostExit('minecraft_stop'"));
        assert!(BADLION_HEADLESS_HOST.contains("event === 'copy-image'"));
        assert!(BADLION_HEADLESS_HOST.contains("host clipboard fallback is disabled"));
        assert!(BADLION_HEADLESS_HOST.contains("native.sendScreenshot(false, (result) =>"));
        assert!(!BADLION_HEADLESS_HOST.contains("child_process"));
        assert!(!BADLION_HEADLESS_HOST.contains("WindowsPowerShell"));
        assert!(BADLION_HEADLESS_HOST.contains("BADLION_QUICK_JOIN"));
        assert!(BADLION_HEADLESS_HOST.contains("function quickLaunchString(raw)"));
        assert!(BADLION_HEADLESS_HOST.contains("value.startsWith('multiplayer:')"));
        assert!(BADLION_HEADLESS_HOST.contains("'multiplayer:' + value"));
        assert!(BADLION_HEADLESS_HOST.contains(
            "const quickJoin = quickLaunchString(process.env.BADLION_QUICK_JOIN)"
        ));

        fs::write(&path, "stale host").unwrap();
        assert_eq!(materialize_badlion_headless_host(&root).unwrap(), path);
        assert_eq!(fs::read_to_string(&path).unwrap(), BADLION_HEADLESS_HOST);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn oauth_refresh_flow_matches_lunar_access_token_origin() {
        use base64::Engine as _;
        let token = |aid: &str| {
            format!(
                "e30.{}.sig",
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(json!({ "aid": aid }).to_string())
            )
        };

        let legacy = oauth_refresh_flow(
            &token("00000000-0000-0000-0000-0000402b5328"),
            "4358653d-21f6-4697-96bb-7963ff974196",
        );
        assert_eq!(legacy.client_id, "00000000402b5328");
        assert_eq!(legacy.xbox_ticket_prefix, "t");
        assert_eq!(
            legacy.scope,
            "service::user.auth.xboxlive.com::MBI_SSL"
        );

        let modern = oauth_refresh_flow(
            &token("4358653d-21f6-4697-96bb-7963ff974196"),
            "",
        );
        assert_eq!(modern.client_id, "4358653d-21f6-4697-96bb-7963ff974196");
        assert_eq!(modern.xbox_ticket_prefix, "d");
        assert_eq!(modern.scope, "XboxLive.signin offline_access");
    }

    #[test]
    fn minecraft_login_accepts_snake_case_access_token() {
        let refreshed = parse_minecraft_refresh_response(
            &json!({
                "username": "Player",
                "access_token": "fresh-access",
                "expires_in": 86400
            }),
            "rotated-refresh".to_string(),
        )
        .unwrap();
        assert_eq!(refreshed.access_token, "fresh-access");
        assert_eq!(refreshed.refresh_token, "rotated-refresh");
        assert_eq!(refreshed.expires_in, 86400);
    }

    #[test]
    #[ignore = "live: refreshes a temporary copy of the signed-in Lunar account"]
    fn live_lunar_oauth_refresh_writes_a_fresh_access_and_refresh_token() {
        let root = super::lunar_root().expect("Lunar root is required for this live probe");
        let source = root.join("settings").join("game").join("accounts.json");
        let scratch = std::env::temp_dir().join(format!(
            "xelun-live-account-refresh-{}",
            std::process::id()
        ));
        let path = scratch.join("accounts.json");
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).unwrap();
        fs::copy(&source, &path).unwrap();

        super::ensure_lunar_account_fresh(
            &scratch,
            &path,
            super::DEFAULT_OAUTH_CLIENT_ID,
        )
        .unwrap();
        let refreshed = super::load_account(&path).unwrap();
        assert!(!super::account_needs_refresh(&refreshed));
        assert!(
            super::jwt_expiry(&refreshed.access_token).is_some_and(|expiry| {
                expiry > super::unix_now().saturating_add(super::TOKEN_REFRESH_LEAD_SECONDS)
            })
        );
        let _ = fs::remove_dir_all(&scratch);
    }

    #[test]
    fn badlion_host_never_uses_the_xelun_data_tree_as_its_working_directory() {
        let local = std::env::temp_dir().join("Xelun");
        let working = super::badlion_host_working_directory(&local);
        assert_eq!(working, std::env::temp_dir());
        assert!(!working.starts_with(&local));
    }

    #[test]
    fn badlion_progress_lines_reach_the_ui_and_terminal_states_release_pending_launch() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = seen.clone();
        let progress: Option<super::LaunchProgress> = Some(std::sync::Arc::new(move |payload| {
            sink.lock().unwrap().push(payload);
        }));
        let mut terminal = false;

        super::BADLION_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
        super::handle_badlion_progress_line("ordinary log line", &progress, &mut terminal);
        assert!(seen.lock().unwrap().is_empty());
        assert!(!terminal);

        super::handle_badlion_progress_line(
            &format!(
                "{}{}",
                super::BADLION_PROGRESS_PREFIX,
                json!({ "target": "badlion", "stage": "auth", "code": "" })
            ),
            &progress,
            &mut terminal,
        );
        assert_eq!(seen.lock().unwrap()[0]["stage"], json!("auth"));
        assert!(!terminal);
        assert!(super::BADLION_PENDING.load(std::sync::atomic::Ordering::SeqCst));

        super::handle_badlion_progress_line(
            &format!(
                "{}{}",
                super::BADLION_PROGRESS_PREFIX,
                json!({ "target": "badlion", "stage": "success", "code": "" })
            ),
            &progress,
            &mut terminal,
        );
        assert!(terminal);
        assert!(!super::BADLION_PENDING.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn badlion_host_watch_requests_parent_termination_on_stop_or_failure() {
        let mut stopped = super::BadlionHostWatch::default();
        assert_eq!(
            stopped.observe_log_line(
                "2026-12-23T02:50:39.312Z BROKER event=minecraft_stop"
            ),
            Some("minecraft-stop")
        );

        let mut failed = super::BadlionHostWatch::default();
        assert_eq!(
            failed.observe_log_line(&format!(
                "{}{}",
                super::BADLION_PROGRESS_PREFIX,
                json!({ "target": "badlion", "stage": "failed", "code": "launch-failed" })
            )),
            Some("launch-failed")
        );
    }

    #[test]
    fn badlion_host_watch_terminates_after_a_seen_game_process_disappears() {
        let mut watch = super::BadlionHostWatch::default();
        assert_eq!(watch.observe_badlion_process(false), None);
        watch.observe_log_line("2026-12-23T02:50:28.453Z BROKER event=minecraft_start");
        assert_eq!(watch.observe_badlion_process(false), None);
        assert_eq!(watch.observe_badlion_process(true), None);
        assert_eq!(watch.observe_badlion_process(false), None);
        assert_eq!(watch.observe_badlion_process(false), None);
        assert_eq!(
            watch.observe_badlion_process(false),
            Some("badlion-process-exited")
        );
    }

    #[cfg(windows)]
    #[test]
    fn badlion_stop_log_terminates_spawned_host_even_when_child_stays_alive() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_TERMINATE,
        };

        let root = std::env::temp_dir().join(format!(
            "xelun-badlion-watchdog-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let log_path = root.join("client-launch.log");
        fs::write(&log_path, b"").unwrap();

        let child = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        super::follow_badlion_progress(log_path.clone(), 0, child, None);

        std::thread::sleep(Duration::from_millis(100));
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(&log_path)
            .unwrap();
        writeln!(log, "2026-12-23T00:00:00.000Z BROKER event=minecraft_stop").unwrap();
        log.flush().unwrap();

        let alive = || unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let _ = CloseHandle(handle);
                    true
                }
                Err(_) => false,
            }
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !alive() {
                let _ = fs::remove_dir_all(&root);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
        let _ = fs::remove_dir_all(&root);
        panic!("Lunar Client host child survived a minecraft_stop log line");
    }

    #[test]
    fn badlion_spawn_returns_starting_until_host_reports_a_terminal_stage() {
        let payload = super::launch_result("badlion", Ok(42), None);
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["code"], json!("starting"));
        assert_eq!(payload["pid"], json!(42));
    }

    #[test]
    fn expiry_formatting_is_rfc3339_utc() {
        assert_eq!(unix_to_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(unix_to_rfc3339(1_704_067_199), "2023-12-31T23:59:59Z");
    }

    #[test]
    fn jwt_expiry_is_read_from_the_payload() {
        // {"exp":1234567890}
        assert_eq!(
            super::jwt_expiry("x.eyJleHAiOjEyMzQ1Njc4OTB9.sig"),
            Some(1_234_567_890)
        );
    }

    #[test]
    fn current_machine_lunar_runtime_builds_a_native_1_8_9_optifine_plan() {
        let Some(root) = super::lunar_root() else {
            return;
        };
        let runtime = super::load_runtime(&root).expect("current Lunar runtime should be discoverable");
        assert!(runtime.java.is_file());
        assert!(runtime.natives.is_dir());
        assert!(runtime.ui.is_dir());
        assert_eq!(runtime.classpath.len(), 7);
        assert!(runtime.external_files.iter().any(|name| name == "OptiFine_v1_8.jar"));
        let account = AccountContext {
            document: json!({}),
            path: root.join("settings/game/accounts.json"),
            locator: AccountLocator::Object("test".into()),
            username: "TestPlayer".into(),
            uuid: "00000000000000000000000000000000".into(),
            access_token: "test-token".into(),
            refresh_token: String::new(),
        };
        let arguments = super::lunar_arguments(&runtime, &account, None);
        assert!(arguments
            .windows(2)
            .any(|pair| pair[0] == "--version" && pair[1] == "1.8.9"));
        assert!(arguments
            .windows(2)
            .any(|pair| pair[0] == "--accessToken" && pair[1] == "test-token"));
        assert!(arguments.iter().any(|arg| arg == "--ichorExternalFiles"));
        assert!(arguments
            .last()
            .is_some_and(|arg| arg.contains("OptiFine_v1_8.jar")));

        let joined = super::lunar_arguments(&runtime, &account, Some("play.example:25565"));
        assert!(joined.windows(2).any(
            |pair| pair[0] == "--server" && pair[1] == "play.example:25565"
        ));
    }

    #[test]
    fn saved_server_addresses_are_validated_for_quick_join() {
        assert_eq!(
            super::normalise_server_address("  mc.example:25565  ").unwrap(),
            "mc.example:25565"
        );
        assert_eq!(
            super::normalise_server_address("--launch").unwrap_err(),
            "server-invalid"
        );
        assert_eq!(
            super::normalise_server_address("bad address").unwrap_err(),
            "server-invalid"
        );
    }
}
