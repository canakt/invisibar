//! All visible texts. English is the default, German is used when Windows runs in German.
use crate::sys::GetUserDefaultUILanguage;

pub struct Text {
    pub tagline: &'static str,
    pub transparent: &'static str,
    pub transparent_hint: &'static str,
    pub opacity: &'static str,
    pub clear: &'static str,
    pub line: &'static str,
    pub line_hint: &'static str,
    pub autostart: &'static str,
    pub autostart_hint: &'static str,
    pub active_one: &'static str,
    pub active_many: &'static str,
    pub off: &'static str,
    pub connecting: &'static str,
    pub failed: &'static str,
    pub not_running: &'static str,
    pub autostart_failed: &'static str,
    pub restart_explorer: &'static str,
    pub menu_settings: &'static str,
    pub menu_quit: &'static str,
}

const ENGLISH: Text = Text {
    tagline: "Your taskbar, out of sight.",
    transparent: "Transparent taskbar",
    transparent_hint: "On all monitors",
    opacity: "Background opacity",
    clear: "Clear",
    line: "Hide top line",
    line_hint: "The thin border above the taskbar",
    autostart: "Start with Windows",
    autostart_hint: "Right after you sign in",
    active_one: "Active on 1 taskbar",
    active_many: "Active on {} taskbars",
    off: "Switched off",
    connecting: "Connecting to the taskbar\u{2026}",
    failed: "Another taskbar tool may be in the way. Quit it, then restart Explorer.",
    not_running: "Invisibar is not running",
    autostart_failed: "Windows did not allow changing the autostart",
    restart_explorer: "Restart Explorer",
    menu_settings: "Settings",
    menu_quit: "Quit",
};

const GERMAN: Text = Text {
    tagline: "Deine Taskleiste, fast unsichtbar.",
    transparent: "Transparente Taskleiste",
    transparent_hint: "Auf allen Monitoren",
    opacity: "Deckkraft des Hintergrunds",
    clear: "Klar",
    line: "Obere Linie ausblenden",
    line_hint: "Der dünne Rand über der Taskleiste",
    autostart: "Mit Windows starten",
    autostart_hint: "Direkt nach der Anmeldung",
    active_one: "Aktiv auf 1 Taskleiste",
    active_many: "Aktiv auf {} Taskleisten",
    off: "Ausgeschaltet",
    connecting: "Verbinde mit der Taskleiste\u{2026}",
    failed: "Ein anderes Taskleisten-Tool ist wohl im Weg. Beende es und starte den Explorer neu.",
    not_running: "Invisibar läuft nicht",
    autostart_failed: "Windows hat die Änderung am Autostart abgelehnt",
    restart_explorer: "Explorer neu starten",
    menu_settings: "Einstellungen",
    menu_quit: "Beenden",
};

pub fn text() -> &'static Text {
    const PRIMARY_LANGUAGE: u16 = 0x3FF;
    const LANG_GERMAN: u16 = 0x07;
    if unsafe { GetUserDefaultUILanguage() } & PRIMARY_LANGUAGE == LANG_GERMAN { &GERMAN } else { &ENGLISH }
}
