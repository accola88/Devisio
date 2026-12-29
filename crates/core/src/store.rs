//! Files with the data of the user, all in one folder on their computer.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub struct Store {
    folder: PathBuf,
    /// Never changes a file, not even a damaged one.
    reads_only: bool,
}

/// Creates a folder that other users of the computer cannot look into.
pub fn private_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)?;
    // One that the user made, for example for a plugin, is open to others. Without a home the folder is not our own
    #[cfg(unix)]
    if path != Path::new(".") {
        let _ = fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    }
    Ok(())
}

/// `~/.local/share/devisio` on Linux.
pub fn data_folder() -> PathBuf {
    let dirs = directories::ProjectDirs::from("", "", "devisio");
    dirs.map_or_else(|| PathBuf::from("."), |d| d.data_dir().to_owned())
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, reads_only: false }
    }

    pub fn reading_only(self) -> Self {
        Self { reads_only: true, ..self }
    }

    pub fn of_user() -> Self {
        Self::new(data_folder())
    }

    /// Adds one line to a list.
    pub fn append<T: Serialize>(&self, name: &str, entry: &T) -> io::Result<()> {
        private_folder(&self.folder)?;
        let mut line = serde_json::to_string(entry)?;
        line.push('\n');
        let mut file = fs::OpenOptions::new().create(true).read(true).append(true).open(self.folder.join(name))?;
        // A line that a power cut left without its end must not take this one with it
        let mut last = [b'\n'];
        if file.seek(SeekFrom::End(-1)).is_ok() {
            file.read_exact(&mut last)?;
        }
        if last != [b'\n'] {
            line.insert(0, '\n');
        }
        file.write_all(line.as_bytes())
    }

    /// Reads a list. A damaged line, for example after a power cut, is left out.
    pub fn list<T: DeserializeOwned>(&self, name: &str) -> Vec<T> {
        let bytes = fs::read(self.folder.join(name)).unwrap_or_else(|e| {
            if e.kind() != io::ErrorKind::NotFound {
                log::error!("cannot read {name}: {e}");
            }
            Vec::new()
        });
        String::from_utf8_lossy(&bytes).lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let read = match fs::read(self.folder.join(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return T::default(),
            Err(e) => Err(e),
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
        };
        read.unwrap_or_else(|e| {
            log::error!("{name} is damaged: {e}");
            if !self.reads_only {
                // Kept, so that the next save does not destroy it
                let _ = fs::rename(self.folder.join(name), self.folder.join(format!("{name}.broken")));
            }
            T::default()
        })
    }

    /// Replaces the file in one step, so a crash never leaves half of it.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        self.write(name, serde_json::to_string_pretty(value)?)
    }

    /// The same for large files that no one reads.
    pub fn save_small<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        self.write(name, serde_json::to_string(value)?)
    }

    fn write(&self, name: &str, text: String) -> io::Result<()> {
        private_folder(&self.folder)?;
        let part = self.folder.join(format!("{name}.part"));
        let mut file = fs::File::create(&part)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(part, self.folder.join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_damage() {
        let folder = std::env::temp_dir().join(format!("devisio-store-{}", std::process::id()));
        let store = Store::new(folder.clone());
        fs::create_dir_all(&folder).unwrap();
        store.append("l", &1).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&folder).unwrap().permissions()) & 0o777, 0o700);
        fs::OpenOptions::new().append(true).open(folder.join("l")).unwrap().write_all(b"{cut").unwrap();
        store.append("l", &2).unwrap();
        fs::OpenOptions::new().append(true).open(folder.join("l")).unwrap().write_all(b"\xff\n").unwrap();
        store.append("l", &3).unwrap();
        assert_eq!(store.list::<i32>("l"), [1, 2, 3]);

        store.save("v", &vec![3]).unwrap();
        assert_eq!(store.load::<Vec<i32>>("v"), [3]);
        fs::write(folder.join("v"), "[3").unwrap();
        assert!(Store::new(folder.clone()).reading_only().load::<Vec<i32>>("v").is_empty());
        assert!(folder.join("v").exists());
        assert!(store.load::<Vec<i32>>("v").is_empty());
        assert!(folder.join("v.broken").exists());
        fs::write(folder.join("w"), b"[\"\xff\"]").unwrap();
        assert!(store.load::<Vec<String>>("w").is_empty());
        assert!(folder.join("w.broken").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
