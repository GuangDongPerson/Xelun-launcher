# Xelun Launcher and Bundled Plugins Privacy Policy

**Version:** 2.3  
**Effective Date:** December 15, 2026  
**Last Updated:** December 15, 2026

## Introduction

Xelun Launcher is a desktop companion tool for Minecraft 1.8.9. This Privacy Policy explains how Xelun Launcher and the three bundled plugins handle and protect user information, including what information is processed only locally, what information may be sent to third-party services when the user takes an action or enables a particular feature, and how users can manage their information.

We follow the principles of data minimization, specified purpose, local-first processing, and user control. Except as expressly described in this Policy, the Launcher does not proactively upload usage data, crash reports, or analytics data to servers operated by the developer.

## 1. Scope and Operator

### 1.1 Scope

This Policy applies to:

1. **Xelun Launcher**, including client detection, account selection and direct launch, the managed Badlion headless host and Lunar/Badlion session authentication, saved-server status checks and quick join, plugin management and injection, settings, updates, logging, replay uploading, and the optional MCP Server feature;
2. **BridgeTap (plugin ID: `bridgetap`)**, which reads and analyzes in-game bridging data and displays a HUD in the game window;
3. **Chat Commands (plugin ID: `chat-commands`)**, which locally dispatches registered in-game slash commands;
4. **BridgeTap Replays & Islands (plugin ID: `bridgetap-replays`)**, which records, plays, imports, exports, and manages replay and island files.

The HUD component distributed with BridgeTap is a runtime library of BridgeTap and is not treated as a separate user plugin for data processing purposes.

### 1.2 Operator and Responsibility

