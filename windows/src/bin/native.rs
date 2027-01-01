//! The native Windows app: no web page anywhere, everything is drawn here.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg(windows)]
// parts of the modules it shares with the app of today are only used there
#![allow(dead_code)]
#[path = "../cache.rs"] mod cache;
#[path = "../designer.rs"] mod designer;
#[path = "../discord.rs"] mod discord;
#[path = "../net.rs"] mod net;
#[path = "../paint.rs"] mod paint;
#[path = "../rules/mod.rs"] mod rules;
#[path = "../site.rs"] mod site;
#[path = "../master/mod.rs"] mod master;
#[path = "../sound.rs"] mod sound;
#[path = "../store.rs"] mod store;
#[path = "../taskbar.rs"] mod taskbar;
#[path = "../update.rs"] mod update;
#[path = "../native/app.rs"] mod app;
#[path = "../native/media.rs"] mod media;
#[path = "../native/moved.rs"] mod moved;
#[path = "../native/moved_files.rs"] mod moved_files;
#[path = "../native/look.rs"] mod look;
#[path = "../native/cut.rs"] mod cut;
#[path = "../native/cutter.rs"] mod cutter;
#[path = "../native/moving.rs"] mod moving;
#[path = "../native/wrapped.rs"] mod wrapped;
#[path = "../video.rs"] mod video;
#[path = "../native/customize.rs"] mod customize;
#[path = "../native/downloads.rs"] mod downloads;
#[path = "../native/tone.rs"] mod tone;
#[path = "../native/lyrics.rs"] mod lyrics;
#[path = "../native/os.rs"] mod os;
#[path = "../native/parts.rs"] mod parts;
#[path = "../native/pictures.rs"] mod pictures;
#[path = "../native/screens.rs"] mod screens;
#[path = "../native/sheets.rs"] mod sheets;
#[path = "../native/ui.rs"] mod ui;

