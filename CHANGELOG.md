# Xelun Launcher Changelog

All notable changes to the launcher are recorded below. This first part is English-only; the corresponding Chinese text follows in the second part.

## [2.1.8] - 2027-01-01

### Changed

- Updated the bundled built-in plugins: BridgeTap and Chat Commands to 1.3.36 (including the rebuilt BridgeTap HUD library) and BridgeTap Replays to 1.0.51, replacing the 2.1.7 copies.
- Updated the Plugin Development Specification to v2.2.4: dependency examples now use the neutral placeholder `hud-core` instead of `bridgetap`, and the spec now requires a plugin to declare only the prerequisites its code actually uses.

### Fixed

- Fixed OptiFine/MCPatcher custom-sky textures still turning black while the BridgeTap HUD was enabled on Badlion by recording `GL_TEXTURE_BINDING_2D` before the HUD draw and explicitly restoring it in `finally`, on top of the existing attribute-stack and GlStateManager cache restore.

## [2.1.7] - 2026-12-29

### Added

- Added the native Mainland China update source at `https://bridgetap.bond/xelun/`, including its static update feed, direct release-asset and checksum paths, a direct network path that bypasses system proxies, and fallback to GitHub.
- Added concurrent update checks against GitHub Releases and `bridgetap.bond`, checksum-first downloads with SHA-256 fetched by GET, segmented multi-connection downloads for large direct assets, and streaming fallback.
- Added Alibaba Cloud ESA human-verification handling to updater downloads: challenge detection for HTML/403/429/503 responses, an in-app verification page, WebView2/verification cookie merging, retry and cancel handling, and localized verification messages.
- Added shared BridgeTap HUD text methods with an explicit GUI-to-device-pixel scale and a live pixel-font mode query for other plugins.
- Added resource-pack reload detection and a fingerprint fallback so the BridgeTap HUD reloads the active game font instead of keeping the sheet decoded at startup.

### Changed

- Aligned BridgeTap HUD game-font rendering with Minecraft 1.8.9: exact 256-slot `ascii.png` mapping, alpha-only glyph advance measurement, Unicode pages for characters outside the mapping, and native 8 GUI-pixel cells; Replays now uses 8px cells in game-font mode while keeping 9px for system fonts, with line-height-based control centering.
- Updated the plugin deployment contract and Plugin Specification to v2.2.3 for dynamic plugin counts, the shared HUD text/scale-isolation interface, Minecraft 1.8.9 game-font parity and resource-pack reload invalidation.
- Changed updater route presentation and probing: the Mainland China route is pinned second, and mirror speed tests use a 4 MiB sample, 64 KiB warm-up, 3-second limit and first-byte latency.
- Changed built-in plugin seeding and version handling: identical versions are content-compared, test builds replace stale bundled copies while releases preserve store/manual copies, version parsing accepts `v` and `-test-N`, and dependency errors show the actual launcher version.
- Changed the User Agreement and Privacy Policy to version 2.3 and disclosed the `bridgetap.bond` Mainland China update source, modern Microsoft OAuth refresh endpoint, update-download human verification and Cookie handling, and unified BridgeTap configuration path.

### Fixed

- Fixed game-font rendering of special characters (`»`, `°`, `±`, CP437/Greek/math symbols) and Chinese/non-ASCII characters, including refreshing the cached font when resource packs reload.
- Fixed BLC game-font oversized letter spacing and Replays text looking blurred or flattened; the BridgeTap Library screen also remains at 1.00x regardless of HUD scale.
- Fixed Replays panel, keystrokes and timeline disappearing on BLC while the BridgeTap HUD was active by restoring the real window viewport and keeping the main framebuffer bound after `updateDisplay` hooks.
- Fixed `showBridgeVelocity` (`tick -1`) coordinate pairs repeating the current tick and using the Z coordinate on axis X; missing samples now show `n/a`.
- Fixed HUD frame-rate loss and game-font HUD disappearance by caching prepared lines, measurements, formatted entries, glyph atlases and per-line display lists, adding an FBO panel texture cache, and removing per-frame GL queries and allocations.
- Fixed remaining Island Overlay frame-rate loss by caching each translucent block in its own display list, removing the per-frame GL buffer query, full attribute-stack push and per-frame model lookup, sorting translucents in place, using raw per-frame GL state updates, and restoring model-renderer state only during list compilation.
- Fixed Chat Commands `run_command`, `suggest_command` and `hoverEvent` events failing when BridgeTap is not loaded by building components through the game's own chat serializer.
- Fixed Lunar token-refresh failures and alternate-account Badlion launch failures through legacy/modern OAuth flow selection, snake_case token response parsing, rotated refresh-token persistence, pre-launch refresh for both clients, and more specific Badlion session-validation diagnostics.

### Removed

- Removed the fixed 8-plugin and 32-slot ceilings from the injector inventory, payload, `bootstrap.ini` parsing and hook tables.

## [2.1.6] - 2026-12-15

### Changed

- Changed the portable launcher and Badlion headless host so neither process uses `%LOCALAPPDATA%\Xelun` as its working directory, preventing stale directory locks after the game exits.
- Updated the User Agreement and Privacy Policy to version 2.1 to disclose the direct Lunar/Mojang/Badlion session-authentication exchange, transient session credentials, Lunar account backups, managed headless-host lifecycle, and the boundary between built-in and third-party plugins.

### Fixed

- Fixed Lunar Client session authentication and Badlion JWT exchange before Badlion startup, including the encrypted Lunar Authenticator handshake, Mojang session registration, Badlion Messenger exchange, and `native.setJWT` confirmation.
- Fixed `Lunar Client.exe` remaining after Badlion exits: when Xelun is running, its Rust parent terminates the exact headless-host child after `minecraft_stop` or disappearance of the game process; the host also synchronously terminates itself from the `minecraft_stop` callback, so cleanup still occurs when Xelun has already been closed.

## \[2.1.5] - 2026-12-15

### Added

* Added upstream-aligned BridgeTap analysis rules, placement evidence, jump velocity/input/yaw/tick data, 33 colour slots, configurable HUD row folding and self-contained history, statistics and tick telemetry.
* Added native Minecraft `KeyBinding` registration for the BridgeTap Replays ClickGUI hotkey, making it editable in the Controls screen.
* Added Six new appearance themes :Soft Mist,Tidal,Amber Dusk,Neon Pulse,Phosphor,Aurora.And a Custom image background based on light and dark themes.
* Added direct Lunar Client and Badlion Client launching with automatic detection, client selection, cached Lunar Electron discovery and multi-account switching.
* Added persistent per-day playtime tracking with a seven-day tree view based on the real game process lifetime.
* Added the server list card with ordered `servers.dat` parsing, proxy-aware Server List Ping, DNS SRV resolution, Ping/Pong latency, cached icons, coloured MOTD rendering and double-click quick join.
* Added overseas, Mainland China and automatic replay upload routes, including challenge-page verification and retry cookies.
* Added separate English and Chinese user agreements and privacy policies, an embedded Markdown viewer and onboarding legal consent.
* Added official Badlion launch failure-code explanations for account, Java, OptiFine, file and game-launch stages.
* Added store-install release provenance, automatic update checks when opening the Plugins page and green update badges on stale plugin cards.
* Added persistent maximized-window state without storing the window position or normal-window size.

