use crate::{
    files,
    service::{id, Service},
    store::*,
};
use anyhow::{ensure, Context, Result};
use reqwest::{blocking::Client, redirect::Policy, Url};
use serde_json::Value;
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::Duration,
};

#[derive(Clone, Debug)]
pub enum Feed {
    Search(String, bool, usize),
    Chart(&'static str),
    Similar(String, String),
    Playlist(String, String, String),
    Mix(Vec<String>),
}
impl Feed {
    pub fn title(&self) -> String {
        match self {
            Self::Search(q, pl, _) => format!(
                "{}  ·  {}",
                if *pl {
                    "Плейлисты"
                } else {
                    "Треки"
                },
                q
            ),
            Self::Chart("world") => "Мировой чарт".into(),
            Self::Chart(_) => "Чарт России".into(),
            Self::Similar(_, name) => format!("Похоже на «{name}»"),
            Self::Playlist(_, _, name) => name.clone(),
            Self::Mix(_) => "По вашим вкусам".into(),
        }
    }
}
#[derive(Clone)]
pub struct Item {
    pub song: Song,
    pub raw: Value,
    pub playlist: Option<Feed>,
    pub link: String,
}
#[derive(Default)]
pub struct Results {
    pub items: Vec<Item>,
    pub more: bool,
}
enum Reply {
    Rows(Result<Results>),
    Artwork,
}
#[derive(Default)]
pub struct Discovery {
    pub feed: Option<Feed>,
    pub back: Vec<Feed>,
    pub results: Results,
    pub loading: bool,
    pub error: String,
    pub playlists: bool,
    rx: Option<Receiver<Reply>>,
    visible: Option<mpsc::Sender<std::ops::Range<usize>>>,
    last_range: std::ops::Range<usize>,
    stop: Arc<AtomicBool>,
}
impl Discovery {
    pub fn show(&mut self, range: std::ops::Range<usize>) {
        if range != self.last_range {
            if let Some(tx) = &self.visible {
                let _ = tx.send(range.clone());
            }
            self.last_range = range;
        }
    }
    pub fn start(&mut self, store: Store, feed: Feed, remember: bool) {
        if remember {
            if let Some(old) = self.feed.take() {
                self.back.push(old);
                if self.back.len() > 20 {
                    self.back.remove(0);
                }
            }
        }
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        let cancel = self.stop.clone();
        self.loading = true;
        self.results = Results::default();
        self.error.clear();
        if let Feed::Search(_, pl, _) = &feed {
            self.playlists = *pl
        }
        self.feed = Some(feed.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (visible, ranges) = mpsc::channel::<std::ops::Range<usize>>();
        self.visible = Some(visible);
        self.last_range = 0..0;
        std::thread::spawn(move || {
            let api = match public_api(store, cancel) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.send(Reply::Rows(Err(e)));
                    return;
                }
            };
            let result = fetch(&api, &feed);
            let covers: Vec<_> = result
                .as_ref()
                .map(|r| {
                    r.items
                        .iter()
                        .map(|i| (i.song.uri.clone(), i.song.cover.clone()))
                        .collect()
                })
                .unwrap_or_default();
            if tx.send(Reply::Rows(result)).is_err() {
                return;
            }
            let mut attempted = HashSet::new();
            while let Ok(mut range) = ranges.recv() {
                loop {
                    if let Some(latest) = ranges.try_iter().last() {
                        range = latest
                    }
                    let Some(i) = range.next() else { break };
                    let Some((uri, path)) = covers.get(i) else {
                        break;
                    };
                    if !attempted.insert(path) {
                        continue;
                    }
                    if api.check().is_err() {
                        break;
                    }
                    if uri.is_empty() || path.exists() {
                        continue;
                    }
                    if let Ok(bytes) = api.public(uri, 2 * 1024 * 1024) {
                        if image::guess_format(&bytes).is_ok()
                            && atomic(path, &bytes).is_ok()
                            && tx.send(Reply::Artwork).is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Reply::Rows(r)) => {
                    self.loading = false;
                    changed = true;
                    match r {
                        Ok(data) => self.results = data,
                        Err(e) => self.error = files::safe(&e),
                    }
                }
                Ok(Reply::Artwork) => changed = true,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.rx = None;
                    if self.loading {
                        self.error = "Запрос прерван".into();
                        self.loading = false;
                        changed = true
                    }
                }
            }
        }
        changed
    }
}
fn public_api(store: Store, cancel: Arc<AtomicBool>) -> Result<Service> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(14))
        .redirect(Policy::none())
        .build()?;
    Ok(Service {
        client,
        store,
        cancel,
        tx: mpsc::channel().0,
        token: String::new(),
    })
}
fn query(q: &str, pl: bool, page: usize) -> Result<String> {
    let url = Url::parse_with_params(
        "https://api.music.yandex.net/search",
        [
            ("text", q),
            ("type", if pl { "playlist" } else { "track" }),
            ("page", &page.to_string()),
            ("nocorrect", "false"),
        ],
    )?;
    Ok(format!("/search?{}", url.query().unwrap_or_default()))
}
fn item(store: &Store, t: &Value, pl: bool) -> Result<Item> {
    let title = text(&t["title"]);
    ensure!(!title.is_empty(), "Нет названия");
    let (key, artist, cover, playlist, link) = if pl {
        let uid = id(&t["uid"])?;
        let kind = id(&t["kind"])?;
        let key = format!("{uid}:{kind}");
        let link = format!("https://music.yandex.ru/users/{uid}/playlists/{kind}");
        (
            key,
            format!("{} треков", t["trackCount"].as_u64().unwrap_or(0)),
            t["cover"]["uri"].as_str().or_else(|| t["ogImage"].as_str()),
            Some(Feed::Playlist(uid, kind, title.clone())),
            link,
        )
    } else {
        let key = id(&t["id"])?;
        let artist = t["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| text(&a["name"]))
            .collect::<Vec<_>>()
            .join(", ");
        let link = match id(&t["albums"][0]["id"]) {
            Ok(a) => format!("https://music.yandex.ru/album/{a}/track/{key}"),
            Err(_) => format!("https://music.yandex.ru/track/{key}"),
        };
        (
            key,
            artist,
            t["coverUri"]
                .as_str()
                .or_else(|| t["albums"][0]["coverUri"].as_str()),
            None,
            link,
        )
    };
    let uri = cover
        .map(|v| {
            format!(
                "https://{}",
                v.trim_start_matches("https://").replace("%%", "100x100")
            )
        })
        .unwrap_or_default();
    let cover = store
        .0
        .join("cover_cache")
        .join(format!("{}.image", digest(uri.as_bytes())));
    let song = Song {
        id: key,
        title,
        artist,
        album: text(&t["albums"][0]["title"]),
        ms: t["durationMs"].as_u64().unwrap_or(0),
        uri,
        cover,
        ..Default::default()
    };
    Ok(Item {
        song,
        raw: t.clone(),
        playlist,
        link,
    })
}
fn fetch(api: &Service, feed: &Feed) -> Result<Results> {
    let mut out = Results::default();
    let mut seen = HashSet::new();
    let mut push = |v: &Value, pl| {
        let v = if v["track"].is_object() {
            &v["track"]
        } else {
            v
        };
        if let Ok(hit) = item(&api.store, v, pl) {
            if seen.insert(hit.song.id.clone()) {
                out.items.push(hit)
            }
        }
    };
    match feed {
        Feed::Search(q, pl, page) => {
            let r = api.api(&query(q, *pl, *page)?, None)?;
            let section = &r[if *pl { "playlists" } else { "tracks" }];
            for v in section["results"].as_array().into_iter().flatten() {
                push(v, *pl)
            }
            out.more = (*page + 1) * (section["perPage"].as_u64().unwrap_or(20) as usize)
                < section["total"].as_u64().unwrap_or(0) as usize;
        }
        Feed::Chart(region) => {
            let r = api.api(&format!("/landing3/chart/{region}"), None)?;
            for v in r["chart"]["tracks"].as_array().context("Чарт недоступен")? {
                push(v, false)
            }
        }
        Feed::Playlist(uid, kind, _) => {
            let r = api.api(&format!("/users/{uid}/playlists/{kind}"), None)?;
            for v in r["tracks"].as_array().context("Плейлист недоступен")? {
                push(v, false)
            }
        }
        Feed::Similar(key, _) => {
            let key = id(&Value::String(key.clone()))?;
            let r = api.api(&format!("/tracks/{key}/similar"), None)?;
            for v in r["similarTracks"].as_array().into_iter().flatten() {
                push(v, false)
            }
        }
        Feed::Mix(keys) => {
            let mut groups = vec![];
            for key in keys.iter().take(4) {
                api.check()?;
                let key = id(&Value::String(key.clone()))?;
                if let Ok(mut r) = api.api(&format!("/tracks/{key}/similar"), None) {
                    if let Value::Array(group) = r["similarTracks"].take() {
                        groups.push(group)
                    }
                }
            }
            ensure!(!groups.is_empty(), "Нет рекомендаций. Выберите другой трек");
            for i in 0..groups.iter().map(Vec::len).max().unwrap_or(0) {
                for g in &groups {
                    if let Some(t) = g.get(i) {
                        push(t, false)
                    }
                }
            }
            out.items.retain(|i| !keys.contains(&i.song.id))
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaped_search_and_playlist() -> Result<()> {
        let path = query("Кино & a?x=3", false, 2)?;
        let u = Url::parse(&format!("https://api.music.yandex.net{path}"))?;
        assert_eq!(u.query_pairs().next().unwrap().1, "Кино & a?x=3");
        let root = tempfile::tempdir()?;
        let store = Store::at(root.path().to_owned())?;
        let p = item(
            &store,
            &serde_json::json!({"uid":42,"kind":7,"title":"Mix","trackCount":3}),
            true,
        )?;
        assert!(matches!(p.playlist, Some(Feed::Playlist(..))));
        Ok(())
    }
    #[test]
    #[ignore = "Live public metadata only"]
    fn live_catalog() -> Result<()> {
        let root = tempfile::tempdir()?;
        let api = public_api(Store::at(root.path().to_owned())?, Default::default())?;
        let mut songs = fetch(&api, &Feed::Search("Justice".into(), false, 0))?;
        assert!(songs.more);
        let hit = songs.items.remove(0);
        let cover = api.public(&hit.song.uri, 2 * 1024 * 1024)?;
        image::guess_format(&cover)?;
        atomic(&hit.song.cover, &cover)?;
        let similar = fetch(&api, &Feed::Similar(hit.song.id.clone(), String::new()))?;
        assert!(!similar.items.is_empty());
        let mix = fetch(
            &api,
            &Feed::Mix(vec![hit.song.id, songs.items[0].song.id.clone()]),
        )?;
        assert!(!mix.items.is_empty());
        let pl = fetch(&api, &Feed::Search("Justice".into(), true, 0))?;
        let tracks = fetch(&api, pl.items[0].playlist.as_ref().unwrap())?;
        assert!(!tracks.items.is_empty());
        for region in ["world", "russia"] {
            assert!(!fetch(&api, &Feed::Chart(region))?.items.is_empty())
        }
        Ok(())
    }
}
