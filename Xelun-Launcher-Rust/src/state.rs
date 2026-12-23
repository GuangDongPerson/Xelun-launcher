//! Launcher state: the two config surfaces (the launcher's own JSON, the client's properties file)
//! plus the field table and the language packs.
//!
//! Everything the old main process kept in `settings.js` / `i18n.js` lives here, and the shapes are
//! the ones the renderer already reads: `settings:read` must answer `{injector, mod}`, `mod` must
//! carry `fields`, `values`, `path`, `exists`, `source`, `paths`. Anything missing here shows up as a
//! blank settings page, not as an error.
//!
//! 启动器状态：两套配置（启动器自己的 JSON 与客户端的 properties 文件）、字段表、语言包。
//!
//! 旧主进程在 `settings.js` / `i18n.js` 里的东西都在这里，形状保持渲染层已经在读的那套：
//! `settings:read` 必须回答 `{injector, mod}`，`mod` 必须带 `fields`、`values`、`path`、`exists`、
//! `source`、`paths`。这里少一个，表现是设置页空白，而不是报错。

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::assets;

/// Live launcher state. One instance, behind a mutex because worker threads (injection, update
/// check) read and write it while the UI thread does the same.
/// 活着的启动器状态。单实例，放在互斥锁后面：工作线程（注入、查更新）与界面线程都会读写它。
pub struct App {
    pub version: String,
    pub exe_dir: PathBuf,
    pub user_data: PathBuf,
    pub local: PathBuf,
    pub settings: Value,
    pub theme: String,
    /// Base light/dark surface used by the custom-image theme. Kept separately from `theme` so
    /// switching through a built-in palette does not discard the user's custom-image choices.
    /// 自定义图片主题使用的浅色/深色基础面。与 `theme` 分开保存，切到内置调色板时不会丢掉用户已选的
    /// 自定义图片设置。
    pub theme_custom_base: String,
    /// File name (not a path) of the imported background under `theme-backgrounds/`.
    /// `theme-backgrounds/` 下已导入背景图件的文件名（不是完整路径）。
    pub theme_background: String,
    pub language: String,
    pub mod_path: Option<PathBuf>,
    /// Which `presence.*` line the Discord card is currently showing. Kept so a language change can
    /// re-render the same line in the new language instead of waiting for the next phase event —
    /// without it the card sits in the old language until the next injection, which reads as "the
    /// setting did not work".
    /// 状态卡当前显示的是哪一条 `presence.*`。留着它，换语言时就能把同一行用新语言重画，而不必等下一次
    /// 阶段事件——否则卡片会停在旧语言直到下次注入，看起来就像"设置没生效"。
    pub presence_key: String,
    /// What the pre-rename data migration carried over, if anything. Reported once the log is up.
    /// 更名前的数据迁移搬过来了什么；有内容时在日志就绪后报一次。
    pub migrated: Option<String>,
}

pub type Shared = std::sync::Arc<std::sync::Mutex<App>>;

/// Take over the data a pre-rename build left behind.
///
/// <p>The product name changed; the folders on disk did not move themselves. Settings are the easy
/// half — `%APPDATA%\<name>` holds a settings file and a theme file, nothing has it open, so the
/// whole folder can be renamed in one step.
///
/// <p>`%LOCALAPPDATA%\<name>` cannot. It contains `app\<version>\<exe>`, and that executable is the
/// one running this code: Windows will not rename a directory holding an open image. So only the
/// parts worth keeping move — the installed plugins, which are the one thing a user would notice
/// losing — and the rest is left for the old build's own cleanup to find.
///
/// <p>Everything here is best-effort. A failed migration means the launcher starts with default
/// settings, which is recoverable; refusing to start is not.
///
/// 接手改名前的构建留下的数据。
///
/// <p>产品名换了，磁盘上的文件夹不会自己跟着搬。设置是容易的一半——`%APPDATA%\<名字>` 里只有一个设置
/// 文件和一个主题文件，没有谁开着它们，所以整个文件夹可以一步改名。
///
/// <p>`%LOCALAPPDATA%\<名字>` 不行。它里面有 `app\<版本>\<exe>`，而那个可执行文件正是运行这段代码的
/// 东西：Windows 不会改名一个装着已打开映像的目录。所以只搬值得留的部分——已安装的插件，那是用户唯一
/// 会注意到丢失的东西——其余留给旧构建自己的清理去找。
///
/// <p>这里全部是尽力而为。迁移失败意味着启动器用默认设置起来，这是可恢复的；拒绝启动不是。
/// The folder name the pre-rename builds used.
///
/// <p>Present only so their settings and plugins can be adopted; no code path creates or refers to it
/// otherwise. Deleting this constant and the two calls below is the whole of removing the last trace
/// of the old name from the launcher — at the cost of every existing install starting from defaults.
///
/// 改名前的构建用的文件夹名。
///
/// <p>只为接手它们的设置与插件而存在；除此之外没有任何代码路径创建或引用它。删掉这个常量与下面两处
/// 使用，就是把这个旧名从启动器里彻底清除的全部工作——代价是每一份已安装的启动器都从默认设置开始。
const LEGACY_DATA_DIR: &str = "BridgeTap";

fn adopt_legacy_data(user_data: &Path, local: &Path) -> Option<String> {
    let mut moved: Vec<&str> = Vec::new();

    if let Some(root) = user_data.parent() {
        let old = root.join(LEGACY_DATA_DIR);
        if !user_data.exists() && old.is_dir() && std::fs::rename(&old, user_data).is_ok() {
            moved.push("settings");
        }
    }

    if let Some(root) = local.parent() {
        let old = root.join(LEGACY_DATA_DIR);
        if old.is_dir() {
            let plugins_old = old.join("plugin");
            let plugins_new = local.join("plugin");
            // Only when there is nothing there yet: a second run must not undo what the user did
            // after the first one.
            // 只在目标还不存在时搬：第二次运行不该撤销用户在上一次之后做的改动。
            if plugins_old.is_dir() && !plugins_new.exists() {
                if std::fs::rename(&plugins_old, &plugins_new).is_ok()
                    || copy_tree(&plugins_old, &plugins_new).is_ok()
                {
                    moved.push("plugins");
                }
            }
            let icon_old = old.join("icon.ico");
            if icon_old.is_file() && !local.join("icon.ico").exists() {
                let _ = std::fs::create_dir_all(local);
                let _ = std::fs::copy(&icon_old, local.join("icon.ico"));
            }
        }
    }

    if moved.is_empty() {
        None
    } else {
        Some(format!("adopted {} from the pre-rename folders", moved.join(" + ")))
    }
}

/// Copy a directory tree. Used only when a rename is refused — a different volume, or a handle that
/// has not closed yet.
/// 复制整棵目录树。只在改名被拒时使用——跨卷，或还没关闭的句柄。
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn env_dir(key: &str) -> PathBuf {
    std::env::var_os(key).map(PathBuf::from).unwrap_or_default()
}