### Changed

* Unified BridgeTap configuration at `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties` for Badlion and Lunar, with one-time migration from the newest legacy file.
* Changed built-in plugin versions to be independent from launcher test versions.
* Kept Client Selection and Client Settings as separate pages, with Client Settings placed immediately to the right.
* Replaced script-driven launch paths with native Rust Lunar launching and a Badlion headless host, with non-blocking startup and real stage progress on the launch button.
* Unified normal exit, tray exit, update hand-over and cleanup, while restoring maximized state only after the window is ready to display.
* Changed the server list to show five rows, expand into scrolling on hover, preserve layout during refreshes and allow wheel scrolling outside the content column.
* Reorganized replay actions and moved replay upload settings beside Record, with glass styling, hover glow and complete fade-in/fade-out transitions.
* Reworked theme, glass-card, button and motion styling with accessible reduced-motion fallbacks, 5px motion blur for page effects and 2px blur for the top-right controls.
* Changed page transitions to transform/opacity compositor animations and aligned wide layouts to a common 1440px container so top-level elements keep stable positions.
* Updated the user agreements and privacy policies to version 2.0 in separate Chinese and English documents.

### Fixed

* Fixed built-in seeding so rebuilt jars replace installed copies with the same version, synchronized shared BridgeTap core classes across bundled jars and eliminated stale-class HUD failures.
* Fixed BridgeTap row folding, Badlion F3 visibility, Badlion take-off yaw and Headhitter detection by matching the upstream entity-collision logic.
* Fixed intermittent WASD glyph corruption by restoring GL texture bindings and fixed BridgeTap Replays Library button text alignment using measured font height.
* Fixed Island Overlay frame loss by caching opaque and translucent geometry in display lists, removing per-frame sorting and limiting translucent rebuilds to coarse camera-cell changes.
* Fixed Explorer reveal actions so replay, island, plugin, log and configuration entries select the correct path.
* Fixed duplicate theme-switch commits and hard cuts, account-menu clipping and missing close transitions, and top-right launch feedback.
* Fixed Badlion quick join by adding the required `multiplayer:` prefix and fixed launch buttons remaining busy until the game exited.
* Fixed compressed server rows, missing overseas servers and inflated latency through proxy fallback, DNS SRV resolution and Ping/Pong timing.
* Fixed maximized startup flashing and incorrect restore positioning without persisting window coordinates.
* Fixed the legal confirmation popup conflicting with first-run onboarding by making consent a required onboarding step.

### Removed

* Removed obsolete BridgeTap rules and extra state-machine branches that were superseded by the upstream-aligned implementation.
* Removed per-client BridgeTap configuration discovery and relative-path writes in favour of one shared absolute configuration.

### Security

* Made raw sensitive log export opt-in, preserved default redaction and warned users before sharing exported logs.

## \[2.1.0] - 2026-12-16

### Added

* Added the opt-in Streamable HTTP MCP server with tool discovery, tool calls, SSE notifications and session management.
* Added MCP plugin management, configuration access, foreground game inspection, plugin injection and replay/island control tools.
* Added the plugin store with catalogue parsing, install/update/remove state derived from disk and verified download routes.
* Added the Replays and Islands plugin, launcher file management, in-game recording/playback, replay tools, custom islands and live game requests.
* Added first-run onboarding, launch-at-logon, tray mode, Discord Rich Presence and automatic update checks.
* Added descriptor-driven plugin settings, dependency gates, cascade enablement, drag-and-drop installation, localized metadata and the centralized built-in plugin seed ledger.
* Added the liquid-glass visual system, animated dropdowns and segmented controls, device-pixel HUD fonts and a shared animated switch component.

### Changed

* Replaced Electron with the Rust/WebView2 launcher and reduced the portable package from about 115 MB to about 7 MB.
* Moved plugins to self-describing jars with isolated directories, explicit enable state, per-plugin data/logs and native multi-plugin injection.
* Standardized launcher and shared logs under the Xelun logs directory, kept root agent.log as the tagged aggregate exception and gave every plugin its own logs directory.
* Changed the default close behavior to quit and applied the shared animated switch component to hard-coded settings, plugin enable controls, onboarding and dynamically declared plugin switches.
* Standardized bilingual metadata, runtime language switching and the bilingual plugin specification, including the v2.2 compatibility contract.

### Fixed

* Hardened MCP transport with fragment-safe reads, keep-alive, bounded timeouts, session expiry, idempotent retries and SSE Last-Event-ID recovery.
* Fixed replay input isolation so playback no longer writes NONE to GameSettings, free-look affects only the replay camera, and barrier exits discard held inputs behind a three-tick guard.
* Fixed duplicate replay HUD drawing, flicker, background stacking and ESC-menu overdraw with per-frame render coordination.
* Fixed BridgeTap Badlion HUD discovery, jump tick drift, void/stall/head-hit classification, chat routing and shaded-ASM loading.
* Fixed launcher update hand-over, portable replacement, download validation, uninstall cleanup, dependency rollback, startup flashing, single-instance locking and log following.
* Fixed UI clipping, invisible controls, missing transitions, language-switch flashing, onboarding movement and inconsistent page states.
* Hardened descriptor/settings validation, install state, prerequisite defaults, exception-safe errors, content-based reload and atomic configuration writes.

### Removed

* Removed Electron, the Node runtime, the console window, the legacy GPU fallback ladder and the obsolete per-view switch implementations.

### Security

* Validated plugin identifiers before filesystem operations and restricted MCP injection and game control to a foreground Badlion or Lunar client.

## \[2.0.5] - 2026-12-10

### Changed

* Changed shared logging to identify BridgeTap, Chat Commands and third-party plugins by owner, and updated the built-in plugins to 1.1.3.
* Changed in-game product prefixes from BridgeTap to Xelun.

### Fixed

* Fixed capitalization inconsistency in hand-written BridgeTap log lines.

## \[2.0.4] - 2026-12-10

### Changed

* Changed deployment, log and diagnostics paths to the Xelun directory and updated built-in plugins to 1.1.1.

### Fixed

* Fixed Badlion HUD discovery and remaining references to the pre-rename BridgeTap data directory.

## \[2.0.3] - 2026-12-09

### Changed

* Updated both built-in plugins with Java and launcher requirements, recommendation metadata and plugin-id log prefixes.

### Fixed

* Fixed agent logging writing to the pre-rename directory.

### Removed

* Removed System.out logging.

## \[2.0.2] - 2026-12-09

### Changed

* Renamed the product, directories, release assets, environment variables and temporary prefixes to Xelun and migrated existing data.
* Enlarged plugin cards, displayed descriptions and introduced versioned descriptor caching.

### Fixed

* Fixed stale descriptor caches hiding newly added version and dependency fields.

## \[2.0.0] - 2026-12-08

### Changed

