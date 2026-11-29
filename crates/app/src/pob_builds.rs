//! The builds the player saved in Path of Building itself, so a build can be
//! opened without a code. Path of Building (PoE2) saves each build as an XML
//! file in `Documents/Path of Building (PoE2)/Builds`, or in the folder set as
//! "Build save path" in its options, which it writes to `Settings.xml`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

/// Files listed at most, newest first.
const MAX: usize = 300;
/// Subfolders followed at most.
const DEPTH: usize = 4;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PobBuild {
    /// Path relative to the builds folder, with `/` between parts.
    pub path: String,
    /// The file name without `.xml`: the name Path of Building shows.
    pub name: String,
    /// The subfolder, when not at the top.
    pub folder: Option<String>,
    pub class: Option<String>,
    pub ascendancy: Option<String>,
    pub level: Option<u32>,
    /// Unix time the file was last saved.
    pub modified: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PobFolder {
    /// The builds folder, when found.
    pub dir: Option<String>,
    pub builds: Vec<PobBuild>,
}

/// Path of Building's builds folder: the save path from its settings when
/// set and present, else the default one, when present.
pub fn folder() -> Option<PathBuf> {
    let user = dirs::document_dir()?.join("Path of Building (PoE2)");
    let custom = fs::read_to_string(user.join("Settings.xml"))
        .ok()
        .and_then(|text| build_path_setting(&text))
        .map(PathBuf::from)
        .filter(|p| p.is_dir());
    custom.or_else(|| Some(user.join("Builds")).filter(|p| p.is_dir()))
}

/// The `buildPath` Path of Building keeps in `Settings.xml`, when set.
fn build_path_setting(settings: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(settings).ok()?;
    doc.descendants()
        .find(|n| n.has_tag_name("Misc"))?
        .attribute("buildPath")
        .map(str::to_owned)
        .filter(|p| !p.trim().is_empty())
}

/// Every build in `dir` and its subfolders, last saved first.
pub fn list(dir: Option<&Path>) -> PobFolder {
    let Some(dir) = dir else {
        return PobFolder {
            dir: None,
            builds: Vec::new(),
        };
    };
    let mut builds = Vec::new();
    walk(dir, dir, 0, &mut builds);
    builds.sort_by_key(|b| std::cmp::Reverse(b.modified));
    builds.truncate(MAX);
    PobFolder {
        dir: Some(dir.display().to_string()),
        builds,
    }
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PobBuild>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if depth < DEPTH {
                walk(root, &path, depth + 1, out);
            }
            continue;
        }
        let is_xml = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"));
        if !is_xml {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let parts: Vec<String> = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let header = read_header(&path);
        let Some(build) = header.as_deref().and_then(build_tag) else {
            // Not a Path of Building build.
            continue;
        };
        out.push(PobBuild {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            folder: (parts.len() > 1).then(|| parts[..parts.len() - 1].join("/")),
            path: parts.join("/"),
            class: attribute(build, "className"),
            ascendancy: attribute(build, "ascendClassName").filter(|a| a != "None"),
            level: attribute(build, "level").and_then(|l| l.parse().ok()),
            modified: modified(&path),
        });
    }
}

/// The start of a file: enough for the `<Build>` tag, which comes first.
fn read_header(path: &Path) -> Option<String> {
    let mut buf = vec![0u8; 4096];
    let n = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The attributes of the `<Build ...>` tag of a Path of Building (PoE2) file.
fn build_tag(header: &str) -> Option<&str> {
    if !header.contains("<PathOfBuilding2") {
        return None;
    }
    let start = header.find("<Build ")? + "<Build ".len();
    let end = start + header[start..].find('>')?;
    Some(&header[start..end])
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let padded = format!(" {tag}");
    let start = padded.find(&key)? + key.len();
    let end = start + padded[start..].find('"')?;
    let value = &padded[start..end];
    (!value.is_empty()).then(|| {
        value
            .replace("&amp;", "&")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
    })
}

/// The file at `relative` inside `dir`, refusing anything outside it.
fn locate(dir: &Path, relative: &str) -> Result<PathBuf, String> {
    let root = dir
        .canonicalize()
        .map_err(|_| "Path of Building's builds folder is gone.".to_string())?;
    let file = root
        .join(relative)
        .canonicalize()
        .map_err(|_| "This build is no longer in Path of Building's folder.".to_string())?;
    if !file.starts_with(&root) {
        return Err("Unknown build.".into());
    }
    Ok(file)
}

/// Reads the build at `relative` inside `dir`, and when it was last saved.
pub fn read(dir: &Path, relative: &str) -> Result<(String, u64), String> {
    let file = locate(dir, relative)?;
    let xml =
        fs::read_to_string(&file).map_err(|e| format!("Cannot read {}: {e}", file.display()))?;
    Ok((xml, modified(&file)))
}

/// When the build at `relative` inside `dir` was last saved.
pub fn saved(dir: &Path, relative: &str) -> Result<u64, String> {
    Ok(modified(&locate(dir, relative)?))
}

fn modified(file: &Path) -> u64 {
    fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_builds_with_class_and_level_newest_first() {
        let root = std::env::temp_dir().join(format!("bd-pob-builds-{}", std::process::id()));
        let sub = root.join("League start");
        fs::create_dir_all(&sub).unwrap();
        let fixture = include_str!("../../../fixtures/builds/maxroll_gd79010q.xml");
        fs::write(root.join("Shaman.xml"), fixture).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(
            sub.join("Witch & co.xml"),
            "<?xml version=\"1.0\"?>\n<PathOfBuilding2>\n<Build level=\"12\" className=\"Witch\" ascendClassName=\"None\">\n</Build></PathOfBuilding2>",
        )
        .unwrap();
        fs::write(root.join("notes.xml"), "<Other/>").unwrap();
        fs::write(root.join("readme.txt"), "x").unwrap();

        let found = list(Some(&root));
        let names: Vec<&str> = found.builds.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Witch & co", "Shaman"]);
        let witch = &found.builds[0];
        assert_eq!(witch.folder.as_deref(), Some("League start"));
        assert_eq!(witch.path, "League start/Witch & co.xml");
        assert_eq!(witch.ascendancy, None);
        assert_eq!(witch.level, Some(12));
        let shaman = &found.builds[1];
        assert_eq!(shaman.class.as_deref(), Some("Druid"));
        assert_eq!(shaman.ascendancy.as_deref(), Some("Shaman"));
        assert_eq!(shaman.level, Some(94));

        let (xml, when) = read(&root, "Shaman.xml").unwrap();
        assert_eq!(xml, fixture);
        assert_eq!(when, shaman.modified);
        assert_eq!(saved(&root, "Shaman.xml").unwrap(), shaman.modified);
        assert!(saved(&root, "../outside.xml").is_err());
        assert!(read(&root, "../outside.xml").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_the_custom_save_path() {
        let settings = r#"<?xml version="1.0"?><PathOfBuilding2><Mode mode="LIST"/><Misc buildSortMode="NAME" buildPath="D:/PoB builds/"/></PathOfBuilding2>"#;
        assert_eq!(
            build_path_setting(settings).as_deref(),
            Some("D:/PoB builds/")
        );
        let default = r#"<PathOfBuilding2><Misc buildSortMode="NAME"/></PathOfBuilding2>"#;
        assert_eq!(build_path_setting(default), None);
    }
}