impl App {
    pub fn new() -> App {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let user_data = env_dir("APPDATA").join("Xelun");
        let local = env_dir("LOCALAPPDATA").join("Xelun");
        // Before anything is read: settings, plugins and the icon all live under the old name on a
        // machine that has run a pre-rename build.
        // 在读取任何东西之前：跑过改名前进过的机器上，设置、插件和图标都还在旧名字底下。
        let migrated = adopt_legacy_data(&user_data, &local);
        let mut app = App {
            version: env!("CARGO_PKG_VERSION").to_string(),
            exe_dir,
            user_data: user_data.clone(),
            local: local.clone(),
            settings: Value::Object(Map::new()),
            theme: "auto".into(),
            theme_custom_base: "auto".into(),
            theme_background: String::new(),
            language: "auto".into(),
            mod_path: None,
            presence_key: "idle".into(),
            migrated,
        };
        // The logs folder has to exist before the first line is written to it: `init_log` runs a few
        // statements later and appends, which does not create parents.
        // 日志目录必须在第一行写进去之前就存在：`init_log` 在后面几条语句里就追加写入，而追加不会
        // 创建父目录。
        let logs = app.logs_dir();
        let _ = fs::create_dir_all(&logs);
        adopt_launcher_log(&app.user_data, &logs);
        adopt_runtime_logs(&app.user_data, &app.local, &logs);
        adopt_unified_mod_config(&app.local);
        app.settings = read_app_settings(&app.user_data);
        let theme = read_theme(&app.user_data);
        app.theme = theme.mode;
        app.theme_custom_base = theme.custom_base;
        app.theme_background = theme.background;
        app.language = app.settings["appLanguage"].as_str().unwrap_or("auto").to_string();
        app.mod_path = Some(unified_mod_path(&app.local));
        app
    }

    /// `%APPDATA%\Xelun\settings.json`.
    pub fn settings_file(&self) -> PathBuf {
        self.user_data.join("settings.json")
    }

    /// The one BridgeTap properties file shared by Badlion and Lunar.
    ///
    /// <p>Both clients receive the same absolute path from their injected agent. The launcher no
    /// longer learns a per-client working-directory path from logs, which was what split one
    /// logical configuration into several files.
    ///
    /// 两个客户端共用的一份 BridgeTap properties 文件。
    ///
    /// <p>注入后的 agent 在两个客户端里都读取同一个绝对路径。启动器不再从日志学习各客户端工作
    /// 目录下的路径，那正是同一套配置被拆成多份的原因。
    pub fn mod_file(&self) -> Option<PathBuf> {
        Some(unified_mod_path(&self.local))
    }

    /// `%LOCALAPPDATA%\Xelun\logs` — shared runtime logs that do not belong to one plugin.
    ///
    /// <p>A directory of its own, rather than scattered between `%APPDATA%`, `%TEMP%` and the local
    /// folder: those three had no reason to be told apart, and a user who needs to send logs should
    /// not have to hunt for them.
    ///
    /// <p>`agent.log` stays where it is on purpose. The agent writes it, the game-side plugin appends
    /// to it, and three separate features read it back — the log viewer, the rotation in `logtail`,
    /// and the mod-path learning that re-reads it whenever its size or mtime changes. Moving it would
    /// move a file this program does not own and break all three at once. Plugin-owned diagnostic
    /// logs stay beside that plugin under `plugin\<id>\logs`.
    ///
    /// `%LOCALAPPDATA%\Xelun\logs`——不属于某个插件、由各运行时组件共享的日志目录。
    ///
    /// <p>给它一个自己的目录，而不是散落在 `%APPDATA%`、`%TEMP%` 和 local 三处：那三处本来也没有
    /// 区分的理由，而需要发日志的用户不该去到处找。
    ///
    /// <p>`agent.log` 有意留在原处。它由 agent 写、游戏侧插件往里追加，而三处功能都要读回它——日志
    /// 查看器、`logtail` 里的轮转、以及尺寸/修改时间一变就重读的 mod 路径学习。动它等于动一个本程序
    /// 并不拥有的文件，并且一次弄坏三处功能。插件自己的诊断日志则留在 `plugin\<id>\logs`。
    pub fn logs_dir(&self) -> PathBuf {
        self.local.join("logs")
    }
}

/// Move a pre-`logs/` launcher log into the new folder, once.
///
/// <p>Upgraded machines still have `%APPDATA%\Xelun\launcher.log`. Leaving it there would silently
/// drop the history out of an exported log zip, and would leave a stale file that looks like the
/// live one. Only moved when the new file does not exist yet, so a restart never overwrites what the
/// current session has written.
///
/// 把引入 `logs/` 之前的启动器日志搬进新目录，只搬一次。
///
/// <p>升级上来的机器上还留着 `%APPDATA%\Xelun\launcher.log`。留在那里等于把这段历史从导出的日志
/// 包里悄悄丢掉，还留下一个看起来像当前日志的旧文件。只在新文件还不存在时才搬，所以重启不会覆盖
/// 本次会话已经写下的内容。
fn adopt_launcher_log(user_data: &Path, logs: &Path) {
    for name in ["launcher.log", "launcher.old.log"] {
        adopt_log_file(&user_data.join(name), &logs.join(name));
    }
}

/// Move every pre-unification runtime log once. Shared components go to `logs/`; the HUD belongs to
/// the built-in BridgeTap plugin and goes to that plugin's own `logs/`. Destination files are never
/// overwritten, so a restart cannot replace the current session's log with stale history.
///
/// 把统一目录之前散落的运行日志各搬一次：共享组件进 `logs/`，HUD 日志属于内置 BridgeTap 插件，进它
/// 自己的 `logs/`。目标文件存在时绝不覆盖，重启不会拿旧历史覆盖本次会话的日志。
fn adopt_runtime_logs(user_data: &Path, local: &Path, logs: &Path) {
    for name in [
        "hook.log",
        "inject-native.log",
        "injector.log",
        "inject.log",
        "bridgetap.log",
    ] {
        adopt_log_file(&local.join(name), &logs.join(name));
    }

    let plugin_logs = local.join("plugin").join("bridgetap").join("logs");
    for name in ["hud.log", "hud-phase.log"] {
        adopt_log_file(&local.join(name), &plugin_logs.join(name));
    }

    // Older builds kept a mirror beside the vanilla client's own logs. Only that known location can
    // be adopted safely; every future mirror write goes straight to the shared logs directory.
    if let Some(app_data) = user_data.parent() {
        adopt_log_file(
            &app_data.join(".minecraft").join("logs").join("bridgetap.log"),
            &logs.join("bridgetap.log"),
        );
    }
    adopt_log_file(
        &std::env::temp_dir().join("xelun-msg.log"),
        &logs.join("xelun-msg.log"),
    );
}

fn adopt_log_file(old: &Path, new: &Path) {
    if !old.is_file() || new.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(old, new).is_ok() {
        return;
    }
    // Different volume, or a writer that allows reading but not renaming: copy and drop the
    // original. If even the copy fails, leave it where it is — a log in the wrong folder is better
    // than no log.
    // 跨盘，或写入方允许读取却拒绝改名：复制后删原件。连复制都失败就留在原地——日志放错地方也
    // 好过没有日志。
    if fs::copy(old, new).is_ok() {
        let _ = fs::remove_file(old);
    }
}

