//! What the app needs from Windows itself: one copy at a time, the window's place, the tray, links and the clipboard.

use super::Msg;
use crate::update;
use std::{fs, path::{Path, PathBuf}};
use tao::{dpi::LogicalSize, event_loop::{EventLoop, EventLoopProxy}, platform::windows::{IconExtWindows, WindowExtWindows}, window::{Icon, Theme, Window, WindowBuilder}};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem}};
use windows::{Win32::{Foundation::*, Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute}, System::{DataExchange::*, Memory::*, Registry::*, Threading::*}, UI::{Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW}, WindowsAndMessaging::*}}, core::*};

/// None when this start has nothing to do: another copy came forward, or an update is being put in.
pub fn begin() -> Option<(isize, update::Status)> {
    // the name Windows groups the taskbar button and the media controls under
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("Fewmet.TrackerPlayer")) };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [first, app] = &args[..] && first == update::APPLY { update::apply(Path::new(app)); return None; }
    // a link of the app's own is handed to the copy that runs
    if let Some(link) = args.first().and_then(|a| a.to_str()).filter(|a| a.starts_with("trackerplayer://")) { let _ = fs::write(link_file(), link); }
    // kept in a variable: freeing it before GetLastError could change the answer
    let name = HSTRING::from(own_name("TrackerPlayerShow"));
    let show = unsafe { CreateEventW(None, false, false, &name) };
    if let Ok(show) = show && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = AllowSetForegroundWindow(u32::MAX); let _ = SetEvent(show); }
        return None;
    }
    let status = update::at_start(&data_dir().join("update"), args.first().is_some_and(|a| a == update::APPLIED)).ok()?;
    Some((show.map_or(0, |s| s.0 as isize), status))
}
/// Set TRACKER_PLAYER_TRIAL while building for a copy to try out: it keeps its files apart from the installed app's, and both can be open.
const TRIAL: &str = if option_env!("TRACKER_PLAYER_TRIAL").is_some() { "Trial" } else { "" };
/// A name other copies of the app can find. A copy with its own data folder (tests) is separate.
pub fn own_name(name: &str) -> String { format!("Local\\{name}{TRIAL}{}", std::env::var("TRACKER_PLAYER_DATA").unwrap_or_default().replace(['\\', '/', ':'], "-")) }
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TRACKER_PLAYER_DATA") { return dir.into(); }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(format!("TrackerPlayer{TRIAL}"))
}
pub fn hwnd(window: &Window) -> HWND { HWND(window.hwnd() as _) }
pub fn sorry(text: &str) { unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Tracker Player"), MB_ICONERROR) }; }
pub fn open_in_browser(url: &str) { if url.starts_with("https://") || url.starts_with("http://") { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) }; } }

pub fn listen(proxy: &EventLoopProxy<Msg>, show: isize) {
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = p.send_event(Msg::Show); }));
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| drop(p.send_event(Msg::Menu(e.id.0))))));
    if show != 0 {
        let p = proxy.clone();
        std::thread::spawn(move || while unsafe { WaitForSingleObject(HANDLE(show as _), INFINITE) }.0 == 0 { let _ = p.send_event(Msg::Show); });
    }
}
pub fn tray(discord: Option<&CheckMenuItem>, update: &MenuItem) -> std::result::Result<TrayIcon, Box<dyn std::error::Error>> {
    let item = |id: &str, text: &str| MenuItem::with_id(id, text, true, None);
    let menu = Menu::new();
    menu.append_items(&[&item("open", "Open"), &PredefinedMenuItem::separator(), &item("play", "Play/Pause"), &item("next", "Next"), &item("back", "Back"), &PredefinedMenuItem::separator()])?;
    if let Some(discord) = discord { menu.append(discord)?; }
    menu.append_items(&[&item("clear", "Clear downloaded songs"), update, &PredefinedMenuItem::separator(), &item("quit", "Quit")])?;
    Ok(TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Tracker Player").with_menu_on_left_click(false).with_icon(tray_icon::Icon::from_resource(1, None)?).build()?)
}

pub fn open_window(target: &EventLoop<Msg>, dir: &Path) -> std::result::Result<Window, Box<dyn std::error::Error>> {
    let window = WindowBuilder::new().with_title("Tracker Player").with_theme(Some(Theme::Dark)).with_background_color((5, 9, 6, 255)).with_window_icon(Some(Icon::from_resource(1, None)?))
        .with_min_inner_size(LogicalSize::new(820.0, 560.0)).with_inner_size(LogicalSize::new(1280.0, 820.0)).with_visible(false).build(target)?;
    let saved: Vec<i32> = fs::read_to_string(dir.join("window.txt")).unwrap_or_default().split_whitespace().filter_map(|n| n.parse().ok()).collect();
    if let (&[x, y, width, height, maximized], Some(mut place)) = (&saved[..], placement(&window)) && width > 0 && height > 0 {
        // a window that is as big small as it is maximized keeps its round corners when it is maximized
        let fills = target.available_monitors().any(|m| width >= m.size().width as i32 && height + 100 >= m.size().height as i32);
        let small = place.rcNormalPosition;
        let (x, y, width, height) = if fills { (x + 60, y + 60, small.right - small.left, small.bottom - small.top) } else { (x, y, width, height) };
        // for a screen that has since been unplugged, Windows moves the window to one that is there
        place.rcNormalPosition = RECT { left: x, top: y, right: x + width, bottom: y + height };
        place.showCmd = if maximized == 1 { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL }.0 as u32;
        let _ = unsafe { SetWindowPlacement(hwnd(&window), &place) };
    }
    Ok(window)
}
/// The title bar takes the colour of the page.
pub fn color_bar(window: &Window, color: u32) {
    let turned = color >> 16 & 255 | color & 0xFF00 | (color & 255) << 16;
    let _ = unsafe { DwmSetWindowAttribute(hwnd(window), DWMWA_CAPTION_COLOR, (&raw const turned).cast(), 4) };
}
fn placement(window: &Window) -> Option<WINDOWPLACEMENT> {
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(window), &mut place) }.ok()?;
    Some(place)
}
pub fn save_window(window: &Window, dir: &Path) {
    if window.is_minimized() || !window.is_visible() { return; }
    // the size it goes back to when it isn't maximized, not the size on screen
    let Some(place) = placement(window) else { return };
    let small = place.rcNormalPosition;
    let _ = fs::write(dir.join("window.txt"), format!("{} {} {} {} {}", small.left, small.top, small.right - small.left, small.bottom - small.top, i32::from(window.is_maximized())));
}