* Changed the source archive to contain only the launcher and rewrote third-party notices and licenses from the actual Rust dependency graph.
* Embedded icons and generated version resources into both Windows executables and made Cargo.toml the single version source.

### Fixed

* Fixed stale built-in plugin labels after launcher upgrades.
* Fixed Badlion jump ticks being counted from a clock rewritten by the network thread.

## \[1.0.9] - 2026-12-05

### Changed

* Changed autostart to a per-user Run entry and portable update targets to the portable executable itself.
* Changed agent.log to rotate on launcher startup and limited the log page to the current session.
* Changed release naming and portable asset selection to include the release name and published checksum.

### Fixed

* Fixed Badlion chat interception and chat replies through the agent-provided chat callbacks.
* Fixed update application, single-instance hand-over, portable self-replacement and automatic update checks.
* Fixed the Windows accent-colored window border.

### Removed

* Removed the obsolete elevated scheduled-task autostart path.

## \[1.5.19] - 2026-12-05

### Fixed

* Fixed end-to-end update application, including update:apply wiring, single-instance hand-over, WebView2 loader copying and elevation handling.
* Fixed failed or declined updates so the original launcher state and mutex are restored.

## \[1.5.18] - 2026-12-05

### Added

* Added the plugin store page with catalogue parsing, install/download states and three parallel update routes.

### Changed

* Changed HTTPS transport to native Schannel through native-tls.

## \[1.5.17] - 2026-12-04

### Changed

* Changed onboarding layout and copy, including skip-link placement, simpler labels and revised text.

### Fixed

* Fixed unintended plugin import while the onboarding overlay is active.

## \[1.5.16] - 2026-12-04

### Changed

* Changed onboarding to cover the entire window and expanded its second step into a grouped settings page with four launch options.
* Standardized the logo across themes and changed skip behavior to require confirmation.

## \[1.5.15] - 2026-12-03

### Added

* Added the four-step first-run tour with unified transitions, persistent completion state and in-flow language selection.
* Added keyboard navigation, skipping and Esc handling to the tour.

## \[1.5.14] - 2026-12-03

### Changed

* Changed drag-over activation to a single brief window lift instead of remaining topmost for the entire drag.

## \[1.5.13] - 2026-12-03

### Changed

* Changed file drag-over behavior to bring the launcher to the foreground.

### Fixed

* Fixed the About page responding to drag gestures.

## \[1.5.12] - 2026-12-03

### Changed

* Changed import feedback to toasts and kept a single permanent toolbar hint.

### Fixed

* Fixed feedback for invalid jars, duplicate imports and failures.

## \[1.5.11] - 2026-12-03

### Added

* Added bundled built-in plugin seeding through the `.builtin.json` ledger with version and fingerprint tracking.

### Changed

* Changed seeded plugins to preserve user replacement, deletion and enabled state.

## \[1.5.10] - 2026-12-02

### Added

* Added live following of agent.log, historical tail loading and ordered batch delivery to the runtime log page.

## \[1.5.9] - 2026-12-02

### Changed

* Changed the HUD adjustment panel visuals to the glass style.

## \[1.5.8] - 2026-12-02

### Fixed

* Fixed non-atomic client config writes, stale config paths after log changes and creation of nonexistent client paths.

## \[1.5.7] - 2026-12-02

### Fixed

* Fixed HUD stick position persistence, incorrect window dimming and loss of decimal precision in position fields.

## \[1.5.6] - 2026-12-02

### Fixed

* Fixed the outer window outline and accidental maximization when clicking an unfocused title bar.

### Removed

* Removed the native WebView2 context menu.

## \[1.5.5] - 2026-12-02

### Changed

* Changed built-in BridgeTap settings to use the client config file while retaining defaults when no client is installed.

## \[1.5.4] - 2026-12-02

### Fixed

* Fixed the missing built-in agent settings table and inconsistent validation between built-in and plugin config writes.

## \[1.5.3] - 2026-12-02

### Fixed

* Fixed the empty client list by correcting the scan result shape.

## \[1.5.2] - 2026-12-02

### Fixed

* Fixed plugin import, dropped-jar handling, install confirmation, mod-config opening and external About links.
* Fixed incomplete uninstall cleanup and stale unpacked version folders.

## \[1.5.1] - 2026-12-02

### Fixed

* Fixed the white startup flash and incorrect initial window placement.

## \[1.5.0] - 2026-12-02

### Changed

* Changed the launcher runtime from Electron to Rust/WebView2 and reduced package size from about 115 MB to about 7 MB.
* Changed packaging to folder, zip and portable forms with icon resources and embedded WebView2 bootstrapping.

### Removed

* Removed the console window, legacy GPU fallback ladder and import progress UI.

## \[1.4.11-preview] - 2026-12-01

### Changed

* Changed Discord settings to a single switch and compiled the application id into the launcher.

### Removed

* Removed the custom Discord title, art-asset controls and title hint.

## \[1.4.10-preview] - 2026-12-01

### Added

* Added discordAssetKey for selecting a fallback rich-presence image asset.

## \[1.4.9-preview] - 2026-12-01

### Added

* Added Discord Rich Presence with local IPC, phase synchronization, validation and silent degradation.

## \[1.4.8-preview] - 2026-12-01

### Changed

* Changed injection order so chat-commands loads first with a short cooldown before remaining plugins.

## \[1.4.7-preview] - 2026-11-30

### Fixed

* Fixed plugins listed before the core jar disappearing from `/plg`.

## \[1.4.6-preview] - 2026-11-30

### Fixed

* Fixed intercepted commands whose replies were not printed to chat.

## \[1.4.5-preview] - 2026-11-30

### Changed

* Changed chat-commands to load independently through multi-hook contracts and ordered chat sinks instead of requiring the overlay agent.

## \[1.4.4-preview] - 2026-11-30

### Added

* Added descriptor-driven per-plugin settings with switch, number, text and select fields plus read/write validation.

## \[1.4.3-preview] - 2026-11-30

### Added

* Added the runtime PluginRegistry table and `/plg` to list plugins actually loaded in the current JVM.

## \[1.4.2-preview] - 2026-11-30

### Added

* Added the chat-commands plugin as the single slash-command listener and registration router.

## \[1.4.1-preview] - 2026-11-30

### Changed

* Changed Java 8 to a hard compatibility requirement in the plugin specification.

### Fixed

* Fixed injections that killed the client and hardened the native injection chain.

## \[1.4.0-preview] - 2026-11-30

### Added

* Added loading of every enabled plugin in one injection session instead of only the first plugin.

### Changed

* Changed the injector into a resident plugin-aware service while keeping the foreground launcher unelevated.

## \[Unreleased]

### Changed

* Changed player-facing BridgeTap text to use externalized language resources with compiled fallback tables.

## \[1.3.2] - 2026-11-30

### Changed

* Changed drag events to normalize browser default behavior.

### Fixed

* Fixed forced elevation, autostart privilege handling and missing recovery guidance after access-denied injection.

## \[1.3.1] - 2026-11-29

### Fixed

* Fixed wedged drag state after missing end events and file detection after dataTransfer was cleared.

## \[1.3.0] - 2026-11-29

### Added

