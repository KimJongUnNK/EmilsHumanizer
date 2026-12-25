//! Umschreiben bei zugeklapptem Laptop: den Rechner wach halten und das Fenster danach neu zeichnen.

use std::time::Duration;

/// Hält Windows wach, solange dieser Wert lebt: kein automatischer Standby, während die App arbeitet. Der Bildschirm
/// darf trotzdem ausgehen. Ob das Zuklappen den Laptop schlafen legt, bestimmt weiter die Einstellung in Windows.
pub struct Wach;

#[cfg(windows)]
fn setze(zustand: u32) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    // SAFETY: nimmt nur Schalter entgegen und gilt nur für diesen Thread.
    unsafe {
        SetThreadExecutionState(zustand);
    }
}

#[cfg(not(windows))]
fn setze(_: u32) {}

const CONTINUOUS: u32 = 0x8000_0000;
const SYSTEM_REQUIRED: u32 = 1;

impl Wach {
    pub fn halten() -> Self {
        setze(CONTINUOUS | SYSTEM_REQUIRED);
        Wach
    }
}

impl Drop for Wach {
    fn drop(&mut self) {
        setze(CONTINUOUS);
    }
}

/// Zeichnet das Fenster jede Sekunde neu. Ist der Laptop zugeklappt, kommt kein Bild an, und das Fenster bliebe nach
/// dem Aufklappen weiß oder schwarz, bis man es anklickt.
pub fn frisch_halten(ctx: &eframe::egui::Context) {
    if cfg!(windows) {
        let ctx = ctx.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            ctx.request_repaint();
        });
    }
}
