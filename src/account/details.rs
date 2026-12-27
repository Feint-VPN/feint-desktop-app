//! Account-only requests. Lists are loaded when their sheet opens, never at sign-in.
use super::api::Session;
use crate::profiles::feed::Result;
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

pub(super) const PAGE: usize = 4;
const INVALID: &str = "account.read_failed";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Sessions,
    Devices,
    History(u8),
    Plans,
    Invites,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct Login {
    pub id: String,
    pub device_id: String,
    pub current: bool,
    pub user_agent: Option<String>,
    pub created_at: Option<String>,
    pub last_refreshed_at: Option<String>,
    pub expires_at: String,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct Daily {
    pub day: String,
    pub server: String,
    pub upload_bytes: u64,
    pub download_bytes: u64,
    #[serde(default)]
    pub partial: bool,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct Invites {
    pub code: String,
    pub accepted: bool,
    pub total: u64,
    pub last_30_days: u64,
    pub joined_at: Vec<String>,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct Plan {
    pub price: f64,
    pub period_seconds: u64,
}

#[derive(Deserialize, PartialEq)]
pub(super) struct Subscription {
    pub id: String,
    pub plan: Plan,
    pub charged_at: String,
}

#[derive(PartialEq)]
pub(super) enum Data {
    Sessions(Vec<Login>),
    History(Vec<Daily>, time::Date),
    Invites(Invites),
    Plans(Vec<Subscription>, BTreeMap<String, Plan>),
}

#[derive(Clone, PartialEq)]
pub(super) enum Operation {
    Revoke(String, bool),
    Device(String),
    Others,
    Invite(String),
    Plan(String, String),
}

pub(super) fn valid_invite(code: &str) -> bool {
    code.len() == 16
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn uuid(s: &str) -> Result<uuid::Uuid> {
    uuid::Uuid::parse_str(s).map_err(|_| INVALID)
}
fn valid_plan(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

impl Session {
    pub(super) async fn details(&self, section: Section, skip: usize) -> Result<Data> {
        let page = format!("?skip={skip}&limit={}", PAGE + 1);
        Ok(match section {
            Section::Sessions => Data::Sessions(self.read(&format!("/me/sessions{page}")).await?),
            Section::Devices => {
                let groups: BTreeMap<String, Vec<Login>> =
                    self.read(&format!("/me/devices{page}")).await?;
                // The server paginates sessions before grouping. Restore the original order
                // before discarding the lookahead row, or a session can disappear between pages.
                let mut entries: Vec<_> = groups.into_values().flatten().collect();
                entries.sort_by(|a, b| {
                    b.created_at
                        .cmp(&a.created_at)
                        .then_with(|| b.id.cmp(&a.id))
                });
                Data::Sessions(entries)
            }
            Section::History(days) => {
                let mut entries: Vec<Daily> = self
                    .read(&format!("/me/traffic/history?days={days}"))
                    .await?;
                let volume = |s: &Daily| s.download_bytes.saturating_add(s.upload_bytes);
                entries.sort_by(|a, b| {
                    b.day
                        .cmp(&a.day)
                        .then_with(|| volume(b).cmp(&volume(a)))
                        .then_with(|| a.server.cmp(&b.server))
                });
                Data::History(entries, time::OffsetDateTime::now_utc().date())
            }
            Section::Invites => {
                let info: Invites = self.read(&format!("/me/referrals{page}")).await?;
                if !valid_invite(&info.code) {
                    return Err(INVALID);
                }
                Data::Invites(info)
            }
            Section::Plans => {
                let subscriptions = self.read("/me/subscriptions").await?;
                let plans: BTreeMap<String, Plan> = match self.read("/me/plans").await {
                    Err("account.unsupported") => BTreeMap::new(),
                    result => result?,
                };
                if !plans.keys().all(|k| valid_plan(k)) {
                    return Err(INVALID);
                }
                Data::Plans(subscriptions, plans)
            }
        })
    }

    /// True if revocation signed out this client too.
    pub(super) async fn apply(&self, op: &Operation) -> Result<bool> {
        match op {
            Operation::Revoke(id, current) => {
                self.request(Method::DELETE, &format!("/me/sessions/{}", uuid(id)?), None)
                    .await?;
                return Ok(*current);
            }
            Operation::Device(id) => {
                self.request(Method::DELETE, &format!("/me/devices/{}", uuid(id)?), None)
                    .await?;
                // The current session may be on a different page of the same device.
                return match self.read::<super::api::Me>("/me").await {
                    Err(super::api::EXPIRED) => Ok(true),
                    result => result.map(|_| false),
                };
            }
            Operation::Others => {
                self.request(Method::DELETE, "/me/sessions", None).await?;
            }
            Operation::Invite(code) => {
                if !valid_invite(code) {
                    return Err("invite.invalid");
                }
                self.request(Method::POST, "/me/referrals", Some(json!({"code":code})))
                    .await?;
            }
            Operation::Plan(id, plan) => {
                if !valid_plan(plan) {
                    return Err(INVALID);
                }
                self.request(
                    Method::PUT,
                    &format!("/me/subscriptions/{}/plan/{plan}", uuid(id)?),
                    None,
                )
                .await?;
            }
        }
        Ok(false)
    }
}
