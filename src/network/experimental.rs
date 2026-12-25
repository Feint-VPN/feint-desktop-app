use crate::{
    app::{App, Scene},
    desktop::option,
    profiles::feed::Result,
    ui::prelude::*,
};
use serde::{Deserialize, Serialize};
pub const DEFAULT_API: &str = "https://vpn.feint.cloud/userapi/v1";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub restart: bool,
    pub ping: bool,
    pub api: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            restart: false,
            ping: true,
            api: String::new(),
        }
    }
}

pub fn endpoint(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(DEFAULT_API.into());
    }
    const BAD: &str = "api.invalid_url";
    let parsed = url::Url::parse(value).map_err(|_| BAD)?;
    if value.len() > 256
        || parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || value.contains(['\\', '@'])
        || value.chars().any(char::is_whitespace)
    {
        return Err(BAD);
    }
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}
pub fn view(a: &App, cx: &mut Context) -> View {
    let cfg = a.settings.borrow();
    let opts = &cfg.experimental;
    let restart = cx.state(opts.restart);
    let ping = cx.state(opts.ping);
    let api = cx.state(opts.api.clone());
    let reset = api.clone();
    let desk = a.clone();
    column()
        .grow()
        .gap(9.)
        .px(14.)
        .pt(6.)
        .child(option(
            "experiments.restart",
            "experiments.restart_hint",
            restart.clone(),
        ))
        .child(
            caption("experiments.restart_warning", 13., DIM)
                .text_wrap(true)
                .px(6.),
        )
        .child(option(
            "experiments.latency",
            "experiments.latency_hint",
            ping.clone(),
        ))
        .child(
            caption("experiments.latency_details", 13., DIM)
                .text_wrap(true)
                .px(6.),
        )
        .child(
            row()
                .items_center()
                .child(title("api.address", 15.))
                .child(space())
                .child(
                    action("common.reset", "sync", false)
                        .h(34.)
                        .on_click(move || {
                            reset.set(String::new());
                        }),
                ),
        )
        .child(input("api.address", DEFAULT_API, api.clone(), false))
        .child(caption("api.warning", 13., DIM).text_wrap(true).px(6.))
        .child(space())
        .child(
            action("common.save", "tick", true).on_click(move || match endpoint(&api.get()) {
                Ok(endpoint) => {
                    let api = if endpoint == DEFAULT_API {
                        String::new()
                    } else {
                        endpoint
                    };
                    if desk.save(|s| {
                        s.experimental = Options {
                            restart: restart.get(),
                            ping: ping.get(),
                            api,
                        }
                    }) {
                        desk.goto(Scene::Network);
                    }
                }
                Err(e) => desk.note.set(e.into()),
            }),
        )
}
#[test]
fn api_endpoint_is_https_only() {
    for s in [
        "file:///tmp",
        "https://user@example.com",
        "https://api.com?q=1",
        "http://api.com",
        "https://example.com#fragment",
    ] {
        assert!(endpoint(s).is_err());
    }
    assert_eq!(endpoint("").unwrap(), DEFAULT_API);
    assert_eq!(
        endpoint("https://example.com/v1/").unwrap(),
        "https://example.com/v1"
    );
}