/* ── App settings ────────────────────────────────────────── */

/// Version of the bundled User Agreement and Privacy Policy. Increment this when users must
/// affirmatively review the changed documents again.
/// 随包用户协议与隐私政策的法律文档版本。需要用户重新主动确认时递增。
pub const LEGAL_DOCUMENT_VERSION: u64 = 3;

pub fn default_app_settings() -> Value {
    json!({
        "logLines": 800,
        // Whether the log segment exists on the bar above. It reads like a BridgeTap setting and used to
        // live in that plugin's properties file, which was the mistake: nothing in BridgeTap consumes
        // it — the bar belongs to this window, and this window is the only reader. So it is stored
        // here, where the rest of this window's choices are, and it survives the plugin being removed.
        // 界面上方那一栏里有没有日志分段。它读起来像 BridgeTap 的设置，原先也真放在那个插件的
        // properties 文件里，那是错的：BridgeTap 里没有任何代码消费它——那一栏属于这个窗口，读它的也只有
        // 这个窗口。所以它存在这里，和这个窗口的其它选择放一起，插件卸掉它也在。
        "showLogTab": false,
        "autoInject": false,
        "autoInjectDelaySec": 20,
        "launchOnStartup": false,
        "appLanguage": "auto",
        "autoUpdateCheck": true,
        "useMirrorCheck": false,
        "discordPresence": true,
        // MCP server transport. Disabled until the user explicitly turns it on; the listener and
        // tools are local-process automation, so silently enabling them on upgrade would be unsafe.
        // MCP 服务传输配置。默认关闭；监听器和工具属于本机自动化接口，升级时静默开启不安全。
        "mcpEnabled": false,
        "mcpAddress": "127.0.0.1",
        "mcpPort": 39273,
        // Replay publishing belongs to the launcher because it chooses the network route for a
        // plugin-owned replay file. `auto` tries the overseas endpoint first, then domestic.
        "replayUploadMode": "auto",
        // What the close button does: `tray` hides the window and keeps the process alive, `quit`
        // ends it. Quitting is the default because closing the main window should behave like
        // closing the application unless the user explicitly chooses the tray alternative.
        // 关闭按钮做什么：`tray` 藏起窗口、进程继续；`quit` 结束进程。默认直接退出，
        // 只有用户明确选择时才改为最小化到托盘。
        "closeAction": DEFAULT_CLOSE_ACTION,
        // Remember only whether the main window was maximized. Position and a custom restored size
        // are deliberately not stored: a normal window always opens at the centred default size,
        // while a maximized window opens maximized.
        // 只记忆主窗口退出时是否最大化。位置和普通窗口的自定义尺寸故意不保存：普通窗口始终以
        // 默认尺寸居中打开，最大化窗口则以上次的最大化状态打开。
        "windowMaximized": false,
        // Written by the first-run tour when it ends (including "skip"). Absent from an existing
        // file means the user has been running the launcher since before the tour existed — see
        // `read_app_settings`.
        // 首次引导结束时写入（"跳过"也算）。已有文件里没有这一项，说明用户在这个引导存在之前就
        // 已经在用启动器了——见 `read_app_settings`。
        "onboardingDone": false,
        // Legal documents are versioned rather than represented by one boolean: a future material
        // update can require confirmation again while a normal upgrade keeps an existing acceptance.
        // 法律文档按版本记录而不是只存一个布尔值：未来发生重大更新时可以要求重新确认，普通升级则保留
        // 用户已经作出的同意。
        "legalDocumentVersion": LEGAL_DOCUMENT_VERSION,
        "legalAcceptedVersion": 0,
        "schema": 5
    })
}

pub fn read_app_settings(user_data: &Path) -> Value {
    let file = user_data.join("settings.json");
    let mut merged = default_app_settings();
    let raw = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let declared = raw
        .as_ref()
        .and_then(|value| value.get("onboardingDone"))
        .is_some();
    if let (Some(base), Some(Value::Object(extra))) = (merged.as_object_mut(), raw)
    {
        for (key, value) in extra {
            base.insert(key, value);
        }
    }
    // A settings file that predates this field belongs to someone who already uses the launcher.
    // Showing them a first-run tour is not a welcome, it is a regression — so absence in an existing
    // file reads as "done", and only a missing file (a genuinely new install) reads as "not yet".
    // 文件里没有这个字段，说明是已经在用启动器的老用户。给他们弹首次引导不是欢迎，是倒退——所以
    // 旧文件里缺这一项就记作"已完成"，只有文件本身不存在（真正的新装）才算"还没走过"。
    if !declared && file.exists() {
        merged["onboardingDone"] = json!(true);
    }
    // Both legal fields are owned by this build, not by a hand-edited file: the required version
    // comes from the shipped documents and an acceptance can never run ahead of that version.
    // 两个法律文档字段由当前构建掌控而不是交给手改文件：要求版本来自随包文档，已接受版本也不能超过它。
    merged["legalDocumentVersion"] = json!(LEGAL_DOCUMENT_VERSION);
    let accepted = merged["legalAcceptedVersion"]
        .as_u64()
        .or_else(|| {
            merged["legalAcceptedVersion"]
                .as_str()
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0)
        .min(LEGAL_DOCUMENT_VERSION);
    merged["legalAcceptedVersion"] = json!(accepted);
    merged
}

/// Merge a patch, coerce it, write the whole object back.
///
/// The old writer did the same thing in the same order, including the clamps: `logLines` stays in
/// 100..5000 and the countdown in 1..120, so a hand-edited file cannot produce a negative timer.
///
/// 合并补丁、做类型转换、整份写回。旧写入器的顺序与钳制范围一致：`logLines` 在 100..5000，
/// 倒计时在 1..120，手改文件也造不出负数计时器。
pub fn write_app_settings(app: &mut App, patch: &Value) -> Value {
    let mut next = app.settings.clone();
    if let (Some(base), Some(extra)) = (next.as_object_mut(), patch.as_object()) {
        for (key, value) in extra {
            base.insert(key.clone(), value.clone());
        }
    }
    let log_lines = next["logLines"].as_f64().unwrap_or(800.0).round().clamp(100.0, 5000.0);
    next["logLines"] = json!(log_lines as i64);

    for key in ["autoInject", "autoUpdateCheck", "useMirrorCheck", "launchOnStartup", "discordPresence", "showLogTab", "mcpEnabled", "windowMaximized"] {
        let on = next[key].as_bool().unwrap_or(false) || next[key].as_str() == Some("true");
        let fallback = default_app_settings()[key].as_bool().unwrap_or(false);
        next[key] = json!(if next[key].is_null() { fallback } else { on });
    }
    let delay = next["autoInjectDelaySec"].as_f64().unwrap_or(20.0).round().clamp(1.0, 120.0);
    next["autoInjectDelaySec"] = json!(delay as i64);

    let address = next["mcpAddress"]
        .as_str()
        .unwrap_or("127.0.0.1")
        .trim()
        .trim_matches(['[', ']']);
    let address_ok = !address.is_empty()
        && address.len() <= 253
        && !address
            .chars()
            .any(|c| c.is_whitespace() || c == '/' || c == '\\');
    next["mcpAddress"] = json!(if address_ok { address } else { "127.0.0.1" });
    let mcp_port = next["mcpPort"].as_f64().unwrap_or(39273.0).round().clamp(1.0, 65535.0);
    next["mcpPort"] = json!(mcp_port as u16);

    let replay_upload_mode = match next["replayUploadMode"].as_str().unwrap_or("auto") {
        "overseas" => "overseas",
        "domestic" => "domestic",
        _ => "auto",
    };
    next["replayUploadMode"] = json!(replay_upload_mode);

    let known = i18n_codes();
    let language = next["appLanguage"].as_str().unwrap_or("auto").to_string();
    if language != "auto" && !known.iter().any(|code| code == &language) {
        next["appLanguage"] = json!("auto");
    }
    // Two legal values, nothing else. A typo written straight into the file would otherwise reach the
    // close handler as a third case, and "close does something nobody wrote" is the worst of the
    // three possible outcomes.
    // 只有两个合法值，别的都不算。直接写进文件里的错字否则会以第三种情况抵达关闭处理，而"关闭做了
    // 谁也没写过的事"是三种结果里最糟的。
    next["closeAction"] = json!(normalise_close_action(next["closeAction"].as_str()));
    next["legalDocumentVersion"] = json!(LEGAL_DOCUMENT_VERSION);
    let accepted = next["legalAcceptedVersion"]
        .as_u64()
        .or_else(|| next["legalAcceptedVersion"].as_str().and_then(|value| value.parse().ok()))
        .unwrap_or(0)
        .min(LEGAL_DOCUMENT_VERSION);
    next["legalAcceptedVersion"] = json!(accepted);
    next["schema"] = json!(5);

    app.settings = next.clone();
    app.language = next["appLanguage"].as_str().unwrap_or("auto").to_string();
    let _ = fs::create_dir_all(&app.user_data);
    if let Ok(text) = serde_json::to_string_pretty(&next) {
        let _ = fs::write(app.settings_file(), text);
    }
    next
}

const DEFAULT_CLOSE_ACTION: &str = "quit";

fn normalise_close_action(raw: Option<&str>) -> &'static str {
    if raw == Some("tray") {
        "tray"
    } else {
        DEFAULT_CLOSE_ACTION
    }
}

