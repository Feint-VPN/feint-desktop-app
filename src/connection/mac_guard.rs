//! Optional PF integration. Only load a new, session-owned child of an
//! administrator-provisioned filter anchor. Never reload the main ruleset.
pub use super::filter_rules::mac::ERROR;
use crate::profiles::feed::Result;
use std::{
    io::Write,
    net::SocketAddr,
    process::{Command, Stdio},
};

fn pf(args: &[&str], input: Option<&str>) -> Result<String> {
    let mut child = Command::new("/sbin/pfctl")
        .args(args)
        .env_clear()
        .env("LC_ALL", "C")
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ERROR)?;
    let sent = child
        .stdin
        .take()
        .ok_or(ERROR)?
        .write_all(input.unwrap_or("").as_bytes());
    let out = child.wait_with_output().map_err(|_| ERROR)?;
    if !out.status.success() || sent.is_err() {
        return Err(ERROR);
    }
    String::from_utf8(out.stdout).map_err(|_| ERROR)
}
use super::filter_rules::mac::{configured, policy};
pub fn available() -> Result<()> {
    if !configured(&pf(&["-s", "info"], None)?, &pf(&["-s", "rules"], None)?) {
        return Err(ERROR);
    }
    Ok(())
}
pub struct Guard {
    anchor: String,
}
impl Guard {
    pub fn arm(dev: &str, peer: SocketAddr) -> Result<Self> {
        let rules = policy(dev, peer)?;
        available()?;
        let anchor = format!("feint/{}", uuid::Uuid::new_v4().simple());
        pf(&["-a", &anchor, "-n", "-f", "-"], Some(&rules))?;
        let guard = Self { anchor };
        pf(&["-a", &guard.anchor, "-f", "-"], Some(&rules))?;
        guard.check()?;
        Ok(guard)
    }
    pub fn check(&self) -> Result<()> {
        available()?;
        let rules = pf(&["-a", &self.anchor, "-s", "rules"], None)?;
        if !rules
            .lines()
            .any(|s| s.starts_with("block ") && s.contains("feint_exempt"))
        {
            return Err(ERROR);
        }
        Ok(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        for _ in 0..3 {
            if pf(&["-a", &self.anchor, "-F", "rules"], None).is_ok() {
                break;
            }
        }
    }
}