* Added drag-and-drop plugin installation, read-only inspection and progress reporting.
* Added a DOM-independent drag state machine, plugin specification and automated tests.

## \[1.2.4] - 2026-11-29

### Removed

* Removed hand-drawn placeholder illustrations from the overview card.

## \[1.2.3] - 2026-11-29

### Changed

* Changed plugin cards and settings pages to use concise labels and client icons instead of paths and redundant badges.

### Fixed

* Fixed stale descriptor caches and version-only built-in seeding comparisons.

## \[1.2.2] - 2026-11-29

### Changed

* Changed plugin settings from a side panel to a dedicated page and simplified cards and device toolbars.

### Removed

* Removed redundant process counters, rescan controls and card marketing text.

## \[1.2.1] - 2026-11-29

### Changed

* Changed plugin configuration to the client directory and moved settings into the built-in plugin detail page.

### Removed

* Removed the duplicate mod settings panel, legacy plugin keys, plugin config files and old config IPC.

## \[1.2.0] - 2026-11-29

### Added

* Added the plugin page, self-describing plugin jars, isolated plugin folders and declarative plugin settings.

### Changed

* Changed agent distribution into a regular plugin and made disabled plugins never load.

### Fixed

* Fixed SDK selection in pack.sh.

## \[1.1.1] - 2026-11-22

### Changed

* Changed HUD polling and drag writes to 8 ms and prevented duplicate writes and DOM updates.

### Fixed

* Fixed main-thread blocking during drag writes.

## \[1.1.0] - 2026-11-22

### Added

* Added startup tracing, crash dumps, child-process monitoring, autostart/tray support and diagnostic tools.

### Changed

* Changed startup delay, chat output and tick-offset defaults with migration for existing configs.

### Fixed

* Fixed several silent startup failures and missing failure explanations.

## \[1.0.25-preview] - 2026-11-22

### Added

* Added scheduled-task autostart, tray menu behavior, task verification and registration rollback.

### Changed

* Changed BridgeTap startup delay, chat output and sampling offsets with existing-install migration.

## \[1.0.23-preview] - 2026-11-22

### Added

* Added detailed injector diagnostics and failure-path tests.

### Fixed

* Fixed injector failure handling for missing, empty, directory or quarantined files and preserved real exit codes.

## \[1.0.22-preview] - 2026-11-22

### Added

* Added a three-level graphics compatibility ladder, persisted graphics state, crash reporting and child-process exit logs.

### Fixed

* Fixed infinite graphics retry loops and invisible renderer failures.

## \[1.0.21-preview] - 2026-11-22

### Added

* Added startup tracing, GPU crash markers, automatic graphics retry and explicit GPU opt-out flags.

### Fixed

* Fixed missing console visibility, absent launcher.log and renderer crash reporting.

## \[1.0.18] - 2026-11-21

### Fixed

* Fixed windows remaining dimmed after minimizing during a drag and restored dimming after interrupted gestures.

## \[1.0.17] - 2026-11-21

### Added

* Added window dimming while the HUD stick moves and trigger it only when the position changes.

## \[1.0.16] - 2026-11-21

### Removed

* Removed redundant hints from the HUD stick and position rows and kept only the Shift fine-adjustment instruction.

## \[1.0.15] - 2026-11-21

### Changed

* Changed HUD polling to a faster cadence during stick drags and increased drag write frequency.

### Fixed

* Fixed excessive reload logging and unnecessary language dictionary reloads.

## \[1.0.14] - 2026-11-21

### Changed

* Changed position guidance to explain the movable-range percentage scale.

### Fixed

* Fixed HUD anchors jumping across 50 percent and matched preview and game formulas.

## \[1.0.13] - 2026-11-21

### Added

* Added the draggable HUD quick-adjust stick with live preview, synchronized numeric fields, root activation, Shift fine mode and arrow-key control.

### Fixed

* Fixed a fresh configuration using the slider minimum instead of the intended HUD scale default.

## \[1.0.12] - 2026-11-20

### Changed

* Changed update mirrors and added transfer diagnostics.

### Fixed

* Fixed cached downloads, truncated responses and dirty retry files.

## \[1.0.11] - 2026-11-20

### Added

* Added file modification times to exported log metadata.

### Changed

* Changed repository links to the new update source.

### Fixed

* Fixed client logs missing from exported bundles and dynamic Lunar profile discovery.

## \[1.0.10] - 2026-11-20

### Added

* Added a title-bar maximize button and zero-radius maximized corners.

### Changed

* Changed product terminology from injector to launcher, simplified device guidance and changed launch-state labels.

## \[1.0.8] - 2026-11-19

### Fixed

* Fixed the extra outer frame introduced in 1.0.6 and restored single-radius corners.

## \[1.0.7] - 2026-11-19

### Changed

* Changed window frame and background colors to be read from stylesheet tokens for both themes.

## \[1.0.6] - 2026-11-18

### Changed

* Changed the window frame to hand-drawn concentric corners with consistent clipping and highlights.

## \[1.0.5] - 2026-11-18

### Added

* Added a log-driven hook-site diagnostic tool for missing render sites.

### Fixed

* Fixed duplicate HUD background painting on the update path.

## \[1.0.4] - 2026-11-17

### Added

* Added drop and previous-height diagnostics for rescued falls.

### Fixed

* Fixed missing ordinary void-fall reporting and false stall detection while walking to the plate.

## \[1.0.3] - 2026-11-17

### Changed

* Changed the failure reason name from Missed Jump to Stalled.

### Fixed

* Fixed false void falls on jumps to lower islands, premature stall detection and failed-run timing.

## \[1.0.2] - 2026-11-17

### Changed

* Changed download progress updates to about eight per second with localized transfer errors.

### Fixed

* Fixed download timeouts, silent waiting and unhelpful timeout messages.

## \[1.0.1] - 2026-11-17

### Changed

* Changed documentation and package metadata version references for a maintenance release that validates the updater.

## \[1.0.0] - 2026-11-17

### Added

* Added native injection for Lunar, Badlion and vanilla 1.8.9, the bridge HUD, in-game commands and log export.
* Added the verified updater, uninstall cleanup, bundled MiSans font and first stable packaging flow.

### Fixed

* Fixed jump baseline and cooldown logic, Java 8/11 class compatibility, missing native logs and silent portable startup.

# Xelun 启动器变更记录

以下为与前半部分英文逐版本对应的中文说明。

## [2.1.8] - 2026-12-15

### 变更

- 更新内置插件：BridgeTap 与 Chat Commands 升至 1.3.36（含重建的 BridgeTap HUD 库），BridgeTap Replays 升至 1.0.51，替换 2.1.7 的旧 JAR。
- 将插件开发规范更新至 v2.2.4：依赖示例改用中性占位 `hud-core` 而不是 `bridgetap`，并明确规范要求插件只声明代码真正用到的前置。

### 修复

- 修复 Badlion 上启用 BridgeTap HUD 时，OptiFine/MCPatcher 自定义天空材质会变黑的问题：HUD 绘制前记录 `GL_TEXTURE_BINDING_2D`，并在 `finally` 中显式恢复，作为现有属性栈与 GlStateManager 缓存恢复的补充。