/// The original Auto/Light/Dark modes keep their exact values; the palette names are additive.
/// 原有自动/浅色/深色模式保留原值；这里新增的是后续调色板名称。
const THEME_MODES: [&str; 10] = [
    "auto",
    "light",
    "dark",
    "mist",
    "tide",
    "ember",
    "neon",
    "terminal",
    "aurora",
    "custom",
];

const MAX_BACKGROUND_BYTES: u64 = 32 * 1024 * 1024;

struct ThemeConfig {
    mode: String,
    custom_base: String,
    background: String,
}

fn normalise_theme_mode(raw: Option<&str>) -> &'static str {
    raw.and_then(|mode| THEME_MODES.iter().find(|known| **known == mode).copied())
        .unwrap_or("auto")
}

fn normalise_custom_base(raw: Option<&str>) -> &'static str {
    match raw {
        Some("light") => "light",
        Some("dark") => "dark",
        _ => "auto",
    }
}

fn valid_background_name(name: &str) -> bool {
    let Some(stem) = name.strip_prefix("background-") else {
        return false;
    };
    let Some((stamp, extension)) = stem.split_once('.') else {
        return false;
    };
    !stamp.is_empty()
        && stamp.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(extension, "png" | "jpg" | "jpeg" | "webp" | "bmp")
}

