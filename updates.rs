use sha2::{Digest, Sha256};
use std::{path::PathBuf, thread::JoinHandle};
type Result<T> = std::result::Result<T, &'static str>;
const SETUP: &str = "GatorLock-Setup.exe";
const REPO: &str = "https://github.com/sosgator/GatorLock/releases/download";
#[derive(Clone, Debug)]
pub struct Offer {
    pub tag: String,
    pub notes: String,
    url: String,
    digest: String,
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut it = s.split('.');
    let mut out = [0; 3];
    for field in &mut out {
        let x = it.next()?;
        *field = x.parse().ok()?;
        if field.to_string() != x {
            return None;
        }
    }
    it.next().is_none().then_some(out)
}
fn release(data: &[u8]) -> Result<Option<Offer>> {
    let j: serde_json::Value =
        serde_json::from_slice(data).map_err(|_| "Invalid release response.")?;
    if j["draft"] != false || j["prerelease"] != false {
        return Err("Stable release unavailable.");
    }
    let tag = j["tag_name"].as_str().ok_or("Missing version.")?;
    let v = tag
        .strip_prefix('v')
        .and_then(version)
        .ok_or("Unexpected version.")?;
    if v <= version(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(None);
    }
    let url = format!("{REPO}/{tag}/{SETUP}");
    let asset = j["assets"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|f| f["name"] == SETUP && f["browser_download_url"] == url)
        })
        .ok_or("Windows installer unavailable.")?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|v| v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Missing installer checksum.")?;
    Ok(Some(Offer {
        tag: tag.into(),
        notes: j["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .take(850)
            .collect(),
        url,
        digest: digest.to_ascii_lowercase(),
    }))
}
fn verified(bytes: &[u8], digest: &str) -> bool {
    bytes.starts_with(b"MZ") && format!("{:x}", Sha256::digest(bytes)) == digest
}
#[cfg(windows)]
fn get(url: &str, limit: &str) -> Result<Vec<u8>> {
    use std::os::windows::process::CommandExt;
    let curl = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows folder missing.")?)
        .join("System32/curl.exe");
    let out = std::process::Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "90",
            "--max-filesize",
            limit,
            "-A",
            "GatorLock",
            "--",
            url,
        ])
        .output()
        .map_err(|_| "Windows curl unavailable.")?;
    if !out.status.success() {
        return Err("Could not reach a published GitHub release. Try again later.");
    }
    Ok(out.stdout)
}
pub enum Event {
    Checked(Option<Offer>),
    Ready(PathBuf),
}
#[derive(Default)]
pub struct Updater {
    pub offer: Option<Offer>,
    job: Option<JoinHandle<Result<Event>>>,
    pub manual: bool,
}
#[cfg(windows)]
impl Updater {
    pub fn new() -> Self {
        let mut s = Self::default();
        s.start(false);
        s
    }
    pub fn label(&self) -> &'static str {
        match (self.job.is_some(), self.offer.is_some()) {
            (true, true) => "Downloading…",
            (true, false) => "Checking…",
            (false, true) => "Update available",
            _ => "Check for updates",
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn start(&mut self, manual: bool) {
        if self.busy() {
            return;
        }
        self.manual = manual;
        let offer = self.offer.clone();
        self.job = Some(std::thread::spawn(move || {
            if let Some(o) = offer {
                let bytes = get(&o.url, "67108864")?;
                if !verified(&bytes, &o.digest) {
                    return Err("Installer verification failed. Update stopped.");
                }
                let folder = PathBuf::from(
                    std::env::var_os("LOCALAPPDATA").ok_or("Local data unavailable.")?,
                )
                .join("GatorLock/Updates")
                .join(&o.tag);
                std::fs::create_dir_all(&folder).map_err(|_| "Cannot create update folder.")?;
                let file = folder.join(SETUP);
                std::fs::write(&file, bytes).map_err(|_| "Cannot save update.")?;
                Ok(Event::Ready(file))
            } else {
                Ok(Event::Checked(release(&get(
                    "https://api.github.com/repos/sosgator/GatorLock/releases/latest",
                    "1048576",
                )?)?))
            }
        }));
    }
    pub fn poll(&mut self) -> Option<Result<Event>> {
        if !self.job.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.job
                .take()?
                .join()
                .unwrap_or(Err("Update task failed.")),
        )
    }
}
#[test]
fn reject_wrong_version_or_origin() {
    for tag in ["v1.0.0-beta", "v../1.0.0", "v1.0", "v01.1.1"] {
        assert!(version(&tag[1..]).is_none())
    }
    let mut j =
        serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v0.10.0","assets":[]});
    let parse = |j: &serde_json::Value| release(j.to_string().as_bytes());
    assert!(parse(&j).unwrap().is_none());
    j["tag_name"] = "v2.0.0".into();
    j["assets"] = serde_json::json!([{"name":SETUP,"browser_download_url":"https://example.org/test","digest":format!("sha256:{}","0".repeat(64))}]);
    assert!(parse(&j).is_err());
    j["assets"][0]["browser_download_url"] = format!("{REPO}/v2.0.0/{SETUP}").into();
    assert!(parse(&j).unwrap().is_some());
    j["assets"][0]["digest"] = serde_json::Value::Null;
    assert!(parse(&j).is_err());
}
#[test]
fn check_integrity() {
    let good = b"MZ test";
    let hash = format!("{:x}", Sha256::digest(good));
    assert!(verified(good, &hash));
    assert!(!verified(b"MZ modified", &hash));
}
