// SPDX-License-Identifier: GPL-3.0-or-later
//! Which Linux desktop this is and the commands that set its wallpaper (AC-WP-3, PLAN.md §5).
//! Pure: the environment and the "is this program installed" check come in as arguments, so every
//! desktop is a unit test (AC-WP-5). The commands are data (a program and its arguments, never a
//! shell line); `linux.rs` runs them.
use std::path::{Path, PathBuf};

/// A desktop Lucidra knows how to set a wallpaper on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    /// GNOME and its relatives (Ubuntu, Unity, Budgie, Pantheon): gsettings, `org.gnome.desktop.background`.
    Gnome,
    /// Cinnamon: gsettings, `org.cinnamon.desktop.background`.
    Cinnamon,
    /// MATE: gsettings, `org.mate.background`.
    Mate,
    /// KDE Plasma: `plasma-apply-wallpaperimage`, else a script over D-Bus.
    Kde,
    /// XFCE: xfconf.
    Xfce,
    /// Sway: `swaymsg output * bg`.
    Sway,
    /// Hyprland: `swww`, else hyprpaper through `hyprctl`.
    Hyprland,
}

/// A program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    /// The desktop may lack what this sets (GNOME before 42 has no dark picture): a failure of
    /// it is not a failure of the wallpaper.
    pub optional: bool,
}

impl Cmd {
    fn new(program: &str, args: &[&str]) -> Cmd {
        Cmd {
            program: program.into(),
            args: args.iter().map(|a| (*a).into()).collect(),
            optional: false,
        }
    }
}

