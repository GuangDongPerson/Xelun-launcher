//! Update check, mirror probing, download and apply.
//!
//! Ported from `updater.js` with the same endpoints, the GitHub mirror prefixes plus the native
//! Mainland China asset mirror, the same
//! `{version, tag, notes, asset:{name,url,size}, sha}` update object, and the same event names
//! (`update:available` / `update:progress` / `update:mirror`) — the renderer's update card is
//! untouched.
//!
//! What is simpler: the JS version hand-rolls route ranking and a streaming downloader over Electron's
//! `net` module. Here one HTTP client (`ureq`) does both, and the ranking rule is the same triple
//! (unusable sinks, then speed desc, then latency asc).
//!
//! 更新检查、镜像测速、下载、替换。
//!
//! 自 `updater.js` 移植，端点、三条镜像前缀、`{version, tag, notes, asset:{name,url,size}, sha}`
//! 更新对象、事件名（`update:available` / `update:progress` / `update:mirror`）全部一致——渲染层的
//! 更新卡片一行没动。
//!
//! 简化的部分：JS 版本自己实现线路排序和基于 Electron `net` 的流式下载；这里一个 HTTP 客户端
//! （`ureq`）把两件事都做了，排序规则仍是同一个三元组（不可用垫底，然后速度降序、延迟升序）。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const REPO: &str = "GuangDongPerson/bridgetap-launcher";
pub const DOMESTIC_SITE: &str = "https://bridgetap.bond/";
const API_LATEST: &str = "https://api.github.com/repos/GuangDongPerson/bridgetap-launcher/releases/latest";
const BRIDGETAP_LATEST: &str = "https://bridgetap.bond/xelun/latest.json";
const UA: &str = "Xelun-Launcher-Updater";
const PROBE_SAMPLE_BYTES: u64 = 4 * 1024 * 1024;
const PROBE_WARMUP_BYTES: u64 = 64 * 1024;
const PROBE_MAX_DURATION: Duration = Duration::from_secs(3);
const SEGMENTED_MIN_BYTES: u64 = 1024 * 1024;
const SEGMENTED_MAX_BYTES: u64 = 64 * 1024 * 1024;
const SEGMENTED_THREADS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MirrorKind {
    /// Prefixes the complete GitHub URL, including API URLs.
    GithubProxy,
    /// Hosts versioned release assets under `base + releases/download/<tag>/<file>`.
    DirectAssets,
}

#[derive(Clone, Copy, Debug)]
struct MirrorRoute {
    id: &'static str,
    name: &'static str,
    host: &'static str,
    base: &'static str,
    kind: MirrorKind,
}

/// Update routes. `check(via: mirror)` uses only GitHub proxies; probes and downloads also use the
/// native static asset mirror because it does not proxy GitHub API requests.
/// 更新线路。`check(via: mirror)` 只使用 GitHub 代理；测速和下载同时使用原生静态资源镜像，
/// 因为它不代理 GitHub API 请求。
const MIRRORS: &[MirrorRoute] = &[
    MirrorRoute {
        id: "bridgetap-cn",
        name: "中国大陆线路",
        host: "bridgetap.bond",
        base: "https://bridgetap.bond/xelun/",
        kind: MirrorKind::DirectAssets,
    },
    MirrorRoute {
        id: "gh-proxy-org",
        name: "GH-Proxy.org",
        host: "gh-proxy.org",
        base: "https://gh-proxy.org/",
        kind: MirrorKind::GithubProxy,
    },
    MirrorRoute {
        id: "chenc",
        name: "chenc.dev",
        host: "github.chenc.dev",
        base: "https://github.chenc.dev/",
        kind: MirrorKind::GithubProxy,
    },
    MirrorRoute {
        id: "keleyaa",
        name: "keleyaa",
        host: "ghp.keleyaa.com",
        base: "https://ghp.keleyaa.com/",
        kind: MirrorKind::GithubProxy,
    },
];

fn safe_path_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn direct_asset_path(upstream: &str) -> Option<String> {
    let (_, tail) = upstream.split_once("/releases/download/")?;
    let tail = tail.split(['?', '#']).next().unwrap_or("");
    let mut parts = tail.split('/');
    let tag = parts.next()?;
    let file = parts.next()?;
    if parts.next().is_some() || !safe_path_segment(tag) || !safe_path_segment(file) {
        return None;
    }
    Some(format!("releases/download/{tag}/{file}"))
}

impl MirrorRoute {
    fn resolve(self, upstream: &str) -> Option<String> {
        match self.kind {
            MirrorKind::GithubProxy => Some(format!("{}{}", self.base, upstream)),
            MirrorKind::DirectAssets => {
                direct_asset_path(upstream).map(|path| format!("{}{}", self.base, path))
            }
        }
    }
}

fn agent(host: &str) -> ureq::Agent {
    // Same stack as the store, and for the same reason: see `net.rs`.
    // 与商店同一套栈，理由相同：见 `net.rs`。
    crate::net::agent(host, Duration::from_secs(15), Duration::from_secs(30), UA)
}

fn route_agent(route: MirrorRoute) -> ureq::Agent {
    if route.kind == MirrorKind::DirectAssets {
        return crate::net::direct_agent(
            Duration::from_secs(15),
            Duration::from_secs(30),
            crate::media::DOMESTIC_USER_AGENT,
        );
    }
    agent(route.host)
}

fn probe_agent(route: MirrorRoute) -> ureq::Agent {
    if route.kind == MirrorKind::DirectAssets {
        return crate::net::direct_agent(
            Duration::from_secs(8),
            Duration::from_secs(6),
            crate::media::DOMESTIC_USER_AGENT,
        );
    }
    crate::net::agent(
        route.host,
        Duration::from_secs(8),
        Duration::from_secs(6),
        UA,
    )
}

pub fn routes() -> Value {
    Value::Array(
        MIRRORS
            .iter()
            .map(|route| {
                json!({
                    "id": route.id,
                    "name": route.name,
                    "host": route.host
                })
            })
            .collect(),
    )
}

fn parse_version(text: &str) -> (Vec<i64>, String) {
    let core = text.trim_start_matches('v');
    let (numbers, pre) = match core.split_once('-') {
        Some((numbers, pre)) => (numbers, pre.to_string()),
        None => (core, String::new()),
    };
    let nums = numbers
        .split('.')
        .map(|part| part.parse::<i64>().unwrap_or(0))
        .collect();
    (nums, pre)
}

