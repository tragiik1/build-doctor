//! Item art for the gear page, from poe2db.tw: an item's page names its art
//! (`og:image`, on cdn.poe2db.tw under `image/Art/2DItems/`), which is the
//! game's own image. Each item is looked up once and kept in `icons/` under
//! the data folder; an item without art is remembered for a week. Path of
//! Building has no item art, and GGG's CDN does not serve PoE2 art by path.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use base64::Engine as _;

const POE2DB: &str = "https://poe2db.tw";
const ART: &str = "https://cdn.poe2db.tw/image/Art/2DItems/";
/// Largest image accepted.
const MAX_BYTES: u64 = 512 * 1024;
/// How long "no art" is remembered before trying again.
const RETRY: Duration = Duration::from_secs(7 * 24 * 3600);

pub struct Icons {
    dir: PathBuf,
    pages: String,
    art: String,
    agent: ureq::Agent,
}

impl Icons {
    pub fn new(data_root: &Path) -> Self {
        // For tests against a local server.
        let local = std::env::var("BUILD_DOCTOR_POE2DB_URL").ok();
        Self {
            dir: data_root.join("icons"),
            pages: local.clone().unwrap_or_else(|| POE2DB.into()),
            art: local.map_or_else(|| ART.into(), |l| format!("{l}/image/Art/2DItems/")),
            agent: ureq::Agent::config_builder()
                .user_agent(concat!(
                    "build-doctor/",
                    env!("CARGO_PKG_VERSION"),
                    " (github.com/tragiik1/build-doctor)"
                ))
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .into(),
        }
    }

    /// The art of the item or base type `name` as a `data:` URL, when
    /// poe2db has it. `fetched` is set when the network was used.
    pub fn get(&self, name: &str, fetched: &mut bool) -> Option<String> {
        let slug = slug(name)?;
        let none = self.dir.join(format!("{slug}.none"));
        for (ext, mime) in [("webp", "image/webp"), ("png", "image/png")] {
            if let Ok(bytes) = fs::read(self.dir.join(format!("{slug}.{ext}"))) {
                return Some(data_url(mime, &bytes));
            }
        }
        let recent = fs::metadata(&none)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < RETRY);
        if recent {
            return None;
        }
        *fetched = true;
        let _ = fs::create_dir_all(&self.dir);
        match self.fetch(&slug) {
            Some((ext, mime, bytes)) => {
                let _ = fs::write(self.dir.join(format!("{slug}.{ext}")), &bytes);
                let _ = fs::remove_file(&none);
                Some(data_url(mime, &bytes))
            }
            None => {
                let _ = fs::write(&none, b"");
                None
            }
        }
    }

    fn fetch(&self, slug: &str) -> Option<(&'static str, &'static str, Vec<u8>)> {
        let page = self
            .agent
            .get(&format!("{}/us/{slug}", self.pages))
            .call()
            .ok()?
            .into_body()
            .read_to_string()
            .ok()?;
        let url = art_url(&page, &self.art)?;
        let bytes = self
            .agent
            .get(&url)
            .call()
            .ok()?
            .into_body()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
            .ok()?;
        image_kind(&bytes).map(|(ext, mime)| (ext, mime, bytes))
    }
}

/// poe2db's page name for an item: words joined by underscores, without
/// apostrophes ("Kalandra's Touch" → "Kalandras_Touch"). None for names
/// with anything else in them.
fn slug(name: &str) -> Option<String> {
    let name = name.trim().replace(['\'', '’'], "");
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == ',');
    ok.then(|| {
        name.replace(',', "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_")
    })
}

/// The page's item art: its `og:image`, when it is under `art`.
fn art_url(page: &str, art: &str) -> Option<String> {
    let start = page.find("og:image\" content=\"")? + "og:image\" content=\"".len();
    let url = &page[start..start + page[start..].find('"')?];
    (url.starts_with(art)
        && !url.contains("..")
        && (url.ends_with(".webp") || url.ends_with(".png")))
    .then(|| url.to_owned())
}

/// The file type, from its first bytes: only WebP and PNG are kept.
fn image_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else {
        None
    }
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_pages_as_poe2db_does() {
        assert_eq!(slug("Kalandra's Touch").as_deref(), Some("Kalandras_Touch"));
        assert_eq!(
            slug("Sirenscale Gloves").as_deref(),
            Some("Sirenscale_Gloves")
        );
        assert_eq!(slug("Mageblood").as_deref(), Some("Mageblood"));
        assert_eq!(slug("../etc/passwd"), None);
        assert_eq!(slug(""), None);
    }

    #[test]
    fn takes_only_item_art_from_the_page() {
        let page = r#"<meta property="og:image" content="https://cdn.poe2db.tw/image/Art/2DItems/Belts/Uniques/Mageblood.webp">"#;
        assert_eq!(
            art_url(page, ART).as_deref(),
            Some("https://cdn.poe2db.tw/image/Art/2DItems/Belts/Uniques/Mageblood.webp")
        );
        let elsewhere = r#"<meta property="og:image" content="https://example.com/x.webp">"#;
        assert_eq!(art_url(elsewhere, ART), None);
        assert_eq!(art_url("<html></html>", ART), None);
    }

    #[test]
    fn keeps_only_images() {
        assert_eq!(
            image_kind(b"RIFF\0\0\0\0WEBPVP8 ").map(|k| k.0),
            Some("webp")
        );
        assert_eq!(
            image_kind(b"\x89PNG\r\n\x1a\nrest").map(|k| k.0),
            Some("png")
        );
        assert_eq!(image_kind(b"<html>not found</html>"), None);
    }
}
