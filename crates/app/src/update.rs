//! Looks for a newer Devisio among the releases on GitHub, and puts it in the place of this one when the user asks for it.
//!
//! Nothing is installed by itself. The file has to come from the project's own releases over https, to have the checksum
//! that GitHub tells for it, and to start on this computer. Only then it replaces the program, whose old version stays
//! beside it. What a package manager or Flatpak installed is left to them.

use devisio_platform::program;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/accola88/Devisio/releases/latest";
/// Where the files of all releases lie. One from another place is not taken.
const FILES: &str = "https://github.com/accola88/Devisio/releases/download/";
/// What the user can read about the newest version.
const PAGE: &str = "https://github.com/accola88/Devisio/releases/latest";
/// More than Devisio will ever have.
const LARGEST: u64 = 200 << 20;
const ANSWER: u64 = 4 << 20;
const PATIENCE: Duration = Duration::from_secs(20);
const DOWNLOAD: Duration = Duration::from_secs(15 * 60);

/// The program that starts when this one ends.
static NEXT: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("{0}")]
    Network(String),
    #[error("GitHub answered with HTTP {0}")]
    Site(u16),
    #[error("the file is not the one of the release")]
    OtherFile,
    #[error("the new version does not start here: {0}")]
    NoStart(String),
    #[error(transparent)]
    File(#[from] io::Error),
}

type Result<T> = std::result::Result<T, UpdateError>;

/// Such as 0.2.0. A later one is larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    fn read(text: &str) -> Option<Self> {
        let parts: Vec<u32> = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
        parts.try_into().ok().map(Self)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// The program of a release for this kind of computer.
#[derive(Debug, Clone, PartialEq)]
struct File {
    url: String,
    size: u64,
    /// SHA-256.
    sum: [u8; 32],
}

/// A version that is newer than this one.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    /// None when the release has no program that Devisio can take by itself.
    file: Option<File>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Unknown,
    Checking,
    Newest,
    Found,
    Installing,
    Failed,
}

/// What the settings show.
#[derive(Debug, Serialize)]
pub struct UpdateView {
    version: &'static str,
    state: State,
    /// The newer version.
    wanted: Option<String>,
    /// Devisio can take it by itself.
    can_install: bool,
    page: &'static str,
    detail: String,
}

/// What Devisio knows about newer versions.
#[derive(Debug, Default)]
pub struct Update {
    pub state: State,
    pub release: Option<Release>,
    pub detail: String,
}

impl Update {
    pub fn is_busy(&self) -> bool {
        matches!(self.state, State::Checking | State::Installing)
    }

    /// The release that Devisio can install by itself.
    pub fn installable(&self) -> Option<Release> {
        self.release.clone().filter(|release| release.file.is_some() && own_place().is_some())
    }

    pub fn view(&self) -> UpdateView {
        UpdateView {
            version: VERSION,
            state: self.state,
            wanted: self.release.as_ref().map(|release| release.version.to_string()),
            can_install: self.installable().is_some(),
            page: PAGE,
            detail: self.detail.clone(),
        }
    }
}

/// The name that the program has in a release, such as `devisio-linux-x86_64`.
fn file_name() -> String {
    format!("devisio-{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Where this program lies, if the user installed it into their own folder.
fn own_place() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let home = directories::BaseDirs::new()?.home_dir().canonicalize().ok()?;
    is_replaceable(&own, &home).then_some(own)
}

/// Not in the folders of the system, which belong to its package manager, and not what a developer just built.
fn is_replaceable(program: &Path, home: &Path) -> bool {
    let is_built = program.components().any(|part| part.as_os_str() == "target");
    program.starts_with(home) && !is_built && program.file_name().is_some_and(|name| name == "devisio")
}

pub fn get(url: &str, patience: Duration) -> Result<ureq::http::Response<ureq::Body>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(patience))
        .http_status_as_error(false)
        .https_only(true)
        .user_agent(format!("Devisio/{VERSION}"))
        .build()
        .into();
    agent.get(url).call().map_err(|e| UpdateError::Network(e.to_string()))
}