fn read_theme(user_data: &Path) -> ThemeConfig {
    let value = fs::read_to_string(user_data.join("theme.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or_else(|| json!({}));
    let mode = normalise_theme_mode(value["mode"].as_str()).to_string();
    let custom_base = normalise_custom_base(value["customBase"].as_str()).to_string();
    let background = value["background"]
        .as_str()
        .filter(|name| {
            valid_background_name(name) && user_data.join("theme-backgrounds").join(name).is_file()
        })
        .unwrap_or("")
        .to_string();
    ThemeConfig {
        mode,
        custom_base,
        background,
    }
}

fn save_theme(app: &App) -> std::io::Result<()> {
    fs::create_dir_all(&app.user_data)?;
    let payload = json!({
        "schema": 2,
        "mode": app.theme,
        "customBase": app.theme_custom_base,
        "background": app.theme_background,
    });
    fs::write(
        app.user_data.join("theme.json"),
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
}

fn resolved_tone(mode: &str, custom_base: &str) -> &'static str {
    match normalise_theme_mode(Some(mode)) {
        // These palettes have their own fixed light/dark construction rather than following Windows.
        // 这些调色板有自己的固定明暗构造，不跟随 Windows。
        "light" | "mist" | "tide" => "light",
        "dark" | "ember" | "neon" | "terminal" | "aurora" => "dark",
        "custom" => match normalise_custom_base(Some(custom_base)) {
            "light" => "light",
            "dark" => "dark",
            _ => system_prefers_dark_tone(),
        },
        _ => system_prefers_dark_tone(),
    }
}

/// The selected palette plus the custom-image base, as the renderer and startup window need it.
/// 供渲染层与启动窗口使用：当前调色板连同自定义图片主题的基础明暗。
pub fn theme_payload(app: &App) -> Value {
    json!({
        "mode": app.theme,
        "resolved": resolved_tone(&app.theme, &app.theme_custom_base),
        "customBase": app.theme_custom_base,
        "background": app.theme_background,
    })
}

pub fn set_theme(app: &mut App, mode: &str) -> Value {
    app.theme = normalise_theme_mode(Some(mode)).to_string();
    let _ = save_theme(app);
    theme_payload(app)
}

pub fn set_theme_custom_base(app: &mut App, base: &str) -> Value {
    app.theme_custom_base = normalise_custom_base(Some(base)).to_string();
    let _ = save_theme(app);
    theme_payload(app)
}

fn image_extension(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("png"),
        "jpg" => Some("jpg"),
        "jpeg" => Some("jpeg"),
        "webp" => Some("webp"),
        "bmp" => Some("bmp"),
        _ => None,
    }
}

fn image_signature_matches(extension: &str, signature: &[u8]) -> bool {
    match extension {
        "png" => signature.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "jpg" | "jpeg" => signature.starts_with(&[0xFF, 0xD8, 0xFF]),
        "webp" => {
            signature.len() >= 12
                && &signature[..4] == b"RIFF"
                && &signature[8..12] == b"WEBP"
        }
        "bmp" => signature.starts_with(b"BM"),
        _ => false,
    }
}

/// Import an image into launcher-owned storage. Copying instead of remembering the source path
/// keeps the theme working after the original file is moved, renamed or deleted.
///
/// 把图片导入启动器自己的存储。复制而不是记住源路径，原文件之后被移动、改名或删除时主题仍然可用。
pub fn set_theme_background(app: &mut App, source: &Path) -> Result<Value, String> {
    let extension = image_extension(source).ok_or_else(|| "unsupported-image".to_string())?;
    let metadata = fs::metadata(source).map_err(|_| "image-unreadable".to_string())?;
    if !metadata.is_file() {
        return Err("image-unreadable".into());
    }
    if metadata.len() == 0 {
        return Err("image-empty".into());
    }
    if metadata.len() > MAX_BACKGROUND_BYTES {
        return Err("image-too-large".into());
    }
    let mut signature = [0u8; 12];
    let read = fs::File::open(source)
        .and_then(|mut file| file.read(&mut signature))
        .map_err(|_| "image-unreadable".to_string())?;
    if !image_signature_matches(extension, &signature[..read]) {
        return Err("image-invalid".into());
    }

    let folder = app.user_data.join("theme-backgrounds");
    fs::create_dir_all(&folder).map_err(|_| "image-save-failed".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let filename = format!("background-{stamp}.{extension}");
    let target = folder.join(&filename);
    fs::copy(source, &target).map_err(|_| "image-save-failed".to_string())?;

    let previous = app.theme_background.clone();
    app.theme_background = filename;
    if save_theme(app).is_err() {
        app.theme_background = previous;
        let _ = fs::remove_file(target);
        return Err("image-save-failed".into());
    }
    if !previous.is_empty() && previous != app.theme_background && valid_background_name(&previous) {
        let _ = fs::remove_file(folder.join(previous));
    }
    Ok(theme_payload(app))
}

pub fn clear_theme_background(app: &mut App) -> Value {
    let previous = std::mem::take(&mut app.theme_background);
    if save_theme(app).is_err() {
        app.theme_background = previous;
    } else if valid_background_name(&previous) {
        let _ = fs::remove_file(app.user_data.join("theme-backgrounds").join(previous));
    }
    theme_payload(app)
}

pub fn theme_background_path(app: &App) -> Option<PathBuf> {
    valid_background_name(&app.theme_background)
        .then(|| app.user_data.join("theme-backgrounds").join(&app.theme_background))
}

pub fn theme_background_mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

/// Colour of the native window before the document paints. Palettes use their own canvas so the
/// WebView2 startup gap matches the theme instead of flashing a different light or dark rectangle.
///
/// 文档绘制前原生窗口的底色。各调色板使用自己的画布色，使 WebView2 启动空隙与主题一致，不会闪成
/// 另一块浅色或深色矩形。
pub fn theme_canvas_rgb(mode: &str, custom_base: &str) -> (u8, u8, u8) {
    match normalise_theme_mode(Some(mode)) {
        "mist" => (238, 242, 237),
        "tide" => (236, 241, 245),
        "ember" => (29, 25, 22),
        "neon" => (13, 11, 24),
        "terminal" => (12, 18, 16),
        "aurora" => (11, 18, 32),
        "light" => (244, 244, 244),
        "dark" => (10, 10, 10),
        "auto" => {
            if resolved_theme("auto") == "dark" {
                (10, 10, 10)
            } else {
                (244, 244, 244)
            }
        }
        "custom" => match normalise_custom_base(Some(custom_base)) {
            "light" => (244, 244, 244),
            "dark" => (10, 10, 10),
            _ if system_prefers_dark() => (10, 10, 10),
            _ => (244, 244, 244),
        },
        _ if system_prefers_dark() => (10, 10, 10),
        _ => (244, 244, 244),
    }
}

/// Electron asked Windows for this; here it is the registry's `AppsUseLightTheme`, falling back to
/// light when the key is missing — the same default Chromium uses.
/// Electron 是问 Windows 的；这里读注册表的 `AppsUseLightTheme`，读不到时回退浅色——与 Chromium 的默认一致。
pub fn resolved_theme(mode: &str) -> &'static str {
    resolved_tone(mode, "auto")
}

fn system_prefers_dark_tone() -> &'static str {
    if system_prefers_dark() {
        "dark"
    } else {
        "light"
    }
}

fn system_prefers_dark() -> bool {
    use std::os::windows::process::CommandExt;
    // Reading it through `reg query` keeps this file free of unsafe Win32 for one boolean.
    // 用 `reg query` 读，避免为一个布尔值在这个文件里写 unsafe Win32。
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .creation_flags(0x0800_0000)
        .output();
    match output {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains("0x0"),
        Err(_) => false,
    }
}

/* ── The client's properties file ────────────────────────── */

/// `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties`.
///
/// <p>This is the single absolute path read by BridgeTap in both Badlion and Lunar and written by
/// the launcher's plugin page. It is deliberately outside both clients' working directories.
pub fn unified_mod_path(local: &Path) -> PathBuf {
    local
        .join("runtime")
        .join("config")
        .join("bridgetap.properties")
}

/// The unified path for callers that do not own an [`App`] instance.
pub fn default_mod_path() -> PathBuf {
    unified_mod_path(&env_dir("LOCALAPPDATA").join("Xelun"))
}

/// Legacy per-client locations that may still hold a pre-unification configuration.
pub fn known_mod_paths() -> Vec<PathBuf> {
    let appdata = env_dir("APPDATA");
    let local = env_dir("LOCALAPPDATA");
    let profile = env_dir("USERPROFILE");
    vec![
        default_mod_path(),
        appdata.join(".minecraft").join("config").join("bridgetap.properties"),
        local.join("Programs").join("Lunar Client").join("config").join("bridgetap.properties"),
        appdata
            .join(".lunarclient")
            .join("offline")
            .join("multiver")
            .join("config")
            .join("bridgetap.properties"),
        appdata.join(".lunarclient").join("settings").join("bridgetap.properties"),
        profile
            .join(".lunarclient")
            .join("offline")
            .join("multiver")
            .join("config")
            .join("bridgetap.properties"),
    ]
}

/// Copies the newest legacy configuration into the unified path once, when the unified file does
/// not exist yet.
///
/// <p>An existing unified file always wins. This is a one-way adoption of pre-unification data,
/// not a merge: choosing the most recently modified legacy file avoids resurrecting an old client
/// copy over settings the user has already changed in the shared file.
fn adopt_unified_mod_config(local: &Path) {
    adopt_unified_mod_config_from(local, known_mod_paths());
}

fn adopt_unified_mod_config_from<I>(local: &Path, candidates: I)
where
    I: IntoIterator<Item = PathBuf>,
{
    let target = unified_mod_path(local);
    if target.exists() {
        return;
    }
    let Some(source) = candidates
        .into_iter()
        .filter(|path| path != &target && path.is_file())
        .max_by_key(|path| {
            fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
        })
    else {
        return;
    };
    let Ok(bytes) = fs::read(&source) else {
        return;
    };
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let temp = target.with_extension("properties.unify.tmp");
    if fs::write(&temp, bytes).is_ok() {
        if fs::rename(&temp, &target).is_err() {
            let _ = fs::remove_file(&temp);
        }
    }
}

