//! Slot zero is the active profile, including in files saved by older builds.
use super::feed::{Profile, Result, Route};
use crate::settings::Settings;
use std::collections::HashMap;
use std::time::UNIX_EPOCH;
use url::Url;

const LIMIT: usize = 24;
const MAX_STORED: usize = 4096;
pub(super) fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}
impl Profile {
    pub fn name(&self) -> String {
        if !self.alias.is_empty() {
            return self.alias.clone();
        }
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if let Some(url) = self.urls.first().and_then(|s| Url::parse(s).ok()) {
            return url
                .host_str()
                .map_or_else(|| crate::i18n::t("subscription.title"), str::to_owned);
        }
        self.routes
            .first()
            .map_or_else(|| crate::i18n::t("profiles.local"), |r| r.name().to_owned())
    }
    pub fn automatic(&self) -> bool {
        !self.urls.is_empty() && self.auto.unwrap_or(self.interval.is_some())
    }
    pub fn due(&self, time: u64) -> bool {
        self.automatic()
            && time.saturating_sub(self.updated) >= self.interval.unwrap_or(24).clamp(1, 720) * 3600
    }

    // Match exact links first. Rotated credentials keep the endpoint and title.
    // A changed title is only a match when the endpoint is unambiguous.
    fn retain_choices(&mut self, old: &Profile) {
        self.alias.clone_from(&old.alias);
        self.auto = old.auto;
        let mut endpoints = HashMap::new();
        for (i, r) in self.routes.iter().enumerate() {
            endpoints
                .entry(r.endpoint())
                .or_insert_with(Vec::new)
                .push(i);
        }
        let mut assigned = vec![None; self.routes.len()];
        let mut used = vec![false; old.routes.len()];
        for pass in 0..3 {
            for (i, r) in old.routes.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let Some(group) = endpoints.get(&r.endpoint()) else {
                    continue;
                };
                let id = group.iter().copied().find(|&j| {
                    assigned[j].is_none()
                        && match pass {
                            0 => {
                                self.routes[j].outbound == r.outbound
                                    && self.routes[j].title == r.title
                            }
                            1 => self.routes[j].matches(r),
                            _ => {
                                group.len() == 1
                                    && old
                                        .routes
                                        .iter()
                                        .filter(|v| v.endpoint() == r.endpoint())
                                        .take(2)
                                        .count()
                                        == 1
                            }
                        }
                });
                if let Some(j) = id {
                    assigned[j] = Some(i);
                    used[i] = true;
                }
            }
        }
        for (j, id) in assigned.into_iter().enumerate() {
            if let Some(i) = id {
                self.routes[j].favorite = old.routes[i].favorite;
                self.routes[j].alias.clone_from(&old.routes[i].alias);
                if old.selected == i {
                    self.selected = j
                }
            }
        }
    }
}
impl Route {
    fn endpoint(&self) -> (&str, &str, u16) {
        (&self.protocol, &self.host, self.port)
    }
}
impl Settings {
    pub fn profiles(&self) -> impl Iterator<Item = &Profile> {
        std::iter::once(&self.profile)
            .filter(|p| p.current().is_some())
            .chain(self.others.iter())
    }
    pub fn select_profile(&mut self, index: usize) {
        if index > 0 {
            let p = self.others.remove(index - 1);
            self.others
                .insert(0, std::mem::replace(&mut self.profile, p));
        }
    }
    pub fn remove_profile(&mut self, index: usize) {
        if index == 0 {
            self.profile = if self.others.is_empty() {
                Profile::default()
            } else {
                self.others.remove(0)
            }
        } else {
            self.others.remove(index - 1);
        }
    }
    pub fn slot(&mut self, index: usize) -> &mut Profile {
        if index == 0 {
            &mut self.profile
        } else {
            &mut self.others[index - 1]
        }
    }
    pub fn check_capacity(&self, count: usize, replace: Option<usize>) -> Result<()> {
        let mut rows = count;
        let mut total = 1;
        for (i, p) in self.profiles().enumerate() {
            if Some(i) != replace {
                total += 1;
                rows += p.routes.len()
            }
        }
        if total > LIMIT || rows > MAX_STORED {
            return Err("profiles.limit");
        }
        Ok(())
    }
    pub fn existing(&self, p: &Profile) -> Option<usize> {
        self.profiles().position(|old| {
            !p.urls.is_empty()
                && old.urls.len() == p.urls.len()
                && old.urls.iter().all(|u| p.urls.contains(u))
                && p.urls.iter().all(|u| old.urls.contains(u))
        })
    }
    pub fn put(&mut self, mut p: Profile, replace: Option<usize>, activate: bool) {
        if let Some(i) = replace {
            let target = self.slot(i);
            p.retain_choices(target);
            *target = p;
            if activate {
                self.select_profile(i)
            }
        } else {
            let old = std::mem::replace(&mut self.profile, p);
            if old.current().is_some() {
                self.others.insert(0, old)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::feed::import;
    use super::*;
    fn subscription(raw: &str) -> Profile {
        let mut p = Profile::parse(raw).unwrap();
        p.urls.push("https://example.org/feed".into());
        p
    }
    const A: &str = "hy2://test@one.example.org:443#First";
    const B: &str = "hy2://test@two.example.org:443#Second";
    #[test]
    fn old_format_and_multiple_profiles() {
        let mut legacy = serde_json::to_value(Settings {
            profile: Profile::parse(A).unwrap(),
            ..Default::default()
        })
        .unwrap();
        legacy.as_object_mut().unwrap().remove("others");
        let p = &mut legacy["profile"];
        for field in ["title", "alias", "auto", "interval", "updated"] {
            p.as_object_mut().unwrap().remove(field);
        }
        for field in ["alias", "source", "favorite"] {
            p["routes"][0].as_object_mut().unwrap().remove(field);
        }
        let mut s: Settings = serde_json::from_value(legacy).unwrap();
        s.put(Profile::parse(B).unwrap(), None, true);
        assert_eq!(s.profiles().count(), 2);
        s.select_profile(1);
        assert_eq!(s.profile.current().unwrap().name(), "First");
        s.remove_profile(0);
        assert_eq!(s.profile.name(), "Second");
        s.remove_profile(0);
        assert_eq!(s.profiles().count(), 0);
    }
    #[test]
    fn refresh_tracks_selection_and_renames() {
        let mut old = subscription(&format!("{A}\n{B}"));
        old.alias = "Work".into();
        old.selected = 1;
        old.routes[1].favorite = true;
        old.routes[1].alias = "Home".into();
        old.auto = Some(false);
        let mut s = Settings {
            profile: old,
            ..Default::default()
        };
        let raw = format!(
            "{}\n{A}",
            B.replace("test", "rotated").replace("Second", "New")
        );
        let next = subscription(&raw);
        let index = s.existing(&next);
        assert_eq!(index, Some(0));
        s.put(next, index, true);
        assert_eq!(s.profiles().count(), 1);
        assert_eq!(s.profile.selected, 0);
        assert_eq!(s.profile.name(), "Work");
        assert_eq!(s.profile.current().unwrap().name(), "Home");
        assert!(s.profile.routes[0].favorite);
        assert!(!s.profile.automatic());
        assert_eq!(s.profile.routes[0].outbound["password"], "rotated");
    }
    #[test]
    fn inactive_and_bounds() {
        let mut s = Settings {
            profile: subscription(A),
            ..Default::default()
        };
        s.put(import(B.into()).unwrap(), None, true);
        let mut next = subscription(B);
        next.updated = 100;
        next.interval = Some(2);
        assert!(!next.due(7299));
        assert!(next.due(7300));
        s.put(next, Some(1), false);
        assert!(s.profile.urls.is_empty());
        assert_eq!(s.others[0].name(), "example.org");
        assert_eq!(s.others[0].current().unwrap().name(), "Second");
        assert!(s.check_capacity(4096, None).is_err());
        for _ in 2..LIMIT {
            s.put(Profile::parse(A).unwrap(), None, true)
        }
        assert!(s.check_capacity(1, None).is_err());
        assert!(s.check_capacity(1, Some(1)).is_ok());
    }
}