## [2.1.7] - 2026-12-15

### 新增

- 新增 `https://bridgetap.bond/xelun/` 中国大陆原生更新源，包含静态更新信息、直连发布文件和校验文件路径、绕过系统代理的直连网络路径以及 GitHub 回退。
- 新增 GitHub Releases 与 `bridgetap.bond` 两路并发更新检查、通过 GET 读取 SHA-256 的校验优先下载、大文件多连接分段下载以及流式回退。
- 新增更新器对阿里云 ESA 人机验证的处理：识别 HTML/403/429/503 挑战、在内置页面中打开验证页、合并 WebView2 与验证 Cookie、重试/取消处理以及本地化提示。
- 新增 BridgeTap HUD 供其他插件调用的显式 GUI→设备像素比例文字接口，以及实时查询当前是否为游戏字体模式的能力。
- 新增资源包重载检测与内容指纹回退，使 BridgeTap HUD 在材质包重载后重新读取当前游戏字体，而不继续使用启动时解码的旧字库。

### 变更

- 将 BridgeTap HUD 的游戏字体渲染对齐 Minecraft 1.8.9：使用完整的 256 槽 `ascii.png` 映射、仅按 alpha 通道测量字宽、映射表外字符使用 Unicode 页、保持原生 8 GUI 像素格；Replays 在游戏字体模式下使用 8px 字格、系统字体模式保持 9px，并按实测行高居中控件。
- 更新插件部署契约与插件规范至 v2.2.3，覆盖动态插件数量、共享 HUD 文字与缩放隔离接口、Minecraft 1.8.9 游戏字体对齐以及资源包重载缓存失效规则。
- 调整更新线路展示与测速：中国大陆线路固定排第二；测速使用 4 MiB 样本、64 KiB 预热、3 秒上限以及首字节延迟。
- 调整内置插件播种与版本处理：相同版本会比较 JAR 内容，测试版替换陈旧内置副本、正式版保留商店/手动安装副本；版本解析支持 `v` 前缀与 `-test-N` 后缀，依赖报错显示真实启动器版本。
- 将用户协议与隐私政策更新至 2.3，并补充披露 `bridgetap.bond` 中国大陆更新源、现代 Microsoft OAuth 刷新端点、更新下载的人机验证与 Cookie 处理，以及 BridgeTap 统一配置路径。

### 修复

- 修复游戏字体模式下 `»`、`°`、`±`、CP437/希腊/数学符号以及中文等非 ASCII 字符显示错误的问题，并在资源包重载后自动刷新字体缓存。
- 修复 BLC 游戏字体字距过大、Replays 字体发虚发扁的问题；BridgeTap Library 界面也始终保持在 1.00x，不随 HUD 缩放变化。
- 修复 BLC 下 BridgeTap HUD 启用时 Replays 面板、按键显示与时间线消失的问题：恢复真实窗口视口，并在 `updateDisplay` 钩子后保持主帧缓冲绑定。
- 修复起跳前坐标（`tick -1`）错误重复当前 tick、以及在 X 轴上仍显示 Z 轴坐标的问题；无上一 tick 样本时显示 `n/a`。
- 修复 HUD 掉帧与游戏字体模式下 HUD 消失的问题：缓存已排版行、测量结果、格式化条目、字形图集和逐行显示列表，增加面板 FBO 纹理缓存，并移除每帧 GL 查询与重复分配。
- 修复岛屿覆盖层剩余掉帧：将每个半透明方块缓存为独立显示列表，移除每帧 GL 缓冲区查询、完整属性栈压入和逐帧模型查找，原地排序半透明方块，逐帧使用原始 GL 状态更新，并仅在编译列表时恢复模型渲染状态。
- 修复未加载 BridgeTap 时 Chat Commands 的 `run_command`、`suggest_command` 与 `hoverEvent` 不可用的问题：改用游戏自身聊天组件序列化器构造组件。
- 修复 Lunar 令牌刷新失败和小号启动 Badlion 失败的问题：按旧版/现代 OAuth 流程选择刷新链路、接受 snake_case 令牌响应、持久化轮换后的 refresh token、启动前刷新双端账号，并细化 Badlion 会话校验诊断。

### 移除

- 移除注入器清单、载荷、`bootstrap.ini` 解析与钩子表中的 8 个插件和 32 个槽位固定上限。


## [2.1.6] - 2026-12-15

### 变更

- 调整便携启动器与 Badlion 无头宿主的工作目录，使两者都不再使用 `%LOCALAPPDATA%\Xelun`，避免游戏退出后残留目录占用。
- 将用户协议和隐私政策更新为 2.1，补充说明 Lunar/Mojang/Badlion 直接会话认证交换、临时会话凭证、Lunar 账号备份、受管理无头宿主生命周期，以及内置插件与第三方插件之间的责任边界。

### 修复

- 修复 Badlion 启动前的 Lunar Client 会话认证与 Badlion JWT 交换，包括 Lunar Authenticator 加密握手、Mojang 会话登记、Badlion Messenger 交换及 `native.setJWT` 成功回执校验。
- 修复 Badlion 退出后 `Lunar Client.exe` 残留的问题：Xelun 仍在运行时，Rust 父进程在收到 `minecraft_stop` 或确认游戏进程消失后终止对应无头宿主；宿主还会在 `minecraft_stop` 回调中同步结束自身，因此即使 Xelun 已经退出也能完成回收。

## \[2.1.5] - 2026-12-22

### 新增

* 新增对齐原版规则的 BridgeTap 分析能力，包括放置证据、跳跃速度/输入/Yaw/逐 tick 数据、33 个颜色槽、可配置 HUD 数据行折叠，以及自包含的历史、统计和逐 tick 遥测。
* 新增 BridgeTap Replays ClickGUI 热键的 Minecraft 原生 `KeyBinding` 注册，可在 按键设置 界面中直接改键。
* 新增六个外观主题：柔雾、潮汐、晚照、霓虹、终端、极光，以及一个基于深浅主题的自定义图片背景。
* 新增 Lunar Client 与 Badlion Client 直接启动能力，包含自动检测、客户端选择、Lunar Electron 路径缓存查找和多账号切换。
* 新增按游戏进程实际存活时间统计的每日游玩时长，以及最近七天树状视图。
* 新增服务器列表卡片：按顺序解析 `servers.dat`，支持代理感知的 Server List Ping、DNS SRV、Ping/Pong 延迟、图标缓存、彩色 MOTD 和双击快速加入。
* 新增海外、中国大陆和自动回放上传线路，包含人机挑战页验证及重试 Cookie。
* 新增中英文独立用户协议与隐私政策、内置 Markdown 查看器和首次引导法律确认步骤。
* 新增 Badlion 官方启动失败码解释，覆盖账号、Java、OptiFine、文件和游戏启动阶段。
* 新增商店安装来源记录、打开插件页时自动检查更新，以及旧插件卡片上的绿色更新提示。
* 新增窗口最大化状态记忆，不保存窗口位置或普通窗口尺寸。

### 变更

