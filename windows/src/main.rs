#![cfg_attr(windows, windows_subsystem = "windows")]

mod cache;
mod discord;
mod site;
#[cfg(windows)]
mod taskbar;
#[cfg_attr(target_os = "macos", path = "update_mac.rs")]
mod update;
#[cfg_attr(target_os = "macos", path = "mac.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod os;

use std::{fs, sync::Arc, time::Duration};

use cache::{Cache, Kind, ORIGIN, Reply};
use discord::{Discord, Song};
use tao::{
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
};
use tray_icon::{
    TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use update::Status;
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

/// #050906, the site's own background
const BACKGROUND: (u8, u8, u8, u8) = (5, 9, 6, 255);
/// the site is asked for a newer page this long after the start, and then this often
const SITE_CHECK: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(15 * 60));
/// how long a song has to stay on before the next one is fetched, so skipping around costs nothing extra
const SETTLED: Duration = Duration::from_secs(10);

const PLAY_PAUSE: &str = "(p => { if (currentSong) p.paused ? p.play() : p.pause(); })(document.getElementById('player'))";

enum Msg {
    Show,
    /// the page went to its own address again, and the saved page has to go in
    #[cfg(target_os = "macos")]
    Load(String),
    /// the player wants this song
    Asked(String),
    Menu(String),
    Reply(u64, Option<Reply>),
    /// an answer the page was given from disk has been replaced
    Changed(String),
    SongWaited(u64),
    /// the site has changed and the new page is on disk
    NewPage,
    /// what the page is playing right now
    Playing(Option<Song>),
    Update(Status),
    /// the page is open and wants to know what the update button should say
    PageOpened,
    /// music started or stopped
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Sound(bool),
}


fn main() {
    os::start();
}

