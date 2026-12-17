#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Start and show the settings. If it is already running, only show the settings.
    Open,
    Background,
    Settings,
    Quit,
    Status,
    Autostart(bool),
    Help,
}

pub const HELP: &str = "Invisibar makes the Windows 11 taskbar transparent.

  invisibar                     start and open the settings
  invisibar --background        start without a window
  invisibar --quit              restore the taskbar and quit
  invisibar --status            show diagnostics
  invisibar --autostart on|off  start with Windows";

pub fn parse<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Command {
    let arguments: Vec<&str> = arguments.into_iter().collect();
    match arguments[..] {
        [] => Command::Open,
        ["--background"] => Command::Background,
        ["--settings"] => Command::Settings,
        ["--quit"] => Command::Quit,
        ["--status"] => Command::Status,
        ["--autostart", "on"] => Command::Autostart(true),
        ["--autostart", "off"] => Command::Autostart(false),
        _ => Command::Help,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, Command::*};

    #[test]
    fn commands() {
        assert_eq!(parse([]), Open);
        assert_eq!(parse(["--background"]), Background);
        assert_eq!(parse(["--settings"]), Settings);
        assert_eq!(parse(["--quit"]), Quit);
        assert_eq!(parse(["--status"]), Status);
        assert_eq!(parse(["--autostart", "on"]), Autostart(true));
        assert_eq!(parse(["--autostart", "off"]), Autostart(false));
        for wrong in [&["--autostart"][..], &["--autostart", "x"], &["--quit", "x"], &["quit"], &["--help"], &[""]] {
            assert_eq!(parse(wrong.iter().copied()), Help, "{wrong:?}");
        }
    }
}
