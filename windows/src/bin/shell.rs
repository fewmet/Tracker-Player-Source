//! The first native window: own drawing, a real Windows text box, a grid that only builds what is visible.
#[allow(dead_code)]
#[path = "../paint.rs"]
mod paint;
#[allow(dead_code)]
#[path = "../rules/mod.rs"]
mod rules;
use paint::{Paint, area};
use std::{cell::Cell, time::Instant};
use tao::{dpi::LogicalSize, event::{Event, MouseScrollDelta, WindowEvent}, event_loop::{ControlFlow, EventLoop}, platform::windows::WindowExtWindows, window::WindowBuilder};
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, UI::{Shell::{DefSubclassProc, SetWindowSubclass}, WindowsAndMessaging::*}}, core::*};

thread_local!(static BACK: Cell<HBRUSH> = Cell::default());
unsafe extern "system" fn dark(w: HWND, m: u32, a: WPARAM, b: LPARAM, _: usize, _: usize) -> LRESULT { unsafe {
    if m == WM_CTLCOLOREDIT {
        let dc = HDC(a.0 as _); SetTextColor(dc, COLORREF(0xF2F2F2)); SetBkColor(dc, COLORREF(0x16_1C_17));
        return LRESULT(BACK.get().0 as _);
    }
    DefSubclassProc(w, m, a, b)
} }

fn main() -> Result<()> {
    let start = Instant::now();
    let events = EventLoop::new();
    let window = WindowBuilder::new().with_title("Tracker Player native test").with_inner_size(LogicalSize::new(1100.0, 720.0)).with_visible(false).with_focused(false).build(&events).unwrap();
    let hwnd = HWND(window.hwnd() as _);
    let (size, scale) = (window.inner_size(), window.scale_factor() as f32);
    let mut paint = Paint::new(hwnd, (size.width, size.height), scale)?;
    let edit = unsafe {
        BACK.set(CreateSolidBrush(COLORREF(0x16_1C_17)));
        let _ = SetWindowSubclass(hwnd, Some(dark), 1, 0);
        let p = |x: f32| (x * scale) as i32;
        let e = CreateWindowExW(WS_EX_LAYERED, w!("EDIT"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), p(30.), p(26.), p(500.), p(24.), Some(hwnd), None, None, None)?;
        // a surface of its own, which Windows puts over the drawing; a plain one lies hidden below it
        SetLayeredWindowAttributes(e, COLORREF(0), 255, LWA_ALPHA)?;
        let f = CreateFontW(-p(16.), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI Variable Text"));
        SendMessageW(e, WM_SETFONT, Some(WPARAM(f.0 as _)), Some(LPARAM(1)));
        e
    };
    let _ = edit;
    let (title, small) = (paint.font(16.0, 600)?, paint.font(14.0, 400)?);
    let names = ["⭐️ Luh geëky", "2 Alivë", "Up 2 Më", "日本語", "A long era name that does not fit in here"];
    let (mut at, mut to, mut drawn, mut slow, mut last, mut shown) = (0f32, 0f32, 0u32, 0u32, Instant::now(), false);
    let mut auto = std::env::args().nth(1).is_some();
    let mut dirty = true;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(s), .. } => { paint.resize(s.width, s.height, window.scale_factor() as f32).unwrap(); dirty = true; }
            Event::WindowEvent { event: WindowEvent::MouseWheel { delta: MouseScrollDelta::LineDelta(_, y), .. }, .. } => { to = (to - y * 100.0).max(0.0); if !dirty { last = Instant::now(); } dirty = true; }
            Event::RedrawRequested(_) => dirty = true,
            // Drawn here and not when Windows asks: a hidden window is never asked, and a redraw asked for while drawing gets lost.
            Event::MainEventsCleared if dirty => {
                let (w, h) = paint.size;
                let cols = ((w - 20.0) / 190.0).floor().max(1.0); let cell = (w - 20.0) / cols; let row = cell + 56.0;
                let took = last.elapsed().as_secs_f32().min(0.05); last = Instant::now();
                if auto { to = (to + took * 3000.0).min(30_000.0); if to >= 30_000.0 { auto = false; } }
                at += (to - at) * (1.0 - (-took * 14.0).exp()); if (to - at).abs() < 0.3 { at = to; }
                paint.frame(0x050906, |p| {
                    let first = (at / row).floor() as usize;
                    for r in first..=first + (h / row) as usize + 1 { for c in 0..cols as usize {
                        let i = r * cols as usize + c; let (x, y) = (16.0 + c as f32 * cell, 80.0 + r as f32 * row - at);
                        p.fill(area(x, y, cell - 12.0, cell - 12.0), 8.0, 0x204030 + (i as u32 * 0x112a17 & 0x7f7f7f));
                        if let Ok(t) = p.lay_out(names[i % 5], &title, cell - 12.0) { p.text(&t, x, y + cell - 6.0, 0xF2F2F2); }
                        if let Ok(t) = p.lay_out(&format!("{} songs", i), &small, cell - 12.0) { p.text(&t, x, y + cell + 16.0, 0x9AA79D); }
                    } }
                    p.fill(area(0.0, 0.0, w, 72.0), 0.0, 0x0B120D); p.fill(area(16.0, 16.0, 528.0, 44.0), 8.0, 0x171C16);
                }).unwrap();
                drawn += 1; if took > 0.025 && drawn > 3 { slow += 1; }
                if !shown { shown = true; unsafe { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); } println!("first picture after {:?}", start.elapsed()); }
                dirty = at != to || auto;
                // presenting waits for the screen, so this is as fast as the screen and no faster
                if dirty { *flow = ControlFlow::Poll; } else { println!("{drawn} pictures drawn, {slow} late, now resting"); }
            }
            _ => {}
        }
    });
}
