// SPDX-License-Identifier: GPL-3.0-or-later
//! What other programs get to see of this app's environment. An AppImage is started with library, theme and
//! module paths of its own, and a browser or file manager that is handed those breaks or looks wrong.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// All that a program gets that must know as little as possible. Nothing in here is set by an AppImage.
const PASSED_ON: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TMPDIR",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "HTTPS_PROXY",
    "NO_PROXY",
    // Windows.
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ALLUSERSPROFILE",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
];

/// Only what any program needs.
pub fn bare(c: &mut Command) {
    c.env_clear();
    for name in PASSED_ON {
        // A proxy's address can have a password in it.
        if let Some(v) = std::env::var_os(name)
            && !(name.to_ascii_lowercase().ends_with("_proxy") && v.to_string_lossy().contains('@'))
        {
            c.env(name, v);
        }
    }
}

/// Everything as the person had it before the app's AppImage added its own. For a program that is opened for them.
pub fn as_before(c: &mut Command) {
    let Some(folder) = std::env::var_os("APPDIR").map(PathBuf::from) else {
        return;
    };
    let exe = std::env::current_exe().unwrap_or_default();
    for (name, value) in undone(&folder, &exe, std::env::vars_os()) {
        match value {
            Some(v) => c.env(name, v),
            None => c.env_remove(name),
        };
    }
}

/// Set to a value of its own by an AppImage's start, whatever was there.
const ITS_OWN: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GTK_THEME",
    "PYTHONDONTWRITEBYTECODE",
];

/// What to change to undo an AppImage's start: the value from before, or nothing for a name to take away.
/// Its start puts its own folders in front of a list, so what is left of the list is what was there.
fn undone(
    folder: &Path,
    exe: &Path,
    all: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, Option<OsString>)> {
    let real = folder.canonicalize().unwrap_or_else(|_| folder.into());
    // Another program's AppImage, a terminal for example, that this app was started from.
    if folder.parent().is_none() || !(exe.starts_with(folder) || exe.starts_with(&real)) {
        return Vec::new();
    }
    let ours = |part: &OsStr| {
        let p = Path::new(part);
        p.starts_with(folder) || p.starts_with(&real)
    };
    all.filter_map(|(name, value)| {
        if ITS_OWN.iter().any(|n| name == *n) {
            return Some((name, None));
        }
        let mut parts: Vec<&OsStr> = split(&value);
        let last = parts.iter().rposition(|p| ours(p))?;
        // The start adds this one behind its own, for people who have no such list.
        if name == "XDG_DATA_DIRS" && parts.get(last + 1).is_some_and(|p| *p == "/usr/share") {
            parts.remove(last + 1);
        }
        parts.retain(|p| !ours(p));
        let left = parts.join(OsStr::new(":"));
        let nothing = parts.iter().all(|p| p.is_empty());
        Some((name, (!nothing).then_some(left)))
    })
    .collect()
}

#[cfg(unix)]
fn split(list: &OsStr) -> Vec<&OsStr> {
    use std::os::unix::ffi::OsStrExt;
    list.as_bytes()
        .split(|b| *b == b':')
        .map(OsStr::from_bytes)
        .collect()
}