/// `path` as one word for sway's command parser, which `swaymsg` feeds the joined arguments: in
/// double quotes, with `\` and `"` escaped (inside them `;` and `,` are text, not separators).
pub fn sway_quote(path: &str) -> String {
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The desktop `var` (the environment) and `has` (a program is on the PATH) describe; `None`:
/// not one Lucidra knows, or its tool is not installed ("Your desktop isn't supported yet").
pub fn detect(var: &dyn Fn(&str) -> Option<String>, has: &dyn Fn(&str) -> bool) -> Option<Adapter> {
    let current = var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    let is = |name: &str| current.split(':').any(|d| d == name);
    let any = |names: &[&str]| names.iter().any(|n| is(n));
    // (the session's own variables name a compositor that sets no XDG_CURRENT_DESKTOP)
    let hypr = is("HYPRLAND") || var("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    let sway = is("SWAY") || var("SWAYSOCK").is_some();
    let adapter = match () {
        _ if hypr => Adapter::Hyprland,
        _ if sway => Adapter::Sway,
        _ if is("X-CINNAMON") || is("CINNAMON") => Adapter::Cinnamon,
        _ if is("MATE") => Adapter::Mate,
        _ if is("KDE") => Adapter::Kde,
        _ if is("XFCE") => Adapter::Xfce,
        _ if any(&["GNOME", "UBUNTU", "UNITY", "BUDGIE", "PANTHEON"]) => Adapter::Gnome,
        _ => return None,
    };
    let tool = match adapter {
        Adapter::Gnome | Adapter::Cinnamon | Adapter::Mate => has("gsettings"),
        Adapter::Kde => has("plasma-apply-wallpaperimage") || qdbus(has).is_some(),
        Adapter::Xfce => has("xfconf-query"),
        Adapter::Sway => has("swaymsg"),
        Adapter::Hyprland => has("swww") || has("hyprctl"),
    };
    tool.then_some(adapter)
}

/// The D-Bus tool Plasma's script goes through (Qt 6's name first).
fn qdbus(has: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    ["qdbus6", "qdbus", "qdbus-qt5"]
        .into_iter()
        .find(|p| has(p))
}

/// The gsettings desktops' schema, the keys that hold the picture, and whether a key's value is
/// a `file://` URI (else a plain path).
fn gsettings(a: Adapter) -> Option<(&'static str, &'static [&'static str], bool)> {
    match a {
        Adapter::Gnome => Some((
            "org.gnome.desktop.background",
            &["picture-uri", "picture-uri-dark"],
            true,
        )),
        Adapter::Cinnamon => Some(("org.cinnamon.desktop.background", &["picture-uri"], true)),
        Adapter::Mate => Some(("org.mate.background", &["picture-filename"], false)),
        _ => None,
    }
}

/// This desktop's tool cannot be handed `path` safely. `swaymsg` joins its arguments and sway runs
/// the line through wordexp, which expands `$` and backticks even inside double quotes and
/// reads `'` as a quote of its own.
// ponytail: refused, not escaped: Lucidra's data folder is under the user's home, so only a home
// with one of these characters in its name hits this; add an escaping layer (or a symlink under
// /tmp) if a Sway user reports it.
pub fn refused_path(a: Adapter, path: &Path) -> bool {
    a == Adapter::Sway && path.to_string_lossy().contains(['\'', '$', '`'])
}

/// The commands that show `path` filling every screen, in order.
pub fn set_cmds(a: Adapter, path: &Path, has: &dyn Fn(&str) -> bool) -> Vec<Cmd> {
    let p = path.to_string_lossy();
    if let Some((schema, keys, uri)) = gsettings(a) {
        // (a GVariant string: quoted, with the quote itself never in it)
        let value = match uri {
            true => format!("'{}'", file_uri(path)),
            false => format!("'{}'", p.replace('\'', "\\'")),
        };
        let mut cmds: Vec<Cmd> = keys
            .iter()
            .map(|k| Cmd {
                // (GNOME before 42 has no `picture-uri-dark`)
                optional: k.ends_with("-dark"),
                ..Cmd::new("gsettings", &["set", schema, k, &value])
            })
            .collect();
        cmds.push(Cmd::new(
            "gsettings",
            &["set", schema, "picture-options", "'zoom'"],
        ));
        return cmds;
    }
    match a {
        Adapter::Kde if has("plasma-apply-wallpaperimage") => {
            vec![Cmd::new("plasma-apply-wallpaperimage", &[&p])]
        }
        Adapter::Kde => {
            let script = format!(
                "for (const d of desktops()) {{ d.wallpaperPlugin = 'org.kde.image'; \
                 d.currentConfigGroup = ['Wallpaper', 'org.kde.image', 'General']; \
                 d.writeConfig('Image', '{}'); }}",
                file_uri(path)
            );
            let tool = qdbus(has).unwrap_or("qdbus");
            vec![Cmd::new(
                tool,
                &[
                    "org.kde.plasmashell",
                    "/PlasmaShell",
                    "org.kde.PlasmaShell.evaluateScript",
                    &script,
                ],
            )]
        }
        Adapter::Sway => vec![Cmd::new(
            "swaymsg",
            &["output", "*", "bg", &sway_quote(&p), "fill"],
        )],
        Adapter::Hyprland if has("swww") => vec![Cmd::new("swww", &["img", &p])],
        Adapter::Hyprland => vec![
            Cmd::new("hyprctl", &["hyprpaper", "preload", &p]),
            Cmd::new("hyprctl", &["hyprpaper", "wallpaper", &format!(",{p}")]),
            // (the previous picture stays in memory otherwise)
            Cmd {
                optional: true,
                ..Cmd::new("hyprctl", &["hyprpaper", "unload", "unused"])
            },
        ],
        // (XFCE sets each of its `last-image` properties: `xfce_sets`, after listing them)
        _ => Vec::new(),
    }
}

/// The commands that read what the desktop shows now (one per key; the answers go to
/// [`parse_got`]). Empty: the desktop does not say.
pub fn get_cmds(a: Adapter) -> Vec<Cmd> {
    match gsettings(a) {
        Some((schema, keys, _)) => keys
            .iter()
            .map(|k| Cmd {
                // (GNOME before 42 has no `picture-uri-dark`)
                optional: k.ends_with("-dark"),
                ..Cmd::new("gsettings", &["get", schema, k])
            })
            .collect(),
        None => Vec::new(),
    }
}

/// A `gsettings get` answer (`'file:///a%20b.jpg'`, `'/a b.jpg'`) as a path; `None`: empty or
/// not a string.
pub fn parse_got(out: &str) -> Option<PathBuf> {
    let s = out.trim().strip_prefix('\'')?.strip_suffix('\'')?;
    let s = s.replace("\\'", "'");
    match s.strip_prefix("file://") {
        Some(rest) => Some(from_bytes(unescape(rest))),
        None if s.is_empty() => None,
        None => Some(PathBuf::from(s)),
    }
}

/// What `get_cmds`' answers say is in use: each command with its answer (`None`: it failed). A
/// required command that failed makes the whole list unknown (`None`); an optional one (the dark
/// picture on GNOME before 42) that failed, or an empty answer, adds nothing.
pub fn in_use_of(answers: &[(&Cmd, Option<String>)]) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for (cmd, answer) in answers {
        match answer {
            Some(text) => out.extend(parse_got(text)),
            None if cmd.optional => {}
            None => return None,
        }
    }
    Some(out)
}

/// XFCE: the `last-image` properties in `xfconf-query -c xfce4-desktop -l`'s listing.
pub fn xfce_props(listing: &str) -> Vec<String> {
    listing
        .lines()
        .map(str::trim)
        .filter(|l| l.ends_with("/last-image"))
        .map(String::from)
        .collect()
}

/// The command that gives XFCE property `prop` the picture `path`.
pub fn xfce_set(prop: &str, path: &Path) -> Cmd {
    Cmd::new(
        "xfconf-query",
        &[
            "-c",
            "xfce4-desktop",
            "-p",
            prop,
            "-n",
            "-t",
            "string",
            "-s",
            &path.to_string_lossy(),
        ],
    )
}

/// `path` as a `file://` URI: every byte outside the unreserved set and `/` is `%XX`.
pub fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in bytes(path) {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(b))
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| char::from(c).to_digit(16);
        match (
            b[i],
            b.get(i + 1).and_then(|c| hex(*c)),
            b.get(i + 2).and_then(|c| hex(*c)),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

#[cfg(unix)]
fn bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn bytes(p: &Path) -> Vec<u8> {
    p.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
fn from_bytes(b: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(b))
}

#[cfg(not(unix))]
fn from_bytes(b: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&b).into_owned())
}