* 将 Badlion 与 Lunar 的 BridgeTap 配置统一到 `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties`，并从最新的旧客户端配置一次性迁移。
* 内置插件版本改为独立于启动器测试版本。
* 保持“客户端选择”和“客户端设置”为两个独立页面，并将“客户端设置”放在其右侧。
* 将脚本启动路径替换为原生 Rust Lunar 启动和 Badlion Headless Host，实现非阻塞启动及启动按钮上的真实阶段进度。
* 统一窗口关闭、托盘退出、更新交接和清理流程，并在窗口准备显示后才恢复最大化状态。
* 服务器列表改为显示五行、悬停后启用滚动、刷新期间保持布局稳定，并允许在内容列外使用滚轮滚动整页。
* 重新整理回放卡片动作并将回放上传设置移到录制按钮旁，加入毛玻璃、悬停光晕和完整淡入淡出过渡。
* 重构主题、毛玻璃卡片、按钮和动效样式，提供“减少动态效果”降级；页面相关动效使用 5px 动态模糊，右上角控件使用 2px。
* 将页面切换改为 `transform`/`opacity` 合成层动画，并以统一 1440px 容器对齐宽屏布局，使顶部元素保持稳定位置。
* 将用户协议和隐私政策更新为 2.0，并拆分为独立中文版和英文版。

### 修复

* 修复内置插件播种：同版本重建 JAR 现在会替换已安装副本；同步随包 JAR 中的 BridgeTap Core 类并消除旧类遮蔽导致的 HUD 消失。
* 修复 BridgeTap 数据行折叠、Badlion F3 自动隐藏、Badlion 起跳 Yaw 不显示，并按原模组实体碰撞逻辑修复 Headhitter 漏判。
* 修复 WASD 字形间歇变成方块的问题，并改用实际字体高度修复 BridgeTap Replays Library 按钮文字对齐。
* 修复 Island Overlay 掉帧：缓存不透明和半透明显示列表，移除每帧排序，并仅在粗粒度摄像机格变化时重建半透明几何。
* 修复“在资源管理器中打开”错误跳转的问题，使回放、岛屿、插件、日志和配置入口正确选中目标。
* 修复主题切换重复提交和硬切、账号菜单被裁切及关闭无动画，以及右上角启动反馈不同步的问题。
* 修复 Badlion 快速加入缺少 `multiplayer:` 前缀的问题，并修复启动按钮一直忙碌到游戏退出的问题。
* 修复服务器行被压缩、海外服务器无法刷新和延迟虚高的问题，补齐代理回退、DNS SRV 与 Ping/Pong 计时。
* 修复最大化启动闪出空白窗口及还原位置错误的问题，同时仍不保存窗口坐标。
* 修复法律确认弹窗与首次运行引导冲突的问题，将法律确认设为必经引导步骤。

### 移除

* 移除被上游对齐实现替代的过时 BridgeTap 规则和额外状态机分支。
* 移除按客户端查找 BridgeTap 配置及相对路径写入，改用单一共享绝对路径。

### 安全

* 原始敏感日志导出改为用户主动选择，默认保持脱敏，并在分享导出日志前向用户发出提示。

## \[2.1.0] - 2026-12-16

### 新增

* 新增可选启用的 Streamable HTTP MCP Server，提供工具发现、工具调用、SSE 通知和会话管理。
* 新增 MCP 插件管理、配置读写、前台游戏检测、插件注入及回放/岛屿操控工具。
* 新增插件商店，支持目录解析、基于磁盘状态判断安装/更新/移除以及带校验的下载线路。
* 新增回放与岛屿插件、启动器文件管理、游戏内录制/回放、回放工具栏、自定义岛屿和实时游戏请求。
* 新增首次运行引导、开机自启、托盘模式、Discord Rich Presence 和自动更新检查。
* 新增描述符驱动的插件设置、依赖门禁、级联启用、拖拽安装、本地化元数据和集中的内置插件播种账本。
* 新增液态玻璃视觉系统、下拉与分段控件动效、设备像素 HUD 字体及统一动画开关组件。

### 变更

* 启动器由 Electron 迁移为 Rust/WebView2，便携包由约 115 MB 降至约 7 MB。
* 插件改为自描述 jar，使用隔离目录、显式启用状态、独立数据与日志，并支持原生多插件注入。
* 启动器与共享日志统一写入 Xelun 日志目录，保留根级 agent.log 作为带标签的聚合异常，并让每个插件拥有独立日志目录。
* 关闭行为默认改为直接退出，并将共享动画开关应用于硬编码设置、插件启用控件、首次引导和动态声明的插件开关。
* 统一双语元数据、运行时语言切换和双语插件规范，并补齐 v2.2 兼容性契约。

### 修复

* 加固 MCP 传输，支持分片读取、持久连接、有界超时、会话过期、幂等重试和 SSE Last-Event-ID 恢复。
* 修复回放输入隔离：播放不再向 GameSettings 写入 NONE，自由视角仅作用于回放相机，退出屏障时用三 tick 保护丢弃仍按住的输入。
* 通过逐帧渲染协调修复回放 HUD 重复绘制、闪烁、背景叠加和 ESC 菜单覆盖问题。
* 修复 BridgeTap 的 Badlion HUD 定位、跳跃 tick 漂移、掉虚空/停滞/顶头判定、聊天路由和 ASM 打包加载问题。
* 修复启动器更新交接、便携版替换、下载校验、卸载清理、依赖回滚、启动闪屏、单实例锁和日志跟随。
* 修复界面裁切、控件不可见、过渡缺失、语言切换闪烁、首次引导位移和页面状态不一致。
* 加固描述符与设置校验、安装状态、前置默认值、异常安全提示、内容比较重载和原子配置写入。

### 移除

* 移除 Electron、Node 运行时、控制台窗口、旧 GPU 降级链和重复的逐页面开关实现。

### 安全

* 在执行文件系统操作前校验插件标识，并将 MCP 注入和游戏操控限制在前台的 Badlion 或 Lunar 客户端。

## \[2.0.5] - 2026-12-10

### 变更

* 共享日志改为按所有者识别 BridgeTap、Chat Commands 和第三方插件，并将内置插件更新到 1.1.3。
* 游戏内产品前缀由 BridgeTap 改为 Xelun。

### 修复

* 修复手写 BridgeTap 日志行大小写不一致的问题。

## \[2.0.4] - 2026-12-10

### 变更

* 将部署、日志和诊断路径统一改为 Xelun 目录，并将内置插件更新到 1.1.1。

### 修复

* 修复 Badlion HUD 定位以及仍引用更名前 BridgeTap 数据目录的问题。

## \[2.0.3] - 2026-12-09

### 变更

* 为两个内置插件补齐 Java/启动器要求和推荐前置元数据，并改用插件 id 日志前缀。

### 修复

* 修复 agent 日志仍写入更名前目录的问题。

### 移除

* 移除 System.out 输出。

## \[2.0.2] - 2026-12-09

### 变更

* 将产品名称、目录、发布文件、环境变量和临时前缀统一改为 Xelun，并迁移已有数据。
* 放大插件卡片、显示插件描述，并引入带版本号的描述符缓存。

