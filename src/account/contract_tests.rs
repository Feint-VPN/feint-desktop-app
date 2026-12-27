use super::*;
use crate::account::details::{Data, Operation, Section};
// The fixture server only listens on an ephemeral loopback port. Its fake cookies
// exercise reqwest's path scoping, including a rotation after a 401.
#[test]
fn login_refresh_edit_and_logout() {
    check_login(false, false);
    check_login(true, false);
}
#[test]
fn reset_and_account_dashboard() {
    check_login(true, true);
}

fn check_login(telegram: bool, reset: bool) {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        time::Duration,
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/userapi/v1", server.local_addr().unwrap());
    let fixture = std::thread::spawn(move || {
        let me = r#"{"nickname":"V","frozen":false,"blocked":false,"status":{"reason":"active"}}"#;
        let mut steps = vec![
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
        ];
        if telegram {
            steps[0].0 = "POST /auth/phone/confirm";
            steps.insert(0, ("POST /auth/phone/confirm", 400, "", ""));
            steps.insert(
                0,
                (
                    "POST /auth/phone",
                    201,
                    "",
                    r#"{"confirmation_id":"529af80b-2e78-44db-ac33-a3667890ecbf"}"#,
                ),
            );
        }
        if reset {
            steps[1].0 = "POST /auth/password/reset";
            steps[2].0 = "POST /auth/password/reset";
            let subscription = r#"{"id":"529af80b-2e78-44db-ac33-a3667890ecbf","url":"https://example.invalid/sub/demo","plan":{"price":9.5,"period_seconds":86400},"charged_at":"2026-01-03T00:00:00Z"}"#;
            let logout = steps.pop().unwrap();
            steps.extend([
                ("POST /me/wallet/invoices",201,"",r#"{"invoice":{"id":"529af80b-2e78-44db-ac33-a3667890ecbf","status":"pending","source_amount":125.50},"payment_form":{"action":"https://yoomoney.ru/quickpay/confirm","receiver":"123456","quickpay-form":"button","paymentType":"AC","label":"529af80b-2e78-44db-ac33-a3667890ecbf","sum":125.50}}"#),
                ("GET /me/wallet/invoices/529af80b-2e78-44db-ac33-a3667890ecbf",200,"",r#"{"id":"529af80b-2e78-44db-ac33-a3667890ecbf","source_amount":125.50,"status":"paid"}"#),
                ("GET /me/sessions?skip=4&limit=5",200,"",r#"[{"id":"529af80b-2e78-44db-ac33-a3667890ecbf","device_id":"529af80b-2e78-44db-ac33-a3667890ecbf","current":false,"expires_at":"2027-01-03T00:00:00Z"}]"#),
                ("GET /me/devices?skip=0&limit=5",200,"",r#"{"a":[{"id":"a","device_id":"a","current":true,"created_at":"2026-01-01","expires_at":"2027-01-01"}],"b":[{"id":"b","device_id":"b","current":false,"created_at":"2026-02-01","expires_at":"2027-02-01"}]}"#),
                ("GET /me/traffic/history?days=31",200,"",r#"[{"day":"2026-01-03","server":"A","upload_bytes":11,"download_bytes":22,"partial":true}]"#),
                ("GET /me/referrals?skip=0&limit=5",200,"",r#"{"code":"ALPHA-abcd_12345","accepted":false,"total":1,"last_30_days":0,"joined_at":["2026-01-01"]}"#),
                ("POST /me/referrals",404,"",""),
                ("POST /me/referrals",204,"",""),
                ("GET /me/subscriptions",200,"",r#"[{"id":"529af80b-2e78-44db-ac33-a3667890ecbf","url":"https://example.invalid/sub/demo","plan":{"price":8.0,"period_seconds":86400},"charged_at":"2026-01-01T00:00:00Z"}]"#),
                ("GET /me/plans",200,"",r#"{"daily":{"price":9.5,"period_seconds":86400}}"#),
                ("PUT /me/subscriptions/529af80b-2e78-44db-ac33-a3667890ecbf/plan/daily",200,"",subscription),
                ("DELETE /me/sessions/529af80b-2e78-44db-ac33-a3667890ecbf",204,"",""),
                ("DELETE /me/devices/529af80b-2e78-44db-ac33-a3667890ecbf",204,"",""),
                ("GET /me",200,"",me),
                ("DELETE /me/sessions",204,"",""),
                ("GET /me/traffic/history?days=7",404,"",""),
                ("GET /me/traffic/history?days=7",429,"",""),
                ("DELETE /me/devices/529af80b-2e78-44db-ac33-a3667890ecbf",204,"",""),
                ("GET /me",401,"",""),
                ("POST /auth/refresh",401,"",""),
                logout
            ]);
        }
        if telegram && !reset {
            let logout = steps.pop().unwrap();
            let reads = steps[steps.len() - 5..].to_vec();
            steps.push(("POST /me/password", 204, "", ""));
            steps.extend(reads);
            steps.push(logout);
        }
        for (i, (request, status, cookies, data)) in steps.into_iter().enumerate() {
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
                matches!(path, "/auth/refresh" | "/auth/revoke")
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
            if path == "/auth/phone" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"phone":"+12025550123"})
                );
            }
            if path == "/auth/phone/confirm" {
                let code = if i == 1 { "000000" } else { "001234" };
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"confirmation_id":"529af80b-2e78-44db-ac33-a3667890ecbf","code":code})
                );
            }
            assert!(headers.contains("user-agent: feint desktop/"));
            if path == "/auth/password/reset" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "confirmation_id":"529af80b-2e78-44db-ac33-a3667890ecbf",
                        "code":if i==1{"000000"}else{"001234"},
                        "new_password":"fixture-only"
                    })
                );
            }
            if method == "DELETE" || method == "PUT" {
                assert!(body.is_empty());
            }
            if method == "POST" && path == "/me/referrals" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"code":"BETA1234567890_-"})
                );
            }
            if path == "/me/password" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"username":"demo","password":"fixture-only"})
                );
            }
            if path == "/me/wallet/invoices" {
                assert!(headers.contains("access_token=renewed"));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"amount":125.5,"method":"AC"})
                );
            }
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
        checkout: Default::default(),
        client: Client::builder()
            .no_proxy()
            .cookie_store(true)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap(),
    };
    crate::profiles::load::run(async {
        if telegram {
            let id = session.request_code("+12025550123").await?;
            let credentials = |code: &str| {
                if reset {
                    Credentials::Reset {
                        confirmation_id: id.clone(),
                        code: code.into(),
                        new_password: "fixture-only".into(),
                    }
                } else {
                    Credentials::Telegram {
                        confirmation_id: id.clone(),
                        code: code.into(),
                    }
                }
            };
            assert_eq!(
                session.login(credentials("000000")).await,
                Err("login.invalid_code")
            );
            session.login(credentials("001234")).await?;
        } else {
            session
                .login(Credentials::Password {
                    user: "demo".into(),
                    password: "test-only".into(),
                })
                .await?;
        }
        let account = session
            .update(Change::Identity(json!({"nickname":"V"})))
            .await?;
        assert_eq!(account.me.nickname, "V");
        assert_eq!(account.traffic, Some(42));
        assert_eq!(account.balance.as_deref(), Some("25.50 ₽"));
        assert!(account.urls.unwrap().is_empty());
        if reset {
            check_details(&session).await?;
        }
        if telegram && !reset {
            session
                .update(Change::CreatePassword("demo".into(), "fixture-only".into()))
                .await?;
        }
        session.revoke().await;
        Ok(())
    })
    .unwrap();
    fixture.join().unwrap();
}

