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
fn mac_bridge_restricts_guarded_sessions() {
    let s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        kill_switch: true,
        mode: Mode::Vpn,
        rules: Rules::parse(false, "example.org", "test.exe").unwrap(),
        ..Default::default()
    };
    let mut user = config(&s, false).unwrap().sing;
    let bridge = super::super::mac_bridge::Bridge::prepare(
        &mut user,
        &s,
        Some("192.0.2.1:443".parse().unwrap()),
    )
    .unwrap();
    let helper = bridge.config().unwrap();
    assert_eq!(helper["inbounds"][0]["dns_address"][0], "172.29.155.2");
    assert_eq!(helper["route"]["rules"][1]["outbound"], "bridge");
    assert!(
        helper["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v.get("process_name").is_none())
    );
    assert!(
        user["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["outbound"] != "direct")
    );
    let mut malformed = serde_json::to_value(&bridge).unwrap();
    malformed["selected"] = json!(80);
    let invalid: super::super::mac_bridge::Bridge = serde_json::from_value(malformed).unwrap();
    assert!(invalid.config().is_err());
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
    let mut auto = s.clone();
    auto.selection = crate::settings::Selection::Servers;
    auto.profile.routes.push(auto.profile.routes[1].clone());
    let grouped = config(&auto.session(), false).unwrap();
    check("sing-box", &["check", "-c", "stdin"], &grouped.sing);
    let x = grouped.xray.unwrap();
    assert_eq!(x["inbounds"].as_array().unwrap().len(), 2);
    check("xray", &["run", "-test", "-config", "stdin:"], &x);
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
            if !proxy {
                let mut user = c.sing.clone();
                let bridge =
                    super::super::mac_bridge::Bridge::prepare(&mut user, &s, None).unwrap();
                check("sing-box", &["check", "-c", "stdin"], &user);
                let helper = bridge.config().unwrap();
                assert!(!helper.to_string().contains("tskey-auth"));
                assert!(
                    user["inbounds"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|i| i["type"] != "tun")
                );
                check("sing-box", &["check", "-c", "stdin"], &helper);
            }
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
    udp_echo(port);
    drop(session);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}
fn udp_echo(port: u16) {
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
}

#[test]
#[ignore = "runs the bundled sing-box against loopback sockets only"]
fn zapret_udp_associate() {
    for mixed in [false, true] {
        let backend = TcpListener::bind("127.0.0.1:0").unwrap();
        backend.set_nonblocking(true).unwrap();
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let port = free_port().unwrap();
        let tcp = mixed.then(|| backend.local_addr().unwrap().port());
        let config = super::super::zapret_relay::config(port, tcp);
        let job = Job::new().unwrap();
        let mut relay = job
            .launch("sing-box", &["run", "-c", "stdin"], &config)
            .unwrap();
        let start = Instant::now();
        let mut client = loop {
            assert!(relay.alive() && start.elapsed() < Duration::from_secs(5));
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                break stream;
            }
            thread::sleep(Duration::from_millis(40));
        };
        udp_echo(port);
        assert!(backend.accept().is_err(), "UDP must not be sent to tpws");
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client.write_all(&[5, 1, 0]).unwrap();
        let mut auth = [0; 2];
        client.read_exact(&mut auth).unwrap();
        assert_eq!(auth, [5, 0]);
        let mut request = vec![5, 1, 0, 1, 127, 0, 0, 1];
        request.extend(target.local_addr().unwrap().port().to_be_bytes());
        client.write_all(&request).unwrap();
        let _ = client.write_all(b"tcp");
        if mixed {
            let start = Instant::now();
            let mut upstream = loop {
                if let Ok((sock, _)) = backend.accept() {
                    break sock;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(3),
                    "missing TCP backend handshake"
                );
                thread::sleep(Duration::from_millis(20));
            };
            upstream.set_nonblocking(false).unwrap();
            upstream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut hello = [0; 3];
            upstream.read_exact(&mut hello).unwrap();
            assert_eq!(hello, [5, 1, 0]);
            upstream.write_all(&[5, 0]).unwrap();
            let mut dest = [0; 10];
            upstream.read_exact(&mut dest).unwrap();
            assert_eq!(dest.as_slice(), request);
            upstream
                .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])
                .unwrap();
            upstream.write_all(b"ok").unwrap();
            let mut response = [0; 12];
            client.read_exact(&mut response).unwrap();
            assert_eq!(&response[..2], &[5, 0]);
            assert_eq!(&response[10..], b"ok");
        } else {
            let mut buf = [0; 32];
            let _ = client.read(&mut buf);
            thread::sleep(Duration::from_millis(100));
        }
        assert!(
            target.accept().is_err(),
            "TCP must never bypass the backend"
        );
        drop(client);
        drop(relay);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }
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