### 修复

* 修复旧描述符缓存导致新版本与依赖字段缺失的问题。

## \[2.0.0] - 2026-12-08

### 变更

* 源码包改为只包含启动器，并根据实际 Rust 依赖重写第三方声明与许可证。
* 为两个 Windows 可执行文件嵌入图标和生成式版本资源，并以 Cargo.toml 作为唯一版本来源。

### 修复

* 修复启动器升级后内置插件标签版本陈旧的问题。
* 修复 Badlion 被网络线程重写的世界时钟造成跳跃 tick 计数错误的问题。

## \[1.0.9] - 2026-12-05

### 变更

* 开机自启改为当前用户的 Run 项，便携版更新直接替换用户启动的便携可执行文件。
* agent.log 改为在启动器启动时轮转，日志页只显示当前会话。
* 发布文件命名和便携资产选择改为使用 Release 名称并附带校验和。

### 修复

* 通过 agent 提供的聊天调用修复 Badlion 的聊天拦截和回复显示。
* 修复更新应用、单实例交接、便携版自替换和自动更新检查。
* 修复 Windows 强调色窗口边框问题。

### 移除

* 移除旧的提权计划任务开机自启路径。

## \[1.5.19] - 2026-12-05

### 修复

* 修复端到端更新应用，包括 update:apply、单实例交接、WebView2 加载器复制和管理员提权处理。
* 修复失败或拒绝提权后的恢复逻辑，使原启动器状态和互斥量得以还原。

## \[1.5.18] - 2026-12-05

### 新增

* 新增插件商店页面，支持目录解析、安装下载状态和三条并行更新线路。

### 变更

* HTTPS 传输改为通过 native-tls 使用系统 Schannel。

## \[1.5.17] - 2026-12-04

### 变更

* 调整首次引导布局与文案，包括跳过链接位置、简化标签和修订说明。

### 修复

* 修复首次引导覆盖层显示期间仍可触发插件导入的问题。

## \[1.5.16] - 2026-12-04

### 变更

* 首次引导改为覆盖整个窗口，并将第二步扩展为包含四项启动设置的分组页面。
* 统一双主题 Logo，并将跳过操作改为先确认。

## \[1.5.15] - 2026-12-03

### 新增

* 新增四步首次引导，包含统一转场、完成状态持久化和流程内语言选择。
* 为首次引导增加键盘导航、跳过和 Esc 处理。

## \[1.5.14] - 2026-12-03

### 变更

* 拖入激活由全程置顶改为一次短暂窗口抬升。

## \[1.5.13] - 2026-12-03

### 变更

* 文件拖到窗口上时自动将启动器置前。

### 修复

* 修复关于页错误响应拖拽手势的问题。

## \[1.5.12] - 2026-12-03

### 变更

* 导入反馈改用 toast，并在工具栏只保留一条固定提示。

### 修复

* 修复非插件 jar、重复导入和失败状态的提示。

## \[1.5.11] - 2026-12-03

### 新增

* 新增基于 `.builtin.json` 账本的内置插件播种，记录版本和指纹。

### 变更

* 播种逻辑保留用户替换、删除和启用状态。

## \[1.5.10] - 2026-12-02

### 新增

* 新增 agent.log 实时跟随、历史尾部加载和按批次有序推送。

## \[1.5.9] - 2026-12-02

### 变更

* HUD 调节面板视觉改为玻璃样式。

## \[1.5.8] - 2026-12-02

### 修复

* 修复客户端配置非原子写入、日志变化后路径陈旧以及创建不存在客户端路径的问题。

## \[1.5.7] - 2026-12-02

### 修复

* 修复 HUD 摇杆位置保存、窗口错误变暗和位置字段小数丢失的问题。

## \[1.5.6] - 2026-12-02

### 修复

* 修复窗口外圈描边以及单击未聚焦标题栏时意外最大化的问题。

### 移除

* 移除 WebView2 原生右键菜单。

## \[1.5.5] - 2026-12-02

### 变更

* 内置 BridgeTap 设置改用客户端配置文件；未安装客户端时保留默认值读取。

## \[1.5.4] - 2026-12-02

### 修复

* 修复内置 agent 设置表缺失以及内置与插件配置写入校验不一致的问题。

## \[1.5.3] - 2026-12-02

### 修复

* 通过修正扫描结果形状修复客户端列表为空的问题。

## \[1.5.2] - 2026-12-02

### 修复

* 修复插件导入、拖入 jar、安装确认、模组配置打开和关于页外链。
* 修复卸载清理不完整和陈旧解包版本目录残留的问题。

## \[1.5.1] - 2026-12-02

### 修复

* 修复启动白屏闪烁和初始窗口位置错误。

## \[1.5.0] - 2026-12-02

### 变更

* 启动器运行时由 Electron 改为 Rust/WebView2，包体由约 115 MB 降至约 7 MB。
* 打包改为文件夹、压缩包和便携版，并加入图标资源与内嵌 WebView2 启动。

### 移除

* 移除控制台窗口、旧 GPU 降级链和导入进度界面。

## \[1.4.11-preview] - 2026-12-01

### 变更

* Discord 设置收敛为一个开关，并将应用 id 编入启动器。

### 移除

* 移除 Discord 自定义标题、图片资源控件和提示行。

## \[1.4.10-preview] - 2026-12-01

### 新增

* 新增 discordAssetKey，用于选择富状态替代图片资源。

## \[1.4.9-preview] - 2026-12-01

### 新增

* 新增基于本地 IPC 的 Discord Rich Presence，支持阶段同步、校验和静默降级。

## \[1.4.8-preview] - 2026-12-01

### 变更

* 调整注入顺序，先加载 chat-commands 并在其余插件前等待短暂冷却。

## \[1.4.7-preview] - 2026-11-30

### 修复

* 修复排在核心 jar 之前的插件从 `/plg` 消失的问题。

## \[1.4.6-preview] - 2026-11-30

### 修复

* 修复指令已拦截但回复未显示在聊天框的问题。

## \[1.4.5-preview] - 2026-11-30

### 变更

* chat-commands 改为通过多钩子合约和有序聊天 sink 独立加载，不再依赖 overlay agent。

## \[1.4.4-preview] - 2026-11-30

### 新增

* 新增描述符驱动的每插件设置，支持 switch、number、text、select 字段及读写校验。

## \[1.4.3-preview] - 2026-11-30

### 新增

* 新增运行时 PluginRegistry 表和 `/plg`，列出当前 JVM 实际加载的插件。

## \[1.4.2-preview] - 2026-11-30

### 新增

* 新增 chat-commands 插件，作为斜杠指令的唯一监听器和注册路由器。

## \[1.4.1-preview] - 2026-11-30

### 变更

* 插件规范将 Java 8 改为硬性兼容要求。

### 修复

* 修复注入导致客户端崩溃的问题并加固原生注入链路。

## \[1.4.0-preview] - 2026-11-30

### 新增

* 新增一次会话加载所有已启用插件的能力，不再只加载第一个插件。

### 变更

