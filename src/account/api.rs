//! First-party cookies never enter the feed or image download clients.
use super::avatar;
use crate::profiles::feed::{Result, body, client};
use reqwest::{Client, Method};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use zgx::image::ImageData;

pub const EXPIRED: &str = "Сессия истекла. Войдите снова.";
const INVALID: &str = "Не удалось прочитать данные аккаунта.";
const REJECTED: &str = "Feint отклонил запрос. Проверьте данные.";
const NETWORK: &str = "Сервер недоступен. Проверьте подключение к сети.";

#[derive(Clone)]
pub struct Session {
    pub base: String,
    client: Client,
}
#[derive(Deserialize)]
pub struct Me {
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub frozen: bool,
    pub blocked: bool,
    pub status: Status,
}
#[derive(Deserialize)]
pub struct Status {
    pub reason: String,
}
#[derive(Deserialize)]
struct Profile {
    avatar: Option<String>,
}
#[derive(Deserialize)]
struct Subscription {
    url: String,
}
#[derive(Deserialize)]
struct Traffic {
    available: bool,
    total_bytes: u64,
}
#[derive(Deserialize)]
struct Wallet {
    balance: Value,
}

pub struct Member {
    pub session: Session,
    pub me: Me,
    pub avatar_url: Option<String>,
    pub photo: Option<Arc<ImageData>>,
    pub balance: Option<String>,
    pub traffic: Option<u64>,
    pub urls: Option<Vec<String>>,
}
pub enum Change {
    Read,
    Sync,
    Identity(Value),
    Picture(Option<String>),
    Pause(bool),
    Password(String, String),
}

