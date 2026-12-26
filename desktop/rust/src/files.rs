use crate::{service::Service, store::*};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, Mac};
use lofty::{
    config::WriteOptions,
    picture::{Picture, PictureType},
    prelude::*,
    tag::{Tag, TagType},
};
use rodio::Source;
use rusqlite::params;
use serde_json::json;
use std::{
    fs::{self, File},
    io::{BufReader, Cursor, Write},
    path::{Path, PathBuf},
};

// Symphonia can decode a stream with a truncated last frame. Check physical
// frame boundaries as well as decoded duration before accepting an export.
fn complete_frames(data: &[u8]) -> bool {
    let mut pos = 0;
    let mut end = data.len();
    if data.starts_with(b"ID3") {
        if end < 10 || data[6..10].iter().any(|b| b & 128 != 0) {
            return false;
        }
        pos = 10
            + data[6..10]
                .iter()
                .fold(0usize, |n, b| n * 128 + *b as usize);
        if data[3] == 4 && data[5] & 16 != 0 {
            pos += 10
        }
    }
    if end >= 128 && data[end - 128..].starts_with(b"TAG") {
        end -= 128
    }
    if end >= 32 && data[end - 32..].starts_with(b"APETAGEX") {
        let n = u32::from_le_bytes(data[end - 20..end - 16].try_into().unwrap()) as usize;
        if n < 32 || n >= end {
            return false;
        }
        end -= n;
    }
    if pos >= end {
        return false;
    }
    while pos < end {
        if end - pos < 4 {
            return false;
        }
        let bits = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap());
        let version = bits >> 19 & 3;
        let rate = (bits >> 10 & 3) as usize;
        let bit = (bits >> 12 & 15) as usize;
        if bits & 0xffe00000 != 0xffe00000
            || version == 1
            || bits >> 17 & 3 != 1
            || bit == 0
            || bit == 15
            || rate == 3
        {
            return false;
        }
        let hz = [44100, 48000, 32000][rate] / [4, 0, 2, 1][version as usize];
        let size = if version == 3 {
            144000
                * [
                    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
                ][bit]
        } else {
            72000 * [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bit]
        };
        pos += (size / hz + ((bits >> 9) & 1)) as usize;
    }
    pos == end
}
fn validate(p: &Path, s: &Song, tags: bool) -> Result<()> {
    ensure!(complete_frames(&fs::read(p)?), "Повреждённые границы MP3");
    ensure!(s.ms > 0, "Неизвестная длительность");
    if tags {
        let f = lofty::read_from_path(p)?;
        let t = f
            .primary_tag()
            .or_else(|| f.first_tag())
            .context("Нет тегов")?;
        ensure!(
            t.title().as_deref() == Some(&s.title)
                && t.artist().as_deref() == Some(&s.artist)
                && t.album().as_deref().unwrap_or("") == s.album,
            "Теги файла отличаются"
        )
    }
    let mut audio = rodio::Decoder::new_mp3(BufReader::new(File::open(p)?))?;
    let rate = audio.sample_rate() as u64 * audio.channels() as u64;
    let ms = audio.by_ref().count() as u64 * 1000 / rate;
    ensure!(
        ms.abs_diff(s.ms) <= 2000.max(s.ms * 15 / 1000) && ms > 0,
        "Неполный MP3"
    );
    Ok(())
}
pub fn embedded_cover(p: &Path, cover: &Path) -> Result<()> {
    ensure!(
        p.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3")),
        "Нет MP3"
    );
    let f = lofty::read_from_path(p)?;
    let pic = f
        .tags()
        .iter()
        .flat_map(|t| t.pictures())
        .find(|pic| !pic.data().is_empty() && pic.data().len() <= 5242880)
        .context("Нет обложки")?;
    image::guess_format(pic.data())?;
    sidecar(cover, pic.data())
}
fn sidecar(p: &Path, bytes: &[u8]) -> Result<()> {
    if p.exists() {
        ensure!(fs::read(p)? == bytes, "Существующий текст сохранён");
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(p.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(p)?;
    Ok(())
}
impl Service {
    fn audio(&self, s: &Song) -> Result<(Vec<u8>, u64)> {
        let data = self.api(&format!("/tracks/{}/download-info", s.id), None)?;
        let info = data
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["codec"] == "mp3" && x["preview"] == false)
            .max_by_key(|x| x["bitrateInKbps"].as_u64())
            .context("Нет полного MP3")?;
        let raw = self.public(&text(&info["downloadInfoUrl"]), 65536)?;
        let xml = roxmltree::Document::parse(std::str::from_utf8(&raw)?)?;
        let get = |key: &str| {
            xml.descendants()
                .find(|n| n.has_tag_name(key))
                .and_then(|n| n.text())
                .context("Неполный ответ сервера")
        };
        let path = get("path")?;
        let host = get("host")?;
        let ts = get("ts")?;
        let sign = md5::compute(format!(
            "XGRlBW9FXlekgbPrRHuSiA{}{}",
            path.strip_prefix('/').context("Неверный путь")?,
            get("s")?
        ));
        Ok((
            self.public(
                &format!("https://{host}/get-mp3/{sign:x}/{ts}{path}"),
                256 * 1024 * 1024,
            )?,
            info["bitrateInKbps"].as_u64().unwrap_or(0),
        ))
    }
    fn words(&self, s: &Song, lrc: bool) -> Result<String> {
        let stamp = now();
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"p93jhgh689SBReK6ghtw62")?;
        mac.update(format!("{}{stamp}", s.id.split(':').next().unwrap()).as_bytes());
        let sign = STANDARD.encode(mac.finalize().into_bytes());
        let query = reqwest::Url::parse_with_params(
            "https://api.music.yandex.net/",
            [
                ("format", if lrc { "LRC" } else { "TEXT" }),
                ("timeStamp", &stamp.to_string()),
                ("sign", &sign),
            ],
        )?;
        let info = self.api(
            &format!("/tracks/{}/lyrics?{}", s.id, query.query().unwrap()),
            None,
        )?;
        let body = String::from_utf8(self.public(&text(&info["downloadUrl"]), 2097152)?)?;
        let body = body
            .trim_start_matches('\u{feff}')
            .trim()
            .replace("\r\n", "\n");
        ensure!(
            !body.is_empty() && !body.starts_with('<') && !body.contains('\0'),
            "Текст недоступен"
        );
        Ok(body + "\n")
    }
    fn save(&self, s: &Song, dir: &Path, retry: bool, want: bool) -> Result<()> {
        let c = self.store.db()?;
        let (available,cover,words,sync,has,staged,rate):(bool,String,String,bool,bool,String,u64)=c.query_row("SELECT COALESCE(available,0),COALESCE(cover_status,''),COALESCE(lyrics_status,''),COALESCE(lyrics_sync,0),COALESCE(lyrics_available,1),COALESCE(download_new_sha,''),COALESCE(bitrate,0) FROM tracks WHERE id=?",[&s.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)))?;
        ensure!(
            s.id.split(':')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
            "Некорректный ID"
        );
        let target = if s.path.as_os_str().is_empty() {
            dir.join(s.filename())
        } else {
            s.path.clone()
        };
        let parent = target.parent().context("Неверная папка")?;
        ensure!(
            !target.is_symlink()
                && target
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mp3")),
            "Неверный путь"
        );
        let fresh = !target.try_exists()?;
        let add_cover = !s.uri.is_empty() && (fresh || retry || cover != "done");
        let add_words =
            want && (sync || has) && (fresh || retry || words != "done" && words != "unavailable");
        if !fresh && s.saved() && !add_cover && !add_words {
            return Ok(());
        }
        if fresh && !available {
            c.execute("UPDATE tracks SET status='unavailable' WHERE id=?", [&s.id])?;
            return Ok(());
        }
        let known = if !fresh {
            let existing = hash(&target)?;
            if s.sha.is_empty() && staged != existing {
                ensure!(
                    target.file_name().unwrap() == std::ffi::OsStr::new(&s.filename()),
                    "Неизвестный MP3"
                );
                validate(&target, s, true)?
            } else {
                ensure!(
                    existing == s.sha || existing == staged,
                    "Файл изменён. Оригинал сохранён"
                )
            }
            existing
        } else {
            ensure!(
                parent.canonicalize()?.starts_with(dir.canonicalize()?),
                "Путь вне папки аккаунта"
            );
            String::new()
        };
        let mut bitrate = rate;
        if !fresh && (!s.saved() || !add_cover && !add_words) {
            c.execute("UPDATE tracks SET status='downloaded',path=?,sha256=?,size=?,error=NULL WHERE id=?",params![target.to_string_lossy(),known,target.metadata()?.len(),s.id])?;
            return Ok(());
        }
        let mut temp = tempfile::Builder::new()
            .suffix(".mp3")
            .tempfile_in(parent)?;
        if fresh {
            let (bytes, kbps) = self.audio(s)?;
            bitrate = kbps;
            temp.write_all(&bytes)?;
            temp.flush()?;
            validate(temp.path(), s, false)?;
        } else {
            std::io::copy(&mut File::open(&target)?, &mut temp)?;
            temp.flush()?
        }
        let mut tag = if fresh {
            Tag::new(TagType::Id3v2)
        } else {
            lofty::read_from_path(temp.path())?
                .primary_tag()
                .cloned()
                .unwrap_or_else(|| Tag::new(TagType::Id3v2))
        };
        if fresh {
            tag.set_title(s.title.clone());
            tag.set_artist(s.artist.clone());
            tag.set_album(s.album.clone());
            if !s.year.is_empty() {
                tag.insert_text(ItemKey::RecordingDate, s.year.clone());
            }
        }
        let mut dirty = fresh;
        let mut cover_state = cover;
        let mut lyrics_state = words;
        if add_cover {
            let pic = (|| -> Result<_> {
                let bytes = if s.cover.is_file() {
                    fs::read(&s.cover)?
                } else {
                    self.public(&s.uri, 5242880)?
                };
                let mut pic = Picture::from_reader(&mut Cursor::new(&bytes))?;
                pic.set_pic_type(PictureType::CoverFront);
                if !s.cover.exists() {
                    atomic(&s.cover, &bytes)?
                }
                Ok(pic)
            })();
            if let Ok(pic) = pic {
                tag.remove_picture_type(PictureType::CoverFront);
                tag.push_picture(pic);
                dirty = true;
                cover_state = "done".into()
            } else {
                cover_state = "failed".into()
            }
        }
        if add_words {
            let result = (|| -> Result<()> {
                let plain = if let Some(lrc) = sync.then(|| self.words(s, true).ok()).flatten() {
                    sidecar(&target.with_extension("lrc"), lrc.as_bytes())?;
                    lyrics(&target)
                        .into_iter()
                        .map(|(_, v)| v)
                        .collect::<Vec<_>>()
                        .join("\n")
                        + "\n"
                } else {
                    self.words(s, false)?
                };
                sidecar(&target.with_extension("txt"), plain.as_bytes())?;
                tag.insert_text(ItemKey::Lyrics, plain);
                Ok(())
            })();
            if result.is_ok() {
                dirty = true;
                lyrics_state = "done".into()
            } else {
                lyrics_state = "failed".into()
            }
        }
        self.check()?;
        if dirty {
            tag.save_to_path(temp.path(), WriteOptions::default())?;
            temp.as_file().sync_all()?;
            validate(temp.path(), s, false)?;
            let sha = hash(temp.path())?;
            c.execute("UPDATE tracks SET download_new_sha=?,download_new_size=?,download_new_bitrate=? WHERE id=?",params![sha,temp.as_file().metadata()?.len(),bitrate,s.id])?;
            if fresh {
                temp.persist_noclobber(&target)?;
            } else {
                ensure!(hash(&target)? == known, "Файл изменён");
                temp.persist(&target)?;
            }
            ensure!(hash(&target)? == sha, "Ошибка проверки записи");
        }
        c.execute("UPDATE tracks SET status='downloaded',path=?,sha256=?,size=?,bitrate=?,cover_status=?,lyrics_status=?,error=NULL,download_new_sha=NULL,download_new_size=NULL,download_new_bitrate=NULL WHERE id=?",params![target.to_string_lossy(),hash(&target)?,target.metadata()?.len(),bitrate,cover_state,lyrics_state,s.id])?;
        Ok(())
    }
    pub fn files(&self, uid: &str, root: &Path, retry: bool, want: bool) -> Result<String> {
        let dir = root.join(format!("account_{uid}"));
        fs::create_dir_all(&dir)?;
        ensure!(
            dir.canonicalize()?.starts_with(root.canonicalize()?),
            "Недопустимая папка"
        );
        let songs: Vec<_> = self
            .store
            .songs()?
            .into_iter()
            .filter(|s| s.liked)
            .collect();
        let db = self.store.db()?;
        let mut errors = 0;
        for (i, s) in songs.iter().enumerate() {
            self.check()?;
            self.progress(format!("{} / {}   ·   {}", i + 1, songs.len(), s.title));
            if let Err(e) = self.save(s, &dir, retry, want) {
                self.check()?;
                errors += 1;
                let msg = safe(&e);
                db.execute("UPDATE tracks SET status=CASE WHEN ? THEN 'downloaded' ELSE 'failed' END,error=? WHERE id=?",params![s.saved()&&s.path.is_file(),msg,s.id])?;
            }
        }
        self.store.export(root)?;
        db.execute(
            "INSERT OR REPLACE INTO meta VALUES('last_sync',?)",
            [now().to_string()],
        )?;
        let count: u64 = db.query_row(
            "SELECT count(*) FROM tracks WHERE liked=1 AND status='downloaded'",
            [],
            |r| r.get(0),
        )?;
        let extras:u64=db.query_row("SELECT count(*) FROM tracks WHERE liked=1 AND status='downloaded' AND (cover_status='failed' OR lyrics_status='failed')",[],|r|r.get(0))?;
        let mut msg = format!("Сохранено {count} из {}", songs.len());
        if errors > 0 {
            msg += &format!("   ·   Ошибок файлов {errors}")
        }
        if extras > 0 {
            msg += &format!("   ·   Ошибок обложек или текстов {extras}")
        }
        Ok(msg)
    }
    pub fn relocate(&self, to: &Path) -> Result<String> {
        let _guard = self.store.lock("music_worker.lock")?;

        ensure!(
            !self.store.0.join("relocation.json").exists(),
            "Завершите предыдущий перенос"
        );
        let old = PathBuf::from(text(&self.store.cfg()?["destination"]));
        let resolved = to.canonicalize()?;
        ensure!(
            to.is_absolute()
                && to.parent().is_some()
                && !resolved.starts_with(old.canonicalize()?)
                && !old.canonicalize()?.starts_with(&resolved),
            "Выберите отдельную папку"
        );
        let mut db = self.store.db()?;
        let mut files = vec![];
        {
            let mut q =
                db.prepare("SELECT id,path,sha256 FROM tracks WHERE status='downloaded'")?;
            for row in q.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    PathBuf::from(r.get::<_, String>(1)?),
                    r.get::<_, String>(2)?,
                ))
            })? {
                let (id, src, sha) = row?;
                let account = src
                    .parent()
                    .and_then(Path::file_name)
                    .context("Неверный путь")?;
                ensure!(
                    account
                        .to_string_lossy()
                        .strip_prefix("account_")
                        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                        && src
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
                        && !src.is_symlink()
                        && hash(&src)? == sha,
                    "Проверьте исходные файлы"
                );
                let dest = to.join(account).join(src.file_name().unwrap());
                fs::create_dir_all(dest.parent().unwrap())?;
                ensure!(
                    dest.parent()
                        .unwrap()
                        .canonicalize()?
                        .starts_with(&resolved),
                    "Неверный путь"
                );
                for ext in ["mp3", "txt", "lrc"] {
                    let p = src.with_extension(ext);
                    if !p.is_file() {
                        continue;
                    }
                    let out = dest.with_extension(ext);
                    let sum = if ext == "mp3" { sha.clone() } else { hash(&p)? };
                    ensure!(
                        !out.exists() && !out.is_symlink(),
                        "В целевой папке уже есть файлы"
                    );
                    files.push((id.clone(), p, out, sum, ext == "mp3"));
                }
            }
        }
        let mut copied = vec![];
        let operation = (|| -> Result<()> {
            let tx = db.transaction()?;
            for (i, (id, p, out, sum, mp3)) in files.iter().enumerate() {
                self.check()?;
                self.progress(format!("Перенос · {} / {}", i + 1, files.len()));
                let mut f = tempfile::NamedTempFile::new_in(out.parent().unwrap())?;
                std::io::copy(&mut File::open(p)?, &mut f)?;
                f.as_file().sync_all()?;
                ensure!(hash(f.path())? == *sum, "Ошибка проверки копии");
                f.persist_noclobber(out)?;
                copied.push((out, sum));
                if *mp3 {
                    tx.execute(
                        "UPDATE tracks SET path=? WHERE id=?",
                        params![out.to_string_lossy(), id],
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(e) = operation {
            for (out, sum) in copied {
                if hash(out).ok().as_ref() == Some(sum) {
                    let _ = fs::remove_file(out);
                }
            }
            return Err(e);
        }
        let mut cfg = self.store.cfg()?;
        cfg["destination"] = json!(to);
        self.store.put("settings.json", &cfg)?;
        for (_, src, dst, sum, _) in files {
            if hash(&src).ok().as_ref() == Some(&sum) && hash(&dst).ok().as_ref() == Some(&sum) {
                let _ = fs::remove_file(src);
            }
        }
        self.store.export(to)?;
        Ok("Библиотека перенесена".into())
    }
}
pub fn safe(e: &anyhow::Error) -> String {
    let s = e.to_string();
    if s.contains("://") || s.contains("OAuth") || s.contains("token") {
        return "Ошибка соединения с сервисом".into();
    }
    s.chars().take(140).collect()
}

#[test]
fn rejects_partial_frame_and_malformed_tags() {
    let mut frame = vec![0u8; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
    assert!(complete_frames(&frame));
    frame.pop();
    assert!(!complete_frames(&frame));
    assert!(!complete_frames(b"ID3\x04\x00\x00\x80\x00\x00\x00"));
}
#[test]
fn silent_mp3_roundtrip() -> Result<()> {
    let root = tempfile::tempdir()?;
    let p = root.path().join("silent.mp3");
    let ffmpeg = if Path::new("../tools/ffmpeg.exe").is_file() {
        "../tools/ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    ensure!(std::process::Command::new(ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=44100:cl=stereo",
            "-t",
            "5",
            "-c:a",
            "libmp3lame"
        ])
        .arg(&p)
        .status()?
        .success());
    let song = Song {
        ms: 5000,
        title: "Тест".into(),
        artist: "Тишина".into(),
        album: "Альбом".into(),
        ..Default::default()
    };
    validate(&p, &song, false)?;
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(song.title.clone());
    tag.set_artist(song.artist.clone());
    tag.set_album(song.album.clone());
    let mut buffer = Cursor::new(Vec::new());
    image::RgbImage::new(8, 8).write_to(&mut buffer, image::ImageFormat::Png)?;
    buffer.set_position(0);
    let mut cover = Picture::from_reader(&mut buffer)?;
    cover.set_pic_type(PictureType::CoverFront);
    tag.push_picture(cover);
    tag.save_to_path(&p, WriteOptions::default())?;
    validate(&p, &song, true)?;
    let cache = root.path().join("cover.image");
    embedded_cover(&p, &cache)?;
    assert_eq!(fs::read(cache)?, buffer.into_inner());
    let mut audio = rodio::Decoder::new_mp3(BufReader::new(File::open(&p)?))?;
    assert!(audio.try_seek(std::time::Duration::from_secs(2)).is_ok());
    assert!(audio.next().is_some());
    let f = File::options().write(true).open(&p)?;
    f.set_len(f.metadata()?.len() - 1)?;
    assert!(validate(&p, &song, true).is_err());
    Ok(())
}
