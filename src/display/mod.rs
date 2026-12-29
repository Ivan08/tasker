mod desktop;
mod shared;
mod wayland;
mod x11;

use crate::runtime::Runtime;
use crate::ui::App;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn run(app: App, backend: &str, portable: bool) -> Result<()> {
    let rt = Runtime::new(app)?;
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("WAYLAND_SOCKET").is_some();
    match backend {
        "wayland" => wayland::run(rt, wayland_client::Connection::connect_to_env()?, portable),
        "x11" => x11::run(rt, portable),
        "auto" if rt.app.is_mini() && std::env::var_os("DISPLAY").is_some() => {
            x11::run(rt, portable)
        }
        "auto" => {
            if wayland && let Ok(connection) = wayland_client::Connection::connect_to_env() {
                return wayland::run(rt, connection, portable);
            }
            if std::env::var_os("DISPLAY").is_some() {
                return x11::run(rt, portable);
            }
            Err("Нет графической сессии Wayland или X11. Для текстовой сводки используйте --snapshot".into())
        }
        _ => Err("Укажите --backend auto, wayland или x11".into()),
    }
}
