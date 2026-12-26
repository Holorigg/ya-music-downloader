use crate::store::*;
use anyhow::{Context, Result};
use rand::seq::SliceRandom;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::{
    fs::File,
    io::BufReader,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

#[derive(Default)]
pub struct Queue {
    pub ids: Vec<String>,
    pub order: Vec<String>,
    pub index: usize,
    pub shuffle: bool,
    pub repeat: u64,
}
impl Queue {
    pub fn reset(&mut self, id: &str) {
        self.order = self.ids.clone();
        self.index = self.order.iter().position(|v| v == id).unwrap_or(0);
        if self.shuffle && !self.order.is_empty() {
            self.order.swap(0, self.index);
            self.index = 0;
            self.order[1..].shuffle(&mut rand::thread_rng());
        }
    }
    pub fn step(&mut self, back: bool) -> Option<String> {
        if self.order.is_empty() {
            return None;
        }
        if back {
            if self.index > 0 {
                self.index -= 1
            } else if self.repeat == 1 && !self.shuffle {
                self.index = self.order.len() - 1
            } else {
                return None;
            }
        } else if self.index + 1 < self.order.len() {
            self.index += 1
        } else if self.repeat != 1 {
            return None;
        } else if !self.shuffle {
            self.index = 0
        } else {
            let mut next = self.ids.clone();
            next.shuffle(&mut rand::thread_rng());
            if next.len() > 1 && next.first() == self.order.last() {
                next.swap(0, 1)
            }
            self.order = self.order.split_off(self.order.len() - self.ids.len());
            self.index = self.order.len();
            self.order.extend(next);
        }
        self.order.get(self.index).cloned()
    }
}
fn output() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host()
        .default_output_device()?
        .name()
        .ok()
}
pub struct Player {
    device: Option<String>,
    device_check: u64,
    resume_at: Option<u64>,
    stream: Option<(OutputStream, OutputStreamHandle)>,
    pub sink: Option<Sink>,
    pub song: Option<Song>,
    pub queue: Queue,
    pub muted: bool,
    pub volume: f32,