/// Asks GitHub for the newest version. None when this one is not older, or when nothing is released yet.
pub fn look() -> Result<Option<Release>> {
    let mut answer = get(LATEST, PATIENCE)?;
    match answer.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        status => return Err(UpdateError::Site(status)),
    }
    let answer = answer.body_mut().with_config().limit(ANSWER).read_json::<Value>().map_err(|e| UpdateError::Network(e.to_string()))?;
    let own = Version::read(VERSION).expect("the version of Devisio has three numbers");
    Ok(read(&answer).filter(|release| release.version > own))
}

fn read(answer: &Value) -> Option<Release> {
    if answer["draft"] == true || answer["prerelease"] == true {
        return None;
    }
    let version = Version::read(answer["tag_name"].as_str()?)?;
    let name = file_name();
    let file = answer["assets"].as_array().into_iter().flatten().find(|file| file["name"] == *name).and_then(read_file);
    Some(Release { version, file })
}

fn read_file(file: &Value) -> Option<File> {
    let url = file["browser_download_url"].as_str().filter(|url| url.starts_with(FILES))?;
    let size = file["size"].as_u64().filter(|size| (1..=LARGEST).contains(size))?;
    // Without a checksum nothing tells whether it is the right file
    let sum = read_sum(file["digest"].as_str()?.strip_prefix("sha256:")?)?;
    Some(File { url: url.to_owned(), size, sum })
}

