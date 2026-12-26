#![windows_subsystem = "windows"]
mod discovery;
use discovery::{Discovery, Feed};
mod files;
mod player;
mod service;
mod store;
mod timeline;
mod ui;
mod update;
mod win;
use gpui::{prelude::*, *};
use player::Player;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{json, Value};
use service::{Event, Service, Task, AUTH, DEVICE};
use souvlaki::MediaControlEvent as Media;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::Duration,
};
use store::*;
type Res<T> = anyhow::Result<T>;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Library,
    Online,
    Stats,
    Settings,
    Account,
    Queue,
    Stage,
    Details,
}
struct Music {
    _tray: Option<tray_icon::TrayIcon>,
    window: AnyWindowHandle,
    store: Store,
    cfg: Value,
    rows: Vec<Song>,
    history: Vec<(String, u64)>,
    list: Vec<usize>,
    p: Player,
    page: Page,
    previous: Page,
    scope: usize,
    update: update::Update,
    online: Discovery,
    other_query: String,
    volume_hover: bool,
    query: String,
    typing: bool,
    selected: usize,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    artwork: Option<Receiver<()>>,
    cards: ScrollHandle,
    words: ScrollHandle,
    timeline: timeline::Timeline,
    motion: ui::Motion,
    msg: String,
    undo: Vec<String>,
    job: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    device: Value,
    account: Value,
    poll: u64,
    auto: u64,
    syncing: bool,
    closing: bool,

