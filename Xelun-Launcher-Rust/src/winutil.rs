//! The two shell actions the launcher needs: open a folder in Explorer, and restart itself elevated.
//!
//! Both are `ShellExecuteW`, which is what the old `shell.openPath` and the elevation path ended up
//! calling anyway. No new dependency, and the same UAC prompt as before.
//!
//! 启动器需要的两个外壳动作：在资源管理器里打开目录，以及以管理员身份重启自己。
//!
//! 两者都是 `ShellExecuteW`——旧代码的 `shell.openPath` 与提权路径最终也是调它。不引新依赖，
//! UAC 提示与以前一样。

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Open a URL in the user's default browser.
///
/// <p>`ShellExecuteW` resolves a URL through the shell's protocol handler. That is what Electron's
/// `shell.openExternal` did, and it is why an
/// `https://` link must never be navigated inside the embedded view — the app would become a browser
/// with no address bar and no way back.
///
/// 用用户默认浏览器打开一个 URL。
///
/// <p>`ShellExecuteW` 会通过外壳的协议处理器解析 URL。这正是
/// Electron 的 `shell.openExternal` 做的事，也是 `https://` 链接绝不能在嵌入式视图里导航的原因——
/// 那样应用就变成了一个没有地址栏、也退不回来的浏览器。
pub fn open_external(url: &str) {
    let target = wide(url);
    let verb = wide("open");
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Show `path` in Explorer: open directories themselves and select files in their parent folder.
///
/// The reliable route is Explorer's own command line, with only the path quoted:
/// `explorer.exe /select,"C:\...\file"`. The `/select,` switch must stay outside those quotes.
/// `SHOpenFolderAndSelectItems` proved unreliable when called from the WebView event-loop thread:
/// it could return `S_OK` while Explorer silently landed on Home/Desktop, so the CLI is the primary
/// path and the shell PIDL helpers remain only as a fallback when `explorer.exe` cannot be spawned.
///
/// 在资源管理器中显示路径：目录直接打开，文件则打开其父目录并选中。页面传来的子目录路径使用
/// 正斜杠，进入这里后先统一为 Windows 路径分隔符，再交给 explorer.exe，避免它解析失败后退回
/// 桌面或文档。
pub fn reveal(path: &Path) -> Result<(), String> {
    let normalized = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
    let path = normalized.as_path();
    if !path.exists() {
        // The file was removed or renamed after the page rendered. Open its containing directory,
        // while preserving the `missing` result so the UI can explain what happened.
        if let Some(parent) = path.parent().filter(|parent| parent.is_dir()) {
            let _ = explorer_open(parent).or_else(|_| shell_open_folder(parent));
            return Err("missing".into());
        }
        return Err("missing".into());
    }

    if explorer_open(path).is_ok() {
        return Ok(());
    }

    let result = if path.is_dir() {
        shell_open_folder(path)
    } else {
        shell_select_file(path)
    };
    if result.is_ok() {
        return Ok(());
    }
    result
}

/// Opens a directory PIDL in Explorer.
fn shell_open_folder(folder: &Path) -> Result<(), String> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{ILFree, SHOpenFolderAndSelectItems, SHParseDisplayName};

    let name = wide(&folder.to_string_lossy());
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let owned = hr.is_ok() && hr != windows::Win32::Foundation::S_FALSE;
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        let result = SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None)
            .and_then(|()| {
                if pidl.is_null() {
                    return Err(windows::core::Error::from_win32());
                }
                SHOpenFolderAndSelectItems(pidl, None, 0)
            });
        if !pidl.is_null() {
            ILFree(Some(pidl));
        }
        if owned {
            CoUninitialize();
        }
        result.map_err(|_| "shell-open".to_string())
    }
}

