use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE},
};
use percent_encoding::percent_decode_str;
use reqwest::{Client, Response, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;

pub type Result<T> = std::result::Result<T, &'static str>;
pub(super) const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_ROUTES: usize = 2048;
pub(crate) const INVALID: &str = "Формат не распознан. Вставьте ссылку Feint или адрес сервера.";

#[derive(Clone, Serialize, Deserialize)]
pub struct Route {
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub source: String,
    pub title: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub outbound: Value,
}
impl Route {
    pub fn name(&self) -> &str {
        if self.alias.is_empty() {
            &self.title
        } else {
            &self.alias
        }
    }
    pub fn xray(&self) -> bool {
        self.protocol == "VLESS"
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.protocol == other.protocol
            && self.host == other.host
            && self.port == other.port
            && self.title == other.title
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub interval: Option<u64>,
    #[serde(default)]
    pub auto: Option<bool>,
    #[serde(default)]
    pub updated: u64,
    pub urls: Vec<String>,
    pub routes: Vec<Route>,
    pub skipped: usize,
    pub selected: usize,
    #[serde(default)]
    pub usage: Usage,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub total: Option<u64>,
    pub expires: Option<u64>,
    pub transferred: Option<u64>,
}
impl Usage {
    pub fn parse(header: &str) -> Self {
        let number = |key: &str| {
            header
                .split(';')
                .filter_map(|s| s.trim().split_once('='))
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| v.parse::<u64>().ok())
        };
        Self {
            total: number("total").filter(|n| *n > 0),
            expires: number("expire").filter(|n| *n > 0),
            transferred: number("upload")
                .zip(number("download"))
                .map(|(u, d)| u.saturating_add(d)),
        }
    }
}
fn decode(s: &str) -> Result<String> {
    let mut s = s.trim().to_owned();
    if s.len() > MAX_BYTES {
        return Err(INVALID);
    }
    while !s.len().is_multiple_of(4) {
        s.push('=')
    }
    let raw = STANDARD
        .decode(&s)
        .or_else(|_| URL_SAFE.decode(&s))
        .map_err(|_| INVALID)?;
    String::from_utf8(raw).map_err(|_| INVALID)
}
fn unescape(s: &str) -> Result<String> {
    percent_decode_str(s)
        .decode_utf8()
        .map(|v| v.into_owned())
        .map_err(|_| INVALID)
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty()).ok_or(INVALID)
}
pub(super) fn route(line: &str) -> Result<Route> {
    if line.len() > 8192 {
        return Err(INVALID);
    }
    let (name, protocol, host, port, mut out) = if let Some(token) = line.strip_prefix("vmess://") {
        let v: Value = serde_json::from_str(&decode(token)?).map_err(|_| INVALID)?;
        if v["net"] != "ws" || v["tls"] != "tls" {
            return Err(INVALID);
        }
        let port = field(&v, "port")?.parse::<u16>().map_err(|_| INVALID)?;
        let host = field(&v, "add")?.to_owned();
        let server = v["sni"].as_str().filter(|s| !s.is_empty()).unwrap_or(&host);
        let mut ws = json!({"type":"ws","path":v["path"].as_str().unwrap_or("/")});
        if let Ok(h) = field(&v, "host") {
            ws["headers"] = json!({"Host":h})
        }
        let out = json!({"type":"vmess","uuid":field(&v,"id")?,"security":"auto",
            "alter_id":0,"transport":ws,"tls":{"enabled":true,"server_name":server}});
        (
            v["ps"].as_str().unwrap_or("").to_string(),
            "VMess",
            host,
            port,
            out,
        )
    } else {
        let url = Url::parse(line).map_err(|_| INVALID)?;
        let host = url
            .host_str()
            .ok_or(INVALID)?
            .trim_matches(['[', ']'])
            .to_owned();
        let port = url.port().ok_or(INVALID)?;
        let user = unescape(url.username())?;
        if user.is_empty() || url.password().is_some() {
            return Err(INVALID);
        }
        let name = unescape(url.fragment().unwrap_or(""))?;
        let q = |key: &str| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let sni = if q("sni").is_empty() {
            host.clone()
        } else {
            q("sni")
        };
        let tls = json!({"enabled":true,"server_name":sni});
        let (proto, out) = match url.scheme() {
            "vless"
                if q("security") == "reality"
                    && matches!(q("type").as_str(), "tcp" | "raw" | "")
                    && !q("pbk").is_empty() =>
            {
                let fp = if q("fp").is_empty() {
                    "chrome".into()
                } else {
                    q("fp")
                };
                (
                    "VLESS",
                    json!({"protocol":"vless","tag":"vpn",
                  "settings":{"address":host,"port":port,"id":user,"encryption":"none","flow":q("flow")},
                  "streamSettings":{"network":"tcp","security":"reality","realitySettings":{
                    "serverName":sni,"fingerprint":fp,"publicKey":q("pbk"),"shortId":q("sid"),"spiderX":q("spx")}}}),
                )
            }
            "hysteria2" | "hy2"
                if q("obfs").is_empty() && matches!(q("insecure").as_str(), "0" | "false" | "") =>
            {
                (
                    "Hysteria2",
                    json!({"type":"hysteria2","password":user,"tls":tls}),
                )
            }
            "trojan"
                if matches!(q("type").as_str(), "tcp" | "")
                    && matches!(q("security").as_str(), "tls" | "") =>
            {
                let mut out = json!({"type":"trojan","password":user,"tls":tls});
                if !q("alpn").is_empty() {
                    out["tls"]["alpn"] = json!(q("alpn").split(',').collect::<Vec<_>>())
                }
                ("Trojan", out)
            }
            "ss" if q("plugin").is_empty() => {
                let secret = decode(&user)?;
                let (method, password) = secret.split_once(':').ok_or(INVALID)?;
                (
                    "Shadowsocks",
                    json!({"type":"shadowsocks","method":method,"password":password}),
                )
            }
            _ => return Err(INVALID),
        };
        (name, proto, host, port, out)
    };
    if host.is_empty() || port == 0 || host.len() > 255 || host.contains(['/', '\\', ' ']) {
        return Err(INVALID);
    }
    if protocol != "VLESS" {
        out["tag"] = json!("vpn");
        out["server"] = json!(host);
        out["server_port"] = json!(port);
    }
    let title = name
        .trim()
        .trim_start_matches("🌌 Feint | ")
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect::<String>();
    let title = title.strip_prefix(protocol).unwrap_or(&title).trim();
    Ok(Route {
        source: line.into(),
        favorite: false,
        alias: String::new(),
        title: if title.is_empty() {
            host.clone()
        } else {
            title.to_owned()
        },
        host,
        port,
        protocol: protocol.into(),
        outbound: out,
    })
}
impl Profile {
    pub fn current(&self) -> Option<&Route> {
        self.routes.get(self.selected)
    }
    fn append(&mut self, raw: &str) -> Result<()> {
        let raw = raw.trim_start_matches('\u{feff}').trim();
        if raw.len() > MAX_BYTES {
            return Err("Подписка больше 2 МиБ.");
        }
        let decoded;
        let lines = if raw.starts_with(['[', '{']) || raw.contains("://") {
            raw
        } else {
            decoded = decode(raw)?;
            &decoded
        };
        let json_links;
        let lines = if lines.starts_with(['[', '{']) {
            json_links = super::transfer::read_json(lines)?;
            &json_links
        } else {
            lines
        };
        for line in lines.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if self.routes.len() + self.skipped >= MAX_ROUTES {
                return Err("Слишком много серверов. Максимум 2 048.");
            }
            match route(line) {
                Ok(item) => self.routes.push(item),
                Err(_) => self.skipped += 1,
            }
        }
        Ok(())
    }
    pub fn parse(raw: &str) -> Result<Self> {
        let mut p = Profile::default();
        p.append(raw)?;
        if p.routes.is_empty() {
            return Err(INVALID);
        }
        Ok(p)
    }
}
pub(crate) fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .cookie_store(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| "Не удалось запустить HTTPS.")
}
pub(crate) async fn body(response: reqwest::Result<Response>) -> Result<String> {
    let mut r = response.map_err(|_| "Сервер недоступен. Проверьте подключение к сети.")?;
    match r.status().as_u16() {
        200..=299 => (),
        401 | 403 => return Err("Доступ запрещён. Проверьте логин, пароль или подписку."),
        429 => return Err("Слишком много запросов. Попробуйте позже."),
        _ => return Err("Сервер отклонил запрос. Проверьте подписку."),
    }
    let mut buf = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| INVALID)? {
        if buf.len() + chunk.len() > MAX_BYTES {
            return Err("Ответ сервера больше 2 МиБ.");
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| INVALID)
}
pub async fn download(urls: Vec<String>) -> Result<Profile> {
    if urls.is_empty() || urls.len() > 8 {
        return Err("Вставьте одну прямую ссылку на подписку.");
    }
    let client = client()?;
    let mut p = Profile::default();
    for link in &urls {
        let url = Url::parse(link).map_err(|_| INVALID)?;
        if url.scheme() != "https"
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(INVALID);
        }
        let response = client.get(url).send().await;
        // Feint reports the same account totals on each of its feeds.
        if let Ok(r) = &response {
            p.headers(r.headers());
        }
        p.append(&body(response).await?)?;
    }
    if p.routes.is_empty() {
        return Err(INVALID);
    }
    p.updated = super::library::now();
    p.urls = urls;
    Ok(p)
}
#[cfg(test)]
pub fn import(value: String) -> Result<Profile> {
    super::load::run(parse_input(value))
}