    pub commands: Receiver<MediaControlEvent>,
    controls: Option<MediaControls>,
    pub end: bool,
}
impl Player {
    pub fn new(hwnd: Option<*mut std::ffi::c_void>, cfg: &serde_json::Value) -> Self {
        let (tx, commands) = mpsc::channel();
        let controls = hwnd
            .and_then(|_| {
                MediaControls::new(PlatformConfig {
                    display_name: "Моя музыка",
                    dbus_name: "my_music",
                    hwnd,
                })
                .ok()
            })
            .and_then(|mut c| {
                c.attach(move |e| {
                    let _ = tx.send(e);
                })
                .ok()?;
                Some(c)
            });
        Self {
            device: None,
            device_check: 0,
            resume_at: None,
            stream: None,
            sink: None,
            song: None,
            queue: Queue {
                shuffle: cfg["playback_shuffle"] == true,
                repeat: cfg["playback_repeat"].as_u64().unwrap_or(0) % 3,
                ..Default::default()
            },
            muted: false,
            volume: (cfg["volume"].as_f64().unwrap_or(80.) / 100.).clamp(0., 1.) as f32,

            controls,
            commands,
            end: false,
        }
    }
    pub fn handle_device_change(&mut self) -> bool {
        if self.stream.is_none() || now() == self.device_check {
            return false;
        }
        self.device_check = now();
        if self.device == output() {
            return false;
        }
        self.resume_at = Some(self.ms());
        self.sink = None;
        self.stream = None;
        self.publish();
        true
    }
    pub fn playing(&self) -> bool {
        self.sink
            .as_ref()
            .is_some_and(|s| !s.is_paused() && !self.end)
    }
    pub fn ms(&self) -> u64 {
        if let Some(ms) = self.resume_at {
            return ms;
        }
        if self.end {
            return self.duration();
        }
        self.sink
            .as_ref()
            .map(|s| s.get_pos().as_millis() as u64)
            .unwrap_or(0)
    }
    pub fn duration(&self) -> u64 {
        self.song.as_ref().map(|s| s.ms).unwrap_or(0)
    }
    pub fn load(&mut self, s: &Song, paused: bool) -> Result<()> {
        anyhow::ensure!(
            s.path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp3")),
            "Ожидался файл MP3"
        );
        let file = File::open(&s.path).context("Не удалось открыть MP3")?;
        let source = Decoder::new_mp3(BufReader::new(file)).context("Повреждённый MP3")?;
        let mut s = s.clone();
        if let Some(duration) = source.total_duration() {
            if s.ms == 0 {
                s.ms = duration.as_millis() as u64
            }
        }
        if self.stream.is_none() {
            self.device = output();
            self.stream = Some(OutputStream::try_default().context("Нет устройства вывода")?)
        }
        let sink = Sink::try_new(&self.stream.as_ref().unwrap().1)?;
        sink.set_volume(if self.muted { 0. } else { self.volume });
        if paused {
            sink.pause()
        }
        sink.append(source);
        self.sink = Some(sink);
        self.resume_at = None;
        self.end = false;

        if let Some(c) = &mut self.controls {
            let url = reqwest::Url::from_file_path(&s.cover)
                .ok()
                .filter(|_| s.cover.is_file());
            let _ = c.set_metadata(MediaMetadata {
                title: Some(&s.title),
                artist: Some(&s.artist),
                album: Some(&s.album),
                duration: Some(Duration::from_millis(s.ms)),
                cover_url: url.as_ref().map(|u| u.as_str()),
            });
        }
        self.song = Some(s);
        self.publish();
        Ok(())
    }
    pub fn publish(&mut self) {
        let progress = Some(MediaPosition(Duration::from_millis(self.ms())));
        let state = if self.song.is_none() {
            MediaPlayback::Stopped
        } else if self.playing() {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        if let Some(c) = &mut self.controls {
            let _ = c.set_playback(state);
        }
    }
    pub fn toggle(&mut self) -> Result<()> {
        if let (Some(ms), Some(song)) = (self.resume_at, self.song.as_ref()) {
            let song = song.clone();
            self.load(&song, true)?;
            self.seek(ms)?;
        }
        if self.end {
            if let Some(s) = self.song.clone() {
                return self.load(&s, false);
            }
        }
        if let Some(s) = &self.sink {
            if s.is_paused() {
                s.play()
            } else {
                s.pause()
            }
        }
        self.publish();
        Ok(())
    }
    pub fn seek(&mut self, ms: u64) -> Result<()> {
        if self.end {
            if let Some(s) = self.song.clone() {
                self.load(&s, true)?
            }
        }
        if let Some(s) = &self.sink {
            s.try_seek(Duration::from_millis(
                ms.min(self.duration().saturating_sub(1)),
            ))
            .map_err(|_| anyhow::anyhow!("Перемотка недоступна"))?
        }
        self.publish();
        Ok(())
    }
    pub fn stop(&mut self) {
        self.resume_at = None;
        self.sink = None;
        self.stream = None;
        self.song = None;

        self.queue.ids.clear();
        self.queue.order.clear();
        self.end = false;
        self.publish()
    }
}
#[test]
fn traversal() {
    let mut q = Queue {
        ids: vec!["a".into(), "b".into(), "c".into()],
        ..Default::default()
    };
    q.reset("c");
    assert!(q.step(false).is_none());
    q.repeat = 1;
    assert_eq!(q.step(false).unwrap(), "a");
    assert_eq!(q.step(true).unwrap(), "c");
    q.shuffle = true;
    q.reset("a");
    let b = q.step(false).unwrap();
    let c = q.step(false).unwrap();
    assert_ne!(b, c);
    assert_ne!(b, "a");
    assert_eq!(q.step(true).unwrap(), b);
    assert_eq!(q.step(false).unwrap(), c);
    assert_ne!(q.step(false).unwrap(), c)
}
