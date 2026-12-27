//! A system browser can open a URL, but YooMoney takes a POST. Serve the
//! validated form once on a random loopback path. No account cookies, files
//! or payment fields in the browser command line.
use super::{Checkout, PAYMENT_URL, rubles};
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};
use uuid::Uuid;

fn page(c: &Checkout) -> String {
    // receiver is ASCII digits, the remaining values are typed or allowlisted.
    format!(
        r#"<!doctype html><meta charset="utf-8"><title>Feint · YooMoney</title>
<form method="post" action="{PAYMENT_URL}">
<input type="hidden" name="receiver" value="{}">
<input type="hidden" name="quickpay-form" value="button">
<input type="hidden" name="sum" value="{}">
<input type="hidden" name="label" value="{}">
<input type="hidden" name="paymentType" value="{}">
<noscript><button>YooMoney →</button></noscript></form>
<script>document.forms[0].submit()</script>"#,
        c.receiver,
        rubles(c.cents),
        c.id,
        c.method
    )
}
fn send(mut client: TcpStream, path: &str, html: &str) -> io::Result<bool> {
    client.set_read_timeout(Some(Duration::from_secs(2)))?;
    client.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut buffer = [0; 8192];
    let mut n = 0;
    while n < buffer.len() {
        let count = client.read(&mut buffer[n..])?;
        if count == 0 {
            return Ok(false);
        }
        n += count;
        if buffer[..n].windows(4).any(|s| s == b"\r\n\r\n") {
            break;
        }
    }
    if !buffer[..n].starts_with(format!("GET /{path} HTTP/1.1\r\n").as_bytes()) {
        client.write_all(
            b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        )?;
        return Ok(false);
    }
    write!(
        client,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; form-action https://yoomoney.ru; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{html}",
        html.len()
    )?;
    Ok(true)
}
pub(super) fn open(c: &Checkout) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let path = Uuid::new_v4().simple().to_string();
    let address = format!("http://{}/{path}", listener.local_addr()?);
    let html = page(c);
    std::thread::Builder::new()
        .name("feint-checkout".into())
        .spawn(move || {
            let until = Instant::now() + Duration::from_secs(45);
            while Instant::now() < until {
                match listener.accept() {
                    Ok((client, _)) => {
                        if send(client, &path, &html).unwrap_or(false) {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(40))
                    }
                    Err(_) => break,
                }
            }
        })?;
    if !crate::desktop::launch_browser(&address) {
        return Err(io::Error::other("browser unavailable"));
    }
    Ok(())
}

#[test]
fn one_time_page_posts_only_payment_fields() {
    let c = Checkout {
        id: Uuid::new_v4(),
        receiver: "1234567".into(),
        method: "AC",
        cents: 1050,
    };
    let html = page(&c);
    assert!(html.contains(&format!("method=\"post\" action=\"{PAYMENT_URL}\"")));
    assert!(html.contains("value=\"10.50\""));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for expected in [false, true] {
            let (client, _) = listener.accept().unwrap();
            assert_eq!(send(client, "fixture", &html).unwrap(), expected);
        }
    });
    for path in ["wrong", "fixture"] {
        let mut client = TcpStream::connect(addr).unwrap();
        write!(client, "GET /{path} HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
        let mut data = String::new();
        client.read_to_string(&mut data).unwrap();
        assert_eq!(data.contains("1234567"), path == "fixture");
        assert!(!data.contains("access_token"));
    }
    server.join().unwrap();
}