pub async fn parse_input(value: String) -> Result<Profile> {
    let value = value.trim().trim_start_matches('\u{feff}').trim();
    if value.len() > MAX_BYTES {
        return Err(INVALID);
    }
    let decoded;
    let value = if let Some(source) = value.strip_prefix("feint://import/") {
        decoded = if source.contains("://") {
            source.to_owned()
        } else {
            unescape(source)?
        };
        decoded.trim()
    } else {
        value
    };
    if value.starts_with("https://") {
        download(vec![value.trim().to_owned()]).await
    } else {
        Profile::parse(value.trim())
    }
}

impl Profile {
    fn headers(&mut self, headers: &reqwest::header::HeaderMap) {
        let get = |key: &str| {
            headers
                .get(key)
                .and_then(|h| std::str::from_utf8(h.as_bytes()).ok())
                .map(str::trim)
        };
        if self.title.is_empty()
            && let Some(s) = get("profile-title")
        {
            let name = if let Some(encoded) = s.strip_prefix("base64:") {
                decode(encoded).unwrap_or_default()
            } else {
                s.into()
            };
            self.title = name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect();
        }
        if let Some(h) = get("subscription-userinfo") {
            self.usage = Usage::parse(h)
        }
        if let Some(hours) = get("profile-update-interval")
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|h| *h > 0)
        {
            self.interval = Some(hours.min(24 * 30));
        }
    }
}
#[test]
fn subscription_metadata() {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("Profile-Title", "base64:RmVpbnQ=".parse().unwrap());
    headers.insert("profile-update-interval", "12".parse().unwrap());
    headers.insert(
        "subscription-userinfo",
        "upload=3; download=4; total=100".parse().unwrap(),
    );
    let mut profile = Profile::default();
    profile.headers(&headers);
    assert_eq!(profile.title, "Feint");
    assert_eq!(profile.interval, Some(12));
    assert_eq!(profile.usage.total, Some(100));
    assert_eq!(profile.usage.transferred, Some(7));
}
