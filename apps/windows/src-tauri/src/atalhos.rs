//! The keys the person gave the palette's commands: `atalhos.json`
//! (docs/atalhos.md), in the folder of the core's `config.lua` and
//! `hosts.json`. The page reads it when it changes and writes it whole; what
//! it says is `../src/atalhos.ts`'s to read.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// `$XDG_CONFIG_HOME/keep/atalhos.json`; else `%APPDATA%\keep\` on Windows and
/// `~/.config/keep/` elsewhere — where `keep lua` looks for `config.lua`.
pub fn file() -> Option<PathBuf> {
    file_in(|name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()))
}

fn file_in(var: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let folder = var("XDG_CONFIG_HOME").map(|x| x.join("keep"));
    #[cfg(windows)]
    let folder = folder.or_else(|| var("APPDATA").map(|a| a.join("keep")));
    #[cfg(not(windows))]
    let folder = folder.or_else(|| var("HOME").map(|h| h.join(".config").join("keep")));
    folder.map(|f| f.join("atalhos.json"))
}

/// The file as it stands if it is not the version `known`: its stamp (`None`
/// when there is no file) and, when that changed and it reads, its text.
pub fn read(path: &Path, known: Option<&str>) -> (Option<String>, Option<String>) {
    crate::status::if_changed(path, known)
}

/// `text` as the file, whole or not at all; the stamp of what was written.
pub fn write(path: &Path, text: &str) -> Result<Option<String>> {
    let dir = path.parent().context("o atalhos.json não tem pasta")?;
    std::fs::create_dir_all(dir).with_context(|| format!("criar {}", dir.display()))?;
    crate::settings::write_atomic(path, text.as_bytes()).with_context(|| format!("gravar {}", path.display()))?;
    Ok(crate::status::stamp(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }

    #[test]
    fn beside_config_lua() {
        let xdg = file_in(env(&[("XDG_CONFIG_HOME", "/x/cfg"), ("HOME", "/h"), ("APPDATA", "/a")]));
        assert_eq!(xdg, Some(Path::new("/x/cfg").join("keep").join("atalhos.json")));
        // An empty variable is no variable.
        let blank = file_in(env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h"), ("APPDATA", "/a")]));
        #[cfg(windows)]
        assert_eq!(blank, Some(Path::new("/a").join("keep").join("atalhos.json")));
        #[cfg(not(windows))]
        assert_eq!(blank, Some(Path::new("/h").join(".config").join("keep").join("atalhos.json")));
        assert_eq!(file_in(env(&[])), None);
    }

    #[test]
    fn written_whole_into_a_new_folder_and_read_back_only_when_it_changed() {
        let dir = std::env::temp_dir().join(format!("keep-atalhos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("keep").join("atalhos.json");
        assert_eq!(read(&path, None), (None, None), "no file yet");
        let first = write(&path, "{\n  \"splitRight\": \"ctrl+shift+k\"\n}\n").unwrap();
        assert!(first.is_some());
        assert_eq!(read(&path, first.as_deref()), (first.clone(), None));
        let (stamp, text) = read(&path, None);
        assert_eq!(stamp, first);
        assert_eq!(text.as_deref(), Some("{\n  \"splitRight\": \"ctrl+shift+k\"\n}\n"));
        // The temporary file does not stay beside it.
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["atalhos.json"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
