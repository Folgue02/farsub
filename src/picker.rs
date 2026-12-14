//! Whether the system can show a file chooser.
//!
//! On Linux and the BSDs, rfd asks the desktop portal (xdg-desktop-portal) for one and
//! falls back to `zenity`. With neither, its dialogs return nothing, exactly as if they
//! had been cancelled: File › Open File… would just do nothing. FarSub checks first and
//! asks for a typed path instead.

/// True if a file chooser can be shown (always, on macOS and Windows).
// Tests answer file requests themselves (`App::test_pick`, `App::test_no_picker`).
#[cfg_attr(test, allow(dead_code))]
pub fn available() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        portal_file_chooser() || crate::lsp::which("zenity").is_some()
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        true
    }
}

/// The portal on the session bus offers a file chooser. (It exports the interface only
/// when one of its backends, such as xdg-desktop-portal-gtk or -kde, implements it.)
#[cfg(all(unix, not(target_os = "macos")))]
#[cfg_attr(test, allow(dead_code))]
fn portal_file_chooser() -> bool {
    use zbus::blocking::{Connection, fdo::PropertiesProxy};
    use zbus::names::InterfaceName;
    let Ok(conn) = Connection::session() else {
        return false;
    };
    let proxy = PropertiesProxy::builder(&conn)
        .destination("org.freedesktop.portal.Desktop")
        .and_then(|b| b.path("/org/freedesktop/portal/desktop"))
        .and_then(|b| b.build());
    let Ok(proxy) = proxy else {
        return false;
    };
    let iface = InterfaceName::from_static_str_unchecked("org.freedesktop.portal.FileChooser");
    proxy.get(iface, "version").is_ok()
}
