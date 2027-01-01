//! What only Windows has: answering the page's requests from the cache, the tray icon, the window's place.

use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use tao::{
    dpi::LogicalSize,
    event_loop::EventLoopProxy,
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Icon, Theme, Window, WindowBuilder},
};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler, take_pwstr};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, RECT},
        Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
        UI::{
            Shell::{SHCreateMemStream, SetCurrentProcessExplicitAppUserModelID, ShellExecuteW},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetWindowPlacement, WINDOWPLACEMENT,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};
use wry::{MemoryUsageLevel, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use crate::{
    BACKGROUND, Msg,
    cache::{self, Cache, Kind, ORIGIN, Reply},
    is_ours, run, update,
};

type Pending = Rc<RefCell<HashMap<u64, (ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2Deferral)>>>;

pub fn start() {
    // the name Windows groups the taskbar button and the media controls under
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("Fewmet.TrackerPlayer")) };

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [first, app] = &args[..]
        && first == update::APPLY
    {
        return update::apply(Path::new(app));
    }

    // a second start only brings the first one forward
    // kept in a variable: freeing it before GetLastError could change the answer
    let name = HSTRING::from(own_name("TrackerPlayerShow"));
    let show = unsafe { CreateEventW(None, false, false, &name) };
    if let Ok(show) = show
        && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS
    {
        unsafe {
            let _ = AllowSetForegroundWindow(u32::MAX);
            let _ = SetEvent(show);
        }
        return;
    }

    let after_update = args.first().is_some_and(|a| a == update::APPLIED);
    let Ok(status) = update::at_start(&data_dir().join("update"), after_update) else { return };

    if let Err(err) = run(status, |proxy| listen(proxy, show.ok().map(|h| h.0 as isize))) {
        let text = HSTRING::from(format!(
            "Tracker Player couldn't start.\n\nIt needs Microsoft Edge WebView2, which comes with Windows 11. \
             On Windows 10, install it from Microsoft and try again.\n\n{err}"
        ));
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        unsafe { MessageBoxW(None, &text, w!("Tracker Player"), MB_ICONERROR) };
    }
}

/// A name other copies of the app can find. A copy with its own data folder (tests) is separate.
pub fn own_name(name: &str) -> String {
    format!("Local\\{name}{}", std::env::var("TRACKER_PLAYER_DATA").unwrap_or_default().replace(['\\', '/', ':'], "-"))
}

pub fn page_script() -> &'static str {
    include_str!("app.js")
}

pub fn hwnd(window: &Window) -> HWND {
    HWND(window.hwnd() as _)
}

pub struct Page {
    pub view: WebView,
    pending: Pending,
}

impl Page {
    pub fn open(
        builder: WebViewBuilder, window: &Window, cache: &Arc<Cache>, proxy: &EventLoopProxy<Msg>,
    ) -> Result<Page, Box<dyn std::error::Error>> {
        let view = builder
            .with_theme(wry::Theme::Dark)
            .with_navigation_handler(|url| {
                let ours = url == "about:blank" || is_ours(&url);
                if !ours {
                    open_in_browser(&url);
                }
                ours
            })
            .build(window)?;
        let pending = Pending::default();
        intercept(&view, cache, proxy, &pending)?;
        view.load_url(&format!("{ORIGIN}/"))?;
        Ok(Page { view, pending })
    }

    pub fn reload(&self) {
        let _ = self.view.reload();
    }

    pub fn set_hidden(&self, hide: bool) {
        let _ = self.view.set_visible(!hide);
        let level = if hide { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal };
        let _ = self.view.set_memory_usage_level(level);
    }

    pub fn reply(&self, id: u64, reply: Option<Reply>) {
        if let Some((args, deferral)) = self.pending.borrow_mut().remove(&id) {
            if let Some(reply) = reply {
                let _ = respond(&self.view, &args, &reply);
            }
            // without a response the request simply goes on to the site
            let _ = unsafe { deferral.Complete() };
        }
    }
}

/// Hands every request the cache knows to a worker thread and lets the rest through.
fn intercept(
    webview: &WebView,
    cache: &Arc<Cache>,
    proxy: &EventLoopProxy<Msg>,
    pending: &Pending,
) -> windows::core::Result<()> {
    let core = webview.webview();
    let (cache, proxy, pending) = (cache.clone(), proxy.clone(), pending.clone());
    let mut next_id = 0;

    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let request = unsafe { args.Request()? };
        if read_string(|s| unsafe { request.Method(s) })? != "GET" {
            return Ok(());
        }
        let url = read_string(|s| unsafe { request.Uri(s) })?;
        let Some((kind, key)) = cache::classify(&url) else { return Ok(()) };
        let headers = unsafe { request.Headers()? };
        let range = read_string(|s| unsafe { headers.GetHeader(w!("Range"), s) }).ok();

        if kind == Kind::Audio {
            let _ = proxy.send_event(Msg::Asked(key.clone()));
        }

        next_id += 1;
        let id = next_id;
        pending.borrow_mut().insert(id, (args.clone(), unsafe { args.GetDeferral()? }));
        let (cache, proxy) = (cache.clone(), proxy.clone());
        std::thread::spawn(move || {
            let reply = cache.answer(kind, &key, range.as_deref());
            let _ = proxy.send_event(Msg::Reply(id, reply));
        });
        Ok(())
    }));

    unsafe {
        let filter = HSTRING::from(format!("{ORIGIN}/*"));
        #[allow(deprecated)]
        core.AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        core.add_WebResourceRequested(&handler, &mut 0)
    }
}

