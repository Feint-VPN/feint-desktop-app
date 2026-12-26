#![cfg_attr(windows, windows_subsystem = "windows")]
mod account;
mod app;
mod connection;
mod desktop;
mod i18n;
mod locations;
mod network;
mod profiles;
mod routing;
mod settings;
mod ui;
mod updater;
use zgx_desktop::{Application, WindowOptions};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--tunnel-worker")) {
        return connection::linux::worker().map_err(Into::into);
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--tunnel-worker")) {
        let id = std::env::args().nth(2).ok_or("missing session")?;
        return connection::mac::worker(&id).map_err(Into::into);
    }
    #[cfg(unix)]
    let _owner = desktop::unix::acquire()?;
    #[cfg(windows)]
    let Some(_owner) = desktop::instance::acquire()? else {
        return Ok(());
    };
    let recovery = desktop::proxy::recover();
    // On Windows the retained DXGI buffers in zgx 0.4.1 can expose a
    // partially painted window during a shader animation. Present the
    // complete frame through wgpu instead, unless explicitly overridden.
    #[cfg(windows)]
    if std::env::var_os("ZGX_DXGI_PRESENT").is_none() {
        // SAFETY: process-local setting at startup, before any worker starts.
        unsafe { std::env::set_var("ZGX_DXGI_PRESENT", "0") };
    }
    // Keep the pull-down attached to the button inside our compact window.
    if std::env::var_os("ZGX_POPUP_WINDOWS").is_none() {
        // SAFETY: same single-threaded startup as the presentation setting.
        unsafe { std::env::set_var("ZGX_POPUP_WINDOWS", "0") };
    }
    Application::new()
        .font(zgx_desktop::FontData::new(
            &include_bytes!("../assets/Comfortaa.ttf")[..],
        )?)
        .font(zgx_desktop::FontData::new(
            &include_bytes!("../assets/AllertaStencil-Regular.ttf")[..],
        )?)
        .font(zgx_desktop::FontData::new(
            &include_bytes!("../assets/Bitcount.ttf")[..],
        )?)
        .window(WindowOptions {
            title: "Feint VPN".into(),
            width: 360.,
            fullscreen: false,
            height: 560.,
            min_size: Some((348., 544.)),
            max_size: Some((440., 680.)),
            titlebar: zgx_desktop::Titlebar::Hidden,
            ..Default::default()
        })
        .run(move |cx| {
            use zgx::theme::{Theme, ThemeKind, tok};
            let themes = cx.ui.theme();
            themes.register(
                Theme::new("Feint", ThemeKind::Light)
                    .with(tok::BACKDROP, zgx::style::rgba(0))
                    .with(tok::FOCUS_RING, zgx::style::rgba(0)),
            );
            themes.set("Feint").expect("registered Feint theme");
            #[cfg(windows)]
            app::window::compact(cx);
            let desk = app::Desk::new(cx);
            if let Err(e) = recovery {
                desk.note.set(e.into());
            }
            desktop::tray::bind(cx, &desk);
            app::Desk::schedule(&desk);
            updater::schedule(&desk);
            if desk.incoming.borrow().is_some() {
                desk.open(app::Sheet::Import);
            }
            cx.render(ui::root(desk, cx.window.clone(), cx.viewport.clone()));
        })
}
