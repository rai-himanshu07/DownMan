// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Native Wayland toplevels have no protocol for a client to request an absolute
    // screen position at all (confirmed via live logging: set_position() was silently
    // ignored, both immediately and 150ms after show()) — only the compositor decides
    // placement. Prefer XWayland, where gtk_window_move() actually works, so the
    // primary-monitor centering logic in lib.rs can take effect; falls back to native
    // Wayland if XWayland genuinely isn't available. Must be set before GTK/GDK init.
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() {
        unsafe { std::env::set_var("GDK_BACKEND", "x11,wayland") };
    }
    downman_lib::run()
}