/// Opens the containing directory and selects the file using its child PIDL.
fn shell_select_file(target: &Path) -> Result<(), String> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{ILFree, SHOpenFolderAndSelectItems, SHParseDisplayName};

    let parent = target.parent().filter(|parent| parent.is_dir()).ok_or("shell-parse")?;
    let parent_name = wide(&parent.to_string_lossy());
    let target_name = wide(&target.to_string_lossy());
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let owned = hr.is_ok() && hr != windows::Win32::Foundation::S_FALSE;
        let mut parent_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        let mut target_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        let result = SHParseDisplayName(PCWSTR(parent_name.as_ptr()), None, &mut parent_pidl, 0, None)
            .and_then(|()| SHParseDisplayName(
                PCWSTR(target_name.as_ptr()), None, &mut target_pidl, 0, None,
            ))
            .and_then(|()| {
                if parent_pidl.is_null() || target_pidl.is_null() {
                    return Err(windows::core::Error::from_win32());
                }
                let child = windows::Win32::UI::Shell::ILFindLastID(target_pidl);
                if child.is_null() {
                    return Err(windows::core::Error::from_win32());
                }
                SHOpenFolderAndSelectItems(parent_pidl, Some(&[child as *const ITEMIDLIST]), 0)
            });
        if !target_pidl.is_null() {
            ILFree(Some(target_pidl));
        }
        if !parent_pidl.is_null() {
            ILFree(Some(parent_pidl));
        }
        if owned {
            CoUninitialize();
        }
        result.map_err(|_| "shell-open".to_string())
    }
}

/// Explorer fallback: open a directory itself, or select a file without quoting the switch.
fn explorer_open(target: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let arg = explorer_argument(target)?;
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|_| "shell-open".to_string())
}

/// Explorer's raw argument. The switch stays outside the quotes; quoting `/select,` together with
/// the path is what used to make Explorer fall back to Desktop/Documents.
fn explorer_argument(target: &Path) -> Result<String, String> {
    // The page identifies nested files with a forward slash (`defaults/Fall Island.btisland`).
    // Windows APIs accept that mixed separator, but explorer.exe's `/select` parser does not: it
    // silently falls back to Desktop/Documents. Normalize before building the command line.
    // 页面用正斜杠标识子目录文件；Windows API 能接受，但 explorer.exe 的 `/select` 解析会失败并
    // 退回桌面/文档。构造命令行前必须先统一成反斜杠。
    let text = target.to_string_lossy().replace('/', "\\");
    if text.contains('"') || text.contains('\n') {
        return Err("shell-open".into());
    }
    Ok(if target.is_dir() {
        format!("\"{text}\"")
    } else {
        format!("/select,\"{text}\"")
    })
}

/// The shell's Open dialog, filtered to one extension. `None` means the user cancelled.
///
/// <p>Electron got this for free from `dialog.showOpenDialog`; the replacement is the same dialog
/// Windows has had since 1995, reached without COM initialisation on this thread (which matters —
/// the event loop thread never calls `CoInitializeEx`, so `IFileOpenDialog` would fail here).
///
/// 外壳的"打开"对话框，按扩展名过滤。`None` 表示用户取消。
///
/// <p>Electron 从 `dialog.showOpenDialog` 免费得到它；替代品是 Windows 从 1995 年就有的同一个对话框，
/// 而且不需要在这个线程上初始化 COM（这一点很要紧——事件循环线程从不调 `CoInitializeEx`，
/// `IFileOpenDialog` 在这里会直接失败）。
pub fn pick_file(
    owner: Option<HWND>,
    title: &str,
    label: &str,
    extension: &str,
) -> Option<std::path::PathBuf> {
    pick_file_pattern(owner, title, label, &format!("*.{extension}"))
}

/// Choose one of the still-image formats the embedded Chromium can decode.
/// 选择内嵌 Chromium 能解码的静态图片格式之一。
pub fn pick_image(owner: Option<HWND>, title: &str) -> Option<std::path::PathBuf> {
    pick_file_pattern(
        owner,
        title,
        "图片文件",
        "*.png;*.jpg;*.jpeg;*.webp;*.bmp",
    )
}