    tint: u32,
    folder: Option<PathBuf>,
    light: bool,
    normal_size: Size<Pixels>,
    mini: bool,
    notice: String,
}
impl Music {
    fn new(store: Store, w: &mut Window, cx: &mut Context<Self>) -> Res<Self> {
        let cfg = store.cfg()?;
        let hwnd = match HasWindowHandle::window_handle(&*w).ok().map(|h| h.as_raw()) {
            Some(RawWindowHandle::Win32(h)) => Some(h.hwnd.get() as *mut _),
            _ => None,
        };
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let p = Player::new(hwnd, &cfg);
        let mut s = Self {
            _tray: win::tray(),
            window: Window::window_handle(w),
            store,
            cfg,
            rows: vec![],
            history: vec![],
            list: vec![],
            p,
            page: Page::Home,
            previous: Page::Home,
            scope: 0,
            update: Default::default(),
            online: Default::default(),
            other_query: String::new(),
            volume_hover: false,
            query: String::new(),
            typing: false,
            selected: 0,
            focus,
            scroll: Default::default(),
            artwork: None,
            cards: Default::default(),
            words: Default::default(),
            timeline: Default::default(),
            motion: Default::default(),
            msg: String::new(),
            undo: vec![],
            job: None,
            cancel: Default::default(),
            device: Value::Null,
            account: Value::Null,
            poll: 0,
            auto: 0,
            syncing: false,
            closing: false,

            tint: 0xd54d82,
            folder: None,
            light: false,
            normal_size: w.viewport_size(),
            mini: false,
            notice: String::new(),
        };
        s.reload()?;
        s.update.startup();
        if s.device["expires_at"].as_f64().unwrap_or_default() > now() as f64 {
            s.poll = now() + 5;
            s.page = Page::Account
        }
        let last = s
            .store
            .db()?
            .query_row("SELECT value FROM meta WHERE key='last_sync'", [], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or_default();
        s.auto = last as u64 + s.hours();
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |v, cx| {
                if v.job.is_some() {
                    v.cancel.store(true, Ordering::Relaxed);
                    v.closing = true;
                    cx.notify();
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
        cx.spawn(async move |this, cx| {
            let mut interval = 100;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(interval))
                    .await;
                if this
                    .update(cx, |v, cx| {
                        interval = if v.p.playing()
                            && matches!(v.page, Page::Stage | Page::Details)
                            && !v.mini
                        {
                            40
                        } else {
                            100
                        };
                        if let Err(e) = v.tick(cx) {
                            v.msg = files::safe(&e);
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Ok(s)
    }
    fn reload(&mut self) -> Res<()> {
        let selected = self.rows.get(self.selected).map(|s| s.id.clone());
        self.rows = self.store.songs()?;
        let missing: Vec<_> = self
            .rows
            .iter()
            .filter(|s| s.saved())
            .map(|r| (r.path.clone(), r.cover.clone()))
            .collect();
        let (tx, rx) = mpsc::channel();
        self.artwork = Some(rx);
        std::thread::spawn(move || {
            for (file, cover) in missing {
                if !cover.exists()
                    && files::embedded_cover(&file, &cover).is_ok()
                    && tx.send(()).is_err()
                {
                    break;
                }
            }
        });
        if let Some(id) = selected {
            if let Some(i) = self.rows.iter().position(|s| s.id == id) {
                self.selected = i
            } else if self.page == Page::Details {
                self.page = Page::Library
            }
        }
        self.history = self.store.plays()?;
        self.cfg = self.store.cfg()?;
        self.account = self.store.get(AUTH).unwrap_or_default()["account"].take();
        self.device = self.store.get(DEVICE).unwrap_or_default();
        self.filter();
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        if self.rows.is_empty() && self.page == Page::Details {
            self.page = Page::Library
        }
        Ok(())
    }
    fn hours(&self) -> u64 {
        self.cfg["auto_hours"].as_u64().unwrap_or(6).clamp(1, 24) * 3600
    }
    fn filter(&mut self) {
        let q = if self.page == Page::Online {
            &self.other_query
        } else {
            &self.query
        }
        .to_lowercase();
        self.list = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.liked == (self.scope != 3)
                    && match self.scope {
                        1 => r.saved(),
                        2 => !r.saved(),
                        _ => true,
                    }
                    && (q.is_empty()
                        || format!("{} {} {}", r.title, r.artist, r.album)
                            .to_lowercase()
                            .contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
    }
    fn browse(&mut self, feed: Feed, remember: bool) {
        if let Feed::Search(q, ..) = &feed {
            if self.page == Page::Online {
                self.query = q.clone()
            } else {
                self.other_query = q.clone()
            }
        }
        self.online.start(self.store.clone(), feed, remember);
        self.go(Page::Online)
    }
    fn search(&mut self, playlists: bool) {
        self.online.playlists = playlists;
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            self.typing = true;
            return;
        }
        self.browse(Feed::Search(q, playlists, 0), true);
    }
    fn go(&mut self, page: Page) {
        self.typing = false;
        if !matches!(self.page, Page::Stage | Page::Details) {
            self.previous = self.page
        }
        if (page == Page::Online) != (self.page == Page::Online) {
            std::mem::swap(&mut self.query, &mut self.other_query);
        }
        if page == Page::Online && self.online.feed.is_none() {
            self.online
                .start(self.store.clone(), Feed::Chart("russia"), false)
        }
        self.page = page;
        self.motion.enter();
        if matches!(page, Page::Stage | Page::Details) {
            self.words = Default::default();
        }
        self.scroll = Default::default();
        if page == Page::Library {
            self.filter()
        }
    }
    fn set(&mut self, k: &str, value: Value) -> Res<()> {
        let mut cfg = self.store.cfg()?;
        cfg[k] = value;
        self.store.put("settings.json", &cfg)?;
        self.cfg = cfg;
        Ok(())
    }
    fn begin(&mut self, task: Task) {
        if self.job.is_some() {
            return;
        }
        self.cancel = Default::default();
        let cancel = self.cancel.clone();
        let store = self.store.clone();
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.syncing = matches!(task, Task::Sync(_));
        self.msg.clear();
        self.notice = match task {
            Task::Favorite(..) => "Обновляем избранное…".into(),
            Task::Poll => String::new(),
            Task::Login | Task::Token(_) => "Проверяем вход…".into(),
            Task::Move(_) => "Проверяем файлы…".into(),
            Task::Sync(_) => "Подключаемся…".into(),
        };
        std::thread::spawn(move || {
            let result = Service::run(store, tx.clone(), cancel, task);
            let _ = tx.send(Event::Done(result));
        });
    }
    fn sync(&mut self, retry: bool) {
        if !self.store.0.join(AUTH).is_file() {
            self.go(Page::Account);
            self.msg = "Сначала войдите через Яндекс".into()
        } else {
            self.auto = now() + self.hours();
            self.begin(Task::Sync(retry))
        }
    }
    fn tick(&mut self, cx: &mut Context<Self>) -> Res<()> {
        let mut changed = self.motion.resume_due() || self.p.playing();
        changed |= self.online.poll();
        changed |= self.update.poll();
        if let Some(rx) = &self.artwork {
            loop {
                match rx.try_recv() {
                    Ok(()) => changed = true,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.artwork = None;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        while let Some(action) = win::tray_action() {
            changed = true;
            match action.as_str() {
                "show" => {
                    let _ = self.window.update(cx, |_, w, _| w.activate_window());
                }
                "toggle" => self.toggle()?,
                "previous" => self.advance(true, false)?,
                "next" => self.advance(false, false)?,
                "sync" => self.sync(false),
                "stop" => self.cancel.store(true, Ordering::Relaxed),
                "quit" => {
                    if self.job.is_some() {
                        self.closing = true;
                        self.cancel.store(true, Ordering::Relaxed)
                    } else {
                        cx.quit();
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        if self.p.handle_device_change() {
            self.msg = "Изменилось устройство вывода. Нажмите «Продолжить»".into();
            changed = true
        }
        while let Ok(event) = self.p.commands.try_recv() {
            changed = true;
            match event {
                Media::Next => self.advance(false, false)?,
                Media::Previous => self.advance(true, false)?,
                Media::Toggle => self.toggle()?,
                Media::Play if !self.p.playing() => self.toggle()?,
                Media::Pause if self.p.playing() => self.toggle()?,
                Media::Stop => self.p.stop(),
                Media::SetPosition(pos) => self.p.seek(pos.0.as_millis() as u64)?,
                _ => {}
            }
        }
        if self.p.playing() && self.p.sink.as_ref().is_some_and(|s| s.empty()) {
            self.advance(false, true)?
        }
        while let Some(rx) = &self.job {
            let event = match rx.try_recv() {
                Ok(e) => e,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => Event::Done(Err(anyhow::anyhow!("Операция прервана"))),
            };
            changed = true;
            match event {
                Event::Progress(t) => self.notice = t,
                Event::Code => {
                    self.device = self.store.get(DEVICE).unwrap_or_default();
                    self.poll = now() + 5;
                    let url = service::device_url(&self.device)?;
                    cx.write_to_clipboard(ClipboardItem::new_string(text(
                        &self.device["user_code"],
                    )));
                    let _ = open::that_detached(url);
                }
                Event::Done(result) => {
                    self.job = None;
                    if self.cfg["notify_results"] == true && self.syncing {
                        let msg = match &result {
                            Ok(msg) => msg.clone(),
                            Err(e) => files::safe(e),
                        };
                        cx.show_system_notification(SystemNotification {
                            tag: "music-sync".into(),
                            title: "Моя музыка".into(),
                            body: msg.into(),
                            actions: vec![],
                        });
                    }
                    self.syncing = false;
                    self.notice.clear();
                    if self.closing {
                        cx.quit();
                        return Ok(());
                    }
                    match result {
                        Ok(t) if t.is_empty() => self.poll = now() + 7,
                        Ok(t) => {
                            self.reload()?;
                            if self.device["user_code"].is_null() {
                                self.poll = 0
                            }
                            self.msg = t;
                        }
                        Err(e) => {
                            self.poll = 0;
                            self.msg = files::safe(&e);
                            self.reload()?;
                        }
                    }
                }
            }
        }
        if self.job.is_none() {
            if self.poll > 0 && now() >= self.poll {
                self.begin(Task::Poll)
            } else if self.cfg["auto_sync"] == true
                && now() >= self.auto
                && self.store.0.join(AUTH).is_file()
            {
                self.auto = now() + 60;
                if self.cfg["wifi_only"] != true || win::wifi() {
                    self.sync(false);
                    changed = true
                }
            }
        }
        if changed {
            cx.notify()
        }
        Ok(())
    }
    fn load(&mut self, i: usize, paused: bool) -> Res<()> {
        let s = &self.rows[i];
        self.p.load(s, paused)?;
        self.cards.set_offset(point(px(0.), px(0.)));
        self.msg.clear();
        self.timeline = timeline::Timeline::read(self.p.song.as_ref().unwrap(), &self.store);
        self.motion.track(self.tint);
        self.words = Default::default();
        self.tint = win::tint(&s.cover).unwrap_or(0xd54d82);
        self.store.played(&s.id)?;
        self.history = self.store.plays()?;
        Ok(())
    }
    fn play(&mut self, i: usize) -> Res<()> {
        let Some(s) = self.rows.get(i) else {
            return Ok(());
        };
        if !s.saved() {
            self.selected = i;
            self.go(Page::Details);
            return Ok(());
        }
        if self.p.song.as_ref().is_some_and(|a| a.id == s.id) {
            return self.p.toggle();
        }
        if self.page == Page::Queue && s.saved() {
            let at = self.p.queue.index;
            if let Some(offset) = self.p.queue.order[at..].iter().position(|k| k == &s.id) {
                self.load(i, false)?;
                self.p.queue.index = at + offset;
                return Ok(());
            }
        }
        let id = s.id.clone();
        let ids = self
            .rows
            .iter()
            .filter(|a| a.saved() && a.liked == s.liked)
            .map(|a| a.id.clone())
            .collect();
        self.load(i, false)?;
        self.p.queue.ids = ids;
        self.p.queue.reset(&id);
        Ok(())
    }
    fn toggle(&mut self) -> Res<()> {
        if self.p.song.is_some() {
            return self.p.toggle();
        }
        if let Some(i) = self.list.iter().copied().find(|i| self.rows[*i].saved()) {
            self.play(i)
        } else {
            self.go(Page::Library);
            self.msg = "В этом списке пока нет скачанных треков".into();
            Ok(())
        }
    }
    fn advance(&mut self, back: bool, auto: bool) -> Res<()> {
        if back && self.p.ms() > 3000 {
            return self.p.seek(0);
        }
        if auto && self.p.queue.repeat == 2 {
            if let Some(song) = self.p.song.clone() {
                if self.p.load(&song, false).is_ok() {
                    return Ok(());
                }
                self.msg = "Не удалось повторить трек".into();
            }
        }
        let paused = !self.p.playing() && !self.p.end;
        for _ in 0..self.p.queue.ids.len() {
            let Some(id) = self.p.queue.step(back) else {
                break;
            };
            if let Some(i) = self.rows.iter().position(|v| v.id == id && v.saved()) {
                if self.load(i, paused).is_ok() {
                    return Ok(());
                }
                self.msg = "Пропущен недоступный файл".into();
            }
        }
        if back {
            self.p.seek(0)?
        } else if auto {
            self.p.end = true;
            self.p.publish()
        }
        Ok(())
    }
    fn hide(&mut self, ids: Vec<String>) -> Res<()> {
        self.store.hide(&ids, true)?;
        self.undo = ids;
        self.msg = "Убрано из архива. Файлы сохранены".into();
        self.reload()?;
        self.go(Page::Library);
        Ok(())
    }
    fn align(&mut self, index: Option<usize>) -> Res<()> {
        self.timeline
            .mark(&self.store, index.map(|i| (i, self.p.ms())))?;
        self.motion.follow();
        Ok(())
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> Res<()> {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let ctrl = k.modifiers.control;
        if self.page == Page::Stage
            && !self.typing
            && key == "t"
            && !e.is_held
            && !self.timeline.rows.is_empty()
        {
            let index = self
                .timeline
                .anchors
                .keys()
                .next_back()
                .map_or(0, |v| v + 1);
            if index < self.timeline.rows.len() {
                self.align(Some(index))?
            }
            return Ok(());
        }
        if ctrl && key == "k" {
            self.go(Page::Online);
            self.typing = true;
            return Ok(());
        }
        if ctrl && key == "f" {
            self.go(Page::Library);
            self.typing = true;
            return Ok(());
        }
        if key == "escape" {
            if self.typing || !self.query.is_empty() {
                self.typing = false;
                self.query.clear();
                self.filter()
            } else if w.is_fullscreen() {
                w.toggle_fullscreen()
            } else {
                self.go(self.previous)
            }
            return Ok(());
        }
        if self.typing {
            match key {
                "backspace" => {
                    self.query.pop();
                }
                "enter" => {
                    self.typing = false;
                    if self.page == Page::Online {
                        self.search(self.online.playlists);
                    } else if let Some(&i) = self.list.first() {
                        self.play(i)?
                    }
                }
                "v" if ctrl => {
                    if let Some(t) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.query.extend(t.chars().take(200))
                    }
                }
                "space" => self.query.push(' '),
                _ if !ctrl => {
                    if let Some(t) = &k.key_char {
                        self.query.push_str(t)
                    }
                }
                _ => {}
            }
            if self.page != Page::Online {
                self.filter();
                self.scroll = Default::default();
            }
        } else {
            match key {
                "space" => self.toggle()?,
                "right" if ctrl => self.advance(false, false)?,
                "left" if ctrl => self.advance(true, false)?,
                "right" => self.p.seek(self.p.ms() + 5000)?,
                "left" => self.p.seek(self.p.ms().saturating_sub(5000))?,
                "f5" => self.sync(false),
                "f11" => w.toggle_fullscreen(),
                _ => {}
            }
        }
        Ok(())
    }
}
fn run() -> Res<()> {
    let store = Store::open()?;
    let _guard = store.lock("native.lock")?;
    store.cfg()?;
    store.songs()?;
    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_app_identity("holorigg.MyMusic", "Моя музыка");
        let area = cx
            .primary_display()
            .map(|d| d.bounds().size)
            .unwrap_or(size(px(1366.), px(860.)));
        let bounds = Bounds::centered(
            None,
            size(
                px(1220.).min(area.width - px(32.)),
                px(780.).min(area.height - px(80.)),
            ),
            cx,
        );
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(420.), px(124.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Моя музыка".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            |w, cx| cx.new(|cx| Music::new(store, w, cx).expect("Не удалось открыть библиотеку")),
        )
        .expect("GPUI");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.activate(true);
    });
    Ok(())
}
fn main() {
    std::panic::set_hook(Box::new(|e| {
        if let Ok(p) = std::env::var("MUSIC_DATA_DIR") {
            let _ = std::fs::write(PathBuf::from(p).join("native-error.log"), e.to_string());
        }
    }));
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("Моя музыка")
            .set_description(files::safe(&e))
            .show();
    }
}
