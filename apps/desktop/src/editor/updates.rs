//! Manual Windows updates. Only accept the expected asset from our release repository.
use eframe::egui;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

const FEED: &str = "https://api.github.com/repos/roboticsRays/kinetra/releases?per_page=30";
const RELEASES: &str = "https://github.com/roboticsRays/kinetra/releases";
const MIB: u64 = 1 << 20;
type Outcome = Result<State, String>;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}
#[derive(Clone, Debug)]
struct Package {
    version: Version,
    url: String,
    size: u64,
    sha256: String,
}

fn select(entries: Vec<Release>, current: &Version) -> Result<Option<Package>, String> {
    let candidate = entries
        .into_iter()
        .filter_map(|r| {
            let v = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            if r.draft
                || !v.build.is_empty()
                || &v <= current
                || (current.pre.is_empty() && (r.prerelease || !v.pre.is_empty()))
            {
                return None;
            }
            let name = format!("Kinetra-Setup-{v}-win64.exe");
            let asset = r.assets.into_iter().find(|a| a.name == name)?;
            Some((v, asset))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((version, asset)) = candidate else {
        return Ok(None);
    };
    let url = format!("{RELEASES}/download/v{version}/{}", asset.name);
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .unwrap_or("");
    if asset.browser_download_url != url
        || !(1..=1024 * MIB).contains(&asset.size)
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Не удалось подтвердить адрес, размер или SHA-256 установщика.".into());
    }
    Ok(Some(Package {
        version,
        url,
        size: asset.size,
        sha256: digest.to_ascii_lowercase(),
    }))
}

// Windows accepts a bare server, an absolute URI or a per-protocol list.
// In particular, adding "http://" to an existing URI breaks DNS resolution.
#[cfg(windows)]
fn windows_proxy(server: &str, exceptions: &str) -> Result<Option<ureq::Proxy>, String> {
    let bad = || "Проверьте адрес прокси-сервера в настройках Windows.".to_owned();
    let mut common = None;
    let mut https = None;
    for part in server.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        match part.split_once('=') {
            Some((proto, value)) if proto.trim().eq_ignore_ascii_case("https") => {
                https = Some(value.trim());
            }
            Some((proto, _)) if !proto.contains("://") => {}
            _ => common = Some(part),
        }
    }
    let Some(address) = https.or(common) else {
        return Ok(None);
    };
    let uri = if address.contains("://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    };
    let proxy = ureq::Proxy::new(&uri).map_err(|_| bad())?;
    if exceptions.is_empty() {
        return Ok(Some(proxy));
    }
    let mut builder = ureq::Proxy::builder(proxy.protocol())
        .host(proxy.host())
        .port(proxy.port());
    for host in exceptions
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "<local>")
    {
        builder = builder.no_proxy(host);
    }
    if let Some(user) = proxy.username() {
        builder = builder.username(user);
    }
    if let Some(password) = proxy.password() {
        builder = builder.password(password);
    }
    builder.build().map(Some).map_err(|_| bad())
}

#[cfg(windows)]
fn update_proxy() -> Result<Option<ureq::Proxy>, String> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    // The engine also enables ureq's registry fallback. Use it only for
    // explicitly set environment proxies, before reading Windows settings.
    if ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"]
        .iter()
        .any(|k| std::env::var(k).is_ok_and(|s| ureq::Proxy::new(&s).is_ok()))
    {
        return Ok(ureq::Proxy::try_from_env());
    }
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
    else {
        return Ok(None);
    };
    if key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 1 {
        return Ok(None);
    }
    let server = key
        .get_value::<String, _>("ProxyServer")
        .map_err(|_| "Не удалось прочитать адрес прокси-сервера Windows.")?;
    let exceptions = key
        .get_value::<String, _>("ProxyOverride")
        .unwrap_or_default();
    windows_proxy(&server, &exceptions)
}