fn pick_file_pattern(
    owner: Option<HWND>,
    title: &str,
    label: &str,
    pattern: &str,
) -> Option<std::path::PathBuf> {
    let mut buffer = [0u16; 1024];
    // The filter is a run of NUL-terminated pairs ending in a double NUL: label, pattern, label,
    // pattern, then an empty string twice. Getting the count wrong here is how the dialog ends up
    // showing every file or no files at all.
    // 过滤器是若干 NUL 结尾的成对字符串，末尾再加一个空串：标签、模式、标签、模式……最后两个空串。
    // 这里的项数算错，就是对话框显示全部文件或者什么都不显示的原因。
    //
    // The label is a parameter rather than a constant because this dialog now serves two unrelated
    // file kinds: a `.jar` is 插件文件, a `.btreplay` / `.btisland` is a recording. Hard-coding one
    // of them tells the user to pick the wrong thing.
    // 标签做成参数而不是常量，因为这个对话框现在服务两类互不相干的文件：`.jar` 是插件文件，
    // `.btreplay` / `.btisland` 是录像。写死其中一个，等于在让用户挑错东西。
    let filter_text: Vec<u16> = format!(
        "{label} ({pattern})\0{pattern}\0所有文件 (*.*)\0*.*\0\0",
        label = label,
        pattern = pattern
    )
    .encode_utf16()
    .collect();
    let title_wide = wide(title);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner.unwrap_or_default(),
        lpstrFilter: PCWSTR(filter_text.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: PCWSTR(title_wide.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let accepted = unsafe { GetOpenFileNameW(&mut ofn) };
    if !accepted.as_bool() {
        return None;
    }
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(0);
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
}

/// Restart elevated, then let the caller exit. Returns false when UAC was refused.
/// 以管理员身份重启，然后由调用方退出。用户取消 UAC 时返回 false。
pub fn relaunch_elevated() -> bool {
    match std::env::current_exe() {
        Ok(exe) => run_elevated(&exe),
        Err(_) => false,
    }
}

/// Start `path` through the shell's `runas` verb — the only way to launch something whose manifest
/// demands administrator while this process is not elevated.
///
/// <p>A plain `CreateProcess` on such a file fails with `ERROR_ELEVATION_REQUIRED` (740), which is
/// what the update installer hit: the published launcher is marked `requireAdministrator`, this
/// process is not. Going through the shell is not a workaround — it is the request for consent, and
/// with consent refused the answer is an error rather than a half-finished update.
///
/// <p>The call blocks until the consent dialog is answered, so it must not run on the UI thread.
///
/// 用 shell 的 `runas` 动词启动 `path`——当本进程没有提权、而目标的清单要求管理员时，这是唯一的启动方式。
///
/// <p>直接 `CreateProcess` 这种文件会失败于 `ERROR_ELEVATION_REQUIRED`（740），这正是更新安装撞上的：
/// 已发布的启动器标着 `requireAdministrator`，而本进程没有。走 shell 不是绕路——那是在请求同意，
/// 用户拒绝时得到的是一个错误，而不是一个做到一半的更新。
///
/// <p>这个调用会一直阻塞到同意框被回答，所以不能跑在界面线程上。
pub fn run_elevated(path: &std::path::Path) -> bool {
    let target = wide(&path.to_string_lossy());
    let verb = wide("runas");
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value > 32 on success; anything below is an error code.
    // ShellExecuteW 成功时返回值大于 32，小于等于 32 都是错误码。
    result.0 as usize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_select_keeps_the_switch_outside_the_quotes() {
        let file = Path::new(
            r"C:\Users\Example User\AppData\Local\Xelun\plugin\bridgetap-replays\data\islands/defaults/Fall Island.btisland",
        );
        assert_eq!(
            explorer_argument(file).unwrap(),
            r#"/select,"C:\Users\Example User\AppData\Local\Xelun\plugin\bridgetap-replays\data\islands\defaults\Fall Island.btisland""#
        );
    }

    #[test]
    fn explorer_directory_argument_is_quoted_as_a_whole_path() {
        let folder = std::env::temp_dir();
        assert_eq!(
            explorer_argument(&folder).unwrap(),
            format!("\"{}\"", folder.to_string_lossy())
        );
    }
}
