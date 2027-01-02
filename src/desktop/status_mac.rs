use super::Event;
use muda::{ContextMenu, Menu, MenuEvent, MenuItem};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSImage, NSMenu, NSStatusBar};
use objc2_foundation::NSString;
use std::sync::mpsc::SyncSender;
pub(super) fn start(a: &crate::app::App, tx: SyncSender<Event>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let menu = Menu::new();
    let open = MenuItem::new(crate::i18n::t("tray.open"), true, None);
    let quit = MenuItem::new(crate::i18n::t("tray.quit"), true, None);
    if menu.append_items(&[&open, &quit]).is_err() {
        return;
    }
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(-1.);
    let Some(button) = status.button(mtm) else {
        return;
    };
    if let Some(icon) = NSImage::imageNamed(&NSString::from_str("FeintStatusTemplate")) {
        icon.setTemplate(true);
        button.setImage(Some(&icon));
        button.setToolTip(Some(&NSString::from_str("Feint")));
    } else {
        button.setTitle(&NSString::from_str("Feint"));
    }
    // SAFETY: muda owns this NSMenu for the lifetime of the task on the AppKit thread.
    let native = unsafe { menu.ns_menu().cast::<NSMenu>().as_ref() };
    if native.is_none() {
        return;
    }
    status.setMenu(native);
    let _ = tx.try_send(Event::Available(true));
    a.tasks.spawn(async move {
        loop {
            zgx::timer::sleep(std::time::Duration::from_millis(150)).await;
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == open.id() {
                    let _ = tx.try_send(Event::Show);
                }
                if event.id == quit.id() {
                    let _ = tx.try_send(Event::Quit);
                }
            }
            let _ = (&menu, &status);
        }
    });
}