fn get(url: &str, seconds: u64) -> Result<ureq::Body, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let builder = ureq::Agent::config_builder();
    #[cfg(windows)]
    let builder = builder.proxy(update_proxy()?);
    let client: ureq::Agent = builder
        .tls_config(tls)
        .https_only(true)
        .max_redirects(5)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .user_agent(concat!("Kinetra/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    client
        .get(url)
        .call()
        .map(|r| r.into_body())
        .map_err(|e| match e {
            ureq::Error::StatusCode(403 | 429) => {
                "GitHub временно ограничил запросы. Повторите позже.".into()
            }
            _ => "Нет ответа от GitHub. Проверьте подключение и повторите попытку.".into(),
        })
}

fn check_feed() -> Outcome {
    let input = get(FEED, 30)?.into_reader().take(4 * MIB);
    let releases =
        serde_json::from_reader(input).map_err(|_| "Не удалось прочитать список выпусков.")?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo version");
    Ok(select(releases, &current)?.map_or(State::Current, State::Available))
}

// Hash the bytes being written and reject both truncated and oversized responses.
fn copy_verified(
    mut src: impl Read,
    mut dst: impl Write,
    p: &Package,
    progress: &AtomicU64,
) -> Result<(), String> {
    let mut sha = Sha256::new();
    let mut total = 0;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = src
            .read(&mut buf)
            .map_err(|_| "Чтение установщика прервано.")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > p.size {
            return Err("Размер установщика превышает заявленный.".into());
        }
        dst.write_all(&buf[..n])
            .map_err(|_| "Не удалось сохранить установщик. Проверьте место на диске.")?;
        sha.update(&buf[..n]);
        progress.store(total, Ordering::Relaxed);
    }
    if total != p.size || format!("{:x}", sha.finalize()) != p.sha256 {
        return Err("Размер или SHA-256 не совпадает. Установка отменена.".into());
    }
    Ok(())
}

fn download(p: Package, progress: Arc<AtomicU64>) -> Outcome {
    let mut file = tempfile::Builder::new()
        .prefix("Kinetra-Setup-")
        .suffix(".exe")
        .tempfile()
        .map_err(|_| "Не удалось создать временный файл.")?;
    copy_verified(get(&p.url, 1800)?.into_reader(), &mut file, &p, &progress)?;
    file.as_file()
        .sync_all()
        .map_err(|_| "Не удалось записать установщик.")?;
    let path = file.into_temp_path();
    #[cfg(windows)]
    {
        let mut zone = path.as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        std::fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")
            .map_err(|_| "Не удалось сохранить сведения об источнике файла.")?;
    }
    Ok(State::Ready(p, path))
}

#[cfg(windows)]
fn install(p: Package, path: tempfile::TempPath) -> Outcome {
    use std::os::windows::fs::OpenOptionsExt;
    // Keep an open read-only handle denying replacement while checking and starting the installer.
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .map_err(|_| "Не удалось открыть установщик.")?;
    copy_verified(&mut file, std::io::sink(), &p, &AtomicU64::default())?;
    std::process::Command::new(path.as_os_str())
        .spawn()
        .map_err(|_| "Windows не удалось запустить установщик.")?;
    Ok(State::Started)
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Current,
    Available(Package),
    Ready(Package, tempfile::TempPath),
    Started,
    Failed(String),
}
#[derive(Default)]
pub(super) struct Updates {
    state: State,
    job: Option<std::thread::JoinHandle<Outcome>>,
    progress: Option<(Arc<AtomicU64>, u64)>,
    message: &'static str,
}

