//! What only the Mac has: the page loaded from memory under the site's address, songs under tp://,
//! the menus at the top of the screen, and the window's place.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{Arc, Mutex},
};

use objc2_foundation::{NSString, NSURL};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::{EventLoop, EventLoopProxy},
    platform::macos::WindowBuilderExtMacOS,
    window::{Theme, Window, WindowBuilder},
};
use tray_icon::{
    TrayIconBuilder,
    menu::{
        Menu, MenuItem, PredefinedMenuItem, Submenu,
        accelerator::{Accelerator, Code, Modifiers},
    },
};
use wry::{BackgroundThrottlingPolicy, WebView, WebViewBuilder, WebViewExtMacOS, http::Response};

use crate::{
    BACKGROUND, Msg,
    cache::{self, Cache, Kind, ORIGIN, Reply},
    discord::quote,
    is_ours, run,
    update::Status,
};

pub fn start() {
    // macOS itself keeps a second copy from opening
    if let Err(err) = run(Status::Idle, |_| app_menu()) {
        eprintln!("Tracker Player couldn't start: {err}");
        std::process::exit(1);
    }
}

/// A script for the page, set while building to test on a Mac nobody is sitting at. A normal build has none.
const TEST: Option<&str> = option_env!("TRACKER_PLAYER_TEST");

pub fn page_script() -> String {
    let app = include_str!("app.js").replace("Windows app", "Mac app");
    format!("{}\n{app}\n{}", include_str!("mac.js"), TEST.unwrap_or_default())
}

pub struct Page {
    pub view: WebView,
    cache: Arc<Cache>,
    /// the next page load is the app's own
    ours: Rc<Cell<bool>>,
}

impl Page {
    pub fn open(
        builder: WebViewBuilder, window: &Window, cache: &Arc<Cache>, proxy: &EventLoopProxy<Msg>,
    ) -> Result<Page, Box<dyn std::error::Error>> {
        let ours = Rc::new(Cell::new(false));
        let view = builder
            // the next song has to start with the window closed too
            .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
            .with_navigation_handler(watch_address(proxy.clone(), ours.clone()))
            .with_asynchronous_custom_protocol("tp".into(), {
                let (cache, proxy) = (cache.clone(), Mutex::new(proxy.clone()));
                move |_, request, responder| {
                    let path = request.uri().path_and_query().map_or("", |p| p.as_str());
                    let Some((Kind::Audio, key)) = cache::classify(&format!("{ORIGIN}{path}")) else {
                        return responder.respond(response(None));
                    };
                    let _ = proxy.lock().unwrap().send_event(Msg::Asked(key.clone()));
                    let range = request.headers().get("range").and_then(|r| r.to_str().ok()).map(String::from);
                    let cache = cache.clone();
                    std::thread::spawn(move || {
                        let reply = cache.answer(Kind::Audio, &key, range.as_deref());
                        responder.respond(response(reply.or_else(|| cache.piece(&key, range.as_deref()?))));
                    });
                }
            })
            .build(window)?;
        let page = Page { view, cache: cache.clone(), ours };
        page.reload();
        Ok(page)
    }

    /// Puts the page saved on disk in the window, as if it came from `url`.
    pub fn load(&self, url: &str) {
        self.ours.set(true);
        match (self.cache.whole_page(), NSURL::URLWithString(&NSString::from_str(url))) {
            (Some(html), Some(base)) => {
                unsafe { self.view.webview().loadHTMLString_baseURL(&NSString::from_str(&html), Some(&base)) };
            }
            _ => drop(self.view.load_url(url)),
        }
    }

    pub fn reload(&self) {
        self.load(&format!("{ORIGIN}/"));
    }

    /// The web view notices by itself.
    pub fn set_hidden(&self, _hide: bool) {}

    pub fn reply(&self, id: u64, reply: Option<Reply>) {
        let text = reply.and_then(|r| Some((r.status, header(&r.headers, "Content-Type"), String::from_utf8(r.body).ok()?)));
        let (status, ctype, body) = text.filter(|t| (200..600).contains(&t.0)).unwrap_or_default();
        let _ = self.view.evaluate_script(&format!("window.appAnswer?.({id}, {status}, {}, {})", quote(&ctype), quote(&body)));
    }
}

/// Decides about every page the window or a frame in it is sent to.
fn watch_address(proxy: EventLoopProxy<Msg>, ours: Rc<Cell<bool>>) -> impl Fn(String) -> bool {
    let current = RefCell::new(String::new());
    move |url| {
        // the lyrics' Genius frame is written by the page itself
        if url.starts_with("about:") {
            return true;
        }
        if !is_ours(&url) {
            open_in_browser(&url);
            return false;
        }
        let mut current = current.borrow_mut();
        let base = |url: &str| url.split('#').next().map(String::from);
        let only_moves = url.contains('#') && url != *current && base(&url) == base(&current);
        if ours.take() || only_moves {
            *current = url;
            return true;
        }
        if let Some((Kind::Shell, key)) = cache::classify(&url)
            && key == "/"
        {
            let _ = proxy.send_event(Msg::Load(url));
            return false;
        }
        true
    }
}