/// There are no AppImages.
#[cfg(not(unix))]
fn split(list: &OsStr) -> Vec<&OsStr> {
    vec![list]
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const MOUNT: &str = "/tmp/.mount_WP.SitAbCdEf";

    fn after(exe: &str, set: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
        let all = set.iter().map(|(n, v)| (n.into(), v.into()));
        let text = |s: OsString| s.into_string().unwrap();
        undone(Path::new(MOUNT), Path::new(exe), all)
            .into_iter()
            .map(|(n, v)| (text(n), v.map(text)))
            .collect()
    }

    /// The values are those that the two start scripts of our AppImage make (linuxdeploy's GTK hook and AppRun).
    #[test]
    fn a_program_gets_what_the_person_had_before_the_appimage() {
        let m = |s: &str| s.replace('@', MOUNT);
        let before: &[(&str, Option<&str>, &str)] = &[
            (
                "PATH",
                Some("/home/ann/bin:/usr/bin::/bin"),
                "@/usr/bin/:@/usr/sbin/:@/usr/games/:@/bin/:@/sbin/:",
            ),
            (
                "LD_LIBRARY_PATH",
                None,
                "@/usr/lib/:@/usr/lib/x86_64-linux-gnu/:@/lib64/:",
            ),
            (
                "QT_PLUGIN_PATH",
                Some("/opt/qt/plugins"),
                "@/usr/lib/qt4/plugins/:@/usr/lib/qt5/plugins/:",
            ),
            (
                "XDG_DATA_DIRS",
                Some("/usr/local/share:/usr/share:/var/lib/flatpak/exports/share"),
                "@/usr/share/:@/usr/share:/usr/share:",
            ),
            (
                "GSETTINGS_SCHEMA_DIR",
                None,
                "@/usr/share/glib-2.0/schemas/:@//usr/share/glib-2.0/schemas",
            ),
            (
                "PERLLIB",
                Some("/home/ann/perl"),
                "@/usr/share/perl5/:@/usr/lib/perl5/:",
            ),
            ("PYTHONPATH", None, "@/usr/share/pyshared/:"),
            ("PYTHONHOME", None, "@/usr/"),
            ("PYTHONDONTWRITEBYTECODE", None, "1"),
            (
                "GST_PLUGIN_SYSTEM_PATH_1_0",
                None,
                "@/usr/lib/gstreamer-1.0:",
            ),
            ("GIO_MODULE_DIR", None, "@//usr/lib/gio/modules"),
            ("GI_TYPELIB_PATH", None, "@//usr/lib/girepository-1.0"),
            ("GTK_PATH", None, "@//usr/lib/gtk-3.0"),
            ("GTK_EXE_PREFIX", None, "@//usr"),
            ("GTK_DATA_PREFIX", None, "@"),
            (
                "GTK_IM_MODULE_FILE",
                None,
                "@//usr/lib/gtk-3.0/3.0.0/immodules.cache",
            ),
            ("GTK_THEME", None, "Adwaita:light"),
            ("APPDIR", None, "@"),
            (
                "APPIMAGE",
                None,
                "/home/ann/Applications/WP.Sites.HQ_0.7.2_amd64.AppImage",
            ),
            ("ARGV0", None, "./WP.Sites.HQ_0.7.2_amd64.AppImage"),
            ("OWD", None, "/home/ann"),
        ];
        let set: Vec<(&str, String)> = before
            .iter()
            .map(|(n, had, added)| (*n, m(added) + had.unwrap_or_default()))
            .collect();
        let set: Vec<(&str, &str)> = set.iter().map(|(n, v)| (*n, &**v)).collect();
        let want: Vec<_> = before
            .iter()
            .map(|(n, had, _)| (n.to_string(), had.map(String::from)))
            .collect();
        assert_eq!(after(&m("@/usr/bin/wp-sites-hq"), &set), want);
    }

    #[test]
    fn what_the_appimage_did_not_set_is_left_alone() {
        let own = [
            ("HOME", "/home/ann"),
            ("GTK_IM_MODULE", "fcitx"),
            ("GDK_BACKEND", "wayland"),
            // A name that only begins alike.
            ("PATH", "/tmp/.mount_WP.SitAbCdEf2/bin:/usr/bin"),
        ];
        let exe = format!("{MOUNT}/usr/bin/wp-sites-hq");
        assert_eq!(after(&exe, &own), []);
        // Started from another program's AppImage: that one's surroundings are the person's.
        let of_a_terminal = [("APPDIR", MOUNT), ("GTK_THEME", "Mine")];
        assert_eq!(after("/usr/bin/wp-sites-hq", &of_a_terminal), []);
    }
}