fn read_sum(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut sum = [0; 32];
    for (byte, at) in sum.iter_mut().zip((0..64).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    Some(sum)
}

/// Loads the release, checks it and puts it in the place of this program. `restart` then starts it.
pub fn install(release: &Release) -> Result<()> {
    let (Some(file), Some(place)) = (&release.file, own_place()) else { return Err(UpdateError::OtherFile) };
    let mut answer = get(&file.url, DOWNLOAD)?;
    if answer.status().as_u16() != 200 {
        return Err(UpdateError::Site(answer.status().as_u16()));
    }
    let content = answer.body_mut().with_config().limit(file.size + 1).reader();
    replace(content, file, release.version, &place)?;
    let _ = NEXT.set(place);
    Ok(())
}

fn replace(content: impl Read, file: &File, version: Version, place: &Path) -> Result<()> {
    let part = place.with_file_name(".devisio-update");
    let done = store(content, file, &part).and_then(|()| try_out(&part, version)).and_then(|()| {
        let old = place.with_file_name("devisio.old");
        let _ = fs::remove_file(&old);
        // The place is never empty, whatever happens in between
        fs::hard_link(place, &old).or_else(|_| fs::copy(place, &old).map(drop))?;
        Ok(fs::rename(&part, place)?)
    });
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Writes the file, and makes it a program only once it is the right one.
fn store(mut content: impl Read, file: &File, part: &Path) -> Result<()> {
    let _ = fs::remove_file(part);
    // Fails when someone else puts a file or a link there at this moment
    let mut out = fs::File::create_new(part)?;
    let (mut sum, mut size, mut buffer) = (Sha256::new(), 0, vec![0; 64 << 10]);
    loop {
        let count = match content.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(UpdateError::Network(e.to_string())),
        };
        size += count as u64;
        if size > file.size {
            return Err(UpdateError::OtherFile);
        }
        sum.update(&buffer[..count]);
        out.write_all(&buffer[..count])?;
    }
    if size != file.size || sum.finalize()[..] != file.sum {
        return Err(UpdateError::OtherFile);
    }
    #[cfg(unix)]
    out.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    out.sync_all()?;
    Ok(())
}

/// Starts it once. It can need a newer Qt than this computer has.
fn try_out(program: &Path, version: Version) -> Result<()> {
    let mut tries = 0;
    let out = loop {
        match program::run(Command::new(program).arg("--version"), Vec::new(), Duration::from_secs(10)) {
            // Another thread that starts a program at this moment can still hold the file open for writing
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            out => break out.map_err(|e| UpdateError::NoStart(e.to_string()))?,
        }
    };
    let said = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && said.trim() == format!("devisio {version}") {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    Err(UpdateError::NoStart(why.lines().next().unwrap_or("it is another version").chars().take(200).collect()))
}

/// Goes on as the new version, if one was installed. Only returns when there is none or when it does not start.
pub fn restart() {
    let Some(program) = NEXT.get() else { return };
    #[cfg(unix)]
    {
        // The same process, so that Steam and systemd still know it
        let error = std::os::unix::process::CommandExt::exec(&mut Command::new(program));
        log::error!("cannot start the new version: {error}");
    }
    #[cfg(not(unix))]
    if let Err(e) = Command::new(program).spawn() {
        log::error!("cannot start the new version: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn version(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    #[test]
    fn compares_versions() {
        assert!(version("v0.10.0") > version("0.9.9") && version("1.0.0") > version("0.99.99"));
        assert_eq!(version("v0.2.1").to_string(), "0.2.1");
        for bad in ["", "v1", "1.2", "1.2.3.4", "1.2.3-beta", "1.-2.3", "latest"] {
            assert_eq!(Version::read(bad), None, "{bad}");
        }
        assert!(Version::read(VERSION).is_some());
    }

    #[test]
    fn takes_only_files_of_the_project() {
        let asset = |changes: Value| {
            let mut asset = json!({ "name": file_name(), "size": 5, "digest": format!("sha256:{}", "ab".repeat(32)), "browser_download_url": format!("{FILES}v9.0.0/{}", file_name()) });
            asset.as_object_mut().unwrap().extend(changes.as_object().unwrap().clone());
            read(&json!({ "tag_name": "v9.0.0", "assets": [{ "name": "other" }, asset] })).unwrap().file
        };
        assert_eq!(asset(json!({})).unwrap().sum, [0xab; 32]);
        for bad in [
            json!({ "browser_download_url": "https://example.com/devisio" }),
            json!({ "browser_download_url": "http://github.com/accola88/Devisio/releases/download/v9.0.0/x" }),
            json!({ "digest": null }),
            json!({ "digest": "md5:ab" }),
            json!({ "digest": format!("sha256:{}", "é".repeat(32)) }),
            json!({ "size": 0 }),
            json!({ "size": LARGEST + 1 }),
            json!({ "name": "devisio-windows" }),
        ] {
            assert_eq!(asset(bad.clone()), None, "{bad}");
        }
        assert_eq!(read(&json!({ "tag_name": "v9.0.0", "prerelease": true })), None);
        assert_eq!(read(&json!({ "message": "Not Found" })), None);
    }

    #[test]
    fn leaves_packages_and_builds_alone() {
        let home = Path::new("/home/me");
        assert!(is_replaceable(Path::new("/home/me/.local/bin/devisio"), home));
        for other in ["/usr/bin/devisio", "/app/bin/devisio", "/home/me/Devisio/target/release/devisio", "/home/me2/devisio", "/home/me/.local/bin/devisio (deleted)"] {
            assert!(!is_replaceable(Path::new(other), home), "{other}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn replaces_the_program_only_with_the_right_one() {
        let folder = std::env::temp_dir().join(format!("devisio-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let place = folder.join("devisio");
        fs::write(&place, "old").unwrap();
        let script = |says: &str| format!("#!/bin/sh\necho {says}\n");
        let file = |content: &str| File { url: String::new(), size: content.len() as u64, sum: Sha256::digest(content).into() };
        let try_it = |content: &str, file: &File| replace(content.as_bytes(), file, version("9.0.0"), &place);
        let good = script("devisio 9.0.0");

        // Changed on the way, cut off, longer, another version, and one that does not start
        assert!(matches!(try_it(&good.replace('9', "8"), &file(&good)), Err(UpdateError::OtherFile)));
        assert!(matches!(try_it(&good[..9], &file(&good)), Err(UpdateError::OtherFile)));
        assert!(matches!(try_it(&(good.clone() + "x"), &file(&good)), Err(UpdateError::OtherFile)));
        for bad in [script("devisio 8.0.0"), "#!/bin/sh\necho no Qt >&2; exit 1\n".into(), "nothing that runs".into()] {
            assert!(matches!(try_it(&bad, &file(&bad)), Err(UpdateError::NoStart(_))), "{bad}");
        }
        let names = || fs::read_dir(&folder).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect::<std::collections::BTreeSet<_>>();
        assert_eq!((fs::read_to_string(&place).unwrap().as_str(), names().len()), ("old", 1));

        try_it(&good, &file(&good)).unwrap();
        assert_eq!(fs::read_to_string(&place).unwrap(), good);
        assert_eq!(fs::read_to_string(folder.join("devisio.old")).unwrap(), "old");
        assert_eq!(names().len(), 2);
        fs::remove_dir_all(folder).unwrap();
    }
}