impl Session {
    pub fn new(base: String) -> Result<Self> {
        Ok(Self {
            base,
            client: client()?,
        })
    }
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
    pub async fn login(&self, user: String, password: String) -> Result<()> {
        body(
            self.client
                .post(self.url("/auth"))
                .json(&json!({
                    "type":"user","username":user.trim(),"password":password
                }))
                .send()
                .await,
        )
        .await
        .map(|_| ())
    }
    pub async fn revoke(&self) {
        let _ = self.client.post(self.url("/auth/revoke")).send().await;
    }
    pub async fn refresh(&self) -> Result<()> {
        let res = self
            .client
            .post(self.url("/auth/refresh"))
            .send()
            .await
            .map_err(|_| NETWORK)?;
        match res.status().as_u16() {
            200..=299 => Ok(()),
            401 | 403 => Err(EXPIRED),
            _ => Err(NETWORK),
        }
    }
    async fn request(&self, method: Method, path: &str, data: Option<Value>) -> Result<String> {
        for attempt in 0..2 {
            let mut request = self.client.request(method.clone(), self.url(path));
            if let Some(value) = &data {
                request = request.json(value);
            }
            let response = request.send().await.map_err(|_| NETWORK)?;
            match response.status().as_u16() {
                401 if attempt == 0 => self.refresh().await?,
                401 => return Err(EXPIRED),
                400 | 403 | 409 | 422 => return Err(REJECTED),
                200..=299 => return body(Ok(response)).await,
                _ => return Err(NETWORK),
            }
        }
        Err(EXPIRED)
    }
    async fn read<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let data = self.request(Method::GET, path, None).await?;
        serde_json::from_str(&data).map_err(|_| INVALID)
    }
    async fn optional<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        match self.read(path).await {
            Ok(data) => Ok(Some(data)),
            Err(EXPIRED) => Err(EXPIRED),
            Err(_) => Ok(None),
        }
    }
    pub async fn update(&self, change: Change) -> Result<Member> {
        match change {
            Change::Read | Change::Sync => (),
            Change::Identity(patch) => {
                self.request(Method::PATCH, "/me", Some(patch)).await?;
            }
            Change::Picture(url) => {
                if url.as_deref().is_some_and(|url| !avatar::allowed(url)) {
                    return Err(avatar::INVALID);
                }
                self.request(Method::PATCH, "/me/profile", Some(json!({"avatar":url})))
                    .await?;
            }
            Change::Pause(pause) => {
                self.request(
                    Method::POST,
                    if pause { "/me/pause" } else { "/me/resume" },
                    None,
                )
                .await?;
            }
            Change::Password(current, new) => {
                self.request(
                    Method::PUT,
                    "/me/password",
                    Some(json!({"current_password":current,"new_password":new})),
                )
                .await?;
            }
        }
        let me: Me = self.read("/me").await?;
        let profile: Profile = self.read("/me/profile").await?;
        let balance = self
            .optional::<Wallet>("/me/wallet")
            .await?
            .and_then(|v| format_balance(v.balance));
        let traffic = self
            .optional::<Traffic>("/me/traffic")
            .await?
            .filter(|v| v.available)
            .map(|v| v.total_bytes);
        let urls = self
            .optional::<Vec<Subscription>>("/me/subscriptions")
            .await?
            .filter(|list| list.len() <= 8)
            .map(|list| list.into_iter().map(|s| s.url).collect());
        let photo = match profile.avatar.as_deref() {
            Some(url) if avatar::allowed(url) => avatar::load(client()?, url).await,
            _ => None,
        };
        Ok(Member {
            session: self.clone(),
            me,
            avatar_url: profile.avatar,
            photo,
            balance,
            traffic,
            urls,
        })
    }
}
fn format_balance(balance: Value) -> Option<String> {
    let value = balance
        .as_f64()
        .or_else(|| balance.as_str()?.parse().ok())?;
    value.is_finite().then(|| format!("{value:.2} ₽"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_contract() {
        let me:Me=serde_json::from_value(json!({"nickname":"Demo","email":null,"phone":null,"blocked":false,"frozen":false,"status":{"active":true,"reason":"active","remaining":null}})).unwrap();
        assert_eq!(me.status.reason, "active");
        assert_eq!(format_balance(json!("12.50")), Some("12.50 ₽".to_string()));
        assert_eq!(format_balance(json!(0)), Some("0.00 ₽".into()));
    }
}

// The fixture server only listens on an ephemeral loopback port. Its fake cookies
// exercise reqwest's path scoping, including a rotation after a 401.
#[cfg(test)]
#[test]
fn login_refresh_edit_and_logout() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        time::Duration,
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/userapi/v1", server.local_addr().unwrap());
    let fixture = std::thread::spawn(move || {
        let me = r#"{"nickname":"V","frozen":false,"blocked":false,"status":{"reason":"active"}}"#;
        for (request, status, cookies, data) in [
            (
                "POST /auth",
                204,
                "Set-Cookie: refresh_token=fixture; Path=/userapi/v1/auth; HttpOnly\r\n",
                "",
            ),
            ("PATCH /me", 401, "", ""),
            (
                "POST /auth/refresh",
                204,
                "Set-Cookie: access_token=renewed; Path=/userapi/v1; HttpOnly\r\n",
                "",
            ),
            ("PATCH /me", 200, "", me),
            ("GET /me", 200, "", me),
            (
                "GET /me/profile",
                200,
                "",
                r#"{"avatar":null,"banner":null}"#,
            ),
            ("GET /me/wallet", 200, "", r#"{"balance":"25.50"}"#),
            (
                "GET /me/traffic",
                200,
                "",
                r#"{"total_bytes":42,"available":true}"#,
            ),
            ("GET /me/subscriptions", 200, "", "[]"),
            ("POST /auth/revoke", 204, "", ""),
        ] {
            let (mut sock, _) = server.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut reader = BufReader::new(&sock);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let (method, path) = request.split_once(' ').unwrap();
            assert_eq!(line, format!("{method} /userapi/v1{path} HTTP/1.1\r\n"));
            let mut headers = String::new();
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                headers.push_str(&line.to_lowercase());
            }
            assert_eq!(
                headers.contains("refresh_token=fixture"),
                path.starts_with("/auth/")
            );
            if path.starts_with("/me") && status == 200 {
                assert!(headers.contains("access_token=renewed"));
            }
            let n = headers
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap_or("0")
                .parse()
                .unwrap();
            let mut body = vec![0; n];
            reader.read_exact(&mut body).unwrap();
            if method == "PATCH" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"nickname":"V"})
                );
            }
            write!(sock,"HTTP/1.1 {status} Test\r\n{cookies}Content-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).unwrap();
        }
    });
    let session = Session {
        base,
        client: Client::builder()
            .no_proxy()
            .cookie_store(true)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap(),
    };
    crate::profiles::load::run(async {
        session.login("demo".into(), "test-only".into()).await?;
        let account = session
            .update(Change::Identity(json!({"nickname":"V"})))
            .await?;
        assert_eq!(account.me.nickname, "V");
        assert_eq!(account.traffic, Some(42));
        assert_eq!(account.balance.as_deref(), Some("25.50 ₽"));
        assert!(account.urls.unwrap().is_empty());
        session.revoke().await;
        Ok(())
    })
    .unwrap();
    fixture.join().unwrap();
}
