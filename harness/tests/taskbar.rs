//! Exercises hook, XAML connection and protocol on a fake taskbar, without touching Explorer.
//! Run `cargo build --workspace` first so that the DLL exists.
use invisibar::inject::inject;
use shared::{win::*, *};
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering::SeqCst},
    thread::sleep,
    time::{Duration, Instant},
};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <maxversiontested Id="10.0.18362.0"/><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
</assembly>"#;

const FILL: usize = 0;
const LINE: usize = 1;
const UNRELATED: usize = 2;
const FLYOUT: usize = 3;
const SECOND: usize = 4;

const CLEAR: Look = Look { enabled: true, opacity: 0, hide_line: true };
const OFF: Look = Look { enabled: false, opacity: 0, hide_line: true };

struct Host {
    process: Child,
    window: Hwnd,
}

impl Host {
    fn start() -> Self {
        let original = Path::new(env!("CARGO_BIN_EXE_fake_taskbar"));
        // Every test gets its own copy, because the manifest has to be there before the first start.
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let folder = original.parent().unwrap().join("hosts");
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join(format!("host-{}-{}.exe", std::process::id(), NUMBER.fetch_add(1, SeqCst)));
        std::fs::write(exe.with_extension("exe.manifest"), MANIFEST).unwrap();
        std::fs::copy(original, &exe).unwrap();
        let mut process = Command::new(exe).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(process.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let window = line.trim().parse::<usize>().expect("the fake taskbar did not start") as Hwnd;
        Self { process, window }
    }

    fn ask(&self, w: usize) -> isize {
        let mut answer = 0;
        unsafe { SendMessageTimeoutW(self.window, RegisterWindowMessageW(w!("Invisibar.Test")), w, 0, SMTO_NORMAL, 5000, &mut answer) };
        answer as isize
    }

    /// Opacity in percent.
    fn opacity(&self, w: usize) -> isize {
        self.ask(w) - 1000
    }

    fn wait_for(&self, w: usize, expected: isize) {
        let begin = Instant::now();
        while self.opacity(w) != expected {
            let error = ask(self.window, ERROR, 0, 1000).unwrap_or(0);
            assert!(begin.elapsed() < Duration::from_secs(15), "surface {w}: {} instead of {expected}, {:?}, 0x{error:08X}", self.opacity(w), state(self.window));
            sleep(Duration::from_millis(20));
        }
    }

    fn inject(&self, look: Look) {
        inject(self.window, &dll(), look).unwrap();
        let begin = Instant::now();
        while state(self.window).unwrap().phase != Phase::Ready {
            assert!(begin.elapsed() < Duration::from_secs(15), "{:?}", state(self.window));
            sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn dll() -> PathBuf {
    let dll = Path::new(env!("CARGO_BIN_EXE_fake_taskbar")).with_file_name("invisibar_hook.dll");
    assert!(dll.exists(), "run `cargo build --workspace` first");
    dll
}

#[test]
fn without_the_dll_everything_is_visible() {
    let host = Host::start();
    assert_eq!(state(host.window), None);
    assert_eq!([FILL, LINE, UNRELATED, FLYOUT].map(|w| host.opacity(w)), [100, 50, 100, 100]);
}

#[test]
fn taskbar_becomes_clear_and_other_surfaces_stay() {
    let host = Host::start();
    host.inject(CLEAR);
    assert_eq!([FILL, LINE, UNRELATED, FLYOUT].map(|w| host.opacity(w)), [0, 0, 100, 100]);
    assert_eq!(state(host.window), Some(Reply { phase: Phase::Ready, taskbars: 1, enabled: true }));
    assert!(ask(host.window, SINCE, 0, 1000).unwrap() > 0);
}

#[test]
fn opacity_and_line_are_adjustable() {
    let host = Host::start();
    host.inject(Look { enabled: true, opacity: 40, hide_line: false });
    assert_eq!([FILL, LINE].map(|w| host.opacity(w)), [40, 50]);
    apply(host.window, Look { enabled: true, opacity: 75, hide_line: true }).unwrap();
    assert_eq!([FILL, LINE].map(|w| host.opacity(w)), [75, 0]);
}

#[test]
fn switching_off_restores_and_on_works_again() {
    let host = Host::start();
    host.inject(CLEAR);
    assert!(!apply(host.window, OFF).unwrap().enabled);
    assert_eq!([FILL, LINE].map(|w| host.opacity(w)), [100, 50]);
    assert!(apply(host.window, CLEAR).unwrap().enabled);
    assert_eq!([FILL, LINE].map(|w| host.opacity(w)), [0, 0]);
}

#[test]
fn second_taskbar_follows_the_current_look() {
    let host = Host::start();
    host.inject(CLEAR);
    assert_eq!(host.ask(10), 1);
    host.wait_for(SECOND, 0);
    assert_eq!(state(host.window).unwrap().taskbars, 2);
}

#[test]
fn new_taskbars_stay_normal_while_off() {
    let host = Host::start();
    host.inject(CLEAR);
    apply(host.window, OFF).unwrap();
    assert_eq!(host.ask(10), 1);
    sleep(Duration::from_millis(500));
    assert_eq!(host.opacity(SECOND), 100);
    apply(host.window, CLEAR).unwrap();
    assert_eq!(host.opacity(SECOND), 0);
}

#[test]
fn removed_taskbar_is_forgotten() {
    let host = Host::start();
    host.inject(CLEAR);
    assert_eq!(host.ask(10), 1);
    host.wait_for(SECOND, 0);
    assert_eq!(host.ask(11), 1);
    let begin = Instant::now();
    while state(host.window).unwrap().taskbars != 1 {
        assert!(begin.elapsed() < Duration::from_secs(5), "{:?}", state(host.window));
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn injecting_twice_is_harmless() {
    let host = Host::start();
    host.inject(CLEAR);
    host.inject(CLEAR);
    for _ in 0..5 {
        apply(host.window, CLEAR).unwrap();
    }
    assert_eq!(state(host.window), Some(Reply { phase: Phase::Ready, taskbars: 1, enabled: true }));
    apply(host.window, OFF).unwrap();
    assert_eq!([FILL, LINE].map(|w| host.opacity(w)), [100, 50]);
}
