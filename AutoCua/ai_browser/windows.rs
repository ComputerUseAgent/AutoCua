//! Windows's AI Browser (service.rs): a shortcut in the Start menu and one on the
//! desktop, to the app's Python without a console (pythonw.exe beside it) with
//! launch.py, and the icon beside launch.py (AI Browser.ico). Windows lets no
//! program pin to the taskbar: the person pins it from the Start menu (right
//! click, Pin to taskbar). The shortcuts are written by Windows's own shell
//! object (WScript.Shell, through PowerShell): no crate writes a .lnk. Compiled
//! on every system, so any build checks it; used on Windows only.
#![cfg_attr(not(windows), allow(dead_code))]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine;

use super::service::{Made, NAME};

/// Writes `AI Browser.lnk` in each folder: AIB_PROGRAMS (else the Start menu's
/// Programs) and AIB_DESKTOP (else the desktop, wherever Windows keeps it), each
/// to AIB_TARGET with AIB_ARGS, starting in AIB_DIR, with AIB_ICON's icon. Prints
/// each shortcut it wrote. The values come in the environment, so nothing in them
/// is read as script.
const SHORTCUTS: &str = r#"$ErrorActionPreference = 'Stop'
$shell = New-Object -ComObject WScript.Shell
$programs = if ($env:AIB_PROGRAMS) { $env:AIB_PROGRAMS } else { [Environment]::GetFolderPath('Programs') }
$desktop = if ($env:AIB_DESKTOP) { $env:AIB_DESKTOP } else { [Environment]::GetFolderPath('Desktop') }
foreach ($dir in @($programs, $desktop)) {
  if (-not $dir) { continue }
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  $path = Join-Path $dir ($env:AIB_NAME + '.lnk')
  $link = $shell.CreateShortcut($path)
  $link.TargetPath = $env:AIB_TARGET
  $link.Arguments = $env:AIB_ARGS
  $link.WorkingDirectory = $env:AIB_DIR
  $link.IconLocation = $env:AIB_ICON + ',0'
  $link.Description = 'Chrome with the AutoCua extension'
  $link.Save()
  Write-Output $path
}
"#;

/// A message box with AIB_TEXT under the title AIB_TITLE.
const MESSAGE: &str = r#"Add-Type -AssemblyName PresentationFramework
[System.Windows.MessageBox]::Show($env:AIB_TEXT, $env:AIB_TITLE, 'OK', 'Error') | Out-Null
"#;

/// Make (or make again) the shortcuts for `python` with `launch`, starting in `cwd`,
/// the icon written beside launch.py from `icon` (a 256 PNG). `home`: the shortcuts
/// go in its Start menu and Desktop folders in place of the person's (tests).
pub fn create(home: Option<&Path>, state: &Path, python: &str, launch: &Path, cwd: &str, icon: &[u8]) -> io::Result<Made> {
    let ico = state.join(format!("{NAME}.ico"));
    fs::write(&ico, ico_of(icon))?;
    // No console window: pythonw.exe, which every Windows Python has beside python.exe.
    let python = Path::new(python);
    let windowless = python.with_file_name("pythonw.exe");
    let target = if windowless.is_file() { windowless } else { python.to_path_buf() };
    let mut cmd = powershell(SHORTCUTS);
    cmd.env("AIB_NAME", NAME)
        .env("AIB_TARGET", &target)
        .env("AIB_ARGS", format!("\"{}\"", launch.display()))
        .env("AIB_DIR", cwd)
        .env("AIB_ICON", &ico);
    match home {
        Some(h) => {
            cmd.env("AIB_PROGRAMS", h.join(r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs"))
                .env("AIB_DESKTOP", h.join("Desktop"));
        }
        None => {
            cmd.env_remove("AIB_PROGRAMS").env_remove("AIB_DESKTOP");
        }
    }
    let out = cmd.stdin(Stdio::null()).output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "the shortcuts could not be made: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let made = String::from_utf8_lossy(&out.stdout);
    let path = made.lines().map(str::trim).find(|l| !l.is_empty()).map(PathBuf::from).unwrap_or(target);
    Ok(Made { path, pinned: false })
}

/// PowerShell running `script`, with no window and no profile.
fn powershell(script: &str) -> Command {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand"])
        .arg(base64::engine::general_purpose::STANDARD.encode(utf16));
    no_window(&mut cmd);
    cmd
}

/// CREATE_NO_WINDOW: no console flashes up for the program started.
#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn no_window(_cmd: &mut Command) {}

/// An .ico of one PNG (Windows reads PNG images in an icon): its size from the
/// PNG's header, where 256 is written as 0.
fn ico_of(png: &[u8]) -> Vec<u8> {
    let side = |at: usize| png.get(at..at + 4).map_or(256, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let byte = |v: u32| if v >= 256 { 0 } else { v as u8 };
    let mut out = Vec::with_capacity(22 + png.len());
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // an icon
    out.extend_from_slice(&1u16.to_le_bytes()); // one image
    out.push(byte(side(16))); // width
    out.push(byte(side(20))); // height
    out.push(0); // no palette
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // where the image starts
    out.extend_from_slice(png);
    out
}

/// Bring the open browser `chrome` forward (on the user data folder `profile`, else
/// the person's own): started again, it hands over to the one open, which opens a
/// window. Not waited for.
pub fn bring_forward(chrome: &Path, profile: Option<&Path>) {
    let mut cmd = Command::new(chrome);
    if let Some(dir) = profile {
        cmd.arg(format!("--user-data-dir={}", dir.display()));
    }
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// A message box with `title` and `text`.
pub fn show_error(title: &str, text: &str) {
    let _ = powershell(MESSAGE)
        .env("AIB_TITLE", title)
        .env("AIB_TEXT", text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
