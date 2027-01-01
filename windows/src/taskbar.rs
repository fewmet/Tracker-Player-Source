//! Previous, play or pause, and next under the small preview Windows shows when
//! the mouse is over the app's taskbar button.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, SetWindowSubclass, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THBN_CLICKED, THUMBBUTTON,
                TaskbarList,
            },
            WindowsAndMessaging::{CreateIcon, GetSystemMetrics, HICON, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND},
        },
    },
    core::w,
};

#[derive(Clone, Copy)]
enum Shape {
    Back,
    Play,
    Pause,
    Next,
}

/// What each button does, named as in the tray menu. The place in the list is the button's id.
const ACTIONS: [&str; 3] = ["back", "play", "next"];

pub struct Buttons {
    window: HWND,
    list: ITaskbarList3,
    /// in the order of `Shape`
    icons: [HICON; 4],
    playing: Cell<bool>,
    /// Windows sends this each time it makes the taskbar button, also after the window was hidden
    created: u32,
    click: Box<dyn Fn(&'static str)>,
}

impl Buttons {
    /// Lives as long as the app. None when Windows has no taskbar to offer; the app works without it.
    pub fn start(window: HWND, click: impl Fn(&'static str) + 'static) -> Option<&'static Buttons> {
        let list: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok()?;
        unsafe { list.HrInit() }.ok()?;
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as usize;
        let shade = if light_taskbar() { 0x20 } else { 0xff };
        let icon = |shape| {
            let pixels = draw(shape, size, shade);
            let mask = vec![0u8; size.div_ceil(16) * 2 * size];
            unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }.ok()
        };
        let buttons: &'static Buttons = Box::leak(Box::new(Buttons {
            window,
            list,
            icons: [icon(Shape::Back)?, icon(Shape::Play)?, icon(Shape::Pause)?, icon(Shape::Next)?],
            playing: Cell::new(false),
            created: unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) },
            click: Box::new(click),
        }));
        unsafe { SetWindowSubclass(window, Some(on_message), 1, buttons as *const Buttons as usize) }.as_bool().then_some(buttons)
    }

    pub fn set_playing(&self, playing: bool) {
        if self.playing.replace(playing) != playing {
            // fails while the window is hidden; the next taskbar button gets the right ones anyway
            let _ = unsafe { self.list.ThumbBarUpdateButtons(self.window, &self.all()) };
        }
    }

    fn all(&self) -> [THUMBBUTTON; 3] {
        let (middle, tip) = if self.playing.get() { (Shape::Pause, "Pause") } else { (Shape::Play, "Play") };
        [(Shape::Back, "Previous song"), (middle, tip), (Shape::Next, "Next song")].map(|(shape, tip)| {
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: match shape {
                    Shape::Back => 0,
                    Shape::Play | Shape::Pause => 1,
                    Shape::Next => 2,
                },
                hIcon: self.icons[shape as usize],
                dwFlags: THBF_ENABLED,
                ..Default::default()
            };
            for (to, from) in button.szTip.iter_mut().zip(tip.encode_utf16()) {
                *to = from;
            }
            button
        })
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let buttons = unsafe { &*(data as *const Buttons) };
    if message == buttons.created {
        let _ = unsafe { buttons.list.ThumbBarAddButtons(window, &buttons.all()) };
    } else if message == WM_COMMAND
        && (w.0 >> 16) as u32 & 0xffff == THBN_CLICKED
        && let Some(action) = ACTIONS.get(w.0 & 0xffff)
    {
        (buttons.click)(action);
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(window, message, w, l) }
}

fn light_taskbar() -> bool {
    let (mut light, mut size) = (0u32, 4u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 1
}

/// The icon as blue, green, red, alpha, drawn at the exact size so it stays sharp.
fn draw(shape: Shape, size: usize, shade: u8) -> Vec<u8> {
    const FINE: usize = 8;
    let inside = |x: f32, y: f32| {
        let from_middle = (y - 0.5).abs();
        let skip = |x: f32| (0.12..0.68).contains(&x) && from_middle < (0.68 - x) * 0.62 || (0.72..0.86).contains(&x) && from_middle < 0.35;
        match shape {
            Shape::Play => (0.22..0.86).contains(&x) && from_middle < (0.86 - x) * 0.6,
            Shape::Pause => ((0.22..0.42).contains(&x) || (0.58..0.78).contains(&x)) && from_middle < 0.36,
            Shape::Next => skip(x),
            Shape::Back => skip(1.0 - x),
        }
    };
    let mut out = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let at = |pixel: usize, part: usize| (pixel as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32;
            let hits = (0..FINE * FINE).filter(|i| inside(at(column, i % FINE), at(row, i / FINE))).count();
            out.extend([shade, shade, shade, (hits * 255 / (FINE * FINE)) as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_different_and_next_mirrors_back() {
        let alpha = |shape| draw(shape, 16, 255).chunks(4).map(|p| p[3]).collect::<Vec<_>>();
        let (back, play, pause, next) = (alpha(Shape::Back), alpha(Shape::Play), alpha(Shape::Pause), alpha(Shape::Next));
        assert!(play != pause && play != next && next != back);
        let mirrored: Vec<u8> = next.chunks(16).flat_map(|row| row.iter().rev().copied()).collect();
        assert!(mirrored.iter().zip(&back).all(|(a, b)| a.abs_diff(*b) < 40));
        assert!([&back, &play, &pause, &next].iter().all(|icon| icon.contains(&255) && icon[0] == 0));
    }
}
