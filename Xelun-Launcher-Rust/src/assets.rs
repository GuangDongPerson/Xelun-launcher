//! Embedded UI assets.
//!
//! The renderer is **not** rewritten: the same HTML/CSS/JS that Electron loaded is compiled into the
//! executable and served over a loopback HTTP server (see `http.rs`). Two reasons, both practical:
//!
//!   · Requirement 2 says the appearance and the flow must not change. Reusing the files makes that
//!     true by construction instead of by careful imitation.
//!   · Everything that made the UI feel like this app — the grid backdrop, the glow, the motion
//!     timings, the HUD stick — lives in CSS and DOM. None of it has anything to do with Electron.
//!
//! 内嵌的界面资源。
//!
//! 渲染层**没有**重写：Electron 加载的那份 HTML/CSS/JS 原样编进可执行文件，由回环 HTTP 服务
//! （见 `http.rs`）提供。两个理由都很实际：
//!
//!   · 需求 2 要求外观与操作流程不变。复用这些文件让这件事在结构上成立，而不是靠小心模仿。
//!   · 让界面像这个应用的一切——网格背景、辉光、动效时长、HUD 摇杆——都在 CSS 和 DOM 里，
//!     与 Electron 无关。

use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets/"]
pub struct Assets;

/// Raw bytes of one asset path, relative to `assets/`.
/// 一个资源的原始字节，路径相对于 `assets/`。
pub fn read(path: &str) -> Option<Vec<u8>> {
    Assets::get(path).map(|file| file.data.into_owned())
}

/// The page the window opens on.
pub const INDEX: &str = "renderer/index.html";

