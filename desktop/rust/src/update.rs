use crate::store::{digest, now};
use anyhow::{ensure, Context, Result};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    io::Read,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ROOT: &str = "https://github.com/Holorigg/ya-music-downloader/releases/download";
const SETUP: &str = "MyMusic-Setup.exe";

fn version(s: &str) -> Result<[u32; 3]> {
    let mut v = [0; 3];
    let mut parts = s.split('.');
    for n in &mut v {
        let part = parts.next().context("Нет версии")?;
        *n = part.parse()?;
        ensure!(part == n.to_string(), "Некорректная версия");
    }
    ensure!(parts.next().is_none(), "Некорректная версия");
    Ok(v)
}
fn get(url: &str, max: u64) -> Result<Vec<u8>> {
    let client = Client::builder()
        .user_agent(concat!("MyMusic/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(90))
        .build()?;
    let mut bytes = Vec::new();
    client
        .get(url)
        .send()?
        .error_for_status()?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        !bytes.is_empty() && bytes.len() as u64 <= max,
        "Некорректный размер"
    );
    Ok(bytes)
}
fn latest() -> Result<String> {
    let data: Value = serde_json::from_slice(&get(
        "https://api.github.com/repos/Holorigg/ya-music-downloader/releases?per_page=30",
        2_000_000,
    )?)?;
    let mut best = version(VERSION)?;
    let mut result = String::new();
    let mut valid = false;
    for release in data.as_array().context("Неверный ответ GitHub")? {
        if release["draft"] != false || release["prerelease"] != false {
            continue;
        }
        let Some(tag) = release["tag_name"]
            .as_str()
            .and_then(|v| v.strip_prefix('v'))
        else {
            continue;
        };
        let Ok(v) = version(tag) else { continue };
        valid = true;
        if v > best
            && release["assets"]
                .as_array()
                .is_some_and(|a| a.iter().any(|f| f["name"] == SETUP))
        {
            best = v;
            result = tag.to_string();
        }
    }
    ensure!(valid, "Нет релизов");
    Ok(result)
}
fn verify(v: &str, bytes: &[u8], sig: &[u8]) -> Result<()> {
    use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};
    let key = UnparsedPublicKey::new(
        &RSA_PKCS1_2048_8192_SHA256,
        include_bytes!("release-public.der"),
    );
    let message = format!("v{v}\n{}\n", digest(bytes));
    ensure!(
        key.verify(message.as_bytes(), sig).is_ok(),
        "Неверная подпись установщика"
    );
    Ok(())
}
struct Package {
    file: tempfile::TempPath,
    sig: Vec<u8>,
}
fn download(v: &str) -> Result<Package> {
    ensure!(version(v)? > version(VERSION)?, "Версия устарела");
    let url = format!("{ROOT}/v{v}/{SETUP}");
    let sig = get(&format!("{url}.sig"), 4096)?;
    let bytes = get(&url, 100 * 1024 * 1024)?;
    verify(v, &bytes, &sig)?;
    let file = tempfile::Builder::new()
        .prefix("MyMusic-")
        .suffix(".exe")
        .tempfile()?
        .into_temp_path();
    std::fs::write(&file, bytes)?;
    Ok(Package { file, sig })
}
enum Reply {
    Checked(String),
    Ready(Package),
}
#[derive(Default)]
pub struct Update {
    rx: Option<Receiver<Result<Reply>>>,
    available: String,
    ready: Option<Package>,
    status: String,
}
impl Update {
    pub fn startup(&mut self) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if !exe.with_file_name("unins000.exe").exists() {
            return;
        }
        let stamp = exe.with_file_name("last-check");
        if std::fs::read_to_string(&stamp)
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|s| now().saturating_sub(s) < 86400)
        {
            return;
        }
        let _ = std::fs::write(stamp, now().to_string());
        self.start()
    }
    pub fn status(&self) -> String {
        if self.status.is_empty() {
            format!("Версия {VERSION}")
        } else {
            self.status.clone()
        }
    }
    pub fn button(&self) -> &'static str {
        if self.rx.is_some() {
            "Подождите…"
        } else if self.ready.is_some() {
            "Закрыть и установить"
        } else if self.available.is_empty() {
            "Проверить обновления"
        } else {
            "Скачать обновление"
        }
    }
    pub fn start(&mut self) {
        if self.rx.is_some() {
            return;
        }
        let v = self.available.clone();
        self.status = if v.is_empty() {
            "Проверяем GitHub…"
        } else {
            "Загружаем и проверяем подпись…"
        }
        .into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(if v.is_empty() {
                latest().map(Reply::Checked)
            } else {
                download(&v).map(Reply::Ready)
            });
        });
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("Проверка прервана")),
        };
        self.rx = None;
        self.status = match r {
            Ok(Reply::Checked(v)) if v.is_empty() => {
                format!("Установлена последняя версия · {VERSION}")
            }
            Ok(Reply::Checked(v)) => {
                self.available = v.clone();
                format!("Доступна версия {v}")
            }
            Ok(Reply::Ready(pkg)) => {
                self.ready = Some(pkg);
                format!("Версия {} · Подпись проверена", self.available)
            }
            Err(_) if self.available.is_empty() => "Не удалось проверить обновления".into(),
            Err(_) => "Ошибка загрузки или подписи. Установка отменена".into(),
        };
        true
    }
    pub fn pending(&self) -> bool {
        !self.available.is_empty()
    }
    pub fn action(&mut self, busy: bool) -> Result<bool> {
        if self.ready.is_none() {
            self.start();
            return Ok(false);
        }
        ensure!(!busy, "Дождитесь завершения текущей операции");
        let pkg = self.ready.take().unwrap();
        verify(&self.available, &std::fs::read(&pkg.file)?, &pkg.sig)?;
        let path: PathBuf = pkg.file.keep()?;
        let result = std::process::Command::new(&path)
            .arg("/SP-")
            .arg("/NORESTART")
            .spawn();
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result?;
        Ok(true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_versions_and_invalid_signature() {
        assert!(version("2.10.0").unwrap() > version("2.9.9").unwrap());
        for s in ["2.0", "2.1.0/evil", "2.1.2-beta", "2.1.02", "2.3.4.5"] {
            assert!(version(s).is_err());
        }
        assert!(verify("2.1.0", b"fake", &[0; 384]).is_err());
    }
    #[test]
    #[ignore = "Verify locally signed installer"]
    fn release_signature() -> Result<()> {
        let data = std::fs::read("../dist/rust/MyMusic-Setup.exe")?;
        let sig = std::fs::read("../dist/rust/MyMusic-Setup.exe.sig")?;
        verify(VERSION, &data, &sig)?;
        assert!(verify("0.0.0", &data, &sig).is_err());
        assert!(verify(VERSION, &data[1..], &sig).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "Check the published release over HTTPS"]
    fn published_installer() -> Result<()> {
        let url = format!("{ROOT}/v{VERSION}/{SETUP}");
        let sig = get(&format!("{url}.sig"), 4096)?;
        let bytes = get(&url, 100 * 1024 * 1024)?;
        verify(VERSION, &bytes, &sig)?;
        assert_eq!(
            digest(&bytes),
            digest(&std::fs::read("../dist/rust/MyMusic-Setup.exe")?)
        );
        Ok(())
    }
}
