//! The zsh of a tab says how each of its commands ended (OSC 133;D), which the
//! daemon reads out of the tab's output (`Tab::exit`) for `keep esperar` and
//! `keep ls --json`.
//!
//! Nothing of the person's is edited: as Ghostty, kitty and VS Code do, the
//! shell is started with `ZDOTDIR` pointing at a folder of the daemon's, whose
//! `.zshenv` (`integracao.zsh`) gives their `ZDOTDIR` back, installs the hooks
//! and reads their own `.zshenv`; zsh then reads the rest of their files from
//! where it always would. The folder is beside the daemon's socket — so a
//! test's daemon writes beside the test's — and the file is written again
//! whenever it is missing or differs. A folder that is not the user's alone is
//! not used, and the shell then starts as it would have without the Keep.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use portable_pty::CommandBuilder;

/// What zsh reads first in a tab, in place of the person's own `.zshenv`.
const ZSHENV: &str = include_str!("integracao.zsh");

/// Start `cmd` — a tab's shell — with the integration in `dir`, if it is a
/// zsh and the folder can be had safely; otherwise leave it as it is.
pub(crate) fn with_integration(cmd: &mut CommandBuilder, dir: &Path) {
    let is_zsh = cmd.get_argv().first().and_then(|p| Path::new(p).file_name()).is_some_and(|n| n == "zsh");
    if !is_zsh || prepare(dir).is_err() {
        return;
    }
    // Theirs is given back by the file; one inherited from elsewhere is not theirs.
    match cmd.get_env("ZDOTDIR").map(OsStr::to_os_string) {
        Some(theirs) => cmd.env("KEEP_ZDOTDIR", theirs),
        None => cmd.env_remove("KEEP_ZDOTDIR"),
    }
    cmd.env("ZDOTDIR", dir);
}

/// The folder, the user's alone, with the file as it is now.
fn prepare(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        // Whatever the umask of the moment let through, the owner can go in.
        Ok(()) => std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    // Every shell of every tab runs what is in it: a folder someone else owns or may write in is refused.
    let meta = std::fs::symlink_metadata(dir)?;
    let mine = meta.uid() == unsafe { libc::geteuid() };
    if !meta.is_dir() || !mine || meta.mode() & 0o022 != 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} is not the user's alone", dir.display())));
    }
    let file = dir.join(".zshenv");
    if std::fs::read(&file).is_ok_and(|b| b == ZSHENV.as_bytes()) {
        return Ok(());
    }
    // Written aside and moved in, so a shell starting meanwhile reads the old file or the new, never half of one.
    let aside = dir.join(format!(".zshenv.{}", std::process::id()));
    std::fs::write(&aside, ZSHENV)?;
    std::fs::rename(&aside, &file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("keepd-zsh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_file_is_kept_as_written_in_a_folder_of_the_users_own() {
        let root = scratch("prepare");
        let dir = root.join("k.zsh");
        prepare(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);
        let file = dir.join(".zshenv");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ZSHENV);
        // Changed, or gone: written again.
        std::fs::write(&file, "echo outro\n").unwrap();
        prepare(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ZSHENV);
        std::fs::remove_file(&file).unwrap();
        prepare(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ZSHENV);
        // Nothing left aside.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_zsh_gets_it_and_their_zdotdir_goes_along() {
        let root = scratch("cmd");
        let dir = root.join("k.zsh");
        let mut zsh = CommandBuilder::new("/opt/homebrew/bin/zsh");
        zsh.env("ZDOTDIR", "/Users/ana/.config/zsh");
        with_integration(&mut zsh, &dir);
        assert_eq!(zsh.get_env("ZDOTDIR"), Some(dir.as_os_str()));
        assert_eq!(zsh.get_env("KEEP_ZDOTDIR"), Some(OsStr::new("/Users/ana/.config/zsh")));
        // No ZDOTDIR of theirs: none to give back, and a KEEP_ZDOTDIR from elsewhere is not taken for one.
        let mut plain = CommandBuilder::new("/bin/zsh");
        plain.env_remove("ZDOTDIR");
        plain.env("KEEP_ZDOTDIR", "/de/outro");
        with_integration(&mut plain, &dir);
        assert_eq!(plain.get_env("ZDOTDIR"), Some(dir.as_os_str()));
        assert_eq!(plain.get_env("KEEP_ZDOTDIR"), None);
        // Any other shell is left alone.
        for other in ["/bin/sh", "/bin/bash", "/usr/bin/zsh-wrapper", "fish"] {
            let mut cmd = CommandBuilder::new(other);
            cmd.env_remove("ZDOTDIR");
            with_integration(&mut cmd, &dir);
            assert_eq!(cmd.get_env("ZDOTDIR"), None, "{other}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_others_may_write_in_is_not_used() {
        let root = scratch("open");
        let dir = root.join("k.zsh");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(prepare(&dir).is_err());
        let mut zsh = CommandBuilder::new("/bin/zsh");
        zsh.env_remove("ZDOTDIR");
        with_integration(&mut zsh, &dir);
        assert_eq!(zsh.get_env("ZDOTDIR"), None, "the shell starts bare");
        assert!(!dir.join(".zshenv").exists());
        // Nor a link to a folder, wherever it points.
        let link = root.join("link.zsh");
        let target = root.join("alvo");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(prepare(&link).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
