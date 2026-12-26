//! Per-user login items. Never overwrite another installation.
use crate::profiles::feed::Result;
use std::{env, fs, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};
const ERROR: &str = "startup.failed";
fn path() -> Result<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").ok_or(ERROR)?);
    #[cfg(target_os = "linux")]
    return Ok(env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("autostart/cloud.feint.desktop"));
    #[cfg(target_os = "macos")]
    Ok(home.join("Library/LaunchAgents/cloud.feint.desktop.plist"))
}
fn entry(exe: &str) -> Result<String> {
    if !exe.starts_with('/') || exe.chars().any(char::is_control) {
        return Err(ERROR);
    }
    #[cfg(target_os = "linux")]
    {
        let path = exe
            .replace('\\', r"\\\\")
            .replace('"', r#"\\""#)
            .replace('$', r"\\$")
            .replace('`', r"\\`")
            .replace('%', "%%");
        Ok(format!(
            "[Desktop Entry]\nType=Application\nName=Feint\nExec=\"{path}\" --startup\nTerminal=false\n"
        ))
    }
    #[cfg(target_os = "macos")]
    {
        let path = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>cloud.feint.desktop</string>
<key>ProgramArguments</key><array><string>{path}</string><string>--startup</string></array>
<key>RunAtLoad</key><true/>
<key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>
"#
        ))
    }
}
fn content() -> Result<String> {
    entry(
        env::current_exe()
            .map_err(|_| ERROR)?
            .to_str()
            .ok_or(ERROR)?,
    )
}
pub fn enabled() -> Result<bool> {
    let p = path()?;
    match fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Ok(m)
            if m.is_file()
                && m.len() < 32768
                && fs::read_to_string(p).map_err(|_| ERROR)? == content()? =>
        {
            Ok(true)
        }
        _ => Err("startup.conflict"),
    }
}
pub fn set(on: bool) -> Result<()> {
    if enabled()? == on {
        return Ok(());
    }
    let p = path()?;
    if !on {
        return fs::remove_file(p).map_err(|_| ERROR);
    }
    let text = content()?;
    fs::create_dir_all(p.parent().ok_or(ERROR)?).map_err(|_| ERROR)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&p)
        .map_err(|_| ERROR)?;
    if file
        .write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(p);
        return Err(ERROR);
    }
    Ok(())
}
#[test]
fn login_item_escapes_paths() {
    assert!(entry("/tmp/Feint\nExec=bad").is_err());
    let s = entry("/opt/Some & App/100% Feint").unwrap();
    assert!(s.contains("--startup"));
    #[cfg(target_os = "linux")]
    assert!(s.contains("100%% Feint"));
    #[cfg(target_os = "macos")]
    assert!(s.contains("&amp; App"));
}