fn run(mut status: Status, also_listen: impl FnOnce(&EventLoopProxy<Msg>)) -> Result<(), Box<dyn std::error::Error>> {
    let dir = os::data_dir();
    fs::create_dir_all(&dir)?;

    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    listen(&proxy);
    also_listen(&proxy);

    let window = os::open_window(&event_loop, &dir)?;
    #[cfg(windows)]
    let buttons = taskbar::Buttons::start(os::hwnd(&window), {
        let proxy = proxy.clone();
        move |action| drop(proxy.send_event(Msg::Menu(action.into())))
    });
    let cache = Arc::new(Cache::new(dir.join("cache"), {
        let proxy = proxy.clone();
        move |changed| drop(proxy.send_event(Msg::Changed(changed)))
    }));
    std::thread::spawn({
        let (cache, proxy) = (cache.clone(), proxy.clone());
        move || {
            cache.trim();
            std::thread::sleep(SITE_CHECK.0);
            loop {
                if cache.update_site() {
                    let _ = proxy.send_event(Msg::NewPage);
                }
                std::thread::sleep(SITE_CHECK.1);
            }
        }
    });

    let mut context = WebContext::new(Some(dir.join("browser")));
    let discord = Discord::start();
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color(BACKGROUND)
        .with_autoplay(true)
        .with_new_window_req_handler(|url, _| {
            // Last.fm signs in through a small window that reports back to the page
            if is_ours(&url) {
                return NewWindowResponse::Allow;
            }
            os::open_in_browser(&url);
            NewWindowResponse::Deny
        });
    builder = builder.with_initialization_script(os::page_script()).with_ipc_handler({
        let proxy = proxy.clone();
        #[cfg(target_os = "macos")]
        let cache = cache.clone();
        move |message| {
            if !is_ours(&message.uri().to_string()) {
                return;
            }
            #[cfg(target_os = "macos")]
            if os::page_asks(message.body(), &cache, &proxy) {
                return;
            }
            let _ = proxy.send_event(match message.body().as_str() {
                "app:update" => Msg::Menu("update".into()),
                "app:state" => Msg::PageOpened,
                "app:playing" => Msg::Sound(true),
                "app:paused" => Msg::Sound(false),
                song => Msg::Playing(Song::read(song)),
            });
        }
    });
    if discord.is_some() {
        builder = builder.with_initialization_script(discord::WATCH);
    }
    let page = os::Page::open(builder, &window, &cache, &proxy)?;
    // the song asked for last, and how many came before it
    let mut playing = (0, String::new());

    // the file is there when it was turned off
    let discord_off = dir.join("discord-off");
    let discord_item = CheckMenuItem::with_id("discord", "Show song on Discord", true, !discord_off.exists(), None);
    let update_item = MenuItem::with_id("update-tray", "", true, None);
    // macOS only takes a menu bar icon once the app is running
    let mut _tray = None;
    let updates = dir.join("update");
    let ask = update::watch(updates.clone(), {
        let proxy = proxy.clone();
        move |status| drop(proxy.send_event(Msg::Update(status)))
    });
    let _ = proxy.send_event(Msg::Update(status));
    let mut song = None;
    let mut hidden = false;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let quit = |flow: &mut ControlFlow| {
            os::save_window(&window, &dir);
            if let Some(discord) = &discord {
                discord.quit();
            }
            *flow = ControlFlow::Exit;
        };

        let show_song = |song: &Option<Song>| {
            if let Some(discord) = &discord {
                discord.show(song.clone().filter(|_| discord_item.is_checked()));
            }
        };

        let show_status = |status: Status| {
            let (label, note) = status.text();
            update_item.set_text(format!("{label} ({note})"));
            let _ = page.view.evaluate_script(&format!("window.showAppUpdate?.({label:?}, {note:?})"));
        };

        match event {
            Event::NewEvents(StartCause::Init) => _tray = tray(discord.is_some().then_some(&discord_item), &update_item).ok(),
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => drop(proxy.send_event(Msg::Show)),
            // quit from the Dock, or the Mac is shutting down
            #[cfg(target_os = "macos")]
            Event::LoopDestroyed => quit(flow),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                // music keeps going from the tray; with nothing playing, closing means closing
                os::save_window(&window, &dir);
                window.set_visible(false);
                hidden = true;
                page.set_hidden(true);
                let proxy = proxy.clone();
                let _ = page.view.evaluate_script_with_callback("document.getElementById('player').paused", move |paused| {
                    if paused != "false" {
                        let _ = proxy.send_event(Msg::Menu("quit".into()));
                    }
                });
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } if !hidden => {
                page.set_hidden(window.is_minimized());
            }
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => {
                let _ = page.view.focus();
            }
            Event::UserEvent(msg) => match msg {
                Msg::Show => {
                    hidden = false;
                    page.set_hidden(false);
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
                Msg::Menu(id) => match id.as_str() {
                    "open" => drop(proxy.send_event(Msg::Show)),
                    "play" => drop(page.view.evaluate_script(PLAY_PAUSE)),
                    "next" => drop(page.view.evaluate_script("nextSong()")),
                    "back" => drop(page.view.evaluate_script("previousSong()")),
                    "reload" => page.reload(),
                    "clear" => cache.clear_songs(),
                    "discord" => {
                        let _ = if discord_item.is_checked() { fs::remove_file(&discord_off) } else { fs::write(&discord_off, "") };
                        show_song(&song);
                    }
                    "update" => match status {
                        // the helper waits for this copy to close, installs, and opens the app again
                        #[cfg(windows)]
                        Status::Ready(new) => {
                            if update::install(&updates) {
                                quit(flow);
                            } else {
                                status = Status::DidNotInstall(new);
                                show_status(status);
                            }
                        }
                        #[cfg(target_os = "macos")]
                        Status::Ready(new) => os::open_in_browser(&update::address(new)),
                        _ => drop(ask.send(())),
                    },
                    "update-tray" => {
                        // the answer shows up in the window's settings
                        if !matches!(status, Status::Ready(_)) {
                            let _ = proxy.send_event(Msg::Show);
                            let _ = page.view.evaluate_script("openSettingsSheet(); document.querySelector('#settingsSheet .appNote')?.scrollIntoView({ block: 'center' })");
                        }
                        let _ = proxy.send_event(Msg::Menu("update".into()));
                    }
                    _ => quit(flow),
                },
                Msg::Reply(id, reply) => page.reply(id, reply),
                #[cfg(target_os = "macos")]
                Msg::Load(url) => page.load(&url),
                Msg::Asked(key) => {
                    if playing.1 != key {
                        playing = (playing.0 + 1, key);
                        wait_for_song(&proxy, playing.0);
                    }
                }
                Msg::Changed(key) => drop(page.view.evaluate_script(&show_change(&key))),
                Msg::Update(now) => {
                    status = now;
                    show_status(status);
                }
                Msg::PageOpened => show_status(status),
                Msg::Sound(_on) => {
                    #[cfg(windows)]
                    if let Some(buttons) = buttons {
                        buttons.set_playing(_on);
                    }
                }
                Msg::NewPage => drop(page.view.evaluate_script("window.siteUpdated?.()")),
                Msg::Playing(now) => {
                    song = now;
                    show_song(&song);
                }
                Msg::SongWaited(turn) => {
                    let (now, key) = playing.clone();
                    if now != turn {
                        return;
                    }
                    if !cache.has_audio(&key) {
                        wait_for_song(&proxy, turn);
                        return;
                    }
                    let cache = cache.clone();
                    let _ = page.view.evaluate_script_with_callback("(queue[0] && queue[0].link) || ''", move |link| {
                        let link = link.trim_matches('"');
                        if let Some((Kind::Audio, key)) = cache::classify(&format!("{ORIGIN}{link}")) {
                            cache.prefetch(&key);
                        }
                    });
                }
            },
            _ => {}
        }
    });
}