async fn check_details(session: &Session) -> Result<()> {
    let checkout = session.create_checkout(12550, "AC").await?;
    assert_eq!(session.check_checkout(&checkout).await?, "paid");
    let Data::Sessions(sessions) = session.details(Section::Sessions, 4).await? else {
        panic!()
    };
    let id = sessions[0].id.clone();
    let Data::Sessions(devices) = session.details(Section::Devices, 0).await? else {
        panic!()
    };
    assert_eq!(devices[0].device_id, "b");
    let Data::History(history, _) = session.details(Section::History(31), 0).await? else {
        panic!()
    };
    assert!(history[0].partial);
    assert_eq!(history[0].download_bytes, 22);
    let Data::Invites(inv) = session.details(Section::Invites, 0).await? else {
        panic!()
    };
    assert_eq!(inv.total, 1);
    let invite = Operation::Invite("BETA1234567890_-".into());
    assert_eq!(
        session.apply(&Operation::Invite("short".into())).await,
        Err("invite.invalid")
    );
    assert_eq!(session.apply(&invite).await, Err("invite.unknown"));
    assert!(!session.apply(&invite).await?);
    let Data::Plans(subs, plans) = session.details(Section::Plans, 0).await? else {
        panic!()
    };
    assert_eq!(subs[0].id, id);
    assert_eq!(plans["daily"].price, 9.5);
    assert!(
        session
            .apply(&Operation::Plan(id.clone(), "../test".into()))
            .await
            .is_err()
    );
    session
        .apply(&Operation::Plan(id.clone(), "daily".into()))
        .await?;
    assert!(!session.apply(&Operation::Revoke(id.clone(), false)).await?);
    assert!(!session.apply(&Operation::Device(id.clone())).await?);
    assert!(!session.apply(&Operation::Others).await?);
    for expected in ["account.unsupported", "api.rate_limited"] {
        assert_eq!(
            session.details(Section::History(7), 0).await.err(),
            Some(expected)
        );
    }
    assert!(session.apply(&Operation::Device(id)).await?);
    Ok(())
}