#[test]
#[ignore = "isolated sing-box and loopback DNS fixtures"]
fn dns_fallback() {
    use std::net::UdpSocket;
    let bind = || {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        socket
    };
    let primary = bind();
    let secondary = bind();
    let mut client = bind();
    let port = free_port().unwrap();
    let mut policy = dns();
    for upstream in &policy["servers"].as_array().unwrap()[1..] {
        assert_eq!(upstream["detour"], "vpn");
        assert_eq!(upstream["type"], "https");
    }
    policy["servers"] = json!([
        {"type":"udp","tag":"secure","server":"127.0.0.1","server_port":primary.local_addr().unwrap().port()},
        {"type":"udp","tag":"backup","server":"127.0.0.1","server_port":secondary.local_addr().unwrap().port()}
    ]);
    policy["rules"][0]["timeout"] = json!("300ms");
    let cfg = json!({
        "dns":policy,
        "inbounds":[{"type":"direct","listen":"127.0.0.1","listen_port":port,"network":"udp"}],
        "route":{"default_domain_resolver":"secure","rules":[{"network":"udp","action":"hijack-dns"}]}
    });
    let job = Job::new().unwrap();
    let mut child = job
        .launch("sing-box", &["run", "-c", "stdin"], &cfg)
        .unwrap();
    let reply = |socket: &UdpSocket, rcode: u8| {
        let mut buf = [0; 512];
        let (n, peer) = socket.recv_from(&mut buf).unwrap();
        buf[2] = 0x81;
        buf[3] = 0x80 | rcode;
        socket.send_to(&buf[..n], peer).unwrap();
    };
    let mut query =
        *b"\x00\x01\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x01a\x04test\x00\x00\x01\x00\x01";
    let mut buf = [0; 512];
    // Wait for the loopback socket without needing any external host.
    primary
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    for n in 0..50 {
        assert!(child.alive());
        client.send_to(&query, ("127.0.0.1", port)).unwrap();
        if primary.peek_from(&mut buf).is_ok() {
            break;
        }
        client = bind(); // Discard any queued ICMP port-unreachable from early startup.
        assert!(n < 49, "DNS listener did not start");
    }
    primary
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    for (i, code) in [Some(3), Some(2), None, Some(0)].into_iter().enumerate() {
        if i != 0 {
            query[13] = b'a' + i as u8;
            client.send_to(&query, ("127.0.0.1", port)).unwrap();
        }
        if let Some(rcode) = code {
            reply(&primary, rcode)
        } else {
            primary.recv_from(&mut buf).unwrap();
        }
        if matches!(code, None | Some(2)) {
            reply(&secondary, 0);
        }
        client.recv_from(&mut buf).unwrap();
        assert_eq!(buf[3] & 15, if code == Some(3) { 3 } else { 0 });
        assert_eq!(buf[13], query[13]);
    }
    secondary.set_nonblocking(true).unwrap();
    assert!(secondary.recv_from(&mut buf).is_err());
}

#[test]
fn automatic_keeps_manual_choice_and_restricts_guard() {
    use crate::settings::Selection;
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        others: vec![Profile::parse("hy2://fixture@example.org:443#Other").unwrap()],
        selection: Selection::Servers,
        ..Default::default()
    };
    s.profile.selected = 2;
    s.profile.routes[3].favorite = true;
    let auto = s.session();
    assert_eq!(auto.profile.routes[0].protocol, "Trojan");
    assert_eq!(auto.profile.routes[1].protocol, "VMess");
    let group = config(&auto, false).unwrap();
    assert_eq!(group.sing["outbounds"][0]["type"], "urltest");
    assert_eq!(
        group.sing["outbounds"][0]["outbounds"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(group.sing["route"]["final"], "vpn");
    s.selection = Selection::Profiles;
    s.others[0].alias = "Backup".into();
    let across = s.session();
    assert_eq!(across.profile.routes.len(), 2);
    assert_eq!(across.profile.routes[1].name(), "Backup · Other");
    assert_eq!(s.others[0].current().unwrap().name(), "Other");
    s.kill_switch = true;
    let guarded = s.session();
    assert_eq!(guarded.selection(), Selection::Manual);
    assert_eq!(guarded.profile.routes.len(), 1);
    assert_eq!(guarded.profile.routes[0].protocol, "Trojan");
    assert!(protected(&guarded, false));
    assert_ne!(
        config(&guarded, false).unwrap().sing["outbounds"][0]["type"],
        "urltest"
    );
    assert_eq!(s.profile.selected, 2);
    s.kill_switch = false;
    s.selection = Selection::Servers;
    s.profile.routes.resize(2048, s.profile.routes[0].clone());
    assert_eq!(s.session().profile.routes.len(), 8);
}

#[test]
#[ignore = "local sing-box with a loopback URLTest target"]
fn auto_skips_unreachable_peer() {
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    target.set_nonblocking(true).unwrap();
    let mut s = Settings {
        profile: Profile::parse(&fixture()).unwrap(),
        mode: Mode::Proxy,
        selection: crate::settings::Selection::Servers,
        ..Default::default()
    };
    s.desktop.system_proxy = false;
    s.desktop.address.set_port(free_port().unwrap());
    s.profile.routes.truncate(2);
    let dead = free_port().unwrap();
    s.profile.routes[0].outbound =
        json!({"type":"socks","server":"127.0.0.1","server_port":dead,"version":"5"});
    s.profile.routes[1].protocol = "fixture".into();
    s.profile.routes[1].outbound = json!({"type":"direct"});
    let mut cfg = config(&s.session(), false).unwrap();
    cfg.sing["outbounds"][0]["url"] =
        json!(format!("http://{}/ping", target.local_addr().unwrap()));
    let job = Job::new().unwrap();
    let mut core = job
        .launch("sing-box", &["run", "-c", "stdin"], &cfg.sing)
        .unwrap();
    let http = Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(300))
        .build()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(
            core.alive() && Instant::now() < deadline,
            "no healthy selection"
        );
        if let Ok((mut stream, _)) = target.accept() {
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut buf = [0; 512];
            let n = stream.read(&mut buf).unwrap();
            assert!(buf[..n].starts_with(b"HEAD /ping "));
            thread::sleep(Duration::from_millis(10));
            stream
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .unwrap();
        }
        let response = http
            .get(format!("http://127.0.0.1:{}/proxies/vpn", cfg.api))
            .bearer_auth(&cfg.secret)
            .send();
        if let Ok(data) = response.and_then(|r| r.json::<Value>())
            && data["now"] == "peer-1"
        {
            break;
        }
        thread::sleep(Duration::from_millis(60));
    }
}