fn wait_for_song(proxy: &EventLoopProxy<Msg>, turn: u64) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SETTLED);
        let _ = proxy.send_event(Msg::SongWaited(turn));
    });
}

/// Redraws the open tracker when the copy it was shown from disk has been replaced.
fn show_change(key: &str) -> String {
    let (path, query) = key.split_once('?').unwrap_or((key, ""));
    match path {
        "/artists" => "loadArtists()".into(),
        "/songs" => format!(
            "(q => {{ if (artistKey === q.get('artist') && \
             (document.getElementById('sectionFilter').value || 'unreleased') === q.get('section')) refreshSongs(); }})\
             (new URLSearchParams({query:?}))"
        ),
        "/covers" => format!(
            "if (artistKey === new URLSearchParams({query:?}).get('artist')) loadCoverLinks().then(refreshVisibleArtwork)"
        ),
        p if p.starts_with("/cover-links") => "loadCoverLinks().then(refreshVisibleArtwork)".into(),
        _ => String::new(),
    }
}

fn is_ours(url: &str) -> bool {
    url.strip_prefix(ORIGIN).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn listen(proxy: &EventLoopProxy<Msg>) {
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| drop(p.send_event(Msg::Menu(e.id.0))))));
}

fn tray(discord: Option<&CheckMenuItem>, update: &MenuItem) -> Result<tray_icon::TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    let item = |id: &str, text: &str| MenuItem::with_id(id, text, true, None);
    menu.append_items(&[
        &item("open", "Open Tracker Player"),
        &PredefinedMenuItem::separator(),
        &item("play", "Play or pause"),
        &item("next", "Next song"),
        &item("back", "Previous song"),
        &PredefinedMenuItem::separator(),
        &item("reload", "Reload"),
        &item("clear", "Clear saved songs"),
    ])?;
    if let Some(discord) = discord {
        menu.append(discord)?;
    }
    menu.append_items(&[&PredefinedMenuItem::separator(), update, &item("quit", "Quit")])?;
    Ok(os::tray_icon(TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Tracker Player"))?.build()?)
}
