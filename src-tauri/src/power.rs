//! Direct D-Bus power-management calls, replacing shell-outs to `systemd-inhibit`/
//! `systemctl`. Those binaries are absolute host paths invisible inside strict snap
//! confinement's mount namespace (silent exec denial, no fallback) — but the CLI tools
//! are themselves thin wrappers around D-Bus calls, and calling the same D-Bus methods
//! directly works identically confined or not. This mirrors what Chromium/Electron's
//! `powerSaveBlocker` does on Linux (org.gnome.SessionManager tried first, since that's
//! the desktop this app targets via the `gnome` snap extension) rather than something
//! bespoke to this app.
use zbus::blocking::Connection;

const SESSION_MANAGER_SUSPEND_SESSION: u32 = 4;
const SESSION_MANAGER_MARK_SESSION_IDLE: u32 = 8;

/// A held inhibitor lock. Drop (or explicit `release()`) tells the session manager it's
/// fine to sleep/idle again.
pub(crate) struct InhibitLock {
    connection: Connection,
    cookie: u32,
}

/// Blocks sleep and idle/screensaver via `org.gnome.SessionManager.Inhibit`. Returns
/// `None` on any failure (service unavailable outside GNOME, D-Bus denied, etc.) — same
/// graceful "no inhibitor available" degradation as today's `find_binary("systemd-inhibit")
/// .is_some()` check.
pub(crate) fn inhibit_sleep(reason: &str) -> Option<InhibitLock> {
    let connection = Connection::session().ok()?;
    let reply = connection
        .call_method(
            Some("org.gnome.SessionManager"),
            "/org/gnome/SessionManager",
            Some("org.gnome.SessionManager"),
            "Inhibit",
            &(
                "DownMan",
                0u32,
                reason,
                SESSION_MANAGER_SUSPEND_SESSION | SESSION_MANAGER_MARK_SESSION_IDLE,
            ),
        )
        .ok()?;
    let cookie: u32 = reply.body().deserialize().ok()?;
    Some(InhibitLock { connection, cookie })
}

impl InhibitLock {
    pub(crate) fn release(self) {
        let _ = self.connection.call_method(
            Some("org.gnome.SessionManager"),
            "/org/gnome/SessionManager",
            Some("org.gnome.SessionManager"),
            "Uninhibit",
            &(self.cookie,),
        );
    }
}

/// One-shot `org.freedesktop.login1.Manager` call — the same service `systemctl
/// poweroff`/`suspend` ultimately talk to.
fn login1_call(method: &str) -> Option<()> {
    let connection = Connection::system().ok()?;
    connection
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            method,
            &(false,), // interactive=false: don't prompt, just act
        )
        .ok()?;
    Some(())
}

pub(crate) fn power_off() {
    login1_call("PowerOff");
}

pub(crate) fn suspend() {
    login1_call("Suspend");
}