impl Updates {
    pub(super) fn check(&mut self) {
        if cfg!(windows) && self.job.is_none() && !matches!(self.state, State::Ready(..)) {
            self.message = "Проверяем выпуски на GitHub…";
            self.job = Some(std::thread::spawn(check_feed));
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong("Обновления");
            ui.hyperlink_to("Выпуски на GitHub", RELEASES);
        });
        if !cfg!(windows) {
            return;
        }
        if let Some(job) = self.job.take() {
            if !job.is_finished() {
                self.job = Some(job);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(self.message);
                });
                if let Some((bytes, size)) = &self.progress {
                    let n = bytes.load(Ordering::Relaxed);
                    ui.add(
                        egui::ProgressBar::new(n as f32 / *size as f32).text(format!(
                            "{} из {} МБ",
                            n / MIB,
                            size / MIB
                        )),
                    );
                }
                ui.ctx().request_repaint_after(Duration::from_millis(100));
                return;
            }
            self.progress = None;
            self.state = job
                .join()
                .unwrap_or_else(|_| Err("Ошибка обновления.".into()))
                .unwrap_or_else(State::Failed);
        }
        match &self.state {
            State::Idle => {
                ui.label("Проверка выполняется по вашему запросу.");
            }
            State::Current => {
                ui.label("Установлена актуальная версия.");
            }
            State::Failed(reason) => {
                ui.colored_label(ui.visuals().error_fg_color, reason);
            }
            State::Started => {
                ui.label("Сохраните работу и закройте Кинетру для продолжения установки.");
                return;
            }
            State::Available(p) => {
                ui.label(format!("Доступна Кинетра {} для Windows x64.", p.version));
                if ui
                    .button(format!("Скачать обновление · {} МБ", p.size.div_ceil(MIB)))
                    .clicked()
                {
                    let p = p.clone();
                    let progress = Arc::new(AtomicU64::default());
                    self.progress = Some((progress.clone(), p.size));
                    self.message = "Загружаем и проверяем установщик…";
                    self.job = Some(std::thread::spawn(move || download(p, progress)));
                    ui.ctx().request_repaint();
                }
                return;
            }
            State::Ready(p, _) => {
                ui.label(format!("Кинетра {} скачана. SHA-256 проверен.", p.version));
                ui.label("Сохраните проект и закройте программу после запуска установщика.");
                #[cfg(windows)]
                if ui.button("Запустить установщик").clicked()
                    && let State::Ready(p, path) = std::mem::take(&mut self.state)
                {
                    self.message = "Проверяем файл перед установкой…";
                    self.job = Some(std::thread::spawn(move || install(p, path)));
                    ui.ctx().request_repaint();
                }
                return;
            }
        }
        if ui.button("Проверить обновления").clicked() {
            self.check();
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(ver: &str) -> Release {
        let name = format!("Kinetra-Setup-{ver}-win64.exe");
        Release {
            tag_name: format!("v{ver}"),
            draft: false,
            prerelease: ver.contains('-'),
            assets: vec![Asset {
                browser_download_url: format!("{RELEASES}/download/v{ver}/{name}"),
                name,
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
            }],
        }
    }
    #[cfg(windows)]
    #[test]
    fn windows_proxy_formats() {
        for s in [
            "localhost:8080",
            "http://localhost:8080",
            "http=other:80; https=http://localhost:8080",
            "https=localhost:8080",
        ] {
            let p = windows_proxy(s, "local;*.test").unwrap().unwrap();
            assert_eq!(p.host(), "localhost");
            assert_eq!(p.port(), 8080);
            assert!(p.is_no_proxy(&"https://a.test/".parse().unwrap()));
            assert!(!p.is_no_proxy(&FEED.parse().unwrap()));
        }
        assert!(windows_proxy("http=proxy:80", "").unwrap().is_none());
        assert!(windows_proxy("https=", "").is_err());
    }
    #[test]
    fn preview_order_and_channels() {
        let current = Version::parse("0.8.0-preview.6").unwrap();
        let mut draft = release("1.0.0");
        draft.draft = true;
        let got = select(
            vec![
                release("0.8.0-preview.10"),
                release("0.8.0-preview.9"),
                draft,
            ],
            &current,
        )
        .unwrap()
        .unwrap();
        assert_eq!(got.version.to_string(), "0.8.0-preview.10");
        assert!(
            select(vec![release("0.8.0-preview.6")], &current)
                .unwrap()
                .is_none()
        );
        assert!(
            select(vec![release("0.9.0-preview.1")], &Version::new(0, 8, 0))
                .unwrap()
                .is_none()
        );
        assert!(select(vec![release("0.8.0")], &current).unwrap().is_some());
    }
    #[test]
    fn reject_invalid_installer_and_redirected_metadata() {
        let mut bad = release("1.0.0");
        bad.assets[0].digest = None;
        assert!(select(vec![bad], &Version::new(0, 8, 0)).is_err());
        let mut bad = release("1.0.0");
        bad.assets[0].browser_download_url = "https://example.org/setup.exe".into();
        assert!(select(vec![bad], &Version::new(0, 8, 0)).is_err());
        let p = select(vec![release("1.0.0")], &Version::new(0, 8, 0))
            .unwrap()
            .unwrap();
        for data in ["ab", "abc", "abd", "abcd"] {
            let mut out = Vec::new();
            assert_eq!(
                copy_verified(data.as_bytes(), &mut out, &p, &AtomicU64::default()).is_ok(),
                data == "abc"
            );
        }
    }

    #[test]
    #[ignore = "online: check the latest public Windows installer without starting it"]
    fn public_installer() {
        let feed = get(FEED, 30).unwrap();
        let entries = serde_json::from_reader(feed.into_reader()).unwrap();
        let p = select(entries, &Version::parse("0.8.0-preview.6").unwrap())
            .unwrap()
            .unwrap();
        assert!(matches!(
            download(p, Arc::new(AtomicU64::default())),
            Ok(State::Ready(..))
        ));
    }
}