fn respond(webview: &WebView, args: &ICoreWebView2WebResourceRequestedEventArgs, reply: &Reply) -> windows::core::Result<()> {
    unsafe {
        let stream = SHCreateMemStream(Some(&reply.body));
        let response = webview.environment().CreateWebResourceResponse(
            stream.as_ref(),
            reply.status.into(),
            w!("OK"),
            &HSTRING::from(&reply.headers),
        )?;
        args.SetResponse(&response)
    }
}

fn read_string(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> windows::core::Result<String> {
    let mut out = PWSTR::null();
    get(&mut out)?;
    Ok(take_pwstr(out))
}

pub fn open_in_browser(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    }
}

fn listen(proxy: &EventLoopProxy<Msg>, show_signal: Option<isize>) {
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            let _ = p.send_event(Msg::Show);
        }
    }));
    if let Some(signal) = show_signal {
        let p = proxy.clone();
        std::thread::spawn(move || {
            let signal = windows::Win32::Foundation::HANDLE(signal as _);
            while unsafe { WaitForSingleObject(signal, INFINITE) }.0 == 0 {
                let _ = p.send_event(Msg::Show);
            }
        });
    }
}

pub fn tray_icon(builder: TrayIconBuilder) -> Result<TrayIconBuilder, tray_icon::BadIcon> {
    Ok(builder.with_menu_on_left_click(false).with_icon(tray_icon::Icon::from_resource(1, None)?))
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TRACKER_PLAYER_DATA") {
        return dir.into();
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("TrackerPlayer")
}

// ---- window size and place, kept between starts ----

pub fn open_window(target: &tao::event_loop::EventLoop<Msg>, dir: &Path) -> Result<Window, Box<dyn std::error::Error>> {
    let saved: Vec<i32> = fs::read_to_string(dir.join("window.txt"))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();

    let window = WindowBuilder::new()
        .with_title("Tracker Player")
        .with_theme(Some(Theme::Dark))
        .with_background_color(BACKGROUND)
        .with_window_icon(Some(Icon::from_resource(1, None)?))
        .with_min_inner_size(LogicalSize::new(360.0, 560.0))
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_visible(false)
        .build(target)?;

    let color = u32::from_le_bytes([BACKGROUND.0, BACKGROUND.1, BACKGROUND.2, 0]);
    let hwnd = HWND(window.hwnd() as _);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const color).cast(), 4) };

    if let ([x, y, width, height, maximized], Some(mut place)) = (&saved[..], placement(&window)) {
        // 1.1.1 and older saved the whole screen as the small size, and a window that is as big small
        // as it is maximized keeps its round corners when it is maximized
        let fills_screen = target.available_monitors().any(|m| *width >= m.size().width as i32 && *height + 100 >= m.size().height as i32);
        let small = place.rcNormalPosition;
        let (x, y, width, height) =
            if fills_screen { (x + 60, y + 60, small.right - small.left, small.bottom - small.top) } else { (*x, *y, *width, *height) };
        // for a screen that has since been unplugged, Windows moves the window to one that is there
        place.rcNormalPosition = RECT { left: x, top: y, right: x + width, bottom: y + height };
        place.showCmd = if *maximized == 1 { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL }.0 as u32;
        if width > 0 && height > 0 {
            let _ = unsafe { SetWindowPlacement(hwnd, &place) };
        }
    }
    window.set_visible(true);
    Ok(window)
}

fn placement(window: &Window) -> Option<WINDOWPLACEMENT> {
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(HWND(window.hwnd() as _), &mut place) }.ok()?;
    Some(place)
}

pub fn save_window(window: &Window, dir: &Path) {
    if window.is_minimized() || !window.is_visible() {
        return;
    }
    // the size it goes back to when it isn't maximized, not the size on screen
    let Some(place) = placement(window) else { return };
    let small = place.rcNormalPosition;
    let (width, height) = (small.right - small.left, small.bottom - small.top);
    let line = format!("{} {} {width} {height} {}", small.left, small.top, window.is_maximized() as i32);
    let _ = fs::write(dir.join("window.txt"), line);
}