/// Mapping from extension to the MIME type the page needs. Only these six types exist in the bundle,
/// and a wrong one breaks the page in a way that looks like a missing file.
pub fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    fn js_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                js_files(&path, out);
            } else if path.extension().and_then(|value| value.to_str()) == Some("js") {
                out.push(path);
            }
        }
    }

    #[test]
    fn every_switch_is_built_by_the_shared_control() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/renderer/scripts");
        let mut files = Vec::new();
        js_files(&root, &mut files);
        let mut owners = Vec::new();
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            if text.contains("switch__knob")
                || text.contains("setAttribute('role', 'switch')")
                || text.contains("setAttribute(\"role\", \"switch\")")
            {
                owners.push(
                    file.strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        owners.sort();
        assert_eq!(owners, vec!["ui/switch-control.js"]);

        for consumer in ["ui/settings-view.js", "ui/plugins-view.js", "ui/onboarding.js"] {
            let text = fs::read_to_string(root.join(consumer)).unwrap();
            assert!(
                text.contains("createSwitchControl"),
                "{consumer} bypasses the shared switch component"
            );
        }
        let css = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/renderer/styles/components.css"),
        )
        .unwrap();
        assert!(css.contains(".switch__knob"));
        assert!(css.contains("transform 300ms"));
        assert!(css.contains(".switch[aria-checked=\"true\"] .switch__knob"));
    }

    #[test]
    fn every_theme_string_exists_in_both_language_packs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let en: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/en.json")).unwrap()).unwrap();
        let zh: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/zh-CN.json")).unwrap()).unwrap();
        let en = en.as_object().unwrap();
        let zh = zh.as_object().unwrap();
        let mut en_keys: Vec<_> = en.keys().cloned().collect();
        let mut zh_keys: Vec<_> = zh.keys().cloned().collect();
        en_keys.sort();
        zh_keys.sort();
        assert_eq!(en_keys, zh_keys, "language packs drifted apart");

        for mode in [
            "auto", "light", "dark", "mist", "tide", "ember", "neon", "terminal", "aurora",
            "custom",
        ] {
            let key = format!("injector.theme.{mode}");
            assert!(en.contains_key(&key) && zh.contains_key(&key), "missing {key}");
        }
        for key in [
            "injector.theme.image.choose",
            "injector.theme.image.replace",
            "injector.theme.image.clear",
            "injector.theme.base.hint",
            "toast.themeImageInvalid",
            "toast.themeImageTooLarge",
        ] {
            assert!(en.contains_key(key) && zh.contains_key(key), "missing {key}");
        }
    }

    #[test]
    fn every_extended_palette_has_tokens_and_custom_image_layers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let tokens = fs::read_to_string(root.join("assets/renderer/styles/tokens.css")).unwrap();
        for mode in ["mist", "tide", "ember", "neon", "terminal", "aurora"] {
            let selector = format!("[data-palette=\"{mode}\"]");
            assert!(tokens.contains(&selector), "missing palette block {selector}");
        }
        let layout = fs::read_to_string(root.join("assets/renderer/styles/layout.css")).unwrap();
        assert!(layout.contains("background-size: cover"));
        assert!(layout.contains("filter: blur(var(--custom-image-blur))"));
        assert!(layout.contains("var(--custom-scrim-top)"));
    }

    #[test]
    fn primary_buttons_use_the_shared_button_fx_style_and_binder() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let html = fs::read_to_string(root.join("assets/renderer/index.html")).unwrap();
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        assert!(html.contains("styles/button-fx.css"));
        for id in [
            "btnInject",
            "btnClientLaunch",
            "onboardNext",
            "confirmOk",
            "uploadVerifyRetry",
            "updGo",
        ] {
            let marker = format!("id=\"{id}\"");
            let start = html.find(&marker).unwrap();
            let tag_start = html[..start].rfind("<button").unwrap();
            let tag = &html[tag_start..start];
            assert!(tag.contains("fx-btn"), "{id} did not receive the shared ButtonFX class");
        }
        assert!(app.contains("mountButtonFx(document)"));
        assert!(root.join("assets/renderer/styles/button-fx.css").is_file());
        assert!(root.join("assets/renderer/scripts/ui/button-fx.js").is_file());
    }

    #[test]
    fn client_setup_and_playtime_controls_are_wired() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let html = fs::read_to_string(root.join("assets/renderer/index.html")).unwrap();
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let bridge = fs::read_to_string(root.join("src/bridge.js")).unwrap();
        for id in [
            "clientSetup",
            "clientSetupGrid",
            "clientSetupEmpty",
            "clientElectronPath",
            "serverListPanel",
            "serverListBody",
            "serverListRefresh",
            "playtimeToday",
            "playtimeTree",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing {id}");
        }
        assert!(app.contains("createClientSetup"));
        assert!(app.contains("createServerList"));
        assert!(app.contains("renderPlaytime"));
        assert!(app.contains("bridge.onPlaytime"));
        assert!(bridge.contains("launchSelectedClient"));
        assert!(bridge.contains("serverList"));
        assert!(bridge.contains("probeServer"));
        assert!(bridge.contains("launchServer"));
        assert!(bridge.contains("onClientLaunchProgress"));
        assert!(bridge.contains("playtime:read"));
        assert!(root.join("assets/renderer/scripts/ui/client-setup.js").is_file());
        assert!(root.join("assets/renderer/scripts/ui/server-list.js").is_file());
        assert!(root.join("assets/renderer/scripts/ui/playtime-view.js").is_file());
        let server_list =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/server-list.js")).unwrap();
        let client_launch =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/client-launch.js")).unwrap();
        assert!(server_list.contains("function renderMotd"));
        assert!(server_list.contains("markRowsLoading"));
        assert!(server_list.contains("probeServer(row.index)"));
        assert!(server_list.contains("dblclick"));
        assert!(server_list.contains("launchServer(row.address)"));
        assert!(server_list.contains("onLaunchStart"));
        assert!(server_list.contains("onLaunchFinish"));
        assert!(app.contains("clientHeader.beginExternalLaunch()"));
        assert!(app.contains("clientHeader.finishExternalLaunch(ticket, result)"));
        assert!(html.contains("data-i18n=\"servers.doubleClickHint\""));
        assert!(server_list.contains("result.icon || row.icon"));
        assert!(server_list.contains("previousRow ? previousRow.icon : server.icon"));
        assert!(server_list.contains("const MAX_VISIBLE_ROWS = 5"));
        assert!(server_list.contains("new ResizeObserver(queueListViewportSync)"));
        assert!(server_list.contains("--server-list-visible-height"));
        assert!(server_list.contains("pointerenter"));
        let client_setup_css =
            fs::read_to_string(root.join("assets/renderer/styles/client-setup.css")).unwrap();
        assert!(client_setup_css.contains("max-height: var(--server-list-visible-height, none)"));
        assert!(client_setup_css.contains("overflow-y: hidden"));
        assert!(client_setup_css.contains("overflow-y: auto"));
        assert!(client_setup_css.contains("scrollbar-gutter: stable"));
        assert!(client_setup_css.contains("flex: 0 0 auto"));
        assert!(app.contains("function installMarginWheelScroll()"));
        assert!(app.contains("installMarginWheelScroll();"));
        assert!(app.contains("connect.getBoundingClientRect()"));
        assert!(app.contains("active.scrollTop += delta"));
        assert!(app.contains("{ passive: false }"));
        assert!(client_launch.contains("onClientLaunchProgress"));
        assert!(client_launch.contains("clientLaunch.progressAuth"));
        assert!(client_launch.contains("result.code === 'starting'"));
        assert!(client_launch.contains("settleLaunchFailure"));
        assert!(client_launch.contains("refs.button.setAttribute('aria-busy'"));
        assert!(client_launch.contains("beginExternalLaunch"));
        assert!(client_launch.contains("finishExternalLaunch"));
        assert!(client_launch.contains("finishAccountMenuClose"));
        assert!(client_launch.contains("account-menu.is-closing") || client_launch.contains("is-closing"));
        let components = fs::read_to_string(
            root.join("assets/renderer/styles/components.css"),
        )
        .unwrap();
        assert!(components.contains(".account-menu.is-closing"));
        let glass = fs::read_to_string(root.join("assets/renderer/styles/glass-cards.css")).unwrap();
        assert!(glass.contains(".account-menu"));
        assert_eq!(glass.matches(".account-menu").count(), 2);
        let electron = html.find("id=\"clientElectronRow\"").unwrap();
        let servers = html.find("id=\"serverListPanel\"").unwrap();
        let playtime = html.find("id=\"playtimePanel\"").unwrap();
        assert!(electron < servers && servers < playtime);
    }

    #[test]
    fn badlion_native_failure_codes_have_localized_explanations() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let host = fs::read_to_string(root.join("src/badlion_headless_host.js")).unwrap();
        let ui = fs::read_to_string(root.join("assets/renderer/scripts/ui/client-launch.js")).unwrap();
        let en: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/en.json")).unwrap()).unwrap();
        let zh: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/zh-CN.json")).unwrap()).unwrap();

        for native_name in [
            "CANT_CREATE_NATIVE_FOLDER",
            "CANT_PARSE_AND_DOWNLOAD_JSON",
            "CANT_MOVE_FILES",
            "CANT_BUILD_ARGUMENTS",
            "MC_ALREADY_RUNNING",
            "CANT_CREATE_BLCLIENT_FOLDER",
            "UNKNOWN_ERROR",
            "PARA_CHECK_FAIL",
            "LAUNCH_FAIL",
            "CANT_CONTACT_OPTIFINE",
            "BAC_RUNNING",
            "OPTIFINE_NOT_INSTALLED",
            "USER_NEEDS_TO_RUN_MINECRAFT_ONCE",
            "INVALID_MC_VERSION",
            "PROFILE_PARSING_ERROR",
            "NO_CLOSED_BETA_ACCESS",
            "BANNED",
            "BADLION_SERVERS_DOWN",
            "INTERNAL_1",
            "PATCHING_ERROR",
            "MISSING_TOKEN",
            "NOT_ENOUGH_MEMORY",
            "FAILED_TO_START_GRPC_SERVER",
            "DOWNLOAD_DEPENDENCY_ISSUE",
            "DELETE_DEPENDENCY_ISSUE",
            "NO_MAC_OS_X_BETA_ACCESS",
            "JAVA_NOT_VERIFIED",
            "PROCESS_UNSUPPORTED_OS",
            "NO_GRAPHICS_DRIVER",
            "JS_COULDNT_CALL_C",
            "ERROR_DOWNLOADING_PATCHES",
            "ERROR_DOWNLOADING_JSON",
            "VERSION_DISABLED",
            "ERROR_CHECKING_FOR_UPDATES",
            "MINECRAFT_UPDATE_REQUIRED",
            "ERROR_UPDATING_ASSETS",
            "REQUIRES_BETA_ACCESS",
            "BL_SERVERS_OFFLINE",
            "UPGRADE_TO_WINDOWS10",
            "UPGRADE_MACHINE",
            "ABORTED",
            "JAVA_PATH_NOT_SPECIFIED",
            "JAVA_PATH_DOES_NOT_EXIST",
            "JAVA_VERSION_INVALID",
        ] {
            assert!(host.contains(native_name), "missing native code {native_name}");
        }

        let table_start = ui.find("const BADLION_ERROR_KEYS = Object.freeze({").unwrap();
        let table = &ui[table_start..];
        let table = &table[..table.find("});").unwrap()];
        let mut mapped = 0;
        for line in table.lines().filter(|line| line.contains(": 'clientLaunch.")) {
            let first = line.find('\'').unwrap() + 1;
            let second = line[first..].find('\'').unwrap() + first;
            let key_start = line.find('\'').unwrap() + 1;
            let key_end = second;
            let value_part = &line[key_end + 1..];
            let value_start = value_part.find('\'').unwrap() + 1;
            let value = &value_part[value_start..];
            let value_end = value.find('\'').unwrap();
            let key = &line[key_start..key_end];
            let locale_key = &value[..value_end];
            assert!(key.starts_with("badlion-"), "bad UI mapping key {key}");
            assert!(en.get(locale_key).and_then(serde_json::Value::as_str).is_some(),
                "missing English explanation for {locale_key}");
            assert!(zh.get(locale_key).and_then(serde_json::Value::as_str).is_some(),
                "missing Chinese explanation for {locale_key}");
            mapped += 1;
        }
        assert!(mapped >= 47, "only {mapped} Badlion failure codes are mapped");
        assert!(ui.contains("event && event.nativeCode"));
        assert!(host.contains("BADLION_LAUNCH_NONFATAL"));
        assert!(host.contains("'-4': ['badlion-build-arguments', 'CANT_BUILD_ARGUMENTS']"));
        assert!(host.contains("'-5': ['badlion-mc-already-running', 'MC_ALREADY_RUNNING']"));
        assert!(host.contains("new Set(['-12', '-31'])"));
        assert!(host.contains("hasAccessToken"));
    }

    #[test]
    fn log_export_defaults_to_redaction_and_warns_after_success() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let bridge = fs::read_to_string(root.join("src/bridge.js")).unwrap();
        assert!(app.contains("log.exportIncludeSensitive"));
        assert!(app.contains("checked: false"));
        assert!(app.contains("bridge.exportLogs(choice.checked === true)"));
        assert!(app.contains("log.exportedWarning"));
        assert!(app.contains("log.exportedPartial"));
        assert!(bridge.contains("includeSensitive === true"));

        let en: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/en.json")).unwrap()).unwrap();
        let zh: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/zh-CN.json")).unwrap()).unwrap();
        for key in [
            "log.exportTitle",
            "log.exportPrompt",
            "log.exportIncludeSensitive",
            "log.exportedTitle",
            "log.exportedWarning",
            "log.exportedPartial",
            "log.exportDone",
        ] {
            assert!(en.get(key).and_then(serde_json::Value::as_str).is_some());
            assert!(zh.get(key).and_then(serde_json::Value::as_str).is_some());
        }
    }

    #[test]
    fn motion_blur_uses_css_transitions_without_a_global_controller() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let motion = fs::read_to_string(root.join("assets/renderer/scripts/ui/motion.js")).unwrap();
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let toast = fs::read_to_string(root.join("assets/renderer/scripts/ui/toast.js")).unwrap();
        let button = fs::read_to_string(root.join("assets/renderer/scripts/ui/button-fx.js")).unwrap();
        let segmented =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/segmented-fade.js")).unwrap();
        let css = fs::read_to_string(root.join("assets/renderer/styles/motion.css")).unwrap();
        let components =
            fs::read_to_string(root.join("assets/renderer/styles/components.css")).unwrap();

        assert!(css.contains("--motion-blur: blur(5px)"));
        assert!(css.contains(".view {\n  opacity: 0;"));
        assert!(css.contains("filter: var(--motion-blur);"));
        assert!(css.contains(".view.is-active"));
        assert!(css.contains("filter: none;"));
        assert!(css.contains("@keyframes toast-in"));
        assert!(css.contains("@keyframes toast-out"));
        assert!(components.contains("@keyframes client-menu-in"));
        assert!(components.contains("@keyframes media-upload-menu-in"));

        assert!(app.contains("motion.animateHeaderSwap(refs.headerCopy)"));
        assert!(motion.contains("const duration = 420"));
        assert!(motion.contains("{ opacity: 0, transform: 'translateY(5px)', filter: 'blur(5px)' }"));
        assert!(motion.contains("{ filter: 'none' }"));
        assert!(motion.contains("const blurAnimation"));
        assert!(motion.contains("fill: 'none'"));
        assert!(!motion.contains("startMotionBlur"));
        assert!(!motion.contains("motion-blur-x"));
        assert!(!motion.contains("animationstart"));
        assert!(!motion.contains("transitionrun"));
        assert!(!toast.contains("startMotionBlur"));
        assert!(!button.contains("startMotionBlur"));
        assert!(segmented.contains("filter: 'blur(5px)'"));
        assert!(segmented.contains("filter: 'none'"));
        assert!(!segmented.contains("startMotionBlur"));

        let client_launch =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/client-launch.js")).unwrap();
        assert!(client_launch.contains("refs.header.classList.add('is-closing')"));
        assert!(client_launch.contains("refs.header.classList.add('is-opening')"));
        assert!(client_launch.contains("headerTimer = window.setTimeout"));
        assert!(client_launch.contains("animateSizeChange(refs.button, () =>"));
        assert!(client_launch.contains("animateSizeChange(refs.chip, () =>"));
        assert!(client_launch.contains("const previousIdentity = {"));
        assert!(client_launch.contains("paintAvatar(true, previousIdentity)"));
        assert!(client_launch.contains("previousIdentity.name !== displayName"));
        assert!(client_launch.contains("previousIdentity.avatarKey !== key"));
        assert!(client_launch.contains("animateVisualSwap(refs.accountName"));
        assert!(client_launch.contains("animateVisualSwap(refs.avatar.parentElement"));
        assert!(motion.contains("export function animateSizeChange"));
        assert!(motion.contains("export function animateVisualSwap"));
        assert!(motion.contains("getPropertyValue('--motion-blur')"));
        assert!(motion.contains("element.classList.remove('is-size-changing')"));
        assert!(css.contains(".is-size-changing"));
        assert!(css.contains("--motion-blur: blur(2px)"));
        assert!(css.contains("animation: rise-in 340ms var(--ease-out) backwards"));
        assert!(css.contains(".connect__header-actions.is-opening > *"));
        assert!(css.contains(".connect__header-actions.is-closing > *"));
    }

    #[test]
    fn language_switch_repaints_plugin_backed_views_and_bypasses_the_media_stamp_shortcut() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let en: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/en.json")).unwrap()).unwrap();
        let zh: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/zh-CN.json")).unwrap()).unwrap();

        assert!(app.contains("function repaintCachedLocaleView()"));
        assert!(app.matches("repaintCachedLocaleView").count() >= 2);
        assert!(app.contains("switchView(state.view);"));
        assert!(app.contains(
            "JSON.stringify([locale(), state.media[kind], state.media.game])"
        ));
        assert_eq!(
            en.get("media.uploadMode.domestic").and_then(serde_json::Value::as_str),
            Some("Mainland China")
        );
        assert_eq!(
            zh.get("media.uploadMode.domestic").and_then(serde_json::Value::as_str),
            Some("中国大陆线路")
        );
    }

    #[test]
    fn maximized_layout_uses_one_balanced_container_for_every_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let layout =
            fs::read_to_string(root.join("assets/renderer/styles/layout.css")).unwrap();

        assert!(layout.contains("max-width: min(100%, clamp(1120px, 84vw, 1440px))"));
        assert!(layout.contains("padding: 6px clamp(40px, 3vw, 64px) 22px"));
        assert!(layout.contains("@media (min-width: 1500px)"));
        assert!(!layout.contains("body[data-view=\"client-settings\"] .connect"));
        assert!(!layout.contains("body[data-view=\"settings\"] .connect"));
        assert!(layout.contains("grid-template-columns: repeat(2, minmax(0, 420px))"));
    }

    #[test]
    fn legal_documents_and_first_use_confirmation_are_bundled() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in [
            "user-agreement.zh-CN.md",
            "user-agreement.en.md",
            "privacy-policy.zh-CN.md",
            "privacy-policy.en.md",
        ] {
            let path = root.join("assets/renderer/legal").join(name);
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.len() > 10_000, "{name} is unexpectedly short");
            assert!(text.contains("2902505215@qq.com"), "{name} lacks contact email");
            assert!(
                text.lines().take(8).any(|line| line.contains("2.3")),
                "{name} lacks legal version 2.3"
            );
            assert!(text.contains("client-launch.json"), "{name} lacks launch-path disclosure");
            assert!(text.contains("server-icons"), "{name} lacks server-icon cache disclosure");
            assert!(text.contains("servers.dat"), "{name} lacks saved-server disclosure");
            if name.starts_with("privacy-policy") {
                assert!(
                    text.contains("authenticator.lunarclientprod.com"),
                    "{name} lacks Lunar authentication disclosure"
                );
                assert!(
                    text.contains("owlmessenger.badlion.net"),
                    "{name} lacks Badlion session-exchange disclosure"
                );
                assert!(
                    text.contains("sessionserver.mojang.com"),
                    "{name} lacks Mojang session disclosure"
                );
                assert!(
                    text.contains("accounts.json.bak"),
                    "{name} lacks account-backup disclosure"
                );
                assert!(
                    text.contains("bridgetap.bond"),
                    "{name} lacks Mainland China update-source disclosure"
                );
                assert!(
                    text.contains("login.microsoftonline.com"),
                    "{name} lacks modern Microsoft OAuth refresh endpoint disclosure"
                );
                assert!(
                    text.contains("runtime\\config\\bridgetap.properties"),
                    "{name} lacks shared BridgeTap configuration-path disclosure"
                );
            } else {
                assert!(
                    text.contains("Lunar Authenticator") && text.contains("Badlion Messenger"),
                    "{name} lacks third-party session-authentication disclosure"
                );
                assert!(
                    text.contains("headless host") || text.contains("无头宿主"),
                    "{name} lacks managed-host lifecycle disclosure"
                );
                assert!(
                    text.contains("bridgetap.bond"),
                    "{name} lacks Mainland China update-source disclosure"
                );
            }
            let embedded = super::read(&format!("renderer/legal/{name}")).unwrap();
            assert!(!embedded.is_empty(), "{name} is not embedded");
        }
        assert_eq!(crate::state::LEGAL_DOCUMENT_VERSION, 5);
        assert_eq!(super::mime_for("legal/document.md"), "text/markdown; charset=utf-8");
        let html = fs::read_to_string(root.join("assets/renderer/index.html")).unwrap();
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let onboarding =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/onboarding.js")).unwrap();
        let main = fs::read_to_string(root.join("src/main.rs")).unwrap();
        for id in [
            "legalConsent",
            "legalConsentAgree",
            "legalConsentReject",
            "legalViewer",
            "legalViewerBody",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing {id}");
        }
        assert!(html.contains("data-legal-doc=\"terms\""));
        assert!(html.contains("data-legal-doc=\"privacy\""));
        assert!(app.contains("ensureLegalConfirmation"));
        assert!(app.contains("legalAcceptedVersion"));
        assert!(app.contains("renderMarkdown(markdown)"));
        assert!(app.contains("bridge.window('quit')"));
        assert!(onboarding.contains(
            "const STEPS = ['welcome', 'settings', 'legal', 'features', 'ready'];"
        ));
        assert!(onboarding.contains("onLegalAccept"));
        assert!(onboarding.contains("legalStep"));
        assert!(app.contains("if (onboardingPending)"));
        assert!(main.contains("\"quit\" =>"));
    }

    #[test]
    fn shutdown_is_unified_and_remembers_only_window_maximization() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let main = fs::read_to_string(root.join("src/main.rs")).unwrap();
        let mcp = fs::read_to_string(root.join("src/mcp.rs")).unwrap();
        let state = fs::read_to_string(root.join("src/state.rs")).unwrap();

        assert!(main.contains("static EXIT_REQUESTED: AtomicBool"));
        assert!(main.contains("fn arm_exit_watchdog()"));
        assert!(main.contains("fn begin_shutdown("));
        assert!(main.contains("mcp::shutdown_for_exit();"));
        assert!(main.contains("window.set_visible(false);"));
        assert!(main.contains("PostMessageW(Some(window), WM_NULL"));
        assert!(!main.contains(".with_maximized(start_maximized)"));
        assert!(main.contains("let first_show = !WINDOW_SHOWN.swap(true, Ordering::Relaxed)"));
        assert!(main.contains("if first_show && start_maximized"));
        assert!(main.contains("window.set_maximized(true);"));
        assert!(mcp.contains("pub fn shutdown_for_exit()"));
        assert!(mcp.contains("drop(server.accept)"));
        assert!(state.contains("\"windowMaximized\": false"));
        assert!(state.contains("\"mcpEnabled\", \"windowMaximized\""));
    }

    #[test]
    fn bridgetap_hud_row_limit_is_configurable_and_localized() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let fields: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/fields.json")).unwrap()).unwrap();
        for table in ["fields", "modFields"] {
            let field = fields[table]
                .as_array()
                .unwrap()
                .iter()
                .find(|field| field["key"].as_str() == Some("hudMaxRows"))
                .unwrap_or_else(|| panic!("missing hudMaxRows in {table}"));
            assert_eq!(field["type"], serde_json::json!("number"));
            assert_eq!(field["min"], serde_json::json!(1));
            assert_eq!(field["max"], serde_json::json!(50));
            assert_eq!(field["defaultValue"], serde_json::json!("8"));
            assert_eq!(field["labelKey"], serde_json::json!("mod.hudMaxRows.label"));
            assert_eq!(field["hintKey"], serde_json::json!("mod.hudMaxRows.hint"));
            assert_eq!(field["unitKey"], serde_json::json!("unit.rows"));
        }
        for locale in ["en.json", "zh-CN.json"] {
            let pack: serde_json::Value =
                serde_json::from_slice(&fs::read(root.join("assets/i18n").join(locale)).unwrap())
                    .unwrap();
            for key in [
                "mod.hudMaxRows.label",
                "mod.hudMaxRows.hint",
                "unit.rows",
            ] {
                assert!(
                    pack.get(key).and_then(serde_json::Value::as_str).is_some(),
                    "{locale} lacks {key}"
                );
            }
        }
    }

    #[test]
    fn store_installed_plugins_check_release_updates_when_the_page_opens() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let app = fs::read_to_string(root.join("assets/renderer/scripts/app.js")).unwrap();
        let view =
            fs::read_to_string(root.join("assets/renderer/scripts/ui/plugins-view.js")).unwrap();
        let css =
            fs::read_to_string(root.join("assets/renderer/styles/components.css")).unwrap();
        let zh: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/zh-CN.json")).unwrap()).unwrap();
        let en: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("assets/i18n/en.json")).unwrap()).unwrap();

        assert!(app.contains("void loadPlugins(true)"));
        assert!(app.contains("async function checkPluginUpdates()"));
        assert!(app.contains("bridge.storeVersions(links, true)"));
        assert!(app.contains("isNewer(remote, plugin.version)"));
        assert!(view.contains("plugin.updateAvailable ? ' has-update'"));
        assert!(view.contains("pcard__updateHint"));
        assert!(css.contains(".pcard.has-update"));
        assert_eq!(zh["plugin.updateAvailable"], "有新版本");
        assert_eq!(en["plugin.updateAvailable"], "Update available");
    }
}
