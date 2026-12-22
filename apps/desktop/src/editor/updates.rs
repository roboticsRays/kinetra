//! User-initiated updates. Only accept a matching installer from our release repository.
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
#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}
#[derive(Clone, Debug)]
struct Package {
    version: Version,
    installer: Installer,
    // Zero denotes the Windows installer. Linux package revisions start at one.
    revision: u32,
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Installer {
    Windows,
    RedOs,
    Arch,
}

impl Installer {
    // Only distribution builds can update a system installation.
    fn current() -> Option<(Self, u32)> {
        if cfg!(windows) {
            return Some((Self::Windows, 0));
        }
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return None;
        }
        let (kind, revision) = match (
            option_env!("KINETRA_RPM_REVISION"),
            option_env!("KINETRA_ARCH_PKGREL"),
        ) {
            (Some(rev), None) => (Self::RedOs, rev),
            (None, Some(rev)) => (Self::Arch, rev),
            _ => return None,
        };
        Some((kind, revision.parse().ok().filter(|n| *n > 0)?))
    }

    fn label(self) -> &'static str {
        match self {
            Self::RedOs => "РЕД ОС 7.3 · RPM",
            Self::Arch => "Arch Linux · pacman",
            Self::Windows => "Windows x64",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::RedOs => ".rpm",
            Self::Arch => ".pkg.tar.zst",
            Self::Windows => ".exe",
        }
    }
}

fn linux_prefix(v: &Version, installer: Installer) -> Option<String> {
    let base = format!("kinetra-{}.{}.{}", v.major, v.minor, v.patch);
    if v.pre.is_empty() {
        return Some(format!("{base}-"));
    }
    let preview = v
        .pre
        .as_str()
        .strip_prefix("preview.")?
        .parse::<u64>()
        .ok()?;
    match installer {
        Installer::RedOs => Some(format!("{base}-0.preview.{preview}.")),
        Installer::Arch => Some(format!("{base}preview{preview}-")),
        Installer::Windows => None,
    }
}

fn revision_for(name: &str, version: &Version, installer: Installer) -> Option<u32> {
    let suffix = match installer {
        Installer::Windows => {
            return (name == format!("Kinetra-Setup-{version}-win64.exe")).then_some(0);
        }
        Installer::RedOs => ".redos7_3.x86_64.rpm",
        Installer::Arch => "-x86_64.pkg.tar.zst",
    };
    let number = name
        .strip_prefix(&linux_prefix(version, installer)?)?
        .strip_suffix(suffix)?;
    let revision = number.parse::<u32>().ok()?;
    (revision > 0 && number == revision.to_string()).then_some(revision)
}