The public maintainer and developer of this project is the **Xelun Project Maintainer (RareKoKo)**. The public source repository is [GuangDongPerson/bridgetap-launcher](https://github.com/GuangDongPerson/bridgetap-launcher), and the privacy and data protection contact email is **2902505215@qq.com**.

This Policy applies only to official builds published by the project. Third-party modified builds, repackaged builds, or builds distributed by other entities are the responsibility of their respective distributors, and this Policy does not automatically apply to them.

### 1.3 User-Configured Third-Party Components

Lunar Client, Badlion Client, Lunar Electron, Minecraft, Minecraft servers selected by the user, Discord, Microsoft/Xbox services, GitHub, browsers, third-party plugins installed by the user, and AI Agents or MCP clients connected by the user are independent third-party services. Their data processing is governed by their own privacy policies.

## 2. Data Processing Principles

Except where otherwise required by law, we process information according to the following principles:

1. **Local-first:** Configuration, statistics, logs, plugin management, and replay management are not centrally stored on developer servers when they can be handled locally.
2. **Specified purpose:** Each category of information is used only for the functions described in this Policy and is not used for advertising targeting, the sale of user profiles, or purposes unrelated to the Launcher’s functions.
3. **Network access on demand:** Client launch and runtime acquisition, saved-server status checks, update checks, the plugin store, avatar retrieval, Discord presence, MCP, and replay uploads are controlled by user settings or affirmative user actions.
4. **No default telemetry upload:** The current version does not integrate a telemetry SDK that automatically sends usage statistics, behavioral analytics, or crash reports to developer-operated servers.
5. **No unnecessary collection:** The Launcher does not request contacts, SMS, call logs, precise location, camera, microphone, health data, or biometric information, and it does not read personal files unrelated to its functions.

## 3. Information Processed by the Launcher

### 3.1 Information Processed Locally

| Category | Specific information | Purpose | Sent to developer servers? |
| --- | --- | --- | --- |
| Configuration and preferences | Theme, language, color palette, custom background file, window and update options, plugin switches, selected launch client, MCP settings, and similar preferences | Save and restore user settings | No |
| Client and runtime environment | Process names and IDs, window titles, foreground state, installation or executable paths for Badlion Client, Lunar Client, and Lunar Electron, path cache in `client-launch.json`, game directory, launch configuration, version information, and running state | Discover launchable clients, reuse saved paths, determine whether injection is possible, launch the game, and display live status | No |
| Account and session information | Player name, UUID, avatar URL, selected account identifier, access token, refresh token, and expiration time stored in Lunar Client’s local account file, plus temporary Lunar/Badlion session credentials created for a Badlion launch | Display the current and selectable accounts, switch the account to launch, launch the client directly, refresh the Minecraft session, and prove the current account identity to Lunar, Mojang, and Badlion authentication services | No, not to developer servers; data needed for a Badlion launch is sent directly to the third-party authentication services described in Sections 3.2 and 5, or provided to the local native launcher module |
| Playtime data | Date, game process start and exit times, and cumulative daily playtime | Display actual playtime for today and the previous seven days | No |
| Saved-server information | Contents read from `servers.dat` in the game directory selected by Lunar Electron’s configuration, including server labels, host names or IP addresses, and ports; status data such as MOTD, server icon, player counts, version, and latency; local icons cached in `server-icons` | Show saved servers in their original order, display online status, replace cached icons when information changes, and pass a selected address to quick join | No; status checks connect directly from the user’s device to the selected game server |
| Logs and diagnostics | Launcher logs, each plugin’s own logs, injector logs, client-launch logs, diagnostic identifiers such as account display names and UUIDs, error information, some file paths, process and window names, plugin status, and network errors; authentication tokens themselves are not written to these logs | Troubleshoot issues, display runtime status, and export diagnostic logs | No; only if the user voluntarily shares logs |
| User-selected local files | Custom theme images, imported plugin JARs, imported `.btreplay` or `.btisland` files, and user-exported or backed-up files | Apply themes, install plugins, manage replays, and save user-requested exports | No, except for replay uploads |
| MCP interaction data | Plugin lists, plugin and Launcher configuration, status, events, and parameters submitted through MCP tools | Allow the connected AI Agent or automation client to read or modify permitted local Launcher capabilities after the user explicitly enables MCP | Not by default; received by the MCP client only when configured and connected by the user |

### 3.2 Special Notice on Login Credentials

When directly launching Lunar Client or launching Badlion Client through Lunar Electron’s native launcher module, the Launcher reads the user name, UUID, access token, and refresh token from Lunar Client’s local `accounts.json`. This information is used only to:

1. identify available accounts and display the selected account, or update the selected account identifier when the user switches accounts;
2. request a session refresh directly from the official Microsoft, Xbox, and Minecraft authentication services when a token is close to expiration or Lunar Client launch requires a refresh;
3. pass a valid token to the Lunar Client game process as a local launch argument; or
4. when launching Badlion Client, let the local Lunar Electron headless host created by the Launcher authenticate the selected account as follows:
   - establish an encrypted connection to Lunar Authenticator (`wss://authenticator.lunarclientprod.com/launcher-v3`), read the Minecraft encryption challenge, and register the current Minecraft session with the Mojang session server (`sessionserver.mojang.com/session/minecraft/join`);
   - after the encrypted handshake, receive a temporary Lunar session token from Lunar Authenticator and hold it only in process memory;
   - connect to Badlion Owl Messenger (`wss://owlmessenger.badlion.net/socket.io/`), submit the temporary Lunar session token, and receive a Badlion JWT; the request enables `fill_ip`, so Badlion may fill source-IP information from the network connection;
   - pass the validated Badlion JWT to the local `launcher.node` interface `native.setJWT`, and provide encrypted Minecraft account data to the local `newMicrosoftOAuth` native interface for the remaining launch steps; and
5. write refreshed Minecraft access tokens, refresh tokens, and expiration times back to Lunar Client’s existing local account file when necessary, and create an `accounts.json.bak` backup in the same directory before an account switch or token refresh.

These authentication exchanges are made directly from the user’s device to the relevant third-party services and do not pass through developer-operated servers. Login tokens, temporary Lunar session tokens, and Badlion JWTs are sensitive personal information. The Launcher does not proactively write these credentials into Launcher logs, plugin configuration, MCP results, avatar requests, or uploaded replay files; authentication diagnostics record only event markers, success status, and Boolean presence indicators. The headless host uses the temporary Lunar session token and Badlion JWT in memory only, and they are discarded when that host exits. How tokens are stored and encrypted in the local account file and its `.json.bak` backup, and who can access them, depend on Lunar Client and Windows user-account permissions. The Launcher does not reduce the protections already applied by Lunar Client.

### 3.3 Network Information Automatically Received by Servers

When the user triggers any network function, the receiving server may inevitably receive network logs such as IP address, connection time, request path, HTTP method, User-Agent, protocol version, response status, and proxy information. This information is received by the relevant service for connection establishment, security protection, troubleshooting, and abuse prevention and does not constitute a user profile actively created by the Launcher.

## 4. Information Processed by the Three Bundled Plugins

### 4.1 BridgeTap

| Item | Description |
| --- | --- |
| Information processed | In-game player position, velocity, orientation, key or movement input, jump and landing state, placed-block positions, game ticks, server name, bridging mode, and run results |
| Purpose | Detect bridging actions, count jumps and timing, determine success or failure, display the HUD, and generate local history and statistics |
| Storage location | `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties` (shared by Badlion and Lunar); local statistics files, history records, and plugin logs |
| Data stored locally | HUD and feature settings; counts, successful runs, elapsed times, best and worst results grouped by server, mode, and time; local history and diagnostic logs |
| Network activity | The BridgeTap plugin itself does not initiate network requests and does not upload game coordinates, server names, player identity, or results to the developer |

Reading and analysis mainly occur in the game process memory. If the user exports logs or manually shares history files, the content may contain server names, results, and diagnostic information; the user decides whether to provide it to others.

### 4.2 Chat Commands

| Item | Description |
| --- | --- |
| Information processed | Slash-command text entered by the user in the game, names of registered commands, and processing results |
| Purpose | Locally recognize and dispatch commands registered by plugins, such as `/btr`, `/island`, `/bt`, and `/plg` |
| Storage | The plugin has no separate configuration file and normally does not write commands to a separate database; error information may enter local plugin logs |
| Network activity | The plugin does not initiate network requests and does not upload chat content or command records to the developer |

A command successfully recognized by a plugin is consumed by the local handler and may not be sent to the game server. Chat messages or commands that are not recognized continue to be handled by Minecraft according to its normal mechanisms.

### 4.3 BridgeTap Replays & Islands

| Item | Description |
| --- | --- |
| Information processed | Player name, UUID, skin texture and signature, server name, movement trajectory, coordinates, view angle, body orientation, key or mouse input, block changes, bridging results, game ticks, and related metadata; island files also contain static block data |
| Purpose | Record replays locally, replay bridging attempts in game, save or import replays, display replay HUD information, manage custom islands, and upload a replay when the user explicitly requests it |
| Local location | Configuration, logs, replay directory, island directory, and temporary request files under `%LOCALAPPDATA%\Xelun\plugin\bridgetap-replays\` |
| Network activity | The plugin itself contains no proactive upload function. Only when the user selects “Share online” on the Launcher’s Replays page does the Launcher read and upload the specified `.btreplay` file |

Replay files contain personally identifiable player information and precise game trajectories and may also contain server names. Before uploading, confirm that you have the right to share the content and understand that anyone who obtains the public link can view the replay. Uploading does not automatically delete the original local file.

## 5. Network Scenarios, Third-Party Recipients, and Sharing

We do not sell user personal information. Information is sent to the following recipients only in the scenarios listed below:

| Scenario | Information sent | Recipient | Trigger and purpose |
| --- | --- | --- | --- |
| Minecraft session refresh | Refresh token, session identifiers, and authentication request content | Official Microsoft, Xbox, and Minecraft authentication domains, including `login.live.com`, `login.microsoftonline.com`, `auth.xboxlive.com`, `xsts.auth.xboxlive.com`, and `api.minecraftservices.com` | Direct communication with the appropriate official service, selected by token source, when Lunar Client is launched directly and the session needs refreshing, or when an authentication interface used during Badlion launch requires a refresh |
| Badlion headless session authentication | Minecraft account display name and UUID, session-registration and authentication handshake data derived from the access token, the temporary Lunar session token, Badlion JWT, and network address information associated with Badlion’s `fill_ip` request | Lunar Authenticator (`authenticator.lunarclientprod.com`), the Mojang session server (`sessionserver.mojang.com`), and Badlion Owl Messenger (`owlmessenger.badlion.net`) | When the user chooses to launch Badlion Client, the headless host on the user’s device completes Lunar Client session proof and Badlion token exchange directly; the Launcher developer does not receive this data |
| Lunar Client / Badlion Client local native launch and quick join | Display information for the selected account, encrypted account data, client version and launch configuration, and selected server address | Lunar Client, Badlion Client, and the Lunar Electron native launcher module on the user’s device, together with their official update and runtime-dependency services | When the user starts a client or double-clicks a server for quick join; the Launcher developer does not receive this data |
| Saved-server status checks | Host name or IP address, port, Minecraft status handshake, source IP address, and connection time | The Minecraft server saved in `servers.dat` that the user selects for refresh | When the user opens and refreshes the server list; the request is sent directly from the user’s device to that server |
| Launcher update checks and downloads | IP address, User-Agent, and request path; when the Mainland China source triggers human verification, necessary verification cookies, browser storage, and anti-abuse signals; no additional user configuration is uploaded for downloads | GitHub, optional mirror proxies `GH-Proxy.org`, `chenc.dev`, and `ghp.keleyaa.com`, and the Mainland China update source `bridgetap.bond` (Alibaba Cloud ESA Pages) | When the user manually checks, enables automatic checks, or downloads an update; when the Mainland China source is selected, the update package and its SHA-256 sidecar are downloaded directly from `bridgetap.bond`; if Alibaba Cloud human verification is triggered, the Launcher opens the actual verification page in embedded WebView2 and retries with the necessary cookies after the user confirms continuation |
| Plugin store | IP address, User-Agent, and request path; the selected plugin JAR is downloaded during installation | GitHub and similar GitHub mirror proxies | When the user opens the store, refreshes the catalogue, checks versions, or installs a plugin |
| Player avatars | Java Edition player UUID | `mc-heads.net` and `crafthead.net` | To display the current account’s or another selectable account’s avatar |
| Discord Rich Presence | Local process ID, Discord application ID, fixed title “Xelun Launcher,” current status text, and start time | The local Discord client; if Discord presence is enabled, the card may be shown to Discord friends or viewers | When the feature is not disabled and Discord is running locally; it can be disabled at any time in Settings |
| Overseas replay upload | The complete `.btreplay` file, IP address, request time, and network metadata | `bridgetap.vercel.app` and its hosting infrastructure | When the user selects Share online with the overseas route or when automatic mode first selects overseas |
| Mainland China replay upload | The complete `.btreplay` file, IP address, request time, necessary verification cookies, and anti-abuse signals | `bridgetap.bond` and Alibaba Cloud ESA/EdgeKV and edge security services | When the user selects the Mainland China route, automatic mode falls back to Mainland China, or the upload is retried after human verification |
| User-enabled MCP clients | Depending on the tools called or events subscribed to, may include plugin information, settings, status, and recent events | An AI Agent, local application, or remote MCP client configured by the user | When the user enables the MCP Server and connects a client; the Launcher does not forward this data to the developer |

### 5.1 Public Nature of Uploaded Replays

After an upload completes, the service generates a viewing link containing a unique identifier. The link requires no account login or password and is therefore public or accessible to anyone holding the link. Do not upload player information, server information, chat excerpts, coordinates, or gameplay that you do not want others to view.

### 5.2 Third-Party Processing and Cross-Border Transfers

GitHub, Microsoft, Mojang, Lunar Client, Badlion, Discord, Vercel, Alibaba Cloud, and mirror services may be located outside mainland China, and a Minecraft server selected for status checking or quick join may also be in another jurisdiction. Network requests described above may therefore involve cross-border data transfers. These entities may retain network logs and security records under the laws of their respective jurisdictions. We send, or enable the sending of, only the data necessary to deliver the requested function and do not provide Launcher settings or the local replay library to these services; when Badlion Client is launched, authentication data is sent directly to the Lunar, Mojang, and Badlion services described above and is subsequently processed under each service’s own policies.

The subsequent processing of information by third parties is governed by their own privacy policies and security measures. We encourage users to review the relevant privacy policies before using the corresponding services.

### 5.3 Legal and Security Exceptions

Where required by applicable law, by a lawful request from a court or competent authority, or where necessary to protect users, the public, or the security of the project, we may provide information strictly to the extent lawfully required. The current Launcher does not maintain a centralized user database for receiving such requests; some requests may therefore only be answered by the third-party service that actually holds the relevant data.

## 6. Device Permissions and Their Purposes

| Permission or capability | Purpose | User control |
| --- | --- | --- |
| View process and foreground-window information | Discover Badlion Client, Lunar Client, and Java game windows and inspect the foreground target as requested by MCP | Used only for the local list when injection is not requested; users can reduce use by not injecting or not enabling automatic injection |
| Read local files and installation directories | Locate game clients, Lunar Electron, the client-path cache, account configuration, `servers.dat`, cached server icons, plugins, replays, islands, logs, and theme images | Access is limited to directories needed for the feature; users may delete local data at any time |
| Write local files and configuration | Save settings, statistics, logs, themes, plugins, plugin configuration, the client-path cache, cached server icons, account selection, Lunar account backups, and replays | Users can avoid the corresponding writes by not enabling the relevant function |
| Inject code into a running Java game process | Load BridgeTap, Chat Commands, and BridgeTap Replays to provide local HUD, command handling, and replay features | Users can disable automatic injection, disable a plugin, or avoid using injection |
| Network access | Client launch and runtime acquisition, Minecraft session refresh, Lunar/Badlion session authentication, saved-server status checks, updates, plugin store, avatars, Discord, replay upload, and MCP | Network functions are triggered by settings or user actions; users may restrict them with a firewall |
| Launch local programs | Launch the selected Lunar Client, Badlion Client, or Lunar Electron | Triggered only by a user click or the automatic-launch setting |
| Manage a managed child process | Start the Lunar Electron headless host to launch Badlion Client and terminate that host after Badlion exits, either from the parent process or from the host itself | Triggered only by a Badlion launch; the host is not a persistent background service |
| Write a current-user startup entry | Register a current-user startup entry when the user enables “Launch on startup” | Can be disabled in Launcher settings or Windows startup items |
| Clipboard access | Write content explicitly requested by the user, such as replay share links or diagnostic information | The Launcher does not read clipboard history or perform background clipboard collection |
| Open the system browser or File Explorer | Open external links, author pages, replay viewer pages, or file locations | Triggered only by the relevant user-clicked button |
| Local loopback HTTP and MCP Server | The Launcher interface loads resources through a random local port; after MCP is enabled, local tools and event interfaces become available | MCP is disabled by default; the normal interface server binds only to `127.0.0.1` and uses a temporary token |

### 6.1 MCP Security Notice

The MCP Server is disabled by default and listens on `127.0.0.1` by default. Once enabled, a program that can connect may read or modify some Launcher and plugin configuration, view events, or perform tools exposed by the Launcher.

The current unauthenticated MCP listener is not suitable for direct exposure to a public network or an untrusted local network. If the user changes the listen address to a non-loopback address, the user should use firewall rules, network isolation, and trusted clients to limit access. Risks arising from such configuration are borne by the person configuring it.

## 7. Storage Locations, Retention, and Deletion

### 7.1 Local Storage

The principal local data locations include:

1. `%APPDATA%\Xelun\`: Launcher settings and user-imported theme backgrounds;
2. `%LOCALAPPDATA%\Xelun\logs\`: Launcher, injector, and shared runtime logs;
3. `%LOCALAPPDATA%\Xelun\plugin\<plugin-id>\`: plugin JARs, state, configuration copies, logs, and plugin data;
4. `%LOCALAPPDATA%\Xelun\plugin\bridgetap-replays\data\`: local replays, islands, and related temporary files;
5. `%LOCALAPPDATA%\Xelun\client-launch.json`: the selected launch client and cached Lunar Electron executable path;
6. `%LOCALAPPDATA%\Xelun\server-icons\`: a server-icon cache named with SHA-256 hashes of server addresses;
7. `servers.dat` in the game client configuration directory, plus BridgeTap’s shared configuration at `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties`, local statistics, and history;
8. the Lunar Client/account configuration directory: the user’s existing `settings/game/accounts.json`, the `accounts.json.bak` backup created before an account switch or token refresh, game configuration, and runtime data. The Launcher reads or writes only files necessary for launch, account selection, session authentication, and quick join; and
9. `%LOCALAPPDATA%\Xelun\runtime\badlion-headless-host.js`: the Badlion headless launch and session-authentication script written by the current version; it contains no user tokens.

These locations are stored under the permissions of the current Windows user. The Launcher does not additionally apply full-disk encryption. Security depends on the Windows user account, disk encryption, and file-access controls. Users should enable a Windows sign-in password, device encryption, and reliable malware protection.

### 7.2 Local Retention

1. Settings, themes, playtime statistics, plugin configuration, the client-path cache, and cached server icons are generally retained until the user deletes or resets them, uninstalls the software, or the data is migrated or overwritten by a later version.
2. Ordinary logs are retained until the user deletes or clears them or uninstalls the application. The current version does not promise a fixed automatic expiration period for all local logs.
3. BridgeTap Replays retains replays marked as protected or imported by the user. For ordinary automatic recordings that are neither protected nor imported, when the number exceeds 50, the oldest recordings are deleted first. The user may manually delete any remaining recordings.
4. Island files and replays manually saved or imported by the user remain until the user deletes them.
5. Temporary Lunar session tokens and Badlion JWTs remain only in headless-host memory and are discarded when the host exits. Refreshed Minecraft tokens and `accounts.json.bak` backups follow the retention rules of Lunar Client’s local account file until overwritten, migrated, or deleted by the user.
6. Deleting the Launcher executable does not necessarily remove data in `%APPDATA%\Xelun` or `%LOCALAPPDATA%\Xelun`. For complete removal, users should also delete those directories (including `%LOCALAPPDATA%\Xelun\runtime\config\bridgetap.properties`) and BridgeTap statistics files in the game client directory.

### 7.3 Retention of Uploaded Replays

Uploaded replays are stored in the developer-operated replay viewing service and its cloud storage. The current service configuration uses a soft capacity limit of approximately 950 MiB. When a new upload would exceed that limit, the service deletes the oldest complete replays first, including metadata, chunk data, and queue records.

This is a capacity-eviction mechanism, not a fixed-day retention policy. Therefore:

1. an uploaded replay may be deleted earlier when the capacity threshold is reached;
2. before eviction or a user deletion request, a replay may remain publicly accessible; and
3. we do not promise permanent retention of uploaded replays.

## 8. Data Security Measures

We adopt technical and organizational measures appropriate to the current project’s scale and data risks, including:

1. HTTPS/TLS for network interfaces to reduce eavesdropping and tampering in transit;
2. SHA-256 checksum files for Launcher updates and checksum verification during the update process;
3. returning only display-required account fields to the page and MCP and never returning access or refresh tokens;
4. disabling MCP by default and binding it only to the local loopback address;
5. validating plugin IDs, file paths, configuration keys, and written values to reduce path traversal and unauthorized file overwrite risks;
6. limiting replay uploads to valid `.btreplay` files no larger than 4 MiB and storing cloud data in chunks while validating operation results;
7. isolating plugin and management data by user directory and plugin directory so ordinary third-party plugins cannot read a built-in plugin’s private implementation through public interfaces; and
8. keeping security and error logs local so users can decide whether to export or provide them;
9. redacting recognizable sensitive content such as tokens, UUIDs, IP addresses, local user names, and email addresses from exported logs by default; raw contents are exported only after the user affirmatively selects that option. Whether or not sensitive content is included, an archive may still contain local paths, server host names, plugin data, or other information that cannot be identified reliably; the interface warns users not to share it publicly and recommends sending it privately to the developer for troubleshooting; and
10. writing a server icon into the cache only after PNG signature and size validation, and naming cache files with a digest of the server address rather than the server label or a raw path;
11. keeping temporary Lunar tokens and Badlion JWTs used for Badlion authentication only in headless-host memory rather than Launcher configuration or authentication logs; authentication callback logs record only Boolean diagnostics such as whether a token exists.

No technical measure can guarantee absolute security. If a data security incident affecting users is identified, we will take reasonable measures appropriate to the incident, including restricting access, fixing vulnerabilities, releasing updates, and notifying affected parties where appropriate.

## 9. User Rights

To the extent permitted by applicable law, users have the following rights regarding their information:

### 9.1 Access and Copy

Users may:

1. view local configuration and files in Launcher settings, plugin details, Replays, and Islands pages;
2. copy diagnostic logs through the Launcher’s log-export function;
3. directly view, copy, or back up relevant local files under `%APPDATA%\Xelun`, `%LOCALAPPDATA%\Xelun`, and the game client directory; and
4. view an uploaded replay that remains accessible through its public link.

### 9.2 Correction and Supplementation

Users may directly modify Launcher settings, account selection, themes, plugin configuration, and local files. If information in an uploaded replay is incorrect, the user may delete the incorrect local version and upload it again or contact us to request handling.

### 9.3 Deletion

Users may:

1. delete replays, islands, imported images, and plugin data in the Launcher;
2. delete local logs, configuration, plugin directories, `client-launch.json`, `server-icons`, plugin log directories, and the `accounts.json.bak` file in the Lunar account directory in File Explorer;
3. disable and stop the MCP Server and delete related local session records;
4. disable or bypass automatic recording and delete unprotected replays; and
5. request deletion of a file still stored in the replay service through the contact information in Section 11.

Because replay uploads do not create user accounts, we can usually process deletion requests only using information that uniquely locates the record, such as the share link, replay ID, and upload time. We may not be able to verify that the requester is the original uploader. To prevent unauthorized deletion of others’ content, we may request supporting proof that only the original uploader could provide and that does not involve account passwords or tokens.

### 9.4 Withdrawal of Consent and Disabling Features

Users may withdraw consent or stop the relevant processing by:

1. disabling Discord presence;
2. disabling automatic update checks or mirror-based checks;
3. disabling the MCP Server or changing its listen address and port;
4. disabling automatic recording, automatic injection, or automatic launch;
5. disabling or deleting the relevant built-in or third-party plugins;
6. ceasing to upload replays and requesting deletion of uploaded records where needed; or
7. ceasing to open the plugin store, retrieve avatars, refresh saved-server status, use quick join, or use external account-refresh functions; or
8. cancelling verification when a human-verification page appears, or aborting a Mainland China update download.

Withdrawing consent does not affect processing already completed based on the user’s consent or affirmative action before withdrawal, nor does it affect information that must be processed by law to provide the core local functions.

### 9.5 Restriction or Refusal of Processing

For non-core network functions, users may refuse processing by not enabling the function, turning off the relevant switch, or blocking network access with a firewall. Refusing necessary local processing may make the corresponding feature unavailable. For example, the Launcher cannot discover or inject into a client without reading process information; it cannot directly launch Lunar Client or Badlion Client without reading local session information; it cannot display saved servers or use quick join without reading `servers.dat`; and it cannot generate a public replay link without uploading the replay.

### 9.6 Portability

Users may directly copy and export local configuration, logs, `.btreplay` files, and `.btisland` files. For uploaded replays, visible content can be exported through the original upload file or the public viewing link, but the cloud service does not promise a lossless bulk export interface in the original file format.

### 9.7 Complaints and Appeals

Users who believe that a data processing activity violates this Policy or applicable law may contact us using the information in Section 11. We will record the request, conduct necessary verification, and respond within a reasonable period.

## 10. Cookies, Local Storage, and Embedded Webpages

1. The main Launcher does not use website tracking cookies and does not run advertising or cross-site behavioral tracking technologies.
2. The Launcher interface may use WebView2 local storage for language, interface state, or theme-related settings. The data is stored in the local WebView2 user-data directory.
3. When a Mainland China replay upload or Launcher update download triggers Alibaba Cloud human verification, the Launcher opens the actual `https://bridgetap.bond` page in an embedded WebView2 window. That page may use cookies, browser storage, and anti-abuse scripts necessary to complete security verification. The cookies are stored in the local WebView2 cookie container and, after the user confirms continuation, are used to submit verification and retry the upload or download request to `bridgetap.bond`.
4. The embedded verification page is governed by the website’s own privacy policy. When the user cancels verification or aborts the corresponding download, the Launcher closes the dialog and navigates the verification frame to a blank page. The actual removal time of website cookies in WebView2 remains subject to the site’s cookie expiration rules and WebView2 data-management mechanisms.

## 11. Privacy Requests and Contact Information

Users may contact us through the following channels with questions about this Policy or to exercise rights such as access, correction, deletion, withdrawal of consent, or restriction of processing:

- **Operator:** Xelun Project Maintainer (RareKoKo)
- **Privacy and data protection email:** 2902505215@qq.com
- **Public project:** [GuangDongPerson/bridgetap-launcher](https://github.com/GuangDongPerson/bridgetap-launcher)
- **General issue feedback:** [Submit a GitHub Issue](https://github.com/GuangDongPerson/bridgetap-launcher/issues)

Please send privacy requests to the email address above first. To protect user privacy, do not submit login tokens, refresh tokens, cookies, passwords, full local paths, account-file contents, or other sensitive information in a public Issue. We recommend using “Privacy Request” in the email subject and providing only the request type and necessary non-sensitive facts in the initial communication. If further verification is needed, we will request necessary locating or ownership proof only to a reasonable extent.

We will process the request within the period required by applicable law after verifying the necessary information. If a request is complex or requires further verification, we will inform the requester of the processing status.

If the user’s jurisdiction has a personal-information protection authority, the user may also lodge a complaint with the competent regulator.

## 12. Policy Updates

1. We may update this Policy due to new features, changes in data processing, changes in third-party services, or changes in applicable law.
2. Non-material revisions will update the “Last Updated” date and clarify wording and will not retroactively expand authorizations previously granted by users.
3. For material changes involving new categories of sensitive information, sharing with a new third party, an expanded processing purpose, a changed scope of cross-border transfer, or a substantial impact on user rights, we will give prominent notice before the changes take effect through GitHub Release notes, repository announcements, or application update notes.
4. Where applicable law requires renewed consent for a material change, we will obtain the user’s consent separately before implementation.
5. When the bundled legal-document version changes, the Launcher may require the user to read and confirm the revised User Agreement and Privacy Policy again. If the user declines, the Launcher will stop providing functions that require acceptance of the revised documents.
6. Users may review revisions to this Policy through the repository’s commit history.

## 13. Miscellaneous

1. This Policy is written in Simplified Chinese and is the primary text for understanding how the Launcher processes information. If other language translations are provided, they are for convenience only. To the extent permitted by applicable law, the Simplified Chinese version controls in the event of inconsistency.
2. This Policy does not constitute a commitment regarding the processing activities of third-party services and does not alter the effect of existing agreements between users and those third-party services.
3. Matters not specified or covered by this Policy are governed by applicable law and the agreement between the user and the relevant service.
