//! Loadouts: named lists of workspaces, stored as JSON at ~/.config/cortexos/loadouts.json
//! (override with CORTEX_LOADOUTS). Holds no record data, only what to launch where.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Spec {
    pub name: String,
    pub cwd: String,
    pub command: String,
    #[serde(default)]
    pub autostart: bool,
}

impl Spec {
    pub fn new(name: &str, cwd: &str, command: &str, autostart: bool) -> Self {
        Spec { name: name.into(), cwd: cwd.into(), command: command.into(), autostart }
    }

    /// The paid-GPU workspace never starts by itself, whatever a file says.
    pub fn is_paid_gpu(&self) -> bool {
        self.command.split_whitespace().any(|w| w == "opencode-aws")
    }

    pub fn may_autostart(&self) -> bool {
        self.autostart && !self.is_paid_gpu()
    }
}

/// Named loadouts in file order.
pub type Loadouts = Vec<(String, Vec<Spec>)>;

pub fn defaults() -> Loadouts {
    vec![
        (
            "main".into(),
            vec![
                Spec::new("cortex", "~", "cortex", true),
                Spec::new("Caltech", "~/Desktop/augenblick-rabin-kalshi", "cortex", true),
                Spec::new("Essays", "~/Desktop/college-essay", "cortex", true),
                Spec::new("Claude", "~", "claude", true),
                Spec::new("Codex", "~", "codex", false),
                Spec::new("AWS Qwen4", "~", "opencode-aws", false),
                Spec::new("shell", "~", "zsh", true),
            ],
        ),
        (
            "essays".into(),
            vec![
                Spec::new("Essays", "~/Desktop/college-essay", "cortex", true),
                Spec::new("Essays Claude", "~/Desktop/college-essay", "claude", false),
            ],
        ),
    ]
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn path() -> PathBuf {
    match std::env::var_os("CORTEX_LOADOUTS") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => home().join(".config/cortexos/loadouts.json"),
    }
}

pub fn parse(text: &str) -> Result<Loadouts, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("loadouts: bad JSON: {e}"))?;
    let object = value.as_object().ok_or("loadouts: expected an object of loadout names")?;
    let mut out = Vec::new();
    for (name, list) in object {
        let specs: Vec<Spec> = serde_json::from_value(list.clone()).map_err(|e| format!("loadout {name}: {e}"))?;
        out.push((name.clone(), specs));
    }
    Ok(out)
}

pub fn render(loadouts: &Loadouts) -> String {
    let mut object = Map::new();
    for (name, specs) in loadouts {
        object.insert(name.clone(), serde_json::to_value(specs).unwrap_or(Value::Null));
    }
    serde_json::to_string_pretty(&Value::Object(object)).unwrap_or_default() + "\n"
}

/// Reads the file, writing the defaults first when it does not exist.
pub fn load_or_create(file: &Path) -> Result<Loadouts, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let loadouts = defaults();
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("loadouts: {}: {e}", dir.display()))?;
            }
            std::fs::write(file, render(&loadouts)).map_err(|e| format!("loadouts: {}: {e}", file.display()))?;
            Ok(loadouts)
        }
        Err(e) => Err(format!("loadouts: {}: {e}", file.display())),
    }
}

/// Replaces (or adds) one loadout, keeping the others as they are.
pub fn save(file: &Path, name: &str, specs: &[Spec]) -> Result<(), String> {
    let mut loadouts = match std::fs::read_to_string(file) {
        Ok(text) => parse(&text)?,
        Err(_) => Vec::new(),
    };
    match loadouts.iter_mut().find(|(n, _)| n == name) {
        Some((_, slot)) => *slot = specs.to_vec(),
        None => loadouts.push((name.to_owned(), specs.to_vec())),
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temp = file.with_extension("json.tmp");
    std::fs::write(&temp, render(&loadouts)).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, file).map_err(|e| e.to_string())
}

/// `~` and `~/x` to the home directory; a missing directory falls back to home.
pub fn resolve_cwd(cwd: &str) -> PathBuf {
    let home = home();
    let expanded = if cwd == "~" || cwd.is_empty() {
        home.clone()
    } else if let Some(rest) = cwd.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(cwd)
    };
    if expanded.is_dir() { expanded } else { home }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_main_and_essays_and_roundtrip() {
        let d = defaults();
        assert_eq!(d[0].0, "main");
        assert_eq!(d[0].1.len(), 7);
        assert_eq!(d[0].1[5].name, "AWS Qwen4");
        assert!(!d[0].1[5].may_autostart());
        assert!(!d[0].1[4].autostart, "Codex waits for Enter");
        assert_eq!(d[1].0, "essays");
        assert_eq!(d[1].1.len(), 2);
        assert_eq!(parse(&render(&d)).unwrap(), d);
    }

    #[test]
    fn parse_fills_autostart_and_rejects_junk() {
        let l = parse(r#"{"x":[{"name":"a","cwd":"~","command":"zsh"}]}"#).unwrap();
        assert!(!l[0].1[0].autostart);
        assert!(parse("[1,2]").is_err());
        assert!(parse("{not json").is_err());
        assert!(parse(r#"{"x":[{"name":"a"}]}"#).is_err());
    }

    #[test]
    fn the_paid_gpu_never_autostarts() {
        assert!(!Spec::new("a", "~", "opencode-aws", true).may_autostart());
        assert!(Spec::new("a", "~", "cortex", true).may_autostart());
    }

    #[test]
    fn create_save_and_missing_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub/loadouts.json");
        let made = load_or_create(&file).unwrap();
        assert_eq!(made, defaults());
        assert!(file.exists());
        save(&file, "main", &[Spec::new("one", "~", "zsh", true)]).unwrap();
        let back = load_or_create(&file).unwrap();
        assert_eq!(back[0].1.len(), 1);
        assert_eq!(back[1].0, "essays", "other loadouts untouched");
        assert_eq!(resolve_cwd("/definitely/not/here"), home());
        assert_eq!(resolve_cwd("~"), home());
    }
}