use app::{App, Then};
use screens::{Screen, Tab};
use std::{sync::Arc, time::{Duration, Instant}};
use tao::{event::{ElementState, Event, MouseButton, MouseScrollDelta, StartCause, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, keyboard::{Key, KeyCode, ModifiersState}, window::CursorIcon};
use tray_icon::menu::{CheckMenuItem, MenuItem};
use windows::Win32::UI::Shell::SetWindowSubclass;

pub enum Msg { Run(Then), Picture(pictures::Wanted, Option<pictures::Pixels>), Sound(sound::Event), Show, Menu(String), Update(update::Status), Seek(f64) }

fn main() {
    let Some((show, status)) = os::begin() else { return };
    if let Err(err) = run(show, status) { os::sorry(&format!("Tracker Player couldn't start.\n\n{err}")); }
}

fn run(show: isize, status: update::Status) -> Result<(), Box<dyn std::error::Error>> {
    let events = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = events.create_proxy();
    let dir = os::data_dir();
    std::fs::create_dir_all(&dir)?;
    let window = os::open_window(&events, &dir)?;
    let hwnd = os::hwnd(&window);
    os::listen(&proxy, show);
    let size = window.inner_size();
    let paint = paint::Paint::new(hwnd, (size.width, size.height), window.scale_factor() as f32)?;

    let web = Arc::new(net::Web::new(&dir));
    let cache = Arc::new(cache::Cache::new(dir.clone(), |_| {}));
    { let cache = cache.clone(); std::thread::spawn(move || cache.trim()); }
    let p = proxy.clone();
    let sound = sound::Sound::new(cache.clone(), move |event| drop(p.send_event(Msg::Sound(event))));
    let p = proxy.clone();
    let post: app::Post = Arc::new(move |then| drop(p.send_event(Msg::Run(then))));
    let p = proxy.clone();
    let arrived = Arc::new(move |wanted, found| drop(p.send_event(Msg::Picture(wanted, found))));
    let pictures = pictures::Pictures::new(dir.join("covers"), web.clone());
    let discord = discord::Discord::start();
    let ui = ui::Ui::new(paint, hwnd, pictures, arrived);
    let _ = unsafe { SetWindowSubclass(hwnd, Some(ui::in_window), 7, 0) };
    let mut screen = Screen::new(ui, App::new(dir.clone(), web, cache.clone(), sound, discord, post));
    screen.app.update = status;

    let p = proxy.clone();
    let ask_update = update::watch(dir.join("update"), move |status| drop(p.send_event(Msg::Update(status))));
    let p = proxy.clone();
    let buttons = taskbar::Buttons::start(hwnd, move |action| drop(p.send_event(Msg::Menu(action.into()))));
    let (p, q) = (proxy.clone(), proxy.clone());
    let mut media = media::Media::start(hwnd, move |action| drop(p.send_event(Msg::Menu(action.into()))), move |to| drop(q.send_event(Msg::Seek(to))));
    let discord_item = CheckMenuItem::with_id("discord", "Show songs on Discord", true, screen.app.discord_on, None);
    let update_item = MenuItem::with_id("update-tray", status.text().0, true, None);

    let (mut tray, mut dirty, mut shown, mut keys, mut bar_color, mut last) = (None, true, false, ModifiersState::empty(), u32::MAX, Instant::now());
    let mut cursor = CursorIcon::Default;
    #[cfg(debug_assertions)]
    let mut script = Script::read();
    events.run(move |event, _, flow| {
        match event {
            Event::NewEvents(StartCause::Init) => tray = os::tray(screen.app.discord.is_some().then_some(&discord_item), &update_item).ok(),
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => {
                    os::save_window(&window, &dir);
                    // music keeps going from the tray; with nothing playing, closing means closing
                    if tray.is_some() && screen.app.playing() { window.set_visible(false); screen.app.store.save(); } else { let _ = proxy.send_event(Msg::Menu("quit".into())); }
                }
                WindowEvent::Resized(size) => if size.width > 0 && size.height > 0 { let _ = screen.ui.p.resize(size.width, size.height, window.scale_factor() as f32); dirty = true; draw(&mut screen, &window); },
                WindowEvent::ScaleFactorChanged { .. } => dirty = true,
                WindowEvent::CursorMoved { position, .. } => { let at = position.to_logical::<f32>(window.scale_factor()); screen.ui.moved(at.x, at.y); dirty = true; }
                WindowEvent::CursorLeft { .. } => { screen.ui.moved(-1.0, -1.0); dirty = true; }
                WindowEvent::MouseInput { state, button, .. } => {
                    match (button, state) {
                        (MouseButton::Left, ElementState::Pressed) => { screen.ui.pressed(); screen.draw_twice(); }
                        (MouseButton::Left, ElementState::Released) => screen.ui.released(),
                        (MouseButton::Right, ElementState::Pressed) => screen.ui.pressed_second(),
                        _ => {}
                    }
                    dirty = true;
                }
                WindowEvent::MouseWheel { delta, .. } => { let by = match delta { MouseScrollDelta::LineDelta(_, y) => y * 100.0 / 3.0, MouseScrollDelta::PixelDelta(at) => at.y as f32, _ => 0.0 }; screen.wheel(by, keys.control_key()); dirty = true; }
                WindowEvent::ModifiersChanged(now) => keys = now,
                WindowEvent::Focused(true) => { screen.app.look_for_edits(); dirty = true; }
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => { screen.key(&event.logical_key, event.physical_key, keys, event.repeat); dirty = true; }
                _ => {}
            },
            Event::RedrawRequested(_) => dirty = true,
            Event::UserEvent(message) => {
                dirty = true;
                match message {
                    Msg::Run(then) => then(&mut screen.app),
                    Msg::Picture(wanted, found) => screen.ui.arrive(wanted, found),
                    Msg::Sound(event) => screen.app.sound_event(event),
                    Msg::Seek(to) => screen.app.seek(to),
                    Msg::Show => { window.set_visible(true); window.set_minimized(false); window.set_focus(); if let Some(link) = os::passed_link() { screen.app.opened_link(&link); } }
                    Msg::Update(now) => { screen.app.update = now; update_item.set_text(now.text().0); }
                    Msg::Menu(what) => match what.as_str() {
                        "open" => drop(proxy.send_event(Msg::Show)),
                        "play" => screen.app.play_pause(),
                        "resume" => if !screen.app.playing() { screen.app.play_pause(); },
                        "pause" => if screen.app.playing() { screen.app.play_pause(); },
                        "next" => screen.app.next(),
                        "back" => screen.app.previous(),
                        "clear" => screen.app.clear_songs(),
                        "discord" => { let on = discord_item.is_checked(); screen.app.set_discord(on); }
                        "update-tray" | "update" => {
                            if what == "update-tray" { let _ = proxy.send_event(Msg::Show); screen.nav.over = screens::Over::Settings; }
                            if matches!(screen.app.update, update::Status::Ready(_)) && update::install(&dir.join("update")) { let _ = proxy.send_event(Msg::Menu("quit".into())); } else { let _ = ask_update.send(()); }
                        }
                        "quit" => { if window.is_visible() { os::save_window(&window, &dir); } screen.app.quit(); tray = None; *flow = ControlFlow::Exit; }
                        _ => {}
                    },
                }
            }
            Event::MainEventsCleared => {
                if *flow == ControlFlow::Exit { return; }
                for (field, key) in screen.ui.keys() { dirty = true; screen.field_key(field, key); }
                dirty |= ui::waiting();
                #[cfg(debug_assertions)]
                { dirty |= script.step(&mut screen, &window); }
                let now = Instant::now();
                let seen = window.is_visible() && !window.is_minimized() || !shown;
                let playing = screen.app.playing();
                // the clock under the bar moves four times a second
                if now.duration_since(last) >= Duration::from_millis(250) { screen.app.tick(); last = now; dirty |= playing || screen.app.toast.is_some(); }
                if let Some(buttons) = buttons { buttons.set_playing(playing); }
                if let (Some(media), Some(song)) = (&mut media, screen.app.current.clone()) {
                    let app = &screen.app;
                    media.tell(&app.heading(&song), &app.artist_of(&song), &net::address(&app.cover_of(&song.era, Some(&song))), playing, app.sound.position(), app.seconds);
                }
                if let Some(what) = screen.app.wants.take() { let _ = proxy.send_event(Msg::Menu(what.into())); }
                if discord_item.is_checked() != screen.app.discord_on { discord_item.set_checked(screen.app.discord_on); }
                let mut again = false;
                if dirty && seen {
                    draw(&mut screen, &window);
                    again = screen.ui.again;
                    dirty = false;
                    if screen.ui.look.bg != bar_color { bar_color = screen.ui.look.bg; os::color_bar(&window, bar_color); }
                    let shape = screen.ui.point.unwrap_or(if screen.ui.hand { CursorIcon::Hand } else { CursorIcon::Default });
                    if shape != cursor { cursor = shape; window.set_cursor_icon(cursor); }
                    if !shown { shown = true; window.set_visible(true); }
                }
                if again { dirty = true; }
                // showing a picture waits for the screen; the pause is for when nobody can see the window and it does not.
                // a longer one would end up to 15 ms late, which is a picture or two
                *flow = ControlFlow::WaitUntil(if again { now + Duration::from_millis(1) } else { last + Duration::from_millis(250) });
            }
            _ => {}
        }
    });
}

