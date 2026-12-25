use super::*;
use crate::{profiles::feed::Profile, routing::Rules};
use base64::{Engine, engine::general_purpose::STANDARD};

fn fixture() -> String {
    let vm=STANDARD.encode(r#"{"net":"ws","tls":"tls","id":"7d64a1a1-8069-4431-8c8d-e8d0dec75115","port":"443","add":"example.org","ps":"London","path":"/vmess"}"#);
    let ss = STANDARD.encode(format!(
        "2022-blake3-aes-128-gcm:{}:{}",
        STANDARD.encode([1; 16]),
        STANDARD.encode([2; 16])
    ));
    format!(
        "hysteria2://pass%2Bword@example.org:2083?insecure=0#RU%20%E2%86%92%20GE\nvless://7d64a1a1-8069-4431-8c8d-e8d0dec75115@example.org:443?security=reality&flow=xtls-rprx-vision&sni=example.org&fp=chrome&pbk=9EqwX1dlLoZqLkPfPqHkzYyXgziUglGoHTA7pFk-5AU&sid=0123&spx=%2F#Netherlands\ntrojan://p%40ss@example.org:443?type=tcp&security=tls#FR\nvmess://{vm}\nss://{ss}@example.org:8080#DE"
    )
}
#[test]
fn subscriptions() {
    let p = Profile::parse(&STANDARD.encode(fixture())).unwrap();
    assert_eq!(p.routes.len(), 5);
    assert_eq!(p.routes[0].title, "RU → GE");
    assert_eq!(p.routes[0].outbound["password"], "pass+word");
    assert_eq!(p.routes[2].outbound["password"], "p@ss");
    assert!(Profile::parse("hy2://x@example.org:123?insecure=1").is_err());
    assert!(Profile::parse("not a profile").is_err());
    assert!(Profile::parse(&"ss://xxx\n".repeat(2200)).is_err());
}
#[test]
fn kill_switch_is_only_for_full_vpn_sessions() {
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        kill_switch: true,
        bypass_lan: true,
        tail_key: "test".into(),
        rules: Rules::parse(true, "example.com", "editor.exe").unwrap(),
        ..Default::default()
    };
    let full = config(&s.session(), false).unwrap();
    assert_eq!(full.sing["route"]["final"], "vpn");
    assert!(full.sing["endpoints"].as_array().unwrap().is_empty());
    assert!(
        full.sing["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["outbound"] != "direct")
    );
    assert!(!protected(&s, true));
    s.mode = Mode::Proxy;
    assert!(!s.session().kill_switch);
    s.mode = Mode::Zapret;
    s.zapret.http = false;
    assert!(!s.session().kill_switch && !s.session().zapret.http);
    assert!(s.bypass_lan && s.rules.only && !s.tail_key.is_empty());
}
#[test]
fn split() {
    let s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        rules: Rules::parse(true, "example.com, example.net", "app.exe").unwrap(),
        ..Default::default()
    };
    let c = config(&s, false).unwrap();
    assert_eq!(c.sing["route"]["final"], "direct");
    let rules = c.sing["route"]["rules"].as_array().unwrap();
    assert!(rules.iter().any(|r| r["process_name"][0] == "app.exe"));
    assert_eq!(rules[0]["inbound"][0], "ip-check");
    assert_eq!(rules[0]["outbound"], "vpn");
    let listener = c.sing["inbounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["tag"] == "ip-check")
        .unwrap();
    let speed = c.sing["inbounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["tag"] == "speed-check")
        .unwrap();
    assert_eq!(speed["listen"], "127.0.0.1");
    assert_eq!(speed["listen_port"], c.speed_port.unwrap());
    assert_eq!(speed["override_address"], crate::network::speed::HOST);
    assert_eq!(rules[1]["inbound"][0], "speed-check");
    assert_eq!(rules[1]["outbound"], "vpn");
    assert_eq!(listener["listen"], "127.0.0.1");
    assert_eq!(listener["override_address"], super::super::ip::HOST);
    assert_eq!(listener["override_port"], 443);
    assert_eq!(listener["listen_port"], c.ip_port.unwrap());
    assert!(config(&s, true).unwrap().ip_port.is_none());
    assert!(Rules::parse(true, "", "").is_err());
    assert!(Rules::parse(false, "https://wrong", "").is_err());
    assert_eq!(config(&s, true).unwrap().sing["route"]["final"], "vpn");
}
#[test]
#[ignore = "requires scripts/cores.ps1"]
fn configurations() {
    fn check(name: &str, args: &[&str], data: &Value) {
        let mut p = Command::new(core(name))
            .args(args)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin
            .take()
            .unwrap()
            .write_all(data.to_string().as_bytes())
            .unwrap();
        assert!(p.wait().unwrap().success());
    }
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        bypass_lan: true,
        tail_key: "tskey-auth-fixture".into(),
        rules: Rules::parse(false, "example.com", "firefox.exe").unwrap(),
        ..Default::default()
    };
    let mut browser = s.clone();
    browser.tail_key.clear();
    browser.browser_tail = true;
    let plan = config(&browser.session(), false).unwrap();
    assert_eq!(plan.sing["endpoints"][0]["type"], "tailscale");
    assert_eq!(plan.sing["endpoints"][0]["auth_key"], "");
    check("sing-box", &["check", "-c", "stdin"], &plan.sing);
    for i in 0..5 {
        s.profile.selected = i;
        for proxy in [false, true] {
            s.mode = if proxy { Mode::Proxy } else { Mode::Vpn };
            let c = config(&s, false).unwrap();
            check("sing-box", &["check", "-c", "stdin"], &c.sing);
            if let Some(x) = c.xray {
                check("xray", &["run", "-test", "-config", "stdin:"], &x)
            }
        }
    }
}
#[test]
#[ignore = "isolated local sing-box, no system routes"]
fn loopback() {
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        mode: Mode::Proxy,
        ..Default::default()
    };
    let route = &mut s.profile.routes[0];
    route.protocol = "VLESS".into();
    route.host = "127.0.0.1".into();
    route.outbound = json!({"protocol":"freedom","tag":"vpn","settings":{}});
    let session = Session::start(&s, true).unwrap();
    let port = session.port;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let worker = thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        while !buf.ends_with(b"\r\n\r\n") && buf.len() < 2048 {
            let mut b = [0];
            client.read_exact(&mut b).unwrap();
            buf.push(b[0]);
        }
        assert_eq!(&buf[..4], b"GET ");
        client
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nFeint")
            .unwrap();
    });
    let text = Client::builder()
        .timeout(Duration::from_secs(3))
        .proxy(reqwest::Proxy::all(format!("socks5://127.0.0.1:{port}")).unwrap())
        .build()
        .unwrap()
        .get(format!("http://{addr}/"))
        .send()
        .unwrap()
        .text()
        .unwrap();
    assert_eq!(text, "Feint");
    worker.join().unwrap();
    assert!(session.totals().is_some());
    // SOCKS5 UDP ASSOCIATE through the same two engines to a local UDP echo.
    use std::net::UdpSocket;
    let bind = || {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s
    };
    let (source, echo) = (bind(), bind());
    let mut ctrl = TcpStream::connect(("127.0.0.1", port)).unwrap();
    ctrl.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    ctrl.write_all(&[5, 1, 0]).unwrap();
    let mut response = [0; 10];
    ctrl.read_exact(&mut response[..2]).unwrap();
    assert_eq!(&response[..2], &[5, 0]);
    ctrl.write_all(&[5, 3, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
    ctrl.read_exact(&mut response).unwrap();
    assert_eq!(&response[..4], &[5, 0, 0, 1]);
    let relay = u16::from_be_bytes([response[8], response[9]]);
    let mut msg = vec![0, 0, 0, 1, 127, 0, 0, 1];
    msg.extend(echo.local_addr().unwrap().port().to_be_bytes());
    msg.extend(b"feint-udp");
    source.send_to(&msg, ("127.0.0.1", relay)).unwrap();
    let mut buf = [0; 128];
    let (len, peer) = echo.recv_from(&mut buf).unwrap();
    assert_eq!(&buf[..len], b"feint-udp");
    echo.send_to(&buf[..len], peer).unwrap();
    let len = source.recv(&mut buf).unwrap();
    assert_eq!(&buf[10..len], b"feint-udp");
    drop(ctrl);
    drop(session);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}
#[test]
#[ignore = "local startup only, no TUN and no upstream requests"]
fn boot_all_protocols() {
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        mode: Mode::Proxy,
        ..Default::default()
    };
    for (i, r) in s.profile.routes.iter_mut().enumerate() {
        r.host = "127.0.0.1".into();
        if i != 1 {
            r.outbound["server"] = json!("127.0.0.1");
        }
    }
    for i in 0..5 {
        s.profile.selected = i;
        let mut session = Session::start(&s, true).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(session.alive());
        assert!(session.totals().is_some());
    }
}

#[test]
fn headers() {
    use crate::profiles::feed::Usage;
    let u = Usage::parse("upload=140; download=260; total=0; expire=125");
    assert_eq!((u.transferred, u.expires), (Some(400), Some(125)));
    let u = Usage::parse("total=0; expire=0");
    assert_eq!((u.transferred, u.expires), (None, None));
}

#[test]
fn proxy_address_reaches_session_and_listener() {
    let mut cfg = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        mode: Mode::Proxy,
        ..Default::default()
    };
    cfg.desktop.address = "127.0.0.2:18888".parse().unwrap();
    let plan = config(&cfg.session(), false).unwrap();
    assert_eq!(plan.sing["inbounds"][0]["listen"], "127.0.0.2");
    assert_eq!(plan.sing["inbounds"][0]["listen_port"], 18888);
    cfg.desktop.address = "0.0.0.0:1080".parse().unwrap();
    assert!(config(&cfg, false).is_err());
    let probe = config(&cfg, true).unwrap();
    assert_eq!(probe.sing["inbounds"][0]["listen"], "127.0.0.1");
}
