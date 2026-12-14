//! Which downloads the page's Open may launch (downloads.rs): a document, a picture, a sheet, an archive opens in its
//! app; a program, a script, an installer or a shortcut to one never does, since a page could start the download and
//! press Open itself. Those get Show in Finder only, where the person opens them by hand and the system asks first
//! (Gatekeeper on macOS, SmartScreen on Windows). Pure and with no app around it, for the tests.

use std::path::Path;

/// Extensions that run code, install something or point at a program when opened, on any of the three systems (the
/// file may have come from a page meant for another one, and a Mac opens a `.jar` as well as Windows does).
const RUNS_CODE: &[&str] = &[
    // macOS: apps, installers, scripts Terminal or Script Editor runs, Automator, shortcuts to a file or a page.
    "app",
    "command",
    "tool",
    "pkg",
    "mpkg",
    "terminal",
    "scpt",
    "scptd",
    "applescript",
    "workflow",
    "action",
    "shortcut",
    "fileloc",
    "webloc",
    "inetloc",
    "dmg",
    "kext",
    "prefpane",
    "saver",
    "osax",
    "plugin",
    "bundle",
    "mobileconfig",
    // Unix shells and interpreters.
    "sh",
    "bash",
    "zsh",
    "csh",
    "tcsh",
    "ksh",
    "fish",
    "py",
    "pyw",
    "pyc",
    "pl",
    "rb",
    "php",
    "lua",
    "js",
    "mjs",
    "cjs",
    // Windows: programs, installers, scripts, shortcuts, control panel and help files that run code.
    "exe",
    "com",
    "scr",
    "pif",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vbe",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "msi",
    "msp",
    "mst",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appref-ms",
    "application",
    "lnk",
    "url",
    "cpl",
    "msc",
    "inf",
    "reg",
    "chm",
    "gadget",
    "scf",
    "library-ms",
    "settingcontent-ms",
    "diagcab",
    "xll",
    // Linux: launchers, self-running images and packages.
    "desktop",
    "appimage",
    "run",
    "bin",
    "deb",
    "rpm",
    "snap",
    "flatpak",
    "flatpakref",
    "flatpakrepo",
    // Java, everywhere.
    "jar",
    "jnlp",
];

/// The file's name says it runs code when opened (its last extension, any case; Windows drops trailing dots and
/// spaces from a name, so `setup.exe.` is `setup.exe` there).
pub fn runs_code(name: &str) -> bool {
    let Some((_, ext)) = name.trim_end_matches(['.', ' ']).rsplit_once('.') else {
        return false;
    };
    RUNS_CODE.contains(&ext.to_ascii_lowercase().as_str())
}

/// Open may launch this file: its name doesn't say it runs code and, on macOS and Linux, it isn't marked executable
/// (a script with no extension runs from Finder or the file manager too).
pub fn opens(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    if runs_code(&name.to_string_lossy()) {
        return false;
    }
    !executable(path)
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    // A file we can't read the mode of isn't opened either.
    std::fs::metadata(path).map_or(true, |m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_open_and_programs_scripts_installers_never_do() {
        for name in ["report.pdf", "photo.JPG", "sheet.xlsx", "notes.txt", "data.csv", "archive.zip", "song.mp3"] {
            assert!(!runs_code(name), "{name}");
        }
        for name in [
            "setup.exe",
            "Setup.EXE",
            "run.command",
            "install.pkg",
            "x.terminal",
            "go.sh",
            "a.bat",
            "a.cmd",
            "a.ps1",
            "a.lnk",
            "a.msi",
            "a.desktop",
            "a.AppImage",
            "a.jar",
            "a.scpt",
            "a.fileloc",
            "a.url",
            "a.vbs",
            "a.hta",
            "a.dmg",
            "invoice.pdf.exe",
            "trailing.exe.",
            "spaced.exe ",
        ] {
            assert!(runs_code(name), "{name}");
        }
        assert!(!runs_code("README"));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_marked_executable_never_opens_whatever_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("agentes-download-kinds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("notes.txt");
        let marked = dir.join("notes-run.txt");
        std::fs::write(&plain, "hi").unwrap();
        std::fs::write(&marked, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&marked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(opens(&plain));
        assert!(!opens(&marked));
        assert!(!opens(&dir.join("gone.txt")));
        assert!(!opens(&dir.join("setup.exe")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