/// Semver-ish: compare the three numbers, then a pre-release ranks below the release.
/// 语义化近似比较：先比三个数字，预发布低于正式版。
fn newer(candidate: &str, current: &str) -> bool {
    let (left, left_pre) = parse_version(candidate);
    let (right, right_pre) = parse_version(current);
    for index in 0..3 {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    left_pre.is_empty() && !right_pre.is_empty()
}

fn fetch_json(url: &str) -> Result<Value, String> {
    let response = agent(&crate::net::host_of(url))
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| error.to_string())?;
    response.into_json::<Value>().map_err(|error| error.to_string())
}

fn fetch_bridgetap_feed() -> Result<Value, String> {
    let response = crate::net::direct_agent(
        Duration::from_secs(15),
        Duration::from_secs(30),
        crate::media::DOMESTIC_USER_AGENT,
    )
    .get(BRIDGETAP_LATEST)
    .set("Accept", "application/json")
    .call()
    .map_err(|error| error.to_string())?;
    let content_type = response
        .header("Content-Type")
        .unwrap_or("")
        .to_ascii_lowercase();
    if content_type.contains("text/html") {
        return Err("bridgetap.bond update feed requires verification".into());
    }
    response.into_json::<Value>().map_err(|error| error.to_string())
}

/// Build the update object out of a release payload, or `None` when this build is already current.
/// The build an update should download.
///
/// <p>Portable first, bare launcher second. A portable exe carries its own payload — the app, the
/// loader DLL, the bundled plugins — so it runs from any folder, including the update folder where
/// it lands. A bare launcher does not: it needs `WebView2Loader.dll` beside it, and a release that
/// ships only that file used to be the only thing this function would accept. Since the project
/// publishes portable packages, that is now the preferred shape, and the bare form stays supported
/// for older tags.
///
/// 一次更新该下载哪个构建。
///
/// <p>便携版优先，裸启动器其次。便携版自带载荷——应用、loader DLL、随包插件——放在任何目录都能跑，
/// 包括它落地的那个更新目录。裸启动器不行：它需要旁边有 `WebView2Loader.dll`，而过去的发布里只要有
/// 这一个文件，这个函数就只认它。项目现在发的是便携包，所以那成了首选形态，裸启动器留给旧 tag。
fn pick_asset(assets: &[Value]) -> Option<Value> {
    let named = |test: fn(&str) -> bool| {
        assets
            .iter()
            .find(|asset| {
                asset["name"]
                    .as_str()
                    .map(test)
                    .unwrap_or(false)
            })
            .cloned()
    };
    named(is_portable_name).or_else(|| named(is_launcher_name))
}

/// Whether an asset *name* says "portable".
///
/// <p>Only a preference when picking between several assets. Since portable packages now ship under
/// the `Xelun-Launcher-x.y.z.exe` name, this is mostly inert — but it keeps a release that does
/// spell it out (`Xelun_1.5.19_portable.exe`) from being ignored, and the `.exe.sha256` beside
/// either shape still fails the suffix test so the checksum is never downloaded as the build.
///
/// 资产**名字**是不是在说"便携包"。
///
/// <p>只在多个资产之间挑选时作为一个偏好。便携包现在沿用 `Xelun-Launcher-x.y.z.exe` 这个名字，
/// 所以这条基本用不上——但它能让一个真的写了 `Xelun_1.5.19_portable.exe` 的发布不被忽略，而两种
/// 形状旁边的 `.exe.sha256` 都过不了结尾判定，校验和不会被当成构建下载。
fn is_portable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("portable") && lower.ends_with(".exe")
}

/// The bare launcher, for tags published before portable packages became the norm.
/// 裸启动器，给便携包成为惯例之前发布的那些 tag。
fn is_launcher_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("launcher") && lower.ends_with(".exe")
}

/// 从一个 release 载荷里构造更新对象；已经是最新时返回 `None`。
fn update_from_release(release: &Value, current: &str) -> Result<Option<Value>, String> {
    let tag = release["tag_name"].as_str().unwrap_or("");
    if tag.is_empty() {
        return Err("release has no tag".into());
    }
    let version = tag.trim_start_matches('v').to_string();
    if !newer(&version, current) {
        return Ok(None);
    }
    let assets = release["assets"].as_array().cloned().unwrap_or_default();
    let exe = pick_asset(&assets).ok_or_else(|| "release has no launcher exe".to_string())?;
    let sha_asset = assets.iter().find(|asset| {
        asset["name"]
            .as_str()
            .map(|name| name.ends_with(".sha256"))
            .unwrap_or(false)
    });
    let digest = exe["digest"]
        .as_str()
        .and_then(|value| value.strip_prefix("sha256:"))
        .and_then(parse_sha256)
        .or_else(|| release["sha256"].as_str().and_then(parse_sha256));
    Ok(Some(json!({
        "version": version,
        "tag": tag,
        "notes": release["body"].as_str().unwrap_or(""),
        "asset": {
            "name": exe["name"],
            "url": exe["browser_download_url"],
            "size": exe["size"].as_u64().unwrap_or(0)
        },
        "shaUrl": sha_asset.map(|asset| asset["browser_download_url"].clone()).unwrap_or(Value::Null),
        "sha": digest
    })))
}

