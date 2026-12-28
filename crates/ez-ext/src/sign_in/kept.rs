//! Where sign-ins are kept: the keys in the keychain, and in a file beside the answers of the user which servers
//! have one. A key can be renewed by any window, so each change is made under one lock.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ez_core::secrets::SecretStore;

/// The bytes of a key that go into one entry. Windows takes 2560, and the tool of macOS reads lines of 4096.
const PART: usize = 1600;

/// The sign-ins of the user.
#[derive(Clone)]
pub struct SignIns {
    folder: PathBuf,
    keys: Arc<dyn SecretStore>,
    /// Which servers had one at the last look, and since when.
    seen: Arc<Mutex<BTreeMap<String, String>>>,
}

impl std::fmt::Debug for SignIns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIns").field("folder", &self.folder).finish()
    }
}

impl SignIns {
    /// Keeps the keys in `keys`, and who has one in `folder`.
    pub fn new(folder: PathBuf, keys: Arc<dyn SecretStore>) -> Self {
        let all = Self {
            folder,
            keys,
            seen: Arc::default(),
        };
        *lock(&all.seen) = all.listed();
        all
    }

    /// The servers whose sign-in is new or gone since the last look.
    pub(crate) fn changed(&self) -> BTreeSet<String> {
        let now = self.listed();
        let mut seen = lock(&self.seen);
        let differs = |name: &&String| seen.get(*name) != now.get(*name);
        let changed = seen.keys().chain(now.keys()).filter(differs).cloned().collect();
        *seen = now;
        changed
    }

    fn list(&self) -> PathBuf {
        self.folder.join("signed-in")
    }

    pub(crate) fn listed(&self) -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(self.list()).unwrap_or_default();
        text.lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(name, since)| (name.to_owned(), since.to_owned()))
            .collect()
    }

    /// Notes that a server has a sign-in from now on, or has none. The caller holds the lock.
    pub(crate) fn note(&self, name: &str, since: Option<String>) -> std::io::Result<()> {
        let mut listed = self.listed();
        match since {
            Some(since) => listed.insert(name.to_owned(), since),
            None => listed.remove(name),
        };
        let lines: String = listed
            .iter()
            .map(|(name, since)| format!("{name}\t{since}\n"))
            .collect();
        let next = self.folder.join("signed-in.next");
        std::fs::write(&next, lines)?;
        std::fs::rename(next, self.list())
    }

    /// Waits until no other window changes a sign-in, and keeps them from it until the file is dropped.
    pub(crate) fn lock(&self) -> std::io::Result<File> {
        std::fs::create_dir_all(&self.folder)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join("signed-in.lock"))?;
        file.lock()?;
        Ok(file)
    }

    pub(crate) fn read(&self, name: &str) -> Result<Option<String>, String> {
        let part = |number| self.keys.get(&account(name, number)).map_err(|error| error.to_string());
        let Some(first) = part(1)? else {
            return Ok(None);
        };
        let Some((count, first)) = first.split_once(':') else {
            return Ok(None);
        };
        let mut text = first.to_owned();
        for number in 2..=count.parse::<usize>().unwrap_or(1) {
            text.push_str(&part(number)?.unwrap_or_default());
        }
        Ok(Some(text))
    }

    pub(crate) fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let count = text.len().div_ceil(PART);
        for (number, part) in (1..).zip(text.as_bytes().chunks(PART)) {
            let part = String::from_utf8_lossy(part);
            let part = if number == 1 {
                format!("{count}:{part}")
            } else {
                part.into_owned()
            };
            let set = self.keys.set(&account(name, number), &part);
            set.map_err(|error| error.to_string())?;
        }
        self.erase_from(name, count + 1)
    }

    /// Deletes the parts from this one on, up to the first that is not there.
    pub(crate) fn erase_from(&self, name: &str, first: usize) -> Result<(), String> {
        for number in first.. {
            let account = account(name, number);
            if self.keys.get(&account).map_err(|error| error.to_string())?.is_none() {
                break;
            }
            self.keys.delete(&account).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

/// How the sign-in for an address is called in the keychain and in the list. What can hold a key of its own, the
/// user and the question of the address, is only told apart by a number.
pub(crate) fn name(address: &str) -> String {
    let (scheme, rest) = address.split_once("://").unwrap_or(("", address));
    let plain = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = plain.split_at(plain.find('/').unwrap_or(plain.len()));
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let shown = format!("{scheme}://{host}{path}");
    if shown == address {
        return shown;
    }
    let number = address.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |number, byte| {
        (number ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{shown} {number:016x}")
}

fn account(name: &str, part: usize) -> String {
    match part {
        1 => format!("mcp {name}"),
        part => format!("mcp {name} {part}"),
    }
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ez_core::secrets::{MemoryStore, SecretStore};

    use super::{PART, SignIns, name};

    #[test]
    fn a_long_key_is_kept_in_parts_and_a_shorter_one_leaves_none_behind() -> Result<(), String> {
        let keys = Arc::new(MemoryStore::default());
        let all = SignIns::new(std::env::temp_dir().join("ez-no-such-folder"), keys.clone());
        let long = "k".repeat(3 * PART + 5);
        all.write("a", &long)?;
        assert_eq!(all.read("a")?.as_deref(), Some(long.as_str()));
        assert!(keys.get("mcp a 4").is_ok_and(|part| part.is_some()));
        all.write("a", "short")?;
        assert_eq!(all.read("a")?.as_deref(), Some("short"));
        assert!(keys.get("mcp a 2").is_ok_and(|part| part.is_none()));
        all.erase_from("a", 1)?;
        assert_eq!(all.read("a")?, None);
        Ok(())
    }

    #[test]
    fn a_key_in_an_address_is_not_part_of_the_name() {
        assert_eq!(name("https://a.example/mcp"), "https://a.example/mcp");
        let with_key = name("https://me:pw@a.example/mcp?key=abc");
        assert!(with_key.starts_with("https://a.example/mcp "), "{with_key}");
        assert!(!with_key.contains("abc") && !with_key.contains("pw"), "{with_key}");
        assert_ne!(with_key, name("https://me:pw@a.example/mcp?key=abd"));
    }
}
