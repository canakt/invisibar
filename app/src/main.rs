#![windows_subsystem = "windows"]

use invisibar::{autostart, cli, inject, sys::*, ui, watcher};
use shared::*;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let code = match cli::parse(arguments.iter().map(String::as_str)) {
        cli::Command::Open if watcher::window().is_some() => ui::run(),
        cli::Command::Open => {
            watcher::open_settings();
            watcher::run()
        }
        cli::Command::Background => watcher::run(),
        cli::Command::Settings => ui::run(),
        cli::Command::Quit => watcher::quit_everything(),
        cli::Command::Status => status(),
        cli::Command::Autostart(on) => match autostart::set(on) {
            Ok(()) => 0,
            Err(error) => {
                print(&error.to_string());
                1
            }
        },
        cli::Command::Help => {
            print(cli::HELP);
            2
        }
    };
    std::process::exit(code);
}

/// A windowed program has no console of its own, so use the caller's unless the output is redirected.
fn print(line: &str) {
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    println!("{line}");
}

fn status() -> i32 {
    let yes_no = |b| if b { "yes" } else { "no" };
    print(&format!("version:   {}", env!("CARGO_PKG_VERSION")));
    print(&format!("running:   {}", yes_no(watcher::window().is_some())));
    print(&format!("autostart: {}", yes_no(autostart::is_on())));
    let Some(taskbar) = inject::taskbar() else {
        print("taskbar:   not found");
        return 1;
    };
    let Some(reply) = state(taskbar) else {
        print("taskbar:   not connected");
        return 1;
    };
    print(&format!("taskbar:   {:?}, enabled: {}, taskbars: {}", reply.phase, yes_no(reply.enabled), reply.taskbars));
    let error = ask(taskbar, ERROR, 0, 5000).unwrap_or(0) as u32;
    if error != 0 {
        print(&format!("error:     0x{error:08X}"));
    }
    let since = ask(taskbar, SINCE, 0, 5000).unwrap_or(0) as u64;
    if let Some(delay) = inject::process_start(taskbar).and_then(|start| since.checked_sub(start)) {
        print(&format!("applied:   {} ms after Explorer started", delay / 10_000));
    }
    (reply.phase == Phase::Failed) as i32
}