fn select(
    entries: Vec<Release>,
    current: &Version,
    (installer, installed_revision): (Installer, u32),
) -> Result<Option<Package>, String> {
    let candidate = entries
        .into_iter()
        .filter_map(|r| {
            let v = Version::parse(r.tag_name.strip_prefix('v')?).ok()?;
            if r.draft
                || !v.build.is_empty()
                || &v < current
                || (current.pre.is_empty() && (r.prerelease || !v.pre.is_empty()))
            {
                return None;
            }
            let (revision, asset) = r
                .assets
                .into_iter()
                .filter_map(|asset| {
                    let revision = revision_for(&asset.name, &v, installer)?;
                    Some((revision, asset))
                })
                .max_by_key(|(revision, _)| *revision)?;
            if &v == current && revision <= installed_revision {
                return None;
            }
            Some((v, revision, asset))
        })
        .max_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    let Some((version, revision, asset)) = candidate else {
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
        installer,
        revision,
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
    let installed = Installer::current().ok_or("Недоступно для этой сборки.")?;
    Ok(select(releases, &current, installed)?.map_or(State::Current, State::Available))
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
        .suffix(p.installer.extension())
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

#[cfg(target_os = "linux")]
fn install(p: Package, path: tempfile::TempPath) -> Outcome {
    use std::io::Seek;
    use std::process::Command;
    let name = p.url.rsplit('/').next().unwrap_or_default();
    if Installer::current().map(|(kind, _)| kind) != Some(p.installer)
        || revision_for(name, &p.version, p.installer) != Some(p.revision)
    {
        return Err("Этот пакет не подходит для установленной Кинетры.".into());
    }
    let (helper, log) = match p.installer {
        Installer::RedOs => ("/usr/libexec/kinetra-update", "/var/log/dnf.log"),
        Installer::Arch => ("/usr/lib/kinetra/kinetra-update", "/var/log/pacman.log"),
        Installer::Windows => return Err("Требуется пакет Linux.".into()),
    };
    // Pass the same open file through stdin. The privileged helper never opens a
    // user-supplied path, and verifies its private copy after authentication.
    let mut file = std::fs::File::open(&path).map_err(|_| "Не удалось открыть пакет.")?;
    copy_verified(&mut file, std::io::sink(), &p, &AtomicU64::default())?;
    file.rewind().map_err(|_| "Не удалось прочитать пакет.")?;
    let status = Command::new("/usr/bin/pkexec")
        .args(["--disable-internal-agent", helper, name])
        .arg(p.size.to_string())
        .arg(&p.sha256)
        .stdin(file)
        .status()
        .map_err(|_| "Не удалось запустить pkexec. Проверьте установку polkit.")?;
    match status.code() {
        Some(0) => Ok(State::Started),
        Some(126) => Err("Установка отменена.".into()),
        Some(127) => Err(
            "Нет разрешения на установку. Проверьте агент polkit в сеансе рабочего стола.".into(),
        ),
        Some(10) => Err("Проверка пакета перед установкой не пройдена.".into()),
        Some(11) => Err("Не удалось сохранить пакет. Проверьте место в /var/tmp.".into()),
        _ => Err(format!(
            "Обновление не подтверждено. Проверьте зависимости и журнал {log}."
        )),
    }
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
        if Installer::current().is_some()
            && self.job.is_none()
            && !matches!(self.state, State::Ready(..) | State::Started)
        {
            self.message = "Проверяем выпуски на GitHub…";
            self.job = Some(std::thread::spawn(check_feed));
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong("Обновления");
            ui.hyperlink_to("Выпуски на GitHub", RELEASES);
        });
        match Installer::current() {
            None => return,
            Some((Installer::Windows, _)) => (),
            Some((kind, revision)) => {
                ui.label(format!("{}, редакция {revision}", kind.label()));
            }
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
                if cfg!(windows) {
                    ui.label("Сохраните работу и закройте Кинетру для продолжения установки.");
                } else {
                    ui.label("Обновление установлено. Сохраните работу и перезапустите Кинетру.");
                }
                return;
            }
            State::Available(p) => {
                if p.revision > 0 {
                    ui.label(format!(
                        "Доступна Кинетра {} · {}, редакция {}.",
                        p.version,
                        p.installer.label(),
                        p.revision
                    ));
                } else {
                    ui.label(format!("Доступна Кинетра {} для Windows x64.", p.version));
                }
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
                #[cfg(windows)]
                let button = {
                    ui.label("Сохраните проект и закройте программу после запуска установщика.");
                    "Запустить установщик"
                };
                #[cfg(target_os = "linux")]
                let button = {
                    ui.label("Сохраните проект. Подтвердите установку в системном окне.");
                    "Установить обновление"
                };
                #[cfg(any(windows, target_os = "linux"))]
                if ui.button(button).clicked()
                    && let State::Ready(p, path) = std::mem::take(&mut self.state)
                {
                    self.message = if cfg!(windows) {
                        "Проверяем файл перед установкой…"
                    } else {
                        "Подтвердите установку и дождитесь её завершения…"
                    };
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
    fn select(entries: Vec<Release>, current: &Version) -> Result<Option<Package>, String> {
        super::select(entries, current, (Installer::Windows, 0))
    }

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

    fn with_rpm(ver: &str, revisions: &[u32]) -> Release {
        let mut r = release(ver);
        let prefix = linux_prefix(&Version::parse(ver).unwrap(), Installer::RedOs).unwrap();
        for revision in revisions {
            let name = format!("{prefix}{revision}.redos7_3.x86_64.rpm");
            r.assets.push(Asset {
                browser_download_url: format!("{RELEASES}/download/v{ver}/{name}"),
                name,
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
            });
        }
        r
    }

    #[test]
    fn redos_revisions_and_channels() {
        let v = "0.8.0-preview.9";
        let current = Version::parse(v).unwrap();
        let rpm = |entries| super::select(entries, &current, (Installer::RedOs, 2)).unwrap();
        assert!(rpm(vec![with_rpm(v, &[1, 2]), release("1.0.0")]).is_none());
        let p = rpm(vec![with_rpm(v, &[10, 3])]).unwrap();
        assert_eq!(p.revision, 10);
        assert!(
            p.url
                .ends_with("/kinetra-0.8.0-0.preview.9.10.redos7_3.x86_64.rpm")
        );
        let p = rpm(vec![with_rpm(v, &[10]), with_rpm("0.8.0-preview.10", &[1])]).unwrap();
        assert_eq!(p.version.to_string(), "0.8.0-preview.10");
        assert_eq!(p.revision, 1);
        assert!(rpm(vec![with_rpm("0.8.0-preview.8", &[99])]).is_none());
        let p = rpm(vec![with_rpm("0.8.0", &[1])]).unwrap();
        assert!(p.url.ends_with("/kinetra-0.8.0-1.redos7_3.x86_64.rpm"));
        assert!(
            super::select(
                vec![with_rpm("0.9.0-preview.2", &[1])],
                &Version::new(0, 8, 0),
                (Installer::RedOs, 1)
            )
            .unwrap()
            .is_none()
        );
        assert!(
            select(vec![with_rpm("0.8.0", &[1])], &current)
                .unwrap()
                .unwrap()
                .url
                .ends_with(".exe")
        );
    }

    #[test]
    fn redos_rejects_mismatched_metadata() {
        let current = Version::new(0, 7, 0);
        let v = Version::parse("0.8.0-preview.9").unwrap();
        for bad in [
            "0.redos7_3.x86_64.rpm",
            "01.redos7_3.x86_64.rpm",
            "2.redos8.x86_64.rpm",
            "2.redos7_3.aarch64.rpm",
            "2.redos7_3.x86_64.rpm.sha256",
        ] {
            assert!(
                revision_for(
                    &format!("kinetra-0.8.0-0.preview.9.{bad}"),
                    &v,
                    Installer::RedOs
                )
                .is_none()
            );
        }
        let mut bad = with_rpm("0.8.0", &[1]);
        bad.assets[1].browser_download_url = "https://example.org/package.rpm".into();
        assert!(super::select(vec![bad], &current, (Installer::RedOs, 1)).is_err());
        let mut bad = with_rpm("0.8.0", &[1]);
        bad.assets[1].digest = None;
        assert!(super::select(vec![bad], &current, (Installer::RedOs, 1)).is_err());
    }

    #[test]
    fn arch_uses_only_matching_packages_and_numeric_pkgrel() {
        let v = "0.8.0-preview.9";
        let current = Version::parse(v).unwrap();
        let mut r = with_rpm(v, &[99]);
        let arch = |r| super::select(vec![r], &current, (Installer::Arch, 2));
        for name in [
            "kinetra-0.8.0preview9-2-x86_64.pkg.tar.zst",
            "kinetra-0.8.0preview9-11-aarch64.pkg.tar.zst",
            "kinetra-0.8.0preview9-11-x86_64.pkg.tar.zst.sha256",
            "kinetra-0.8.0preview9-011-x86_64.pkg.tar.zst",
            "kinetra-0.8.0preview10-11-x86_64.pkg.tar.zst",
            "kinetra-0.8.0-11-x86_64.pkg.tar.zst",
        ] {
            assert!(revision_for(name, &current, Installer::Arch).is_none_or(|rev| rev <= 2));
        }
        assert!(arch(with_rpm(v, &[99])).unwrap().is_none());
        for rev in [10, 3] {
            let name = format!("kinetra-0.8.0preview9-{rev}-x86_64.pkg.tar.zst");
            let mut a = r.assets[0].clone();
            a.browser_download_url = format!("{RELEASES}/download/v{v}/{name}");
            a.name = name;
            r.assets.push(a);
        }
        let pkg = arch(r).unwrap().unwrap();
        assert_eq!((pkg.installer, pkg.revision), (Installer::Arch, 10));
        assert_eq!(
            revision_for(
                "kinetra-0.8.0-1-x86_64.pkg.tar.zst",
                &Version::new(0, 8, 0),
                Installer::Arch
            ),
            Some(1)
        );
    }

    #[test]
    #[ignore = "online: download and verify the latest public RPM without installing it"]
    fn public_rpm() {
        let entries = serde_json::from_reader(get(FEED, 30).unwrap().into_reader()).unwrap();
        let p = super::select(
            entries,
            &Version::parse("0.8.0-preview.7").unwrap(),
            (Installer::RedOs, 1),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            download(p, Arc::new(AtomicU64::default())),
            Ok(State::Ready(..))
        ));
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
