use crate::store::*;
use anyhow::{bail, ensure, Context, Result};
use reqwest::{blocking::Client, redirect::Policy, Url};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Duration,
};
pub const AUTH: &str = "auth_private.json";
pub const DEVICE: &str = "device_private.json";
const CLIENT: &str = "23cabbbdc6cd418abb4b39c32c41195d";
const SECRET: &str = "53bc75238f0c4d08a118e51fe9203300";
pub enum Event {
    Progress(String),
    Code,
    Done(Result<String>),
}
pub enum Task {
    Login,
    Poll,
    Token(String),
    Sync(bool),
    Favorite(Value, bool),
    Move(std::path::PathBuf),
}
pub struct Service {
    pub store: Store,
    pub client: Client,
    pub tx: Sender<Event>,
    pub cancel: Arc<AtomicBool>,
    pub(crate) token: String,
}
pub(crate) fn id(v: &Value) -> Result<String> {
    let s = if let Some(n) = v.as_u64() {
        n.to_string()
    } else {
        text(v)
    };
    ensure!(
        s.len() < 64
            && s.split(':')
                .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())),
        "Некорректный ID"
    );
    Ok(s)
}
fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str().is_some_and(|h| {
            ["yandex.ru", "yandex.net"]
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{d}")))
        })
}
pub fn device_url(data: &Value) -> Result<String> {
    let s = text(&data["verification_url"]);
    let u = Url::parse(&s)?;
    ensure!(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && (matches!(u.host_str(), Some("oauth.yandex.ru" | "oauth.yandex.com"))
                || u.host_str() == Some("ya.ru") && u.path() == "/device"),
        "Неверный адрес входа"
    );
    Ok(s)
}
impl Service {
    pub fn run(
        store: Store,
        tx: Sender<Event>,
        cancel: Arc<AtomicBool>,
        task: Task,
    ) -> Result<String> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .redirect(Policy::none())
            .build()?;
        let mut s = Service {
            store,
            client,
            tx,
            cancel,
            token: String::new(),
        };
        match task {
            Task::Move(p) => s.relocate(&p),
            Task::Favorite(track, liked) => {
                let _guard = s.store.lock("music_worker.lock")?;
                s.token = text(&s.store.get(AUTH)?["access_token"]);
                ensure!(!s.token.is_empty(), "Войдите через Яндекс");
                let uid = s.account_uid()?;
                let key = id(&track["id"])?;
                let action = if liked { "add-multiple" } else { "remove" };
                let result = s.api(&format!("/users/{uid}/likes/tracks/{action}"), Some(key))?;
                s.commit_favorite(&uid, &track, liked, &result)?;
                Ok(if liked {
                    "Добавлено в избранное Яндекс Музыки"
                } else {
                    "Убрано из избранного Яндекс Музыки"
                }
                .into())
            }
            Task::Sync(retry) => {
                let _lock = s.store.lock("music_worker.lock")?;
                ensure!(
                    !s.store.0.join("relocation.json").exists(),
                    "Сначала завершите перенос в прежнем клиенте"
                );
                s.token = text(&s.store.get(AUTH)?["access_token"]);
                ensure!(!s.token.is_empty(), "Войдите через Яндекс");
                s.sync(retry)
            }
            Task::Login => {
                let mut d = s.oauth(
                    "device/code",
                    &[
                        ("client_id", CLIENT),
                        ("device_name", "Моя музыка Windows"),
                        ("device_id", &format!("{:016x}", rand::random::<u64>())),
                    ],
                )?;
                device_url(&d)?;
                ensure!(
                    d["user_code"].is_string() && d["device_code"].is_string(),
                    "Яндекс не выдал код"
                );
                d["expires_at"] = json!(now() + d["expires_in"].as_u64().unwrap_or(600));
                s.store.put(DEVICE, &d)?;
                s.check()?;
                let _ = s.tx.send(Event::Code);
                Ok("Подтвердите вход в браузере".into())
            }
            Task::Poll => {
                let d = s.store.get(DEVICE)?;
                ensure!(
                    d["expires_at"].as_f64().unwrap_or(0.) > now() as f64,
                    "Код истёк. Запросите новый"
                );
                let v = s.oauth(
                    "token",
                    &[
                        ("grant_type", "device_code"),
                        ("code", &text(&d["device_code"])),
                        ("client_id", CLIENT),
                        ("client_secret", SECRET),
                    ],
                )?;
                if matches!(
                    v["error"].as_str(),
                    Some("authorization_pending" | "slow_down")
                ) {
                    return Ok(String::new());
                }
                s.check()?;
                ensure!(
                    s.store.get(DEVICE)?["device_code"] == d["device_code"],
                    "Код входа изменился"
                );
                s.authorize(v)
            }
            Task::Token(t) => s.authorize(json!({"access_token":t})),
        }
    }
    fn oauth(&self, path: &str, data: &[(&str, &str)]) -> Result<Value> {
        Ok(self
            .client
            .post(format!("https://oauth.yandex.ru/{path}"))
            .form(data)
            .send()?
            .json()?)
    }
    fn authorize(&mut self, mut data: Value) -> Result<String> {
        let _guard = self.store.lock("auth_worker.lock")?;
        self.token = text(&data["access_token"]);
        ensure!(
            !self.token.is_empty()
                && self.token.len() <= 4096
                && !self.token.contains(char::is_whitespace),
            "Проверьте код или токен"
        );
        let account = &self.api("/account/status", None)?["account"];
        let uid = id(&account["uid"])?;
        self.verify(&uid)?;
        data["account"] = json!({"uid":uid,"name":account["displayName"],"checked_at":now()});
        data["saved_at"] = json!(now());
        self.check()?;
        self.store.put(AUTH, &data)?;
        let _ = fs::remove_file(self.store.0.join(DEVICE));
        Ok("Аккаунт подключён".into())
    }
    fn verify(&self, uid: &str) -> Result<()> {
        let old: Option<String> = self
            .store
            .db()?
            .query_row("SELECT value FROM meta WHERE key='uid'", [], |r| r.get(0))
            .optional()?;
        ensure!(
            old.as_deref().is_none_or(|v| v == uid),
            "В библиотеке другой аккаунт. Данные сохранены"
        );
        Ok(())
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.cancel.load(Ordering::Relaxed),
            "Остановлено. Прогресс сохранён"
        );
        Ok(())
    }
    fn auth_headers(&self) -> Result<reqwest::header::HeaderMap> {
        let mut h = reqwest::header::HeaderMap::new();
        if !self.token.is_empty() {
            let mut auth =
                reqwest::header::HeaderValue::from_str(&format!("OAuth {}", self.token))?;
            auth.set_sensitive(true);
            h.insert(reqwest::header::AUTHORIZATION, auth);
        }
        Ok(h)
    }
    pub fn api(&self, path: &str, batch: Option<String>) -> Result<Value> {
        let url = format!("https://api.music.yandex.net{path}");
        for attempt in 0..3 {
            self.check()?;
            let req = if let Some(b) = &batch {
                self.client.post(&url).form(&[("track-ids", b)])
            } else {
                self.client.get(&url)
            };
            let res = req
                .headers(self.auth_headers()?)
                .header("X-Yandex-Music-Client", "YandexMusicAndroid/24023621")
                .send()?;
            let code = res.status().as_u16();
            if code == 401 || code == 403 {
                bail!("Нужен повторный вход в Яндекс")
            }
            if (code == 429 || code >= 500) && attempt < 2 && !path.contains("/likes/tracks/") {
                std::thread::sleep(Duration::from_secs(2 + attempt));
                continue;
            }
            ensure!(code == 200, "Ошибка Яндекс Музыки · HTTP {code}");
            let mut data: Value = res.json()?;
            ensure!(!data["result"].is_null(), "Пустой ответ сервиса");
            return Ok(data["result"].take());
        }
        bail!("Сервис недоступен")
    }
    pub fn public(&self, url: &str, max: usize) -> Result<Vec<u8>> {
        let mut u = Url::parse(url)?;
        for _ in 0..6 {
            self.check()?;
            ensure!(trusted(&u), "Неизвестный сервер");
            let mut res = self.client.get(u.clone()).send()?;
            if res.status().is_redirection() {
                u = u.join(
                    res.headers()
                        .get("location")
                        .context("Нет адреса")?
                        .to_str()?,
                )?;
                continue;
            }
            ensure!(res.status().as_u16() == 200, "Файл недоступен");
            let expected = res.content_length();
            let mut buf = [0; 65536];
            let mut bytes = vec![];
            loop {
                self.check()?;
                let n = res.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                ensure!(bytes.len() + n <= max, "Слишком большой файл");
                bytes.extend_from_slice(&buf[..n]);
            }
            ensure!(
                !bytes.is_empty() && expected.is_none_or(|n| n == bytes.len() as u64),
                "Неполный файл"
            );
            return Ok(bytes);
        }
        bail!("Слишком много перенаправлений")
    }
    pub fn progress(&self, msg: String) {
        let _ = self.tx.send(Event::Progress(msg));
    }
    fn account_uid(&mut self) -> Result<String> {
        let mut account = self.api("/account/status", None);
        if account
            .as_ref()
            .is_err_and(|e| e.to_string().contains("повторный вход"))
        {
            let _guard = self.store.lock("auth_worker.lock")?;
            let mut d = self.store.get(AUTH)?;
            if d["refresh_token"].is_string() {
                let updated = self.oauth(
                    "token",
                    &[
                        ("grant_type", "refresh_token"),
                        ("refresh_token", &text(&d["refresh_token"])),
                        ("client_id", CLIENT),
                        ("client_secret", SECRET),
                    ],
                )?;
                if updated["access_token"].is_string() {
                    self.token = text(&updated["access_token"]);
                    account = self.api("/account/status", None);
                    if let Ok(ref a) = account {
                        self.verify(&id(&a["account"]["uid"])?)?;
                        d.as_object_mut()
                            .unwrap()
                            .extend(updated.as_object().unwrap().clone());
                        self.store.put(AUTH, &d)?;
                    }
                }
            }
        }
        let uid = id(&account?["account"]["uid"])?;
        self.verify(&uid)?;
        Ok(uid)
    }
    fn sync(&mut self, retry: bool) -> Result<String> {
        self.progress("Проверяем избранное…".into());
        let uid = self.account_uid()?;
        let data = self.api(&format!("/users/{uid}/likes/tracks"), None)?;
        let likes = data["library"]["tracks"]
            .as_array()
            .or_else(|| data["tracks"].as_array())
            .context("Неполное избранное")?;
        let mut ids = likes
            .iter()
            .map(|t| id(&t["id"]))
            .collect::<Result<Vec<_>>>()?;
        let mut seen = std::collections::HashSet::new();
        ids.retain(|i| seen.insert(i.clone()));
        let mut tracks = std::collections::HashMap::new();
        for batch in ids.chunks(100) {
            let result = self.api("/tracks", Some(batch.join(",")))?;
            for t in result.as_array().context("Нет каталога")? {
                tracks.insert(id(&t["id"])?, t.clone());
            }
            self.progress(format!(
                "Проверяем избранное · {} / {}",
                tracks.len(),
                ids.len()
            ))
        }
        self.catalog(&uid, &ids, &tracks)?;
        let cfg = self.store.cfg()?;
        let dir = std::path::PathBuf::from(text(&cfg["destination"]));
        fs::create_dir_all(&dir)?;
        self.files(&uid, &dir, retry, cfg["lyrics"] == true)
    }
    fn save_track(tx: &rusqlite::Transaction, key: &str, i: i64, t: &Value) -> Result<()> {
        let artist = t["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| text(&a["name"]))
            .collect::<Vec<_>>()
            .join(", ");
        let album = &t["albums"][0];
        let ok = t["available"] == true || t["availableForPremiumUsers"] == true;
        tx.execute("INSERT INTO tracks(id,position,title,artist,album,year,duration_ms,available,status,liked,cover_uri,lyrics_available,lyrics_sync)
 VALUES(?,?,?,?,?,?,?,?,?,1,?,?,?) ON CONFLICT(id) DO UPDATE SET position=excluded.position,title=excluded.title,artist=excluded.artist,album=excluded.album,year=excluded.year,duration_ms=excluded.duration_ms,available=excluded.available,liked=1,archive_hidden=0,cover_uri=excluded.cover_uri,lyrics_available=excluded.lyrics_available,lyrics_sync=excluded.lyrics_sync,status=CASE WHEN tracks.status='downloaded' THEN tracks.status ELSE excluded.status END",
 params![key,i,text(&t["title"]),artist,text(&album["title"]),album["year"].as_u64().map(|n|n.to_string()),t["durationMs"].as_u64().unwrap_or(0),ok,if ok{"pending"}else{"unavailable"},t["coverUri"].as_str(),t["lyricsInfo"]["hasAvailableTextLyrics"].as_bool(),t["lyricsInfo"]["hasAvailableSyncLyrics"].as_bool()])?;
        Ok(())
    }
    fn commit_favorite(&self, uid: &str, t: &Value, liked: bool, result: &Value) -> Result<()> {
        ensure!(
            result["revision"].is_number() || result == "ok",
            "Яндекс не подтвердил изменение. Проверьте избранное"
        );
        self.verify(uid)?;
        let key = id(&t["id"])?;
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        tx.execute("INSERT OR REPLACE INTO meta VALUES('uid',?)", [uid])?;
        if liked {
            let position: i64 = tx.query_row(
                "SELECT COALESCE(MIN(position),0)-1 FROM tracks WHERE liked=1",
                [],
                |row| row.get(0),
            )?;
            Self::save_track(&tx, &key, position, t)?;
        } else {
            tx.execute("UPDATE tracks SET liked=0,archive_hidden=CASE WHEN status='downloaded' THEN 0 ELSE 1 END WHERE id=?",[key])?;
        }
        tx.commit()?;
        Ok(())
    }
    fn catalog(
        &self,
        uid: &str,
        ids: &[String],
        tracks: &std::collections::HashMap<String, Value>,
    ) -> Result<()> {
        self.verify(uid)?;
        self.check()?;
        let mut db = self.store.db()?;
        let tx = db.transaction()?;
        tx.execute("INSERT OR REPLACE INTO meta VALUES('uid',?)", [uid])?;
        tx.execute("UPDATE tracks SET liked=0", [])?;
        for (i, key) in ids.iter().enumerate() {
            let Some(t) = tracks
                .get(key)
                .or_else(|| tracks.get(key.split(':').next().unwrap()))
            else {
                tx.execute("INSERT INTO tracks(id,position,title,status,liked,available) VALUES (?1,?2,?1,'unavailable',1,0) ON CONFLICT(id) DO UPDATE SET liked=1,archive_hidden=0,position=?2",params![key,i])?;
                continue;
            };
            Self::save_track(&tx, key, i as i64, t)?;
        }
        self.check()?;
        tx.commit()?;
        Ok(())
    }
}
#[test]
fn allowlist() {
    for s in [
        "https://evil.com/",
        "https://yandex.ru.foo.net/",
        "https://user@yandex.ru/",
        "http://music.yandex.net/",
    ] {
        assert!(!trusted(&Url::parse(s).unwrap()))
    }
    assert!(trusted(
        &Url::parse("https://avatars.yandex.net/foo").unwrap()
    ));
    assert!(id(&json!("../x")).is_err());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn favorite_requires_confirmation_and_preserves_local_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let api = offline(Store::at(dir.path().to_owned())?);
        let t = json!({"id":123,"title":"Test","available":true});
        assert!(api.commit_favorite("10", &t, true, &json!({})).is_err());
        assert!(api.store.songs()?.is_empty());
        api.commit_favorite("10", &t, true, &json!({"revision":1}))?;
        let s = api.store.songs()?;
        assert!(s[0].liked);
        assert_eq!(s[0].status, "pending");
        api.store
            .db()?
            .execute("UPDATE tracks SET path='file.mp3', status='downloaded'", [])?;
        api.commit_favorite("10", &t, false, &json!({"revision":2}))?;
        assert!(!api.store.songs()?[0].liked);
        api.commit_favorite("10", &t, true, &json!({"revision":3}))?;
        assert!(api.store.songs()?[0].saved());
        assert_eq!(api.store.songs()?[0].path, std::path::Path::new("file.mp3"));
        assert!(api
            .commit_favorite("11", &t, false, &json!({"revision":4}))
            .is_err());
        Ok(())
    }
    #[test]
    fn catalog_preserves_local_exports_and_cancelled_updates() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let s = offline(Store::at(dir.path().to_owned())?);
        s.store.db()?.execute_batch("INSERT INTO tracks(id,title,liked,status,path) VALUES ('7','Old',1,'downloaded','test.mp3'),('8','Other',1,'downloaded','other.mp3')")?;
        let tracks = std::collections::HashMap::from([(
            "7".to_owned(),
            json!({"title":"Новое название","artists":[{"name":"Тест"}],"albums":[{"title":"Альбом","year":2024}],"durationMs":3500,"available":true}),
        )]);
        s.catalog("42", &["7".into(), "9".into()], &tracks)?;
        let rows = s.store.songs()?;
        assert_eq!(rows[0].title, "Новое название");
        assert!(rows[0].saved());
        assert_eq!(rows[0].path, std::path::Path::new("test.mp3"));
        assert_eq!(rows[1].status, "unavailable");
        assert!(!rows[2].liked);
        assert!(s.catalog("99", &[], &tracks).is_err());
        s.cancel.store(true, Ordering::Relaxed);
        assert!(s.catalog("42", &[], &tracks).is_err());
        assert_eq!(s.store.songs()?.iter().filter(|r| r.liked).count(), 2);
        Ok(())
    }
    fn offline(store: Store) -> Service {
        Service {
            store,
            client: Client::new(),
            tx: std::sync::mpsc::channel().0,
            cancel: Default::default(),
            token: String::new(),
        }
    }
    #[test]
    fn account_isolation_and_cancel() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let s = offline(Store::at(dir.path().to_owned())?);
        s.store
            .db()?
            .execute("INSERT INTO meta VALUES('uid','42')", [])?;
        assert!(s.verify("43").is_err());
        s.verify("42")?;
        s.cancel.store(true, Ordering::Relaxed);
        assert!(s.check().is_err());
        assert!(device_url(&json!({"verification_url":"https://ya.ru.evil.org/device"})).is_err());
        Ok(())
    }
    #[test]
    fn relocation_collision_and_verified_copy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let s = offline(Store::at(root.path().to_owned())?);
        let old = root.path().join("old");
        let to = root.path().join("new");
        let path = old.join("account_42/test.mp3");
        let out = to.join("account_42/test.mp3");
        fs::create_dir_all(path.parent().unwrap())?;
        fs::create_dir_all(out.parent().unwrap())?;
        s.store
            .put("settings.json", &json!({"destination":old,"other":true}))?;
        fs::write(&path, "original")?;
        fs::write(path.with_extension("lrc"), "text")?;
        s.store.db()?.execute(
            "INSERT INTO tracks(id,path,status,sha256) VALUES('1',?,'downloaded',?)",
            params![path.to_string_lossy(), hash(&path)?],
        )?;
        fs::write(&out, "other")?;
        assert!(s.relocate(&to).is_err());
        assert!(path.exists());
        assert_eq!(fs::read_to_string(&out)?, "other");
        fs::remove_file(&out)?;
        s.relocate(&to)?;
        assert_eq!(s.store.songs()?[0].path, out);
        assert_eq!(fs::read_to_string(&out)?, "original");
        assert_eq!(fs::read_to_string(out.with_extension("lrc"))?, "text");
        assert!(!path.exists());
        assert_eq!(s.store.cfg()?["other"], true);
        Ok(())
    }
}