fn draw(screen: &mut Screen, window: &tao::window::Window) {
    screen.ui.begin();
    #[cfg(debug_assertions)]
    let from = Instant::now();
    screen.draw();
    #[cfg(debug_assertions)]
    if let Some(at) = screen.ui.moving_at().filter(|_| std::env::var_os("TP_FRAMES").is_some()) { println!("frame {:.1} after {:.1} ms, drawn in {:.2} ms", at, screen.ui.took * 1000.0, from.elapsed().as_secs_f32() * 1000.0); }
    if screen.ui.end().is_err() {
        // the graphics card went away: sleep, or a new driver
        let size = window.inner_size();
        if let Ok(new) = paint::Paint::new(os::hwnd(window), (size.width, size.height), window.scale_factor() as f32) { screen.ui.renew(new); }
        screen.ui.again = true;
    }
}

impl Screen {
    /// A press and its release can come before the next picture: what is under the mouse has to be known first.
    fn draw_twice(&mut self) { self.ui.again = true; }
    fn field_key(&mut self, field: u64, key: ui::Key) {
        match key { ui::Key::Enter => self.enter(), ui::Key::Escape => { if !self.close_top() { self.ui.leave_field(); } } ui::Key::Tab => { let back = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0; self.ui.tab(Some(field), back) }, _ => {} }
    }
    /// The site's keys: space, the arrows, "/", S and M.
    fn key(&mut self, key: &Key, code: KeyCode, held: ModifiersState, repeat: bool) {
        if *key == Key::Escape { self.close_top(); return; }
        if *key == Key::Tab && !held.control_key() && !held.alt_key() { return self.ui.tab(None, held.shift_key()); }
        if (*key == Key::Enter || code == KeyCode::Space) && self.ui.use_tabbed() { return; }
        if self.cutter.is_some() { return self.key_cutter(key, code, held); }
        if self.wrapped.is_some() { return self.key_wrapped(key); }
        if held.control_key() || held.alt_key() || held.super_key() || self.is_open() { return; }
        let shift = held.shift_key();
        let by = |app: &mut App, step: f64| if app.current.is_some() { let to = app.sound.position() + step; app.seek(to); };
        match (key, code) {
            (_, KeyCode::Space) if !repeat => self.app.play_pause(),
            (Key::ArrowRight, _) => if shift { if !repeat { self.app.next(); } } else { by(&mut self.app, 5.0); },
            (Key::ArrowLeft, _) => if shift { if !repeat { self.app.previous(); } } else { by(&mut self.app, -5.0); },
            (Key::Character("/"), _) => self.go(Tab::Search),
            (Key::Character(c), _) if !repeat && c.eq_ignore_ascii_case("s") => self.app.toggle_shuffle(),
            (Key::Character(c), _) if !repeat && c.eq_ignore_ascii_case("m") => self.app.toggle_mute(),
            _ => {}
        }
    }
}