fn check_github(via_mirror: bool, current: &str) -> Result<Option<Value>, String> {
    if !via_mirror {
        return fetch_json(API_LATEST)
            .and_then(|release| update_from_release(&release, current));
    }
    let mut last = String::new();
    for route in MIRRORS
        .iter()
        .filter(|route| route.kind == MirrorKind::GithubProxy)
    {
        let Some(url) = route.resolve(API_LATEST) else {
            continue;
        };
        match fetch_json(&url).and_then(|release| update_from_release(&release, current)) {
            Ok(update) => return Ok(update),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn check_bridgetap(current: &str) -> Result<Option<Value>, String> {
    fetch_bridgetap_feed().and_then(|release| update_from_release(&release, current))
}

#[cfg(test)]
fn combine_update_checks(
    github: Result<Option<Value>, String>,
    bridgetap: Result<Option<Value>, String>,
) -> Value {
    if let (Err(github), Err(bridgetap)) = (&github, &bridgetap) {
        return json!({
            "ok": false,
            "error": format!("GitHub: {github}; bridgetap.bond: {bridgetap}"),
            "via": "parallel"
        });
    }
    let mut best: Option<Value> = None;
    for candidate in [github.ok().flatten(), bridgetap.ok().flatten()]
        .into_iter()
        .flatten()
    {
        let newer_candidate = best
            .as_ref()
            .and_then(|current| current["version"].as_str())
            .map(|current| {
                newer(candidate["version"].as_str().unwrap_or(""), current)
            })
            .unwrap_or(true);
        if newer_candidate {
            best = Some(candidate);
        }
    }
    json!({ "ok": true, "update": best, "via": "parallel" })
}

/// Fetch GitHub Release and bridgetap.bond's static update feed concurrently and keep the newest
/// valid result. A failure on either side never blocks the other.
pub fn check(via_mirror: bool, current: &str) -> Value {
    use std::sync::mpsc;

    let (sender, receiver) = mpsc::channel();
    let github_current = current.to_string();
    let github_sender = sender.clone();
    std::thread::spawn(move || {
        let _ = github_sender.send(("GitHub", check_github(via_mirror, &github_current)));
    });
    let bridgetap_current = current.to_string();
    let bridgetap_sender = sender.clone();
    std::thread::spawn(move || {
        let _ = bridgetap_sender.send((
            "bridgetap.bond",
            check_bridgetap(&bridgetap_current),
        ));
    });
    drop(sender);

    let mut errors = Vec::new();
    let mut up_to_date = false;
    let mut wait = Duration::from_secs(40);
    loop {
        match receiver.recv_timeout(wait) {
            Ok((_, Ok(Some(update)))) => {
                return json!({ "ok": true, "update": update, "via": "parallel" });
            }
            Ok((_, Ok(None))) => {
                up_to_date = true;
                // One current feed is enough to answer "up to date"; give the other route a short
                // grace period in case it knows about a release published moments earlier.
                wait = Duration::from_secs(3);
            }
            Ok((source, Err(error))) => {
                errors.push(format!("{source}: {error}"));
                if errors.len() == 2 && !up_to_date {
                    return json!({
                        "ok": false,
                        "error": errors.join("; "),
                        "via": "parallel"
                    });
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if up_to_date {
        return json!({ "ok": true, "update": Value::Null, "via": "parallel" });
    }
    json!({
        "ok": false,
        "error": if errors.is_empty() {
            "both update feeds timed out".to_string()
        } else {
            errors.join("; ")
        },
        "via": "parallel"
    })
}

fn probe_speed(
    elapsed: f64,
    latency: f64,
    measured_elapsed: Option<f64>,
    measured: u64,
    received: u64,
) -> f64 {
    if measured > 0 {
        return measured as f64 / measured_elapsed.unwrap_or(0.001).max(0.001);
    }
    if received > 0 {
        return received as f64 / (elapsed - latency).max(0.001);
    }
    0.0
}

fn probe_sort_key(item: &Value) -> (u8, u8, i64, i64) {
    let pinned = if item["id"] == "bridgetap-cn" { 0 } else { 1 };
    (
        pinned,
        if item["ok"].as_bool() == Some(true) { 0 } else { 1 },
        -(item["speed"].as_f64().unwrap_or(0.0) as i64),
        item["latency"].as_u64().unwrap_or(u64::MAX) as i64,
    )
}

fn sort_probe_results(results: &mut [Value]) {
    results.sort_by(|left, right| probe_sort_key(left).cmp(&probe_sort_key(right)));
}

/// Probe every route against the real asset and report one result per route.
/// 对真实资产逐条测速，每条约一份结果。
pub fn probe(asset_url: &str, current: &str, on_result: &dyn Fn(Value)) -> Value {
    let mut results = Vec::new();
    for route in MIRRORS.iter().copied() {
        let started = Instant::now();
        let mut received: u64 = 0;
        let mut measured: u64 = 0;
        let mut first_byte_seconds: Option<f64> = None;
        let mut measurement_started: Option<Instant> = None;
        let ok = match route.resolve(asset_url) {
            Some(url) => {
                match probe_agent(route)
                    .get(&url)
                    .call()
                {
                    Ok(response) => {
                        let content_type = response
                            .header("Content-Type")
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if content_type.contains("text/html") {
                            // A direct route may serve Alibaba Cloud's challenge page. Keep it
                            // selectable so the actual download can open the verification modal.
                            route.kind == MirrorKind::DirectAssets
                        } else {
                            let mut buffer = [0u8; 32 * 1024];
                            let mut stream = response.into_reader();
                            // Match the real updater request: do not send Range. bridgetap.bond's
                            // full-object path is substantially faster than partial ranges. We stop
                            // the reader after the bounded sample instead of waiting for all 8 MB.
                            while received < PROBE_SAMPLE_BYTES
                                && started.elapsed() < PROBE_MAX_DURATION
                            {
                                match stream.read(&mut buffer) {
                                    Ok(0) | Err(_) => break,
                                    Ok(read) => {
                                        let now = Instant::now();
                                        let was_warm = received >= PROBE_WARMUP_BYTES;
                                        received += read as u64;
                                        if first_byte_seconds.is_none() {
                                            first_byte_seconds =
                                                Some(started.elapsed().as_secs_f64());
                                        }
                                        if was_warm {
                                            if measurement_started.is_none() {
                                                measurement_started = Some(now);
                                            }
                                            measured += read as u64;
                                        } else if received >= PROBE_WARMUP_BYTES {
                                            measurement_started = Some(now);
                                            measured = 0;
                                        }
                                    }
                                }
                            }
                            received > 0
                        }
                    }
                    Err(ureq::Error::Status(status, response))
                        if route.kind == MirrorKind::DirectAssets
                            && matches!(status, 403 | 429 | 503)
                            && response
                                .header("Content-Type")
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains("text/html") =>
                    {
                        // Alibaba Cloud can challenge the probe itself. Keep the route selectable so
                        // the real download can open the verification page and retry with cookies.
                        true
                    }
                    Err(_) => false,
                }
            }
            None => false,
        };
        let elapsed = started.elapsed().as_secs_f64().max(0.001);
        let latency = first_byte_seconds.unwrap_or(elapsed);
        let measured_elapsed = measurement_started.map(|instant| instant.elapsed().as_secs_f64());
        let speed = probe_speed(elapsed, latency, measured_elapsed, measured, received);
        let result = json!({
            "id": route.id,
            "name": route.name,
            "host": route.host,
            "ok": ok,
            "code": if ok { 200 } else { 0 },
            "latency": (latency * 1000.0).round(),
            "speed": speed.round(),
            "received": received
        });
        on_result(result.clone());
        results.push(result);
    }
    // The UI inserts the direct GitHub row first, so pinning bridgetap-cn first here makes the
    // Mainland China route permanently second. Remaining routes keep the existing quality ranking.
    sort_probe_results(&mut results);
    let _ = current;
    json!({ "ok": true, "results": results })
}

fn update_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("Xelun").join("update")
}

fn parse_sha256(text: &str) -> Option<String> {
    let digest = text
        .split_whitespace()
        .next()?
        .trim()
        .to_ascii_lowercase();
    (digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(digest)
}

fn checksum_candidates(upstream: &str, selected: Option<MirrorRoute>) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(route) = selected {
        if let Some(url) = route.resolve(upstream) {
            candidates.push(url);
        }
    }
    if !candidates.iter().any(|url| url == upstream) {
        candidates.push(upstream.to_string());
    }
    candidates
}

fn verification_value(headers: &[(String, String)]) -> Value {
    let cookies = headers
        .iter()
        .filter(|(name, _)| name == "set-cookie")
        .filter_map(|(_, value)| value.split(';').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    json!({
        "ok": false,
        "code": "verification-required",
        "error": "The Mainland China update source requires human verification.",
        "verificationUrl": DOMESTIC_SITE,
        "verificationCookies": cookies,
        "canRetry": true
    })
}

fn resource_requires_verification(
    status: u16,
    content_type: &str,
    headers: &[(String, String)],
    body: &str,
) -> bool {
    let content_type = content_type.to_ascii_lowercase();
    let html_challenge = (200..300).contains(&status) && content_type.contains("text/html");
    html_challenge
        || crate::media::is_captcha_response(status, &content_type, headers, body)
}

fn request_resource(
    url: &str,
    selected: Option<MirrorRoute>,
    cookie: &str,
) -> Result<ureq::Response, Value> {
    request_resource_inner(url, selected, cookie, None)
}

fn request_resource_range(
    url: &str,
    selected: Option<MirrorRoute>,
    cookie: &str,
    start: u64,
    end: u64,
) -> Result<ureq::Response, Value> {
    request_resource_inner(url, selected, cookie, Some((start, end)))
}

fn request_resource_inner(
    url: &str,
    selected: Option<MirrorRoute>,
    cookie: &str,
    range: Option<(u64, u64)>,
) -> Result<ureq::Response, Value> {
    let host = crate::net::host_of(url);
    let http = selected.map(route_agent).unwrap_or_else(|| agent(&host));
    let mut request = http.get(url);
    if selected.is_some_and(|route| route.kind == MirrorKind::DirectAssets)
        && !cookie.trim().is_empty()
    {
        request = request.set("Cookie", cookie);
    }
    if let Some((start, end)) = range {
        request = request
            .set("Range", &format!("bytes={start}-{end}"))
            .set("Accept-Encoding", "identity");
    }
    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(error) => return Err(json!({ "ok": false, "error": error.to_string() })),
    };
    let status = response.status();
    let content_type = response
        .header("Content-Type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let direct = selected.is_some_and(|route| route.kind == MirrorKind::DirectAssets);
    if direct
        && (content_type.contains("text/html")
            || matches!(status, 403 | 429 | 503))
    {
        let headers = crate::media::response_headers(&response);
        let body = crate::media::read_response_body(response);
        if resource_requires_verification(status, &content_type, &headers, &body) {
            return Err(verification_value(&headers));
        }
        return Err(json!({
            "ok": false,
            "code": "http",
            "error": format!("HTTP {status}")
        }));
    }
    if status >= 400 {
        return Err(json!({
            "ok": false,
            "code": "http",
            "error": format!("HTTP {status}")
        }));
    }
    Ok(response)
}

fn fetch_checksum(
    update: &Value,
    selected: Option<MirrorRoute>,
    cookie: &str,
) -> Result<Option<String>, Value> {
    let Some(upstream) = update["shaUrl"].as_str() else {
        return Ok(None);
    };
    for (index, url) in checksum_candidates(upstream, selected).into_iter().enumerate() {
        let route = if index == 0 { selected } else { None };
        match request_resource(&url, route, cookie) {
            Ok(response) => {
                if let Some(digest) = response
                    .into_string()
                    .ok()
                    .as_deref()
                    .and_then(parse_sha256)
                {
                    return Ok(Some(digest));
                }
            }
            Err(error) if error["code"] == "verification-required" => {
                return Err(error);
            }
            Err(_) => {}
        }
    }
    Ok(None)
}

fn record_worker_error(
    slot: &Mutex<Option<Value>>,
    cancel: &AtomicBool,
    error: Value,
) {
    if let Ok(mut pending) = slot.lock() {
        if pending.is_none() {
            *pending = Some(error);
        }
    }
    cancel.store(true, Ordering::SeqCst);
}

fn segmented_download(
    url: &str,
    route: MirrorRoute,
    cookie: &str,
    total: u64,
    on_progress: &dyn Fn(u64, u64),
) -> Result<Vec<u8>, Value> {
    let workers = ((total.div_ceil(256 * 1024)) as usize)
        .clamp(1, SEGMENTED_THREADS);
    let segment_size = total.div_ceil(workers as u64);
    let shared_error = Arc::new(Mutex::new(None::<Value>));
    let cancel = Arc::new(AtomicBool::new(false));
    let completed = Arc::new(AtomicU64::new(0));

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for index in 0..workers {
            let start = index as u64 * segment_size;
            if start >= total {
                break;
            }
            let end = (start + segment_size).min(total) - 1;
            let url = url.to_string();
            let cookie = cookie.to_string();
            let shared_error = shared_error.clone();
            let cancel = cancel.clone();
            let completed = completed.clone();
            handles.push(scope.spawn(move || -> Result<(usize, Vec<u8>), ()> {
                if cancel.load(Ordering::SeqCst) {
                    return Err(());
                }
                let response =
                    match request_resource_range(&url, Some(route), &cookie, start, end) {
                        Ok(response) => response,
                        Err(error) => {
                            record_worker_error(&shared_error, &cancel, error);
                            return Err(());
                        }
                    };
                if response.status() != 206 {
                    record_worker_error(
                        &shared_error,
                        &cancel,
                        json!({
                            "ok": false,
                            "code": "range-unsupported",
                            "error": format!("expected HTTP 206, got HTTP {}", response.status())
                        }),
                    );
                    return Err(());
                }
                let expected = (end - start + 1) as usize;
                let mut bytes = Vec::with_capacity(expected);
                let mut reader = response.into_reader();
                let mut buffer = [0u8; 64 * 1024];
                while bytes.len() < expected {
                    if cancel.load(Ordering::SeqCst) {
                        return Err(());
                    }
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            let take = read.min(expected - bytes.len());
                            bytes.extend_from_slice(&buffer[..take]);
                            completed.fetch_add(take as u64, Ordering::Relaxed);
                        }
                        Err(error) => {
                            record_worker_error(
                                &shared_error,
                                &cancel,
                                json!({ "ok": false, "error": error.to_string() }),
                            );
                            return Err(());
                        }
                    }
                }
                if bytes.len() != expected {
                    record_worker_error(
                        &shared_error,
                        &cancel,
                        json!({
                            "ok": false,
                            "error": "segmented download ended early",
                            "received": bytes.len(),
                            "expected": expected
                        }),
                    );
                    return Err(());
                }
                Ok((index, bytes))
            }));
        }

        while handles.iter().any(|handle| !handle.is_finished()) {
            on_progress(completed.load(Ordering::Relaxed).min(total), total);
            std::thread::sleep(Duration::from_millis(50));
        }

        let mut chunks = (0..workers)
            .map(|_| None)
            .collect::<Vec<Option<Vec<u8>>>>();
        for handle in handles {
            match handle.join() {
                Ok(Ok((index, bytes))) => chunks[index] = Some(bytes),
                Ok(Err(())) | Err(_) => {}
            }
        }
        if let Some(error) = shared_error.lock().ok().and_then(|pending| pending.clone()) {
            return Err(error);
        }

        let mut all = Vec::with_capacity(total as usize);
        for chunk in chunks {
            let Some(chunk) = chunk else {
                return Err(json!({
                    "ok": false,
                    "error": "segmented download left a missing chunk"
                }));
            };
            all.extend_from_slice(&chunk);
        }
        if all.len() as u64 != total {
            return Err(json!({
                "ok": false,
                "error": "segmented download size mismatch",
                "received": all.len(),
                "expected": total
            }));
        }
        on_progress(total, total);
        Ok(all)
    })
}

fn streaming_download(
    url: &str,
    selected: Option<MirrorRoute>,
    cookie: &str,
    partial: &std::path::Path,
    total: u64,
    on_progress: &dyn Fn(u64, u64),
) -> Result<String, Value> {
    let response = request_resource(url, selected, cookie)?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut stream = response.into_reader();
    let mut handle = std::fs::File::create(partial)
        .map_err(|error| json!({ "ok": false, "error": error.to_string() }))?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if handle.write_all(&buffer[..read]).is_err() {
                    return Err(json!({ "ok": false, "error": "cannot write the update file" }));
                }
                hasher.update(&buffer[..read]);
                received += read as u64;
                on_progress(received, total);
            }
            Err(error) => {
                let _ = std::fs::remove_file(partial);
                return Err(json!({ "ok": false, "error": error.to_string() }));
            }
        }
    }
    drop(handle);
    if total > 0 && received != total {
        let _ = std::fs::remove_file(partial);
        return Err(json!({
            "ok": false,
            "error": "download ended early",
            "received": received,
            "total": total
        }));
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Download the asset, streaming progress, and verify it when a checksum is available.
/// 下载资产、推送进度，并在能拿到校验和时验证。
pub fn download(
    update: &Value,
    mirror: Option<&str>,
    cookie: &str,
    on_progress: &dyn Fn(u64, u64),
) -> Value {
    let url = update["asset"]["url"].as_str().unwrap_or("");
    let name = update["asset"]["name"].as_str().unwrap_or("Xelun-Launcher.exe");
    let total = update["asset"]["size"].as_u64().unwrap_or(0);
    if url.is_empty() {
        return json!({ "ok": false, "error": "update has no asset url" });
    }
    let selected = mirror.and_then(|id| MIRRORS.iter().copied().find(|route| route.id == id));
    let target = selected
        .and_then(|route| route.resolve(url))
        .unwrap_or_else(|| url.to_string());

    // Fetch and validate the checksum first. Besides avoiding a large wasted download on a bad
    // release, this lets Alibaba Cloud's challenge surface before any partial launcher file exists.
    // 先获取并校验 SHA-256。除了避免下载完大文件才发现版本异常外，也会在创建任何更新临时文件前
    // 识别阿里云人机挑战。
    let declared_checksum =
        update["sha"].as_str().is_some() || update["shaUrl"].as_str().is_some();
    let expected = match update["sha"].as_str().and_then(parse_sha256) {
        Some(digest) => Some(digest),
        None => match fetch_checksum(update, selected, cookie) {
            Ok(digest) => digest,
            Err(error) => return error,
        },
    };
    if declared_checksum && expected.is_none() {
        return json!({
            "ok": false,
            "code": "noChecksum",
            "error": "could not download the declared checksum"
        });
    }

    let dir = update_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(name);
    let partial = file.with_extension("part");

    let segmented_route = selected.filter(|route| {
        route.kind == MirrorKind::DirectAssets
            && total >= SEGMENTED_MIN_BYTES
            && total <= SEGMENTED_MAX_BYTES
    });
    let actual = if let Some(route) = segmented_route {
        match segmented_download(&target, route, cookie, total, on_progress) {
            Ok(bytes) => {
                if let Err(error) = std::fs::write(&partial, &bytes) {
                    return json!({ "ok": false, "error": error.to_string() });
                }
                hex::encode(Sha256::digest(&bytes))
            }
            Err(error) if error["code"] == "range-unsupported" => {
                match streaming_download(&target, selected, cookie, &partial, total, on_progress) {
                    Ok(digest) => digest,
                    Err(error) => return error,
                }
            }
            Err(error) => return error,
        }
    } else {
        match streaming_download(&target, selected, cookie, &partial, total, on_progress) {
            Ok(digest) => digest,
            Err(error) => return error,
        }
    };
    if let Some(expected) = expected {
        if !expected.is_empty() && expected != actual {
            let _ = std::fs::remove_file(&partial);
            return json!({
                "ok": false,
                "code": "checksumMismatch",
                "error": "checksum mismatch",
                "expected": expected,
                "actual": actual
            });
        }
    }
    if let Err(error) = std::fs::rename(&partial, &file) {
        return json!({ "ok": false, "error": error.to_string() });
    }
    json!({ "ok": true, "file": file.to_string_lossy(), "sha": actual })
}

/// Whether a file is a portable shell, judged by the payload footer and **not** by its name.
///
/// <p>The name cannot answer this any more: portable packages keep the `Xelun-Launcher-x.y.z.exe`
/// shape, the same as the bare launcher they replaced, so a name test would either miss every real
/// portable or claim a bare exe is one. The footer can: a portable ends with `BTPORT\x01\x00` plus
/// the payload's offset and length. Reading 32 bytes is cheaper and truer than trusting a filename.
///
/// 这个文件是不是便携壳，看尾注而不是看名字。
///
/// <p>名字已经回答不了这个问题：便携包沿用 `Xelun-Launcher-x.y.z.exe` 的形状，和它取代的裸启动器
/// 一模一样，按名字判断要么漏掉每一个真的便携包，要么把一个裸 exe 说成便携包。尾注能回答：便携包以
/// `BTPORT\x01\x00` 加载荷偏移与长度结尾。读 32 个字节比信任文件名更省也更准。
fn is_portable_file(path: &std::path::Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    const FOOTER: u64 = 32;
    const MAGIC: &[u8; 8] = b"BTPORT\x01\x00";
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(size) = file.metadata().map(|meta| meta.len()) else {
        return false;
    };
    if size < FOOTER || file.seek(SeekFrom::End(-(FOOTER as i64))).is_err() {
        return false;
    }
    let mut footer = [0u8; FOOTER as usize];
    if file.read_exact(&mut footer).is_err() {
        return false;
    }
    &footer[..8] == MAGIC
}

/// Start the downloaded build in place of this one, and let the caller hand over.
///
/// <p>What "install" means here is a hand-over, not a file swap: the downloaded file *is* the new
/// launcher, so starting it is the update. The caller releases the single-instance mutex first (the
/// new build checks it within milliseconds) and exits after. `WebView2Loader.dll` is copied beside
/// the download when the running build has one, because a launcher cannot load it from a folder it
/// does not live in.
///
/// <p>Two launch paths, because the two releases this can meet want different things. A launcher
/// built as `asInvoker` (what this build is) starts with a plain spawn. One built as
/// `requireAdministrator` (the published 1.1.0) cannot: `CreateProcess` answers `ERROR_ELEVATION_REQUIRED`
/// and the update would stop with a number. That case is handed to the shell's `runas` verb, which
/// raises the consent dialog; a refusal is reported as an error, and nothing is left half-installed.
///
/// 把下载好的构建就地拉起来，交给调用方完成交接。
///
/// <p>这里的"安装"是一次交接，不是文件替换：下载下来的就是新启动器，把它启动起来就是更新。调用方先
/// 放掉单实例互斥体（新构建几毫秒内就会去查它），然后退出。当前构建带 `WebView2Loader.dll` 时，会把它
/// 复制到下载文件旁边——启动器没法从一个自己不在的目录里加载它。
///
/// <p>两条启动路径，因为可能遇到的两种发布要的东西不同。按 `asInvoker` 构建的启动器（也就是本构建）
/// 直接拉起即可；按 `requireAdministrator` 构建的（已发布的 1.1.0）不行：`CreateProcess` 会回
/// `ERROR_ELEVATION_REQUIRED`，更新就停在一个数字上。那种情况交给 shell 的 `runas` 动词，它负责弹出
/// 同意框；拒绝就会得到一个错误，而不会留下一个装了一半的东西。
///
/// <p>两条启动路径，因为可能遇到的两种发布要的东西不同。按 `asInvoker` 构建的启动器（也就是本构建）
/// 直接拉起即可；按 `requireAdministrator` 构建的（已发布的 1.1.0）不行：`CreateProcess` 会回
/// `ERROR_ELEVATION_REQUIRED`，更新就停在一个数字上。那种情况交给 shell 的 `runas` 动词，它负责弹出
/// 同意框；拒绝就会得到一个错误，而不会留下一个装了一半的东西。
pub fn apply(file: &str) -> Value {
    let path = std::path::Path::new(file);
    if !path.exists() {
        return json!({ "ok": false, "error": "the update file is gone" });
    }

    // A launcher exe cannot run outside its own folder: it loads `WebView2Loader.dll` from beside
    // itself, and the update folder has only the downloaded file. Without this the new build dies on
    // a hard-error dialog — "由于找不到 WebView2Loader.dll" — before any window exists, which is
    // exactly what the first run of this channel produced. The loader is the same file the running
    // build is using, so copying it across is the whole fix.
    // 启动器 exe 离了自己的目录跑不起来：它从自己旁边加载 `WebView2Loader.dll`，而更新目录里只有下载
    // 下来的那一个文件。少了这一步，新构建会在任何窗口出现之前死在一个硬错误弹窗上——"由于找不到
    // WebView2Loader.dll"——这正是这条通道第一次跑出来的结果。这个 loader 就是当前构建正在用的那个
    // 文件，复制过去就是全部修复。
    if let (Ok(current), Some(target_dir)) = (std::env::current_exe(), path.parent()) {
        if let Some(source_dir) = current.parent() {
            let source = source_dir.join("WebView2Loader.dll");
            let target = target_dir.join("WebView2Loader.dll");
            if source.exists() && !target.exists() {
                let _ = std::fs::copy(&source, &target);
            }
        }
    }

    // A portable update also replaces the file the user double-clicks.
    //
    // <p>That file is not the running image — the shell unpacks to `app\<version>` and exits, so the
    // portable itself is unlocked by the time an update is applied. Copying the new build over it is
    // what stops the update from being undone on the next double-click: without this, the desktop
    // exe stays at the old version and offers the same update again every launch.
    //
    // <p>Only for portable assets. The other shape a release can carry is a bare launcher, and
    // writing that over somebody's portable would replace a working package with half of one.
    //
    // 便携包的更新也会替换用户双击的那个文件。
    //
    // <p>那个文件不是正在运行的映像——外壳解包到 `app\<版本>` 之后自己就退出了，所以应用更新时便携包
    // 本身没有被锁。把新构建覆盖上去，才是"这次更新不会在下次双击时被撤销"的原因：少了这一步，桌面上
    // 那个 exe 永远停在旧版本，每次启动都再提示一次同样的更新。
    //
    // <p>只针对便携版资产。发布里可能带的另一种形态是裸启动器，把它写到别人的便携包上，等于用一个
    // 残件替换一个能用的整包。
    let portable_asset = is_portable_file(path);
    if portable_asset {
        if let Ok(origin) = std::env::var("XELUN_PORTABLE_PATH") {
            let origin = std::path::Path::new(&origin);
            if origin.exists() && origin != path {
                let _ = std::fs::copy(path, origin);
            }
        }
    }

    use std::os::windows::process::CommandExt;
    match std::process::Command::new(file).creation_flags(0x0000_0008).spawn() {
        Ok(_) => json!({ "ok": true }),
        // 740 = ERROR_ELEVATION_REQUIRED. The file's own manifest is asking for administrator.
        // 740 = ERROR_ELEVATION_REQUIRED：文件自己的清单在要管理员。
        Err(error) if requires_elevation(&error) => {
            if crate::winutil::run_elevated(path) {
                json!({ "ok": true, "elevated": true })
            } else {
                json!({ "ok": false, "error": "elevation was refused" })
            }
        }
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

/// `ERROR_ELEVATION_REQUIRED` — the one error that means "this file would start, if it were allowed
/// to". Kept as a function so the rule can be checked without an actual administrator-only binary.
/// `ERROR_ELEVATION_REQUIRED`——唯一一个意思是"这个文件本来能起来，只是没被允许"的错误。写成函数是
/// 为了不用真的准备一个只许管理员运行的程序就能验证这条规则。
fn requires_elevation(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(740)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridgetap_mirror_maps_release_assets_and_checksums_to_the_same_version_path() {
        let route = MIRRORS
            .iter()
            .copied()
            .find(|route| route.id == "bridgetap-cn")
            .unwrap();
        assert_eq!(route.kind, MirrorKind::DirectAssets);
        assert_eq!(route.name, "中国大陆线路");
        assert_eq!(route.host, "bridgetap.bond");
        assert_eq!(
            route.resolve(
                "https://github.com/GuangDongPerson/bridgetap-launcher/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe"
            ),
            Some(
                "https://bridgetap.bond/xelun/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe"
                    .into()
            )
        );
        assert_eq!(
            route.resolve(
                "https://github.com/GuangDongPerson/bridgetap-launcher/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe.sha256"
            ),
            Some(
                "https://bridgetap.bond/xelun/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe.sha256"
                    .into()
            )
        );
        assert!(route
            .resolve("https://github.com/example/not-a-release/archive.zip")
            .is_none());
        assert!(route
            .resolve("https://github.com/o/r/releases/download/v1/../secret")
            .is_none());
    }

    #[test]
    fn bridgetap_downloads_the_checksum_before_falling_back_to_github() {
        let route = MIRRORS
            .iter()
            .copied()
            .find(|route| route.id == "bridgetap-cn")
            .unwrap();
        let upstream =
            "https://github.com/GuangDongPerson/bridgetap-launcher/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe.sha256";
        assert_eq!(
            checksum_candidates(upstream, Some(route)),
            vec![
                "https://bridgetap.bond/xelun/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe.sha256"
                    .to_string(),
                upstream.to_string()
            ]
        );
    }

    #[test]
    #[ignore = "network: checks the latest GitHub release with an old diagnostic version and downloads through bridgetap.bond"]
    fn live_update_check_ignores_version_and_downloads_via_bridgetap() {
        let checked = {
            let direct = check(false, "0.0.0");
            if direct["ok"] == true {
                direct
            } else {
                check(true, "0.0.0")
            }
        };
        assert_eq!(checked["ok"], true, "update check failed: {checked}");
        let update = checked["update"].clone();
        assert!(!update["version"].as_str().unwrap_or("").is_empty());
        let probe_started = Instant::now();
        let probe_results = probe(
            update["asset"]["url"].as_str().unwrap_or(""),
            "",
            &|_| {},
        );
        let probe_elapsed = probe_started.elapsed().as_secs_f64();
        eprintln!(
            "LIVE_PROBE_MS={} LIVE_PROBE={}",
            (probe_elapsed * 1000.0).round(),
            serde_json::to_string(&probe_results).unwrap()
        );
        let china = probe_results["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|result| result["id"] == "bridgetap-cn")
            .unwrap();
        assert_eq!(china["ok"], true, "Mainland China probe failed: {china}");
        assert!(china["received"].as_u64().unwrap_or(0) > 0);
        assert!(china["speed"].as_f64().unwrap_or(0.0) > 0.0);

        let root = std::env::temp_dir().join(format!("xelun-live-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let previous = std::env::var_os("LOCALAPPDATA");
        std::env::set_var("LOCALAPPDATA", &root);
        let download_started = Instant::now();
        let result = download(&update, Some("bridgetap-cn"), "", &|_, _| {});
        let download_elapsed = download_started.elapsed().as_secs_f64();
        match previous {
            Some(value) => std::env::set_var("LOCALAPPDATA", value),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
        assert_eq!(result["ok"], true, "download failed: {result}");
        eprintln!(
            "LIVE_DOWNLOAD_MS={} LIVE_DOWNLOAD_SHA={}",
            (download_elapsed * 1000.0).round(),
            result["sha"].as_str().unwrap_or("")
        );
        let file = PathBuf::from(result["file"].as_str().unwrap());
        assert!(file.is_file());
        assert!(is_portable_file(&file));
        assert_eq!(
            result["sha"],
            json!(hex::encode(Sha256::digest(std::fs::read(&file).unwrap())))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_github_proxies_are_used_for_mirrored_api_checks() {
        let ids: Vec<&str> = MIRRORS
            .iter()
            .filter(|route| route.kind == MirrorKind::GithubProxy)
            .map(|route| route.id)
            .collect();
        assert_eq!(ids, vec!["gh-proxy-org", "chenc", "keleyaa"]);
        assert!(routes()
            .as_array()
            .unwrap()
            .iter()
            .any(|route| route["id"] == "bridgetap-cn"));
    }

    #[test]
    fn checksum_text_must_be_a_full_sha256_digest() {
        let digest = "48fe5a5cb9422618a939bc446922de33b02ba26fa4a99b4bb8f253b5912dc33c";
        assert_eq!(
            parse_sha256(&format!("{digest} *Xelun-Launcher-2.1.6.exe\n")),
            Some(digest.into())
        );
        assert_eq!(parse_sha256("not-a-digest"), None);
        assert_eq!(parse_sha256(&digest[..63]), None);
    }

    #[test]
    fn speed_excludes_connection_handshake_and_uses_the_transfer_sample() {
        assert_eq!(
            probe_speed(
                5.125,
                5.0,
                Some(0.125),
                1_000_000,
                1_064_000
            ),
            8_000_000.0
        );
        assert_eq!(probe_speed(2.0, 1.0, None, 0, 500_000), 500_000.0);
        assert_eq!(probe_speed(2.0, 1.0, None, 0, 0), 0.0);
    }

    #[test]
    fn mainland_route_stays_first_in_probe_results_so_ui_shows_it_second() {
        let mut results = vec![
            json!({ "id": "chenc", "ok": true, "speed": 9_000_000.0, "latency": 100 }),
            json!({ "id": "bridgetap-cn", "ok": false, "speed": 0.0, "latency": 9999 }),
            json!({ "id": "gh-proxy-org", "ok": true, "speed": 8_000_000.0, "latency": 200 }),
        ];
        sort_probe_results(&mut results);
        assert_eq!(results[0]["id"], "bridgetap-cn");
        assert_eq!(results[1]["id"], "chenc");
        assert_eq!(results[2]["id"], "gh-proxy-org");
    }

    #[test]
    fn bridgetap_challenge_responses_become_a_retryable_verification_result() {
        let headers = vec![(
            "set-cookie".to_string(),
            "acw_tc=seed; Path=/; HttpOnly".to_string(),
        )];
        assert!(resource_requires_verification(
            200,
            "text/html; charset=utf-8",
            &[],
            "<html><script>acw_sc__v2='challenge'</script></html>"
        ));
        assert!(resource_requires_verification(
            403,
            "text/html; charset=utf-8",
            &[],
            "<html><title>Human verification</title></html>"
        ));
        assert!(!resource_requires_verification(
            403,
            "application/xml",
            &headers,
            "<Error><Code>AccessForbidden</Code></Error>"
        ));
        assert!(!resource_requires_verification(
            200,
            "application/x-msdos-program",
            &headers,
            "MZ"
        ));
        let result = verification_value(&headers);
        assert_eq!(result["code"], "verification-required");
        assert_eq!(result["verificationUrl"], DOMESTIC_SITE);
        assert_eq!(result["verificationCookies"], json!(["acw_tc=seed"]));
    }

    #[test]
    fn elevation_error_is_recognised_by_its_os_code() {
        assert!(requires_elevation(&std::io::Error::from_raw_os_error(740)));
        assert!(!requires_elevation(&std::io::Error::from_raw_os_error(5)));
        assert!(!requires_elevation(&std::io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn the_portable_build_wins_when_a_release_has_both() {
        let assets = vec![
            json!({ "name": "Xelun-Launcher-9.0.0.exe", "size": 1 }),
            json!({ "name": "Xelun-Portable-9.0.0.exe", "size": 2 }),
            json!({ "name": "Xelun-Launcher-9.0.0.exe.sha256", "size": 3 }),
        ];
        let picked = pick_asset(&assets).unwrap();
        assert_eq!(picked["name"], "Xelun-Portable-9.0.0.exe");
    }

    #[test]
    fn release_asset_digest_avoids_a_separate_checksum_download() {
        let digest =
            "48fe5a5cb9422618a939bc446922de33b02ba26fa4a99b4bb8f253b5912dc33c";
        let release = json!({
            "tag_name": "v2.1.7",
            "body": "",
            "assets": [{
                "name": "Xelun-Launcher-2.1.7.exe",
                "size": 123,
                "browser_download_url": "https://github.com/example/launcher/releases/download/v2.1.7/Xelun-Launcher-2.1.7.exe",
                "digest": format!("sha256:{digest}")
            }, {
                "name": "Xelun-Launcher-2.1.7.exe.sha256",
                "browser_download_url": "https://github.com/example/launcher/releases/download/v2.1.7/Xelun-Launcher-2.1.7.exe.sha256"
            }]
        });
        let update = update_from_release(&release, "2.1.6")
            .unwrap()
            .unwrap();
        assert_eq!(update["sha"], digest);
        assert!(update["shaUrl"].as_str().is_some());
    }

    #[test]
    fn bridgetap_feed_can_supply_the_sha256_directly() {
        let digest =
            "48fe5a5cb9422618a939bc446922de33b02ba26fa4a99b4bb8f253b5912dc33c";
        let release = json!({
            "tag_name": "v2.1.6",
            "body": "Mainland feed",
            "sha256": digest,
            "assets": [{
                "name": "Xelun-Launcher-2.1.6.exe",
                "size": 123,
                "browser_download_url": "https://github.com/example/launcher/releases/download/v2.1.6/Xelun-Launcher-2.1.6.exe"
            }]
        });
        let update = update_from_release(&release, "2.1.5")
            .unwrap()
            .unwrap();
        assert_eq!(update["sha"], digest);
    }

    #[test]
    fn parallel_update_check_keeps_the_newest_successful_feed() {
        let github = Ok(Some(json!({ "version": "2.1.6" })));
        let bridgetap = Ok(Some(json!({ "version": "2.1.7" })));
        let result = combine_update_checks(github, bridgetap);
        assert_eq!(result["ok"], true);
        assert_eq!(result["update"]["version"], "2.1.7");
        assert_eq!(result["via"], "parallel");

        let fallback = combine_update_checks(
            Err("GitHub unavailable".into()),
            Ok(Some(json!({ "version": "2.1.7" }))),
        );
        assert_eq!(fallback["ok"], true);
        assert_eq!(fallback["update"]["version"], "2.1.7");

        let current = combine_update_checks(Ok(None), Ok(None));
        assert_eq!(current["ok"], true);
        assert!(current["update"].is_null());
    }

    #[test]
    fn a_bare_launcher_is_still_accepted() {
        // Old tags carry only this shape; refusing it would make every older release look empty.
        // 旧的 tag 只有这一种形态；拒绝它会让所有更早的发布看起来是空的。
        let assets = vec![json!({ "name": "Xelun-Launcher-1.0.0.exe", "size": 1 })];
        assert_eq!(pick_asset(&assets).unwrap()["name"], "Xelun-Launcher-1.0.0.exe");
    }

    #[test]
    fn sha_files_and_other_assets_are_not_mistaken_for_the_build() {
        let assets = vec![
            json!({ "name": "Xelun-Portable-9.0.0.exe.sha256" }),
            json!({ "name": "notes.txt" }),
        ];
        assert!(pick_asset(&assets).is_none());
    }

    #[test]
    fn portability_is_read_from_the_footer_not_the_name() {
        let dir = std::env::temp_dir().join(format!("xelun-upd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // Same name in both cases — that is the point: the name stopped being evidence.
        // 两种情况名字一样——这正是重点：名字已经不是证据了。
        let bare = dir.join("Xelun-Launcher-9.0.0.exe");
        std::fs::write(&bare, b"MZ\x00\x00 this one has no payload").unwrap();
        assert!(!is_portable_file(&bare));

        let portable = dir.join("Xelun-Launcher-9.0.1.exe");
        let mut bytes = b"MZ\x00\x00 payload follows".to_vec();
        bytes.extend_from_slice(b"BTPORT\x01\x00");
        bytes.extend_from_slice(&[0u8; 24]);
        std::fs::write(&portable, &bytes).unwrap();
        assert!(is_portable_file(&portable));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