/// True when the message was the page asking for data, see mac.js.
pub fn page_asks(message: &str, cache: &Arc<Cache>, proxy: &EventLoopProxy<Msg>) -> bool {
    if let (Some(_), Some(line)) = (TEST, message.strip_prefix("test:")) {
        use std::io::Write;
        let file = fs::OpenOptions::new().create(true).append(true).open("/tmp/app.txt");
        let _ = file.and_then(|mut file| writeln!(file, "{line}"));
        return true;
    }
    let ask = message.strip_prefix("get:").filter(|rest| !rest.contains('\n')).and_then(|rest| rest.split_once(':'));
    let Some((Ok(id), url)) = ask.map(|(id, url)| (id.parse(), url)) else { return false };
    let Some((kind @ Kind::Data(_), key)) = cache::classify(url) else {
        let _ = proxy.send_event(Msg::Reply(id, None));
        return true;
    };
    let (cache, proxy) = (cache.clone(), proxy.clone());
    std::thread::spawn(move || {
        let reply = cache.answer(kind, &key, None);
        let _ = proxy.send_event(Msg::Reply(id, reply));
    });
    true
}

fn header(headers: &str, name: &str) -> String {
    headers.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(": ")).unwrap_or_default().into()
}

fn response(reply: Option<Reply>) -> Response<Cow<'static, [u8]>> {
    // 502: the site could not be reached
    let Some(reply) = reply else { return Response::builder().status(502).body(Cow::default()).unwrap() };
    let mut out = Response::builder().status(reply.status);
    for (name, value) in reply.headers.lines().filter_map(|line| line.split_once(": ")) {
        out = out.header(name, value);
    }
    out.body(Cow::Owned(reply.body)).unwrap_or_else(|_| response(None))
}

pub fn open_in_browser(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = Command::new("/usr/bin/open").arg(url).status();
    }
}

/// The menus at the top of the screen. Without the Edit menu, copy and paste keys do nothing in the page.
fn app_menu() {
    let item = |id: &str, text: &str, key: Option<Code>| {
        MenuItem::with_id(id, text, true, key.map(|key| Accelerator::new(Modifiers::META, key)))
    };
    let line = PredefinedMenuItem::separator;
    let menus = (|| {
        Menu::with_items(&[
            &Submenu::with_items("Tracker Player", true, &[
                &PredefinedMenuItem::about(None, None), &line(),
                &PredefinedMenuItem::hide(None), &PredefinedMenuItem::hide_others(None), &PredefinedMenuItem::show_all(None), &line(),
                &item("quit", "Quit Tracker Player", Some(Code::KeyQ)),
            ])?,
            &Submenu::with_items("Edit", true, &[
                &PredefinedMenuItem::undo(None), &PredefinedMenuItem::redo(None), &line(),
                &PredefinedMenuItem::cut(None), &PredefinedMenuItem::copy(None), &PredefinedMenuItem::paste(None),
                &PredefinedMenuItem::select_all(None),
            ])?,
            &Submenu::with_items("Controls", true, &[
                &item("play", "Play or pause", None), &item("next", "Next song", None), &item("back", "Previous song", None), &line(),
                &item("reload", "Reload", Some(Code::KeyR)),
            ])?,
            &Submenu::with_items("Window", true, &[
                &PredefinedMenuItem::minimize(None), &PredefinedMenuItem::fullscreen(None), &PredefinedMenuItem::close_window(None),
            ])?,
        ])
    })();
    if let Ok(menus) = menus {
        menus.init_for_nsapp();
        // it is there for as long as the app is
        std::mem::forget(menus);
    }
}

pub fn tray_icon(builder: TrayIconBuilder) -> Result<TrayIconBuilder, tray_icon::BadIcon> {
    // a template: macOS colours it to fit the menu bar
    let icon = tray_icon::Icon::from_rgba(include_bytes!("../assets/menubar.rgba").to_vec(), 44, 44)?;
    Ok(builder.with_menu_on_left_click(true).with_icon_templated(icon))
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TRACKER_PLAYER_DATA") {
        return dir.into();
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/Tracker Player")
}

// ---- window size and place, kept between starts ----

pub fn open_window(target: &EventLoop<Msg>, dir: &Path) -> Result<Window, Box<dyn std::error::Error>> {
    let saved: Vec<f64> = fs::read_to_string(dir.join("window.txt"))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    let mut window = WindowBuilder::new()
        .with_title("Tracker Player")
        .with_theme(Some(Theme::Dark))
        .with_background_color(BACKGROUND)
        .with_titlebar_transparent(true)
        .with_min_inner_size(LogicalSize::new(360.0, 560.0))
        .with_inner_size(LogicalSize::new(1280.0, 820.0));
    if let [x, y, width, height] = saved[..] {
        window = window.with_inner_size(LogicalSize::new(width, height));
        // the screen it was on may have been unplugged
        let on_screen = target.available_monitors().any(|m| {
            let (at, size) = (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()));
            (at.x..at.x + size.width - 100.0).contains(&x) && (at.y..at.y + size.height - 100.0).contains(&y)
        });
        if on_screen {
            window = window.with_position(LogicalPosition::new(x, y));
        }
    }
    Ok(window.build(target)?)
}

pub fn save_window(window: &Window, dir: &Path) {
    if window.is_minimized() || !window.is_visible() || window.fullscreen().is_some() {
        return;
    }
    let Ok(at) = window.outer_position() else { return };
    let (at, size) = (at.to_logical::<f64>(window.scale_factor()), window.inner_size().to_logical::<f64>(window.scale_factor()));
    let _ = fs::write(dir.join("window.txt"), format!("{} {} {} {}", at.x, at.y, size.width, size.height));
}
