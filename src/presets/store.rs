//! What the shell keeps for the preset sheet of one copy of an app: favourites, the last presets loaded, and the
//! user's own presets of a generic app. Damaged files are ignored; nothing here can stop an app from loading.
use super::bank::GPreset;
use std::collections::BTreeSet;
use std::path::PathBuf;

pub fn key(category: &str, name: &str) -> String {
    format!("{category}/{name}")
}

pub struct Store {
    root: PathBuf,
}

const RECENT: usize = 16;

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }
    pub fn favourites(&self) -> BTreeSet<String> {
        std::fs::read_to_string(self.root.join("favorites.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .map(|v| v.into_iter().collect())
            .unwrap_or_default()
    }
    pub fn set_favourite(&self, key: &str, on: bool) {
        let mut f = self.favourites();
        if on {
            f.insert(key.to_string());
        } else {
            f.remove(key);
        }
        self.write("favorites.json", &serde_json::to_string(&f.into_iter().collect::<Vec<_>>()).unwrap_or_default());
    }
    pub fn recents(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("recent.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .unwrap_or_default()
    }
    pub fn push_recent(&self, key: &str) {
        let mut r = self.recents();
        r.retain(|k| k != key);
        r.insert(0, key.to_string());
        r.truncate(RECENT);
        self.write("recent.json", &serde_json::to_string(&r).unwrap_or_default());
    }
    fn write(&self, file: &str, text: &str) {
        if std::fs::create_dir_all(&self.root).is_ok() {
            let _ = std::fs::write(self.root.join(file), text);
        }
    }

    /// The user's presets of a generic app: `<root>/user/<category>/<name>.json`.
    pub fn load_user(&self) -> Vec<GPreset> {
        let mut out = Vec::new();
        let Ok(cats) = std::fs::read_dir(self.root.join("user")) else { return out };
        let mut cats: Vec<_> = cats.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        cats.sort();
        for c in cats {
            let Ok(files) = std::fs::read_dir(&c) else { continue };
            let mut files: Vec<_> = files.filter_map(Result::ok).map(|e| e.path()).collect();
            files.sort();
            for f in files {
                if f.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Some(p) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<UserFile>(&t).ok()) else { continue };
                if p.values.is_empty() || p.values.iter().any(|(_, v)| !v.is_finite()) {
                    continue;
                }
                out.push(GPreset {
                    name: p.name,
                    category: p.category,
                    character: "user".into(),
                    purpose: "Saved from the panel.".into(),
                    values: p.values.into_iter().map(|(k, v)| (k, v.clamp(0.0, 1.0))).collect(),
                    user: true,
                });
            }
        }
        out
    }
    pub fn save_user(&self, p: &GPreset) -> std::io::Result<()> {
        let dir = self.root.join("user").join(super::slug(&p.category));
        std::fs::create_dir_all(&dir)?;
        let f = UserFile { name: p.name.clone(), category: p.category.clone(), values: p.values.clone() };
        std::fs::write(dir.join(format!("{}.json", super::slug(&p.name))), serde_json::to_string_pretty(&f).unwrap_or_default())
    }
}

impl Store {
    /// Removes a user preset's file (a file already gone is not an error: the preset is gone either way).
    pub fn delete_user(&self, p: &GPreset) -> std::io::Result<()> {
        let f = self.root.join("user").join(super::slug(&p.category)).join(format!("{}.json", super::slug(&p.name)));
        match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct UserFile {
    name: String,
    category: String,
    values: Vec<(String, f32)>,
}