/// `key=value` per line; `#` and `!` start a comment. Values keep their raw text — the agent parses
/// them itself, and re-formatting numbers here would change what the game sees.
/// 每行 `key=value`，`#` 与 `!` 是注释。值保留原文——解析由 agent 自己做，这里重新格式化数字会改变
/// 游戏看到的东西。
pub fn parse_properties(text: &str) -> Map<String, Value> {
    let mut map = Map::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let split = trimmed.find('=').or_else(|| trimmed.find(':'));
        let Some(index) = split else { continue };
        let key = trimmed[..index].trim();
        if key.is_empty() {
            continue;
        }
        let value = trimmed[index + 1..].trim();
        map.insert(key.to_string(), json!(value));
    }
    map
}

pub fn serialize_properties(values: &Map<String, Value>) -> String {
    let mut out = String::from("#BridgeTap Configuration\n#edited by the desktop launcher\n");
    for (key, value) in values {
        out.push_str(key);
        out.push('=');
        out.push_str(value.as_str().unwrap_or(""));
        out.push('\n');
    }
    out
}

/* ── Field table ─────────────────────────────────────────── */

pub fn field_table() -> Value {
    static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| {
            let raw = assets::read("fields.json").unwrap_or_default();
            serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "fields": [], "modFields": [] }))
        })
        .clone()
}

pub fn fields() -> Vec<Value> {
    field_table()["fields"].as_array().cloned().unwrap_or_default()
}

fn field_by_key(key: &str) -> Option<Value> {
    field_table()["modFields"]
        .as_array()?
        .iter()
        .find(|field| field["key"].as_str() == Some(key))
        .cloned()
}

