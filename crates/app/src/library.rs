//! Builds the player has loaded, kept so the next start is one click: each
//! build's XML in `builds/` under the data folder, and an index with what the
//! home screen shows. Newest first; at most `KEEP`.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use analysis::BuildInfo;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const KEEP: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub id: String,
    pub class: String,
    pub ascendancy: Option<String>,
    pub level: Option<u32>,
    pub main_skill: Option<String>,
    /// Unix time it was last opened.
    pub opened: u64,
}

#[derive(Debug)]
pub struct Library {
    dir: PathBuf,
}

impl Library {
    pub fn new(data_root: &std::path::Path) -> Self {
        Self {
            dir: data_root.join("builds"),
        }
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join("index.json")
    }

    /// The kept builds, last opened first. Entries whose file is gone are
    /// left out.
    pub fn list(&self) -> Vec<Saved> {
        let mut list: Vec<Saved> = fs::read_to_string(self.index_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        list.retain(|s| self.file(&s.id).is_file());
        list.sort_by_key(|s| std::cmp::Reverse(s.opened));
        list
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.xml"))
    }

    /// Keeps `xml` (or marks it opened now, if kept already).
    pub fn save(&self, xml: &str, info: &BuildInfo) -> Result<Saved, String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("Cannot keep the build in {}: {e}", self.dir.display()))?;
        let id: String = Sha256::digest(xml.as_bytes())
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::write(self.file(&id), xml).map_err(|e| format!("Cannot keep the build: {e}"))?;
        let saved = Saved {
            id: id.clone(),
            class: info.class.clone(),
            ascendancy: info.ascendancy.clone(),
            level: info.level,
            main_skill: info.main_skill.clone(),
            opened: now(),
        };
        let mut list = self.list();
        list.retain(|s| s.id != id);
        list.insert(0, saved.clone());
        for gone in list.iter().skip(KEEP) {
            let _ = fs::remove_file(self.file(&gone.id));
        }
        list.truncate(KEEP);
        self.write_index(&list)?;
        Ok(saved)
    }

    /// The kept build's XML.
    pub fn read(&self, id: &str) -> Result<String, String> {
        if !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Unknown build.".into());
        }
        fs::read_to_string(self.file(id)).map_err(|_| "This build is no longer kept.".into())
    }

    pub fn forget(&self, id: &str) -> Result<(), String> {
        if !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Unknown build.".into());
        }
        let _ = fs::remove_file(self.file(id));
        let mut list = self.list();
        list.retain(|s| s.id != id);
        self.write_index(&list)
    }

    fn write_index(&self, list: &[Saved]) -> Result<(), String> {
        let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        fs::write(self.index_path(), text).map_err(|e| format!("Cannot keep the build list: {e}"))
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(class: &str) -> BuildInfo {
        BuildInfo {
            class: class.into(),
            ascendancy: Some("Blood Mage".into()),
            level: Some(93),
            main_skill: Some("Comet".into()),
            tree_version: None,
            latest_tree_version: None,
            tree_outdated: false,
            pob_version: "0.23.1".into(),
        }
    }

    #[test]
    fn keeps_builds_newest_first_once_each() {
        let root = std::env::temp_dir().join(format!("bd-library-{}", std::process::id()));
        let library = Library::new(&root);
        let a = library.save("<a/>", &info("Witch")).unwrap();
        let b = library.save("<b/>", &info("Ranger")).unwrap();
        assert_eq!(
            library
                .list()
                .iter()
                .map(|s| s.id.clone())
                .collect::<Vec<_>>(),
            [b.id.clone(), a.id.clone()]
        );
        // Opening a kept build again moves it to the top without a copy.
        library.save("<a/>", &info("Witch")).unwrap();
        let list = library.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, a.id);
        assert_eq!(library.read(&a.id).unwrap(), "<a/>");
        library.forget(&a.id).unwrap();
        assert_eq!(library.list().len(), 1);
        assert!(library.read(&a.id).is_err());
        assert!(library.read("../secret").is_err());
        for i in 0..KEEP + 3 {
            library.save(&format!("<x{i}/>"), &info("Witch")).unwrap();
        }
        assert_eq!(library.list().len(), KEEP);
        fs::remove_dir_all(&root).unwrap();
    }
}
