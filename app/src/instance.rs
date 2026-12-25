//! Nur ein Fenster gleichzeitig: Ein zweiter Start holt das offene Fenster nach vorne und beendet sich.

/// Startet sich die App nach einem Update neu, läuft die alte Version noch einen Moment. Mit dieser Angabe wartet die
/// neue, bis die alte weg ist, statt sich selbst zu beenden.
pub const AFTER_UPDATE: &str = "--nach-update";

/// `true`, wenn dieser Start die Oberfläche zeigen darf.
#[cfg(windows)]
pub fn claim(after_update: bool) -> bool {
    use std::time::Duration;
    // Nach einem Update bis zu 15 Sekunden, sonst gar nicht warten.
    let tries = if after_update { 75 } else { 1 };
    for i in 0..tries {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
        if win::lock() {
            return true;
        }
    }
    // Das offene Fenster kann gerade erst entstehen.
    for _ in 0..25 {
        if win::show_existing() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

#[cfg(not(windows))]
pub fn claim(_: bool) -> bool {
    true
}

/// Entfernt die Markierung "aus dem Internet" von der eigenen Datei. Wer die App einmal bewusst gestartet hat, wird
/// sonst von Windows je nach Einstellung bei jedem Start neu gefragt. Die Prüfung vor dem ersten Start bleibt.
pub fn forget_download_mark(exe: &std::path::Path) {
    if cfg!(windows) {
        let mut stream = exe.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        let _ = std::fs::remove_file(stream);
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr::null;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn IsIconic(window: *mut c_void) -> i32;
        fn ShowWindow(window: *mut c_void, command: i32) -> i32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Belegt die Sperre. Sie gilt für dieses Windows-Konto und endet mit dem Programm, auch bei einem Absturz.
    pub fn lock() -> bool {
        let name = wide("Local\\EmilsHumanizer.Fenster");
        // SAFETY: nullterminierter Name; das Handle bleibt absichtlich bis zum Programmende offen.
        unsafe {
            let handle = CreateMutexW(null(), 0, name.as_ptr());
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            if !handle.is_null() && taken {
                CloseHandle(handle);
            }
            // Klappt die Sperre aus einem anderen Grund nicht, lieber starten als gar nicht erscheinen.
            !taken
        }
    }

    /// Holt das offene Humanizer-Fenster nach vorne.
    pub fn show_existing() -> bool {
        // "Window Class" heißen die Fenster der Oberflächen-Bibliothek winit. So trifft es keinen Explorer-Ordner, der
        // zufällig "Humanizer" heißt.
        let (class, title) = (wide("Window Class"), wide("Humanizer"));
        // SAFETY: nullterminierte Texte; das Fenster-Handle wird nur bei Erfolg benutzt.
        unsafe {
            let window = FindWindowW(class.as_ptr(), title.as_ptr());
            if window.is_null() {
                return false;
            }
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
            true
        }
    }
}
