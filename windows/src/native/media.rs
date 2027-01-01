//! The media keys, and the song in Windows' own volume panel and on the lock screen.

use windows::{Foundation::{TimeSpan, TypedEventHandler, Uri}, Media::*, Storage::Streams::RandomAccessStreamReference, Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop}, core::{HSTRING, Result, factory}};

pub struct Media { controls: SystemMediaTransportControls, told: (String, String, String), playing: Option<bool>, line: (i64, i64) }

impl Media {
    /// None where Windows has none, such as the editions without media features.
    pub fn start(window: HWND, act: impl Fn(&'static str) + Send + Sync + 'static, seek: impl Fn(f64) + Send + Sync + 'static) -> Option<Media> {
        let made = || -> Result<Media> {
            let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window)? };
            controls.SetIsEnabled(true)?;
            controls.SetIsPlayEnabled(true)?;
            controls.SetIsPauseEnabled(true)?;
            controls.SetIsNextEnabled(true)?;
            controls.SetIsPreviousEnabled(true)?;
            controls.ButtonPressed(&TypedEventHandler::new(move |_, args: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                match args.ok()?.Button()? {
                    SystemMediaTransportControlsButton::Play => act("resume"),
                    SystemMediaTransportControlsButton::Pause => act("pause"),
                    SystemMediaTransportControlsButton::Next => act("next"),
                    SystemMediaTransportControlsButton::Previous => act("back"),
                    _ => {}
                }
                Ok(())
            }))?;
            controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
                seek(args.ok()?.RequestedPlaybackPosition()?.Duration as f64 / 1e7);
                Ok(())
            }))?;
            Ok(Media { controls, told: Default::default(), playing: None, line: (-1, -1) })
        };
        made().ok()
    }
    /// Called often; Windows only hears of what changed.
    pub fn tell(&mut self, title: &str, artist: &str, cover: &str, playing: bool, at: f64, length: f64) {
        let _ = self.pass_on(title, artist, cover, playing, at, length);
    }
    fn pass_on(&mut self, title: &str, artist: &str, cover: &str, playing: bool, at: f64, length: f64) -> Result<()> {
        if title.is_empty() { return Ok(()); }
        let song = (title.to_string(), artist.to_string(), cover.to_string());
        if self.told != song {
            self.told = song;
            let show = self.controls.DisplayUpdater()?;
            show.SetType(MediaPlaybackType::Music)?;
            show.MusicProperties()?.SetTitle(&HSTRING::from(title))?;
            show.MusicProperties()?.SetArtist(&HSTRING::from(artist))?;
            show.SetThumbnail(Uri::CreateUri(&HSTRING::from(cover)).and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri)).ok().as_ref())?;
            show.Update()?;
            self.line = (-1, -1);
        }
        if self.playing != Some(playing) {
            self.playing = Some(playing);
            self.controls.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
            self.line = (-1, -1);
        }
        // Windows moves the line on by itself; now and then it is set right
        let now = (at as i64, length as i64);
        if length > 0.0 && (now.1 != self.line.1 || (now.0 - self.line.0).abs() >= 5 || now.0 < self.line.0) {
            self.line = now;
            let span = |s: f64| TimeSpan { Duration: (s * 1e7) as i64 };
            let times = SystemMediaTransportControlsTimelineProperties::new()?;
            times.SetStartTime(span(0.0))?;
            times.SetMinSeekTime(span(0.0))?;
            times.SetEndTime(span(length))?;
            times.SetMaxSeekTime(span(length))?;
            times.SetPosition(span(at.min(length)))?;
            self.controls.UpdateTimelineProperties(&times)?;
        }
        Ok(())
    }
}
