//! StatusNotifierItem without a second GUI event loop.
use dbus::{blocking::Connection, channel::MatchingReceiver, message::MatchRule};
use std::{sync::mpsc::SyncSender, time::Duration};
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "/StatusNotifierItem";
pub(super) fn start(tx: SyncSender<super::Event>) {
    let _ = std::thread::Builder::new()
        .name("feint-tray".into())
        .spawn(move || {
            if serve(&tx).is_err() {
                let _ = tx.send(super::Event::Available(false));
            }
        });
}
fn serve(tx: &SyncSender<super::Event>) -> Result<(), Box<dyn std::error::Error>> {
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
    use dbus_crossroads::{Crossroads, IfaceBuilder};
    let conn = Connection::new_session()?;
    let mut cr = Crossroads::new();
    let token = cr.register(
        "org.kde.StatusNotifierItem",
        |b: &mut IfaceBuilder<SyncSender<super::Event>>| {
            for (key, value) in [
                ("Category", "ApplicationStatus"),
                ("Id", "cloud.feint.desktop"),
                ("Title", "Feint"),
                ("Status", "Active"),
            ] {
                b.property::<String, _>(key)
                    .get(move |_, _| Ok(value.to_owned()));
            }
            b.property::<dbus::Path<'static>, _>("Menu")
                .get(|_, _| Ok("/Menu".into()));
            b.property::<bool, _>("ItemIsMenu").get(|_, _| Ok(false));
            b.property::<Vec<(i32, i32, Vec<u8>)>, _>("IconPixmap")
                .get(|_, _| {
                    let rgba = image::load_from_memory(include_bytes!("../../assets/100x100.png"))
                        .expect("icon")
                        .thumbnail(32, 32)
                        .into_rgba8();
                    let bytes = rgba
                        .pixels()
                        .flat_map(|p| [p[3], p[0], p[1], p[2]])
                        .collect();
                    Ok(vec![(rgba.width() as i32, rgba.height() as i32, bytes)])
                });
            for method in ["Activate", "SecondaryActivate", "ContextMenu"] {
                b.method(method, ("x", "y"), (), |_, sender, (_, _): (i32, i32)| {
                    let _ = sender.try_send(super::Event::Show);
                    Ok(())
                });
            }
        },
    );
    cr.insert(ITEM, &[token], tx.clone());
    let menu = cr.register("com.canonical.dbusmenu", menu);
    cr.insert("/Menu", &[menu], tx.clone());
    conn.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |msg, conn| {
            let _ = cr.handle_message(msg, conn);
            true
        }),
    );
    let proxy = conn.with_proxy(WATCHER, "/StatusNotifierWatcher", Duration::from_secs(2));
    let mut seen = false;
    loop {
        let hosted = proxy
            .get::<bool>(WATCHER, "IsStatusNotifierHostRegistered")
            .unwrap_or(false);
        let registered = hosted
            && proxy
                .get::<Vec<String>>(WATCHER, "RegisteredStatusNotifierItems")
                .is_ok_and(|items| {
                    items
                        .iter()
                        .any(|name| name == &format!("{}{ITEM}", conn.unique_name()))
                });
        let available = hosted
            && (registered
                || proxy
                    .method_call::<(), _, _, _>(WATCHER, "RegisterStatusNotifierItem", (ITEM,))
                    .is_ok());
        if available != seen {
            tx.send(super::Event::Available(available))?;
            seen = available;
        }
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            conn.process(Duration::from_millis(500))?;
        }
    }
}

use dbus::arg::{PropMap, RefArg, Variant};
type Value = Variant<Box<dyn RefArg>>;
type Item = (i32, PropMap, Vec<Value>);
fn item(id: i32, depth: i32) -> Item {
    let mut props = PropMap::new();
    let mut children = Vec::new();
    if id == 0 {
        props.insert(
            "children-display".into(),
            Variant(Box::new("submenu".to_owned())),
        );
        if depth != 0 {
            for id in [1, 2] {
                children.push(Variant(Box::new(item(id, 0)) as Box<dyn RefArg>));
            }
        }
    } else {
        let label = crate::i18n::t(if id == 1 { "tray.open" } else { "tray.quit" }).to_string();
        props.insert("label".into(), Variant(Box::new(label)));
        for key in ["enabled", "visible"] {
            props.insert(key.into(), Variant(Box::new(true)));
        }
    }
    (id, props, children)
}
fn menu(b: &mut dbus_crossroads::IfaceBuilder<SyncSender<super::Event>>) {
    b.property::<u32, _>("Version").get(|_, _| Ok(3));
    b.property::<String, _>("Status")
        .get(|_, _| Ok("normal".into()));
    b.property::<String, _>("TextDirection")
        .get(|_, _| Ok("ltr".into()));
    b.method(
        "GetLayout",
        ("parentId", "recursionDepth", "propertyNames"),
        ("revision", "layout"),
        |_, _, (id, depth, _): (i32, i32, Vec<String>)| Ok((1u32, item(id, depth))),
    );
    b.method(
        "AboutToShow",
        ("id",),
        ("needUpdate",),
        |_, _, (_,): (i32,)| Ok((false,)),
    );
    b.method(
        "GetGroupProperties",
        ("ids", "propertyNames"),
        ("properties",),
        |_, _, (mut ids, _): (Vec<i32>, Vec<String>)| {
            if ids.is_empty() {
                ids = vec![0, 1, 2];
            }
            Ok((ids
                .into_iter()
                .filter(|id| (0..=2).contains(id))
                .map(|id| (id, item(id, 0).1))
                .collect::<Vec<_>>(),))
        },
    );
    b.method(
        "Event",
        ("id", "eventId", "data", "timestamp"),
        (),
        |_, tx, (id, event, _, _): (i32, String, Value, u32)| {
            if event == "clicked" {
                match id {
                    1 => {
                        let _ = tx.try_send(super::Event::Show);
                    }
                    2 => {
                        let _ = tx.try_send(super::Event::Quit);
                    }
                    _ => (),
                }
            }
            Ok(())
        },
    );
}