/// For tests: does what a file says, one line at a time, as if someone sat there. "click 300 200", "wait 500", "type 300 200 words", "wheel 300 200 -3", "say".
#[cfg(debug_assertions)]
struct Script { lines: std::collections::VecDeque<String>, next: Instant, up: bool }
#[cfg(debug_assertions)]
impl Script {
    fn read() -> Script {
        let text = std::env::var("TP_SCRIPT").ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        Script { lines: text.lines().map(Into::into).collect(), next: Instant::now(), up: false }
    }
    fn step(&mut self, screen: &mut Screen, window: &tao::window::Window) -> bool {
        if Instant::now() < self.next { return false; }
        if std::mem::take(&mut self.up) { screen.ui.released(); self.next = Instant::now() + Duration::from_millis(60); return true; }
        let Some(line) = self.lines.pop_front() else { return false };
        let words: Vec<&str> = line.splitn(4, ' ').collect();
        let n = |i: usize| words.get(i).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        self.next = Instant::now() + Duration::from_millis(40);
        match words[0] {
            "move" => screen.ui.moved(n(1), n(2)),
            "down" => screen.ui.pressed(),
            "up" => screen.ui.released(),
            "click" => { screen.ui.moved(n(1), n(2)); self.lines.push_front("press".into()); }
            "right" => { screen.ui.moved(n(1), n(2)); self.lines.push_front("second".into()); }
            "second" => screen.ui.pressed_second(),
            "press" => { screen.ui.pressed(); self.up = true; }
            // as Windows sends it
            "notch" => { use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEWHEEL}}; let _ = unsafe { PostMessageW(Some(os::hwnd(window)), WM_MOUSEWHEEL, WPARAM(((n(1) * 120.0) as i32 as usize & 0xFFFF) << 16), LPARAM(0)) }; }
            "wheel" => { screen.ui.moved(n(1), n(2)); let by = line.split(' ').nth(3).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0); screen.wheel(by * 100.0, line.ends_with("ctrl")); }
            "type" => screen.ui.type_for_test(&line[5..]),
            "enter" => screen.enter(),
            // "key s", "key Delete", "key Space", "key ctrl z"
            "key" => {
                let last = words[words.len() - 1];
                let held = match words[1] { "ctrl" => ModifiersState::CONTROL, "alt" => ModifiersState::ALT, "shift" => ModifiersState::SHIFT, _ => ModifiersState::empty() };
                let key = match last { "Delete" => Key::Delete, "Left" => Key::ArrowLeft, "Right" => Key::ArrowRight, "Up" => Key::ArrowUp, "Down" => Key::ArrowDown, "Home" => Key::Home, "End" => Key::End, "Escape" => Key::Escape, "Space" => Key::Space, "Tab" => Key::Tab, "Return" => Key::Enter, text => Key::Character(Box::leak(text.to_string().into_boxed_str())) };
                screen.key(&key, if last == "Space" { KeyCode::Space } else { KeyCode::F24 }, held, false);
            }
            "escape" => { screen.close_top(); }
            "wait" => self.next = Instant::now() + Duration::from_millis(n(1) as u64),
            "size" => window.set_inner_size(tao::dpi::LogicalSize::new(n(1), n(2))),
            "say" => { let a = &screen.app; println!("{} | on: {:?} playing {} at {:.1} of {:.1} loop {} | eras {} songs {} | queue {} | lyrics {:?} {} | toast {:?}", line, a.current.as_ref().map(|s| a.heading(s)), a.playing(), a.sound.position(), a.seconds, a.looping, a.eras.len(), a.visible.len(), a.queue.items.len(), a.words.timed.as_ref().map(|t| t.rows.len()), a.words.note, a.toast.as_ref().map(|t| &t.text)); }
            "shot" => { let done = std::path::PathBuf::from(words[1]); let _ = std::fs::write(&done, ""); self.next = Instant::now() + Duration::from_millis(700); }
            "quit" => { screen.app.store.save(); std::process::exit(0); }
            _ => {}
        }
        true
    }
}