pub fn default_of(field: &Value) -> String {
    if let Some(value) = field["defaultValue"].as_str() {
        return value.to_string();
    }
    match field["type"].as_str().unwrap_or("") {
        "switch" => "true".into(),
        "range" | "number" => field["min"].as_f64().map(|v| format!("{}", v)).unwrap_or_else(|| "0".into()),
        "select" | "segmented" => field["options"]
            .as_array()
            .and_then(|options| options.first())
            .and_then(|option| option["value"].as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

pub fn read_mod(app: &App) -> Value {
    let path = app.mod_file();
    let paths: Vec<String> = path
        .as_ref()
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let fields = fields();
    let path_text = path.as_ref().map(|p| p.to_string_lossy().into_owned());

    let mut values = Map::new();
    let (exists, map) = match path.as_ref().and_then(|p| fs::read_to_string(p).ok()) {
        Some(text) => (true, parse_properties(&text)),
        None => (false, Map::new()),
    };
    for field in &fields {
        let key = field["key"].as_str().unwrap_or("");
        // Action rows have no value to read: `hudJoystick` opens a panel, `modPath` shows where the
        // file is. Reading them would put two keys in the mapping that no file ever contains, and
        // every later write would then carry them along.
        // 动作行没有值可读：`hudJoystick` 打开一个面板，`modPath` 显示文件在哪。读它们等于往映射里塞
        // 两个任何文件都没有的键，之后每次写入都会把它们一起带上。
        if key.is_empty() || key == "hudJoystick" || key == "modPath" {
            continue;
        }
        let value = map
            .get(key)
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
            .unwrap_or_else(|| default_of(field));
        values.insert(key.to_string(), json!(value));
    }

    json!({
        "fields": fields,
        "values": Value::Object(values),
        "path": path_text,
        "exists": exists,
        "source": "unified",
        "paths": paths,
        "reason": if exists { Value::Null } else { json!("missing") }
    })
}

/// One field's value, coerced the way the old writer coerced it. An unknown option or a non-number
/// is an error the settings page shows next to the control, not a silent write.
/// 单个字段的值，按旧写入器的规则转换。未知选项或非数字是设置页会显示在控件旁的错误，而不是静默写入。
/// Validate one value against its field: text is trimmed and capped, switches become true/false,
/// selects must be one of the declared options, numbers are clamped and snapped to the step.
///
/// <p>`pub(crate)` because the plugin page writes through the same rules as the built-in settings
/// page — two validation paths is how the same file ends up with a value one page would reject.
///
/// 按字段校验一个值：文本去空白并限长，开关变 true/false，下拉必须是声明的选项之一，数值夹紧并按步长
/// 取整。
///
/// <p>`pub(crate)` 是因为插件页与内置设置页必须走同一套规则——两条校验路径，就是同一个文件里出现
/// 另一页会拒绝的值的方式。
pub(crate) fn coerce(field: &Value, raw: &Value) -> Result<String, String> {
    let label = field["labelKey"].as_str().unwrap_or(field["key"].as_str().unwrap_or(""));
    match field["type"].as_str().unwrap_or("") {
        "text" => {
            let text = raw.as_str().unwrap_or("").replace(['[', ']', '\r', '\n'], " ");
            let max = field["maxLength"].as_u64().unwrap_or(64).clamp(1, 200) as usize;
            Ok(text.trim().chars().take(max).collect())
        }
        "switch" => Ok(if raw.as_bool() == Some(true) || raw.as_str() == Some("true") {
            "true".into()
        } else {
            "false".into()
        }),
        "select" | "segmented" => {
            let value = raw.as_str().unwrap_or("");
            let allowed: Vec<String> = field["options"]
                .as_array()
                .map(|options| {
                    options
                        .iter()
                        .filter_map(|option| option["value"].as_str().map(|v| v.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            if allowed.iter().any(|item| item == value) {
                Ok(value.to_string())
            } else {
                Err(format!("{}: {}", label, allowed.join(" / ")))
            }
        }
        "range" | "number" => {
            let number = raw
                .as_f64()
                .or_else(|| raw.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
                .ok_or_else(|| format!("{}: number required", label))?;
            let mut min = field["min"].as_f64().unwrap_or(f64::NEG_INFINITY);
            let mut max = field["max"].as_f64().unwrap_or(f64::INFINITY);
            if max < min {
                std::mem::swap(&mut min, &mut max);
            }
            let clamped = number.min(max).max(min);
            let step = field["step"].as_f64().unwrap_or(1.0);
            let rounded = if step > 0.0 && step.is_finite() {
                let anchor = if min.is_finite() { min } else { 0.0 };
                anchor + ((clamped - anchor) / step).round() * step
            } else {
                clamped
            };
            Ok(format!("{}", (rounded * 1000.0).round() / 1000.0))
        }
        _ => Ok(raw.as_str().unwrap_or("").to_string()),
    }
}

/// Keys the launcher writes that are **not** settings rows.
///
/// <p>`hudStickUntil` is a lease: the page writes an epoch-ms deadline, the agent polls at 8 ms until
/// that moment and then falls back to 500 ms. It is never shown, never defaulted and never part of
/// the field table — a normal page write lays the defaults down first, and a lease in that table
/// would be re-created on every save.
///
/// 启动器会写、但**不是**设置项的键。
///
/// <p>`hudStickUntil` 是一张租约：页面写一个 epoch 毫秒的截止点，agent 在那之前按 8ms 轮询，之后退回
/// 500ms。它从不显示、没有默认值、也不进字段表——普通写入会先把默认值铺一遍，租约要是进了那张表，
/// 每次保存都会被重新造出来。
const LEASE_KEYS: [&str; 1] = ["hudStickUntil"];

/// Coerce one lease value: an epoch-ms deadline, clamped to "now … now + 60 s".
///
/// <p>The agent clamps by the same ceiling, so a clock that jumped or a queued write that arrived
/// late can leave the agent polling fast for at most a minute — never for a session.
///
/// 校验租约值：一个 epoch 毫秒截止点，夹在"现在 … 现在 + 60 秒"之间。
///
/// <p>agent 侧用同一个上限夹紧，所以跳表或者排队太久的写入最多让 agent 快轮询一分钟，绝不会是一整个会话。
fn coerce_lease(raw: &Value) -> String {
    let value = raw
        .as_f64()
        .or_else(|| raw.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
        .unwrap_or(0.0)
        .max(0.0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as f64)
        .unwrap_or(0.0);
    let ceiling = now + 60_000.0;
    let clamped = if value == 0.0 { 0.0 } else { value.min(ceiling) };
    format!("{}", clamped.round() as i64)
}

/// Write a file so that a reader never sees it half-written.
///
/// <p>`fs::write` truncates first and fills afterwards. The agent watches this exact file and reloads
/// on every change, so a truncate is visible to it as "the config became empty" — and an empty file
/// means *defaults*: the HUD snaps to `hudXPercent=1.6 / hudYPercent=2.8` (the top-left corner) and
/// the background plate comes back on (its default is `true`), which is precisely the jump the user
/// saw mid-drag. The next write puts the real values back, so it looks like the HUD bounced.
///
/// <p>Writing a sibling file and renaming over the target is atomic on NTFS: the watcher sees one
/// change, and the change it sees is always a complete file. Same `<name>.injector.tmp` suffix the
/// Electron build used, so nothing that already ignores that name has to learn a new one.
///
/// 让读者永远看不到写了一半的文件。
///
/// <p>`fs::write` 先截断再填内容。agent 正好盯着这个文件、每次变化都重载，于是截断在它眼里就是
/// "配置变空了"——而空文件意味着**默认值**：HUD 跳到 `hudXPercent=1.6 / hudYPercent=2.8`（左上角），
/// 背景板也回来了（默认是 `true`），这正是用户拖动中看到的那一跳；下一次写入再把真值放回去，看起来
/// 就像 HUD 弹了一下。
///
/// <p>写同目录的临时文件再改名覆盖，在 NTFS 上是原子的：watcher 只看到一次变化，而那次变化里永远是
/// 一个完整的文件。临时后缀沿用 Electron 版的 `<name>.injector.tmp`，已经忽略这个名字的东西不用再学新的。
pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("properties.injector.tmp");
    fs::write(&temp, text)?;
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

pub fn write_mod(app: &App, patch: &Value) -> Result<Value, String> {
    let Some(path) = app.mod_file() else {
        return Err("no config path".into());
    };
    let mut map = fs::read_to_string(&path)
        .map(|text| parse_properties(&text))
        .unwrap_or_default();

    // One stray key must not cost the whole patch: the joystick writes position *and* lease in a
    // single call, and the Rust port used to answer `unknown key: hudStickUntil` — which the page
    // turned into a red toast while the position it was dragging never reached the disk. Leases are
    // written now; anything else unrecognised is skipped and reported back instead of aborting.
    // 一个陌生键不该让整批改动作废：摇杆把位置和租约放在同一次调用里，而 Rust 版回的是
    // `unknown key: hudStickUntil`——页面把它变成一条红色提示，而正在拖的位置一次都没落盘。现在租约
    // 照写，其它不认识的键跳过并在返回值里报出来，不再中断整批。
    let mut ignored: Vec<String> = Vec::new();
    if let Some(patch) = patch.as_object() {
        for (key, raw) in patch {
            if let Some(field) = field_by_key(key) {
                map.insert(key.clone(), json!(coerce(&field, raw)?));
            } else if LEASE_KEYS.contains(&key.as_str()) {
                map.insert(key.clone(), json!(coerce_lease(raw)));
            } else {
                ignored.push(key.clone());
            }
        }
    }

    // Same file, same header, same key order as the old writer: the agent reads this file and a diff
    // on the user's machine should look like an edit, not a rewrite.
    // 同一个文件、同一个文件头、同样的键顺序：agent 读这个文件，用户机器上的差异应该像一次编辑，
    // 而不是一次重写。
    let mut ordered = Map::new();
    for field in field_table()["modFields"].as_array().cloned().unwrap_or_default() {
        let key = field["key"].as_str().unwrap_or("");
        if let Some(value) = map.get(key) {
            ordered.insert(key.to_string(), value.clone());
        }
    }
    for (key, value) in &map {
        if !ordered.contains_key(key) {
            ordered.insert(key.clone(), value.clone());
        }
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    write_atomic(&path, &serialize_properties(&ordered)).map_err(|error| error.to_string())?;

    let mut values = Map::new();
    for (key, value) in &ordered {
        values.insert(key.clone(), value.clone());
    }
    Ok(json!({
        "ok": true,
        "values": Value::Object(values),
        "path": path.to_string_lossy(),
        "ignored": ignored
    }))
}

/* ── Language packs ──────────────────────────────────────── */

/// Where the shipped `i18n/` folder sits, when there is one next to the exe.
///
/// The Electron build treated the language packs as **editable resources**: dropping a json into
/// `i18n/` and adding one line to `index.json` grew the language list without a rebuild. Keeping that
/// promise costs one directory read, so the file on disk wins over the embedded copy.
///
/// 随包 `i18n/` 目录的位置（exe 旁边有的话）。
///
/// Electron 版把语言包当**可编辑资源**：往 `i18n/` 丢一个 json、在 `index.json` 加一行，语言列表就
/// 多一项，不用重新编译。守住这个承诺的代价是一次目录读取，所以磁盘上的文件优先于内嵌副本。
static EXE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_exe_dir(dir: PathBuf) {
    let _ = EXE_DIR.set(dir);
}

fn read_i18n(relative: &str) -> Option<Vec<u8>> {
    if let Some(dir) = EXE_DIR.get() {
        if let Ok(bytes) = fs::read(dir.join("i18n").join(relative)) {
            return Some(bytes);
        }
    }
    assets::read(&format!("i18n/{}", relative))
}

pub fn i18n_index() -> Value {
    let raw = read_i18n("index.json").unwrap_or_default();
    serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "default": "zh-CN", "locales": [] }))
}

pub fn i18n_codes() -> Vec<String> {
    i18n_index()["locales"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["code"].as_str().map(|c| c.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// The merged dictionary: the requested pack over the default one, so a missing key falls back
/// instead of rendering as its own name.
/// 合并后的字典：请求的语言包叠在默认包之上，缺键时回退，而不是把键名画出来。
pub fn i18n_pack(code: &str) -> Value {
    let index = i18n_index();
    let fallback = index["default"].as_str().unwrap_or("zh-CN").to_string();
    let file_of = |code: &str| -> String {
        index["locales"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["code"].as_str() == Some(code)))
            .and_then(|item| item["file"].as_str())
            .map(|f| f.to_string())
            .unwrap_or_else(|| format!("{}.json", code))
    };
    let mut merged = Map::new();
    for code in [fallback.as_str(), code] {
        let path = file_of(code);
        if let Some(raw) = read_i18n(&path) {
            if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&raw) {
                for (key, value) in map {
                    merged.insert(key, value);
                }
            }
        }
    }
    Value::Object(merged)
}

#[cfg(test)]
mod tests {
    use super::{
        adopt_unified_mod_config_from, clear_theme_background, default_app_settings,
        normalise_close_action, normalise_theme_mode, read_app_settings, read_theme, resolved_tone,
        set_theme, set_theme_background, unified_mod_path, valid_background_name,
        write_app_settings, App,
    };
    use serde_json::json;
    use std::fs;

    #[test]
    fn closing_quits_by_default() {
        assert_eq!(default_app_settings()["closeAction"], json!("quit"));
        assert_eq!(default_app_settings()["windowMaximized"], json!(false));
        assert_eq!(normalise_close_action(None), "quit");
        assert_eq!(normalise_close_action(Some("invalid")), "quit");
    }

    #[test]
    fn explicit_tray_choice_is_preserved() {
        assert_eq!(normalise_close_action(Some("tray")), "tray");
    }

    #[test]
    fn legal_acceptance_is_versioned_and_bounded() {
        let defaults = default_app_settings();
        assert_eq!(defaults["legalAcceptedVersion"], json!(0));
        assert!(defaults["legalDocumentVersion"].as_u64().unwrap() >= 1);

        let root = std::env::temp_dir().join(format!(
            "xelun-legal-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let mut app = App {
            version: "test".into(),
            exe_dir: root.clone(),
            user_data: root.join("roaming"),
            local: root.join("local"),
            settings: default_app_settings(),
            theme: "auto".into(),
            theme_custom_base: "auto".into(),
            theme_background: String::new(),
            language: "auto".into(),
            mod_path: None,
            presence_key: "idle".into(),
            migrated: None,
        };
        let saved = write_app_settings(
            &mut app,
            &json!({
                "legalAcceptedVersion": 999,
                "legalDocumentVersion": 999,
                "windowMaximized": true
            }),
        );
        assert_eq!(saved["legalAcceptedVersion"], saved["legalDocumentVersion"]);
        assert_eq!(saved["legalDocumentVersion"], json!(super::LEGAL_DOCUMENT_VERSION));
        assert_eq!(saved["windowMaximized"], json!(true));
        assert_eq!(read_app_settings(&app.user_data)["windowMaximized"], json!(true));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extended_palettes_keep_their_expected_tone() {
        assert_eq!(resolved_tone("mist", "auto"), "light");
        assert_eq!(resolved_tone("tide", "auto"), "light");
        assert_eq!(resolved_tone("ember", "auto"), "dark");
        assert_eq!(resolved_tone("neon", "auto"), "dark");
        assert_eq!(resolved_tone("custom", "light"), "light");
        assert_eq!(resolved_tone("custom", "dark"), "dark");
        assert_eq!(normalise_theme_mode(Some("not-a-theme")), "auto");
        assert_eq!(normalise_theme_mode(Some("aurora")), "aurora");
    }

    #[test]
    fn background_names_cannot_escape_the_theme_folder() {
        assert!(valid_background_name("background-123.png"));
        assert!(valid_background_name("background-9.webp"));
        assert!(!valid_background_name("../background-1.png"));
        assert!(!valid_background_name("background-1.exe"));
        assert!(!valid_background_name("background-.jpg"));
    }

    #[test]
    fn imported_background_is_copied_persisted_and_cleared() {
        let root = std::env::temp_dir().join(format!(
            "xelun-theme-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let fake = root.join("fake.png");
        fs::write(&fake, [0u8; 12]).unwrap();
        let source = root.join("chosen.PNG");
        fs::write(
            &source,
            [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 0],
        )
        .unwrap();
        let mut app = App {
            version: "test".into(),
            exe_dir: root.clone(),
            user_data: root.join("roaming"),
            local: root.join("local"),
            settings: default_app_settings(),
            theme: "auto".into(),
            theme_custom_base: "auto".into(),
            theme_background: String::new(),
            language: "auto".into(),
            mod_path: None,
            presence_key: "idle".into(),
            migrated: None,
        };

        assert_eq!(
            set_theme_background(&mut app, &fake).unwrap_err(),
            "image-invalid"
        );
        let chosen = set_theme_background(&mut app, &source).unwrap();
        let name = chosen["background"].as_str().unwrap().to_string();
        let stored = app.user_data.join("theme-backgrounds").join(&name);
        assert!(name.starts_with("background-") && name.ends_with(".png"));
        assert!(stored.is_file());
        fs::remove_file(&source).unwrap();
        assert!(stored.is_file());
        assert_eq!(read_theme(&app.user_data).background, name);

        set_theme(&mut app, "custom");
        let cleared = clear_theme_background(&mut app);
        assert_eq!(cleared["background"], json!(""));
        assert!(!stored.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bridge_tap_config_is_one_shared_file_across_clients() {
        let root = std::env::temp_dir().join(format!(
            "xelun-unified-config-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let local = root.join("local").join("Xelun");
        let legacy = root.join("legacy-lunar.properties");
        fs::create_dir_all(&root).unwrap();
        fs::write(&legacy, "hudScale=1.25\nhudMaxRows=6\n").unwrap();

        adopt_unified_mod_config_from(&local, [legacy.clone()]);
        let shared = unified_mod_path(&local);
        assert_eq!(
            shared,
            local
                .join("runtime")
                .join("config")
                .join("bridgetap.properties")
        );
        assert_eq!(
            fs::read_to_string(&shared).unwrap(),
            "hudScale=1.25\nhudMaxRows=6\n"
        );

        // Once the shared file exists, stale client-specific copies must never replace it.
        fs::write(&shared, "hudScale=1.8\nhudMaxRows=9\n").unwrap();
        adopt_unified_mod_config_from(&local, [legacy]);
        assert_eq!(
            fs::read_to_string(&shared).unwrap(),
            "hudScale=1.8\nhudMaxRows=9\n"
        );

        let app = App {
            version: "test".into(),
            exe_dir: root.clone(),
            user_data: root.join("roaming"),
            local,
            settings: default_app_settings(),
            theme: "auto".into(),
            theme_custom_base: "auto".into(),
            theme_background: String::new(),
            language: "auto".into(),
            mod_path: Some(shared.clone()),
            presence_key: "idle".into(),
            migrated: None,
        };
        assert_eq!(app.mod_file(), Some(shared));
        let _ = fs::remove_dir_all(&root);
    }
}
