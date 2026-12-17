<p align="center"><img src="assets/logo.svg" width="96" alt=""></p>
<h1 align="center">Invisibar</h1>
<p align="center">A tiny, fast way to make the Windows 11 taskbar transparent.</p>
<p align="center"><img src="docs/settings.png" width="420" alt="The settings window with switches for the transparent taskbar, its opacity, the top line and autostart"></p>

## What it does

- Makes the taskbar background clear on all monitors, or as see-through as you like
- Hides the thin line above the taskbar
- Starts right after you sign in, without the delay Windows gives normal startup apps
- Lives in the tray: click for settings, right-click to switch it off or quit
- Puts the original taskbar back when you quit

It has no updater, no telemetry and no network access. The settings are in English and German.

## Install

Download `Invisibar-x.y.z-setup.exe` from [Releases](../../releases) and run it. It installs for your user account only and needs no admin rights.

The files are not code-signed, so Windows SmartScreen may warn you. If you would rather not trust a stranger's build, [build it yourself](#build).

**Requirements:** Windows 11 (64-bit, Intel or AMD).

## Good to know

- **One taskbar tool at a time.** TranslucentTB, Windhawk taskbar mods and similar tools change the same parts of the taskbar, so they get in each other's way. Quit them first, then restart Explorer.
- **Windows updates can break it.** The names inside the taskbar are not documented, and Microsoft can change them at any time. In that case the taskbar simply looks normal. If Explorer ever crashes repeatedly, Invisibar switches itself off.
- **Games with anti-cheat.** Invisibar loads a small DLL into Explorer, never into games. How anti-cheat software judges that has not been tested. Quitting Invisibar restores the taskbar, but the DLL stays loaded until Explorer restarts.

## How it works

Most of the work happens once:

1. `invisibar.exe` finds the taskbar and loads `invisibar_hook.dll` into Explorer with a short-lived window hook.
2. The DLL asks Windows for the taskbar's XAML elements through [XAML Diagnostics](https://learn.microsoft.com/windows/win32/api/xamlom/), finds the background and its border, and sets their opacity.
3. After that nothing runs. There is no polling and no redrawing. The app sleeps until you click the tray icon or Explorer restarts.

The settings window is a separate process, so its memory is freed as soon as you close it. Autostart uses a Task Scheduler sign-in trigger, because Windows deliberately delays programs in the regular startup list.

The code talks to Win32 and COM directly and uses no third-party crates.

| Folder | Content |
| --- | --- |
| `app` | Tray icon, settings window, command line |
| `hook` | The DLL that runs inside Explorer |
| `shared` | Win32 declarations and the messages between the two |
| `harness` | A fake taskbar and the integration tests, so nothing has to be tried out on Explorer first |

## Command line

```
invisibar                     start and open the settings
invisibar --background        start without a window
invisibar --quit              restore the taskbar and quit
invisibar --status            show diagnostics
invisibar --autostart on|off  start with Windows
```

## Build

You need [Rust](https://rustup.rs) with the GNU toolchain, and [Inno Setup 6.6+](https://jrsoftware.org/isdl.php) for the installer.

```powershell
rustup default stable-x86_64-pc-windows-gnu
.\build.ps1
```

The script builds everything, runs the tests and puts the installer into `dist\`. To only build and test:

```powershell
cargo build --workspace
cargo test --workspace -- --test-threads=1
```

## Credits

[TranslucentTB](https://github.com/TranslucentTB/TranslucentTB) showed that the Windows 11 taskbar can be reached through XAML Diagnostics. Invisibar is written from scratch and shares no code with it. If you want blur, acrylic, colors or different looks per window state, use TranslucentTB.

## License

[MIT](LICENSE)