* 注入器改为常驻的插件感知服务，同时启动器保持非提权状态。

## \[Unreleased]

### 变更

* BridgeTap 玩家可见文本改为外置语言资源，并保留编译内置兜底表。

## \[1.3.2] - 2026-11-30

### 变更

* 拖拽事件统一阻止浏览器默认行为。

### 修复

* 修复强制提权、自启权限以及注入被拒绝后缺少恢复提示的问题。

## \[1.3.1] - 2026-11-29

### 修复

* 修复缺少结束事件时拖拽卡死以及 dataTransfer 清空后无法识别文件的问题。

## \[1.3.0] - 2026-11-29

### 新增

* 新增拖拽安装插件、只读检查和进度报告。
* 新增不依赖 DOM 的拖拽状态机、插件规范和自动化测试。

## \[1.2.4] - 2026-11-29

### 移除

* 移除首页概览卡片中的手绘占位插画。

## \[1.2.3] - 2026-11-29

### 变更

* 插件卡片和设置页改用简洁标签和客户端图标，不再显示路径与重复徽标。

### 修复

* 修复描述符缓存陈旧和仅按版本比较内置插件播种的问题。

## \[1.2.2] - 2026-11-29

### 变更

* 插件设置由侧栏改为独立页面，并精简卡片和设备工具栏。

### 移除

* 移除多余进程计数、重扫按钮和卡片营销文案。

## \[1.2.1] - 2026-11-29

### 变更

* 插件配置迁移到客户端目录，设置项移入内置插件详情页。

### 移除

* 移除重复的模组设置面板、旧插件键、插件配置文件及旧配置 IPC。

## \[1.2.0] - 2026-11-29

### 新增

* 新增插件页、自描述插件 jar、隔离插件目录和声明式插件设置。

### 变更

* agent 改为普通插件分发，并确保禁用插件绝不加载。

### 修复

* 修复 pack.sh 选择错误 SDK 路径的问题。

## \[1.1.1] - 2026-11-22

### 变更

* HUD 轮询与拖拽写入提高到 8 ms，并避免重复写盘和 DOM 更新。

### 修复

* 修复拖拽写入阻塞主线程的问题。

## \[1.1.0] - 2026-11-22

### 新增

* 新增启动追踪、崩溃转储、子进程监测、自启/托盘支持和诊断工具。

### 变更

* 调整自动启动延迟、聊天输出和采样偏移默认值，并迁移已有配置。

### 修复

* 修复多种静默启动失败及失败原因缺失的问题。

## \[1.0.25-preview] - 2026-11-22

### 新增

* 新增计划任务式自启、托盘菜单、任务校验和注册回滚。

### 变更

* 调整 BridgeTap 启动延迟、聊天输出和采样偏移，并迁移已有安装配置。

## \[1.0.23-preview] - 2026-11-22

### 新增

* 新增详细注入器诊断和失败路径测试。

### 修复

* 修复注入器缺失、空文件、目录或隔离文件的失败处理，并保留真实退出码。

## \[1.0.22-preview] - 2026-11-22

### 新增

* 新增三级图形兼容降级、图形状态持久化、崩溃报告和子进程退出日志。

### 修复

* 修复图形降级无限重试和渲染进程失败不可见的问题。

## \[1.0.21-preview] - 2026-11-22

### 新增

* 新增启动追踪、GPU 崩溃标记、自动重试和显式禁用 GPU 参数。

### 修复

* 修复无控制台可见性、launcher.log 缺失和渲染崩溃报告缺失的问题。

## \[1.0.18] - 2026-11-21

### 修复

* 修复拖动中最小化后窗口持续变暗的问题，并恢复中断手势后的变暗状态。

## \[1.0.17] - 2026-11-21

### 新增

* 新增 HUD 摇杆移动时的窗口变淡，并仅在位置实际变化时触发。

## \[1.0.16] - 2026-11-21

### 移除

* 移除 HUD 摇杆与位置行的重复说明，只保留 Shift 精细调节提示。

## \[1.0.15] - 2026-11-21

### 变更

* 拖动摇杆时提高 HUD 轮询和写入频率。

### 修复

* 修复重载日志过多和无必要语言字典重载的问题。

## \[1.0.14] - 2026-11-21

### 变更

* 位置说明改为解释可移动范围百分比刻度。

### 修复

* 修复 HUD 锚点跨过 50% 时跳变的问题，并统一预览与游戏公式。

## \[1.0.13] - 2026-11-21

### 新增

* 新增可拖动 HUD 快捷调节摇杆，支持实时预览、数字框同步、根目录启动、Shift 精细模式和方向键。

### 修复

* 修复新配置使用滑块最小值而非预期 HUD 缩放默认值的问题。

## \[1.0.12] - 2026-11-20

### 变更

* 更换更新镜像并增加传输诊断。

### 修复

* 修复缓存下载、响应截断和重试文件残留问题。

## \[1.0.11] - 2026-11-20

### 新增

* 在导出日志元数据中加入文件修改时间。

### 变更

* 仓库链接改为新的更新源。

### 修复

* 修复导出包缺失客户端日志和 Lunar 配置动态发现问题。

## \[1.0.10] - 2026-11-20

### 新增

* 新增标题栏最大化按钮，并让最大化窗口圆角归零。

### 变更

* 产品术语由注入器改为启动器，简化设备页引导并调整启动状态文案。

## \[1.0.8] - 2026-11-19

### 修复

* 修复 1.0.6 引入的外圈边框，并恢复单一半径圆角。

## \[1.0.7] - 2026-11-19

### 变更

* 窗口边框与背景色改为从样式表令牌读取，并适配双主题。

## \[1.0.6] - 2026-11-18

### 变更

* 窗口边框改为手绘同心圆角，并统一裁切与高光。

## \[1.0.5] - 2026-11-18

### 新增

* 新增基于日志的绘制站点缺失诊断工具。

### 修复

* 修复更新路径上 HUD 背景重复绘制的问题。

## \[1.0.4] - 2026-11-17

### 新增

* 新增被救回坠落的高度诊断信息。

### 修复

* 修复普通掉虚空不报告以及走向压力板误判停滞的问题。

## \[1.0.3] - 2026-11-17

### 变更

* 失败原因名称由 Missed Jump 改为 Stalled。

### 修复

* 修复跳向低处岛屿误判掉虚空、停滞判断过早和失败成绩计时错误。

## \[1.0.2] - 2026-11-17

### 变更

* 下载进度改为约每秒八次更新，并使用本地化传输错误。

### 修复

* 修复下载超时、静默等待和超时提示不明确的问题。

## \[1.0.1] - 2026-11-17

### 变更

* 维护版本更新文档和包元数据版本引用，用于验证内置更新器。

## \[1.0.0] - 2026-11-17

### 新增

* 新增 Lunar、Badlion 和原版 1.8.9 原生注入、搭路 HUD、游戏内指令和日志导出。
* 新增带校验更新器、卸载清理、内置 MiSans 字体和首个稳定打包流程。

### 修复

* 修复跳跃基准与冷却逻辑、Java 8/11 类兼容、原生日志缺失和便携版静默启动。