pub fn copy(text: &str) -> bool {
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    put_on_clipboard(&[(13, &wide)]) // 13 is text
}
/// The picture itself, and as a PNG for the programs that ask for one.
pub fn copy_picture(png: &[u8], from: &super::pictures::Pixels) -> bool {
    let mut plain = Vec::with_capacity(40 + from.bytes.len());
    for n in [40, from.w, from.h, 1 | 32 << 16, 0, from.bytes.len() as u32, 0, 0, 0, 0] { plain.extend(n.to_le_bytes()); }
    for row in from.bytes.chunks_exact(from.w as usize * 4).rev() { plain.extend(row); }
    let own = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    put_on_clipboard(&[(own, png), (8, &plain)]) // 8 is a picture without any compression
}
fn put_on_clipboard(all: &[(u32, &[u8])]) -> bool {
    unsafe {
        if OpenClipboard(None).is_err() { return false; }
        let done = (|| -> Result<()> {
            EmptyClipboard()?;
            for (kind, bytes) in all {
                let room = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
                let to = GlobalLock(room) as *mut u8;
                if to.is_null() { return Err(Error::from_thread()); }
                to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                let _ = GlobalUnlock(room);
                SetClipboardData(*kind, Some(HANDLE(room.0)))?;
            }
            Ok(())
        })().is_ok();
        let _ = CloseClipboard();
        done
    }
}
/// Whether Windows has any connection at all.
pub fn online() -> bool {
    #[cfg(debug_assertions)]
    // the test machine has no network of its own, so a file in the data folder says it
    { return !data_dir().join("offline").exists(); }
    #[cfg(not(debug_assertions))]
    {
    let mut kind = Default::default();
    unsafe { windows::Win32::Networking::WinInet::InternetGetConnectedState(&mut kind, None) }.is_ok()
    }
}
/// Free bytes on the drive a folder is on.
pub fn room(folder: &Path) -> u64 {
    let mut free = 0;
    let _ = unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) };
    free
}
pub fn downloads_folder() -> Option<PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath}};
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.0 as _));
        path.filter(|p| p.is_dir())
    }
}
pub fn show_in_folder(file: &Path) {
    let text = HSTRING::from(format!("/select,\"{}\"", file.display()));
    unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), &text, PCWSTR::null(), SW_SHOWNORMAL) };
}
/// 64 letters nobody can guess.
pub fn random() -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut bytes = [0u8; 32];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then(|| crate::net::hexed(&bytes))
}
/// Links that begin with trackerplayer:// open this app, for this user only.
pub fn take_links() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let set = |key: &str, name: &str, text: &str| {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\Classes\trackerplayer{key}")), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) }.is_ok()
    };
    set("", "", "URL:Tracker Player") && set("", "URL Protocol", "") && set(r"\shell\open\command", "", &format!("\"{}\" \"%1\"", exe.display()))
}
fn link_file() -> PathBuf { data_dir().join("link.txt") }
/// The link another copy of the app was started with, once.
pub fn passed_link() -> Option<String> { let text = fs::read_to_string(link_file()).ok()?; let _ = fs::remove_file(link_file()); Some(text) }
/// "Windows 11 (26100)", for reports.
pub fn windows_version() -> String {
    let (mut text, mut size) = ([0u16; 32], 64u32);
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    let build = if read.is_ok() { String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]) } else { String::new() };
    format!("Windows {} ({build})", if build.parse().unwrap_or(0) >= 22000 { 11 } else { 10 })
}
