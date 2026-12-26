use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn hash(p: &Path) -> Result<String> {
    let mut h = Sha256::new();
    std::io::copy(&mut File::open(p)?, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
pub fn atomic(p: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(p.parent().context("Нет папки")?)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(p)?;
    Ok(())
}
#[derive(Clone, Debug, Default)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub ms: u64,
    pub status: String,
    pub path: PathBuf,
    pub liked: bool,
    pub cover: PathBuf,
    pub uri: String,
    pub sha: String,
    pub error: String,
}
impl Song {
    pub fn saved(&self) -> bool {
        self.status == "downloaded"
    }
    pub fn filename(&self) -> String {
        let name: String = format!("{} - {}", self.artist, self.title)
            .chars()
            .map(|c| {
                if c < ' ' || "<>:\"/\\|?*".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let name: String = name.trim_matches([' ', '.']).chars().take(120).collect();
        let name = name.trim_end_matches([' ', '.']);
        format!(
            "{}__{}.mp3",
            if name.is_empty() { "Track" } else { name },
            self.id.replace(':', "_")
        )
    }
}
#[derive(Clone)]
pub struct Store(pub PathBuf);
impl Store {
    pub fn open() -> Result<Self> {
        let dir = std::env::var_os("MUSIC_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("YaMusicDownloader")
            });
        Self::at(dir)
    }
    pub fn at(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(dir.join("cover_cache"))?;
        let s = Self(dir);
        let mut c = s.db()?;
        c.execute_batch(include_str!("schema.sql"))?;
        // A pre-2.0 profile may lack fields that Python added at startup.
        let tx = c.transaction()?;
        let schema = include_str!("schema.sql")
            .split_once("tracks(")
            .unwrap()
            .1
            .trim()
            .trim_end_matches(");");
        let fields = tx
            .prepare("SELECT * FROM tracks LIMIT 0")?
            .column_names()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        ensure!(
            fields.iter().any(|s| s == "id"),
            "Неизвестная версия библиотеки"
        );
        for definition in schema.split(',') {
            let col = definition.split_whitespace().next().unwrap();
            if !fields.iter().any(|f| f == col) {
                tx.execute_batch(&format!("ALTER TABLE tracks ADD COLUMN {definition}"))?;
            }
        }
        tx.commit()?;
        c.execute_batch("CREATE TABLE IF NOT EXISTS plays(id TEXT PRIMARY KEY,stamp INTEGER NOT NULL,count INTEGER NOT NULL);")?;
        Ok(s)
    }
    pub fn db(&self) -> Result<Connection> {
        let c = Connection::open(self.0.join("music_state.db"))?;
        c.busy_timeout(std::time::Duration::from_secs(8))?;
        Ok(c)
    }
    pub fn lock(&self, name: &str) -> Result<File> {
        let f = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.0.join(name))?;
        f.try_lock().context("Операция уже запущена")?;
        Ok(f)
    }
    pub fn get(&self, key: &str) -> Result<Value> {
        let p = self.0.join(key);
        if !p.try_exists()? {
            return Ok(json!({}));
        }
        let v: Value = serde_json::from_slice(&fs::read(p)?)?;
        ensure!(v.is_object(), "Повреждён профиль");
        Ok(v)
    }
    pub fn put(&self, key: &str, v: &Value) -> Result<()> {
        atomic(&self.0.join(key), &serde_json::to_vec_pretty(v)?)
    }
    pub fn cfg(&self) -> Result<Value> {
        let mut v = self.get("settings.json")?;
        for (k,x) in json!({"theme":"dark","auto_hours":6,"lyrics":true,"notify_results":true,"volume":80,"destination":PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join("Music")}).as_object().unwrap(){
 if v[k].is_null(){v[k]=x.clone()}
 }
        Ok(v)
    }
    pub fn songs(&self) -> Result<Vec<Song>> {
        let db = self.db()?;
        let mut q=db.prepare("SELECT id,title,artist,album,year,duration_ms,status,path,liked,cover_uri,sha256,error FROM tracks WHERE liked=1 OR archive_hidden=0 ORDER BY liked DESC,position")?;
        let rows = q
            .query_map([], |r| {
                let val = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
                let mut uri = val(9)?.replace("%%", "400x400");
                if !uri.is_empty() && !uri.starts_with("https://") {
                    uri = format!("https://{uri}")
                }
                let sha = val(10)?;
                let cover = self.0.join("cover_cache").join(format!(
                    "{}.image",
                    if uri.is_empty() {
                        if sha.is_empty() {
                            digest(val(0)?.as_bytes())
                        } else {
                            digest(sha.as_bytes())
                        }
                    } else {
                        digest(uri.as_bytes())
                    }
                ));
                Ok(Song {
                    id: val(0)?,
                    title: val(1)?,
                    artist: val(2)?,
                    album: val(3)?,
                    year: val(4)?,
                    ms: r.get::<_, Option<u64>>(5)?.unwrap_or(0),
                    status: val(6)?,
                    path: val(7)?.into(),
                    liked: r.get(8)?,
                    cover,
                    uri,
                    sha,
                    error: val(11)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn hide(&self, ids: &[String], hide: bool) -> Result<()> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        for id in ids {
            tx.execute(
                "UPDATE tracks SET archive_hidden=? WHERE id=? AND liked=0",
                params![hide, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn plays(&self) -> Result<Vec<(String, u64)>> {
        let c = self.db()?;
        let mut q = c.prepare("SELECT id,count FROM plays ORDER BY stamp DESC")?;
        let v = q
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }
    pub fn played(&self, id: &str) -> Result<()> {
        self.db()?.execute("INSERT INTO plays VALUES(?,?,1) ON CONFLICT(id) DO UPDATE SET stamp=excluded.stamp,count=count+1",params![id,SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64])?;
        Ok(())
    }
    pub fn export(&self, dir: &Path) -> Result<()> {
        let mut list = String::from("#EXTM3U\n");
        let mut csv = csv::Writer::from_writer(vec![239, 187, 191]);
        csv.write_record([
            "ID",
            "Исполнитель",
            "Название",
            "Статус",
            "Битрейт",
            "Путь",
            "Ошибка",
            "В избранном",
            "Текст",
        ])?;
        let db = self.db()?;
        let mut q=db.prepare("SELECT id,artist,title,status,CAST(bitrate AS TEXT),path,error,CAST(liked AS TEXT),lyrics_status FROM tracks ORDER BY position")?;
        for record in q.query_map([], |r| {
            (0..9)
                .map(|i| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default))
                .collect::<rusqlite::Result<Vec<_>>>()
        })? {
            let a = record?;
            let p = Path::new(&a[5]);
            if a[3] == "downloaded" && a[7] == "1" && p.is_file() {
                list += &p
                    .strip_prefix(dir)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace(['\n', '\r'], "");
                list.push('\n')
            }
            csv.write_record(a.into_iter().map(|v| {
                if v.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
                    format!("'{v}")
                } else {
                    v
                }
            }))?;
        }
        atomic(&dir.join("Мне_нравится.m3u8"), list.as_bytes())?;
        atomic(&dir.join("Список_музыки.csv"), &csv.into_inner()?)
    }
}
pub fn lyrics(p: &Path) -> Vec<(u64, String)> {
    let data = fs::read_to_string(p.with_extension("lrc"))
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| fs::read_to_string(p.with_extension("txt")).ok())
        .unwrap_or_default();
    let offset = data
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<i64>()
                .ok()
        })
        .next()
        .unwrap_or(0);
    let mut out = vec![];
    for line in data.trim_start_matches('\u{feff}').lines() {
        let mut rest = line;
        let mut times = vec![];
        while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|v| v.split_once(']')) {
            if let Some(ms) = crate::timeline::stamp(tag) {
                times.push(ms.saturating_add_signed(offset.saturating_neg()));
            } else if !tag.contains(':') {
                break;
            }
            rest = tail;
        }
        if rest.trim().is_empty() {
            continue;
        }
        if times.is_empty() {
            times.push(0)
        }
        for ms in times {
            out.push((ms, rest.trim().to_owned()))
        }
    }
    out.sort_by_key(|v| v.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_profile_archive_and_export() -> Result<()> {
        let root = tempfile::tempdir()?;
        let s = Store::at(root.path().to_owned())?;
        s.put("settings.json", &json!({"theme":"light","unknown":11}))?;
        assert_eq!(s.cfg()?["unknown"], 11);
        let file = root.path().join("трек.mp3");
        fs::write(&file, b"local")?;
        let db = s.db()?;
        db.execute("INSERT INTO tracks(id,title,liked,status,path) VALUES ('1','=formula',1,'downloaded',?1),('2','архив',0,'downloaded',?1)",[file.to_string_lossy()])?;
        s.hide(&["1".into(), "2".into()], true)?;
        assert_eq!(s.songs()?.len(), 1);
        s.hide(&["2".into()], false)?;
        assert_eq!(s.songs()?.len(), 2);
        assert_eq!(fs::read(&file)?, b"local");
        s.export(root.path())?;
        assert!(fs::read_to_string(root.path().join("Список_музыки.csv"))?.contains("'=formula"));
        assert_eq!(
            fs::read_to_string(root.path().join("Мне_нравится.m3u8"))?,
            "#EXTM3U\nтрек.mp3\n"
        );
        s.played("1")?;
        s.played("1")?;
        assert_eq!(s.plays()?[0].1, 2);
        Ok(())
    }
    #[test]
    fn timed_lyrics_and_plain_text() -> Result<()> {
        let root = tempfile::tempdir()?;
        let p = root.path().join("track.mp3");
        fs::write(p.with_extension("txt"), "первый\nвторой")?;
        assert_eq!(lyrics(&p)[1], (0, "второй".into()));
        fs::write(
            p.with_extension("lrc"),
            "\u{feff}[ar:demo]\n[00:02.30][00:01,25]Строка",
        )?;
        assert_eq!(
            lyrics(&p),
            vec![(1250, "Строка".into()), (2300, "Строка".into())]
        );
        Ok(())
    }
    #[test]
    fn profile_lock_and_corruption() -> Result<()> {
        let root = tempfile::tempdir()?;
        let s = Store::at(root.path().to_owned())?;
        let _guard = s.lock("music_worker.lock")?;
        assert!(s.lock("music_worker.lock").is_err());
        fs::write(root.path().join("settings.json"), b"{")?;
        assert!(s.cfg().is_err());
        Ok(())
    }
}
