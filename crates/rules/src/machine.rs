use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use freespace_scan::space;
use freespace_verdict::Usage;

use crate::Scratch;

#[cfg(target_os = "linux")]
use crate::proc::open_paths;

/// A file or working directory held by a running program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpenPath {
    pub path: PathBuf,
    pub program: String,
    /// Everything below is in use too: the folder is mounted in a container, and what the
    /// container does there cannot be seen.
    pub whole: bool,
}

impl OpenPath {
    fn holds_around(&self, path: &Path) -> bool {
        self.whole && path.starts_with(&self.path)
    }
}

/// A desktop application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// As the user sees it, such as `Pi Roam`.
    pub name: String,
    pub path: PathBuf,
    /// Such as `com.google.Chrome`.
    pub id: Option<String>,
}

/// Facts about this computer that do not come from the scanned tree.
#[derive(Debug, Clone)]
pub struct Machine {
    pub home: PathBuf,
    /// Seconds since the Unix epoch.
    pub now: i64,
    /// Names of installed programs: lowercase letters and digits only.
    pub programs: HashSet<String>,
    pub apps: Vec<App>,
    /// Files and working directories of running programs, `None` when unknown.
    pub open: Option<Vec<OpenPath>>,
    /// Windows tells who uses a file only when asked about that file, which is too slow for
    /// everything. [`Machine::ask_usage`] does it.
    pub ask_about_files: bool,
    /// Whether Docker may be asked: for what it stores, and for the folders its containers
    /// work on. Without the second answer their usage stays unknown.
    pub check_docker: bool,
    /// Used space of the whole disk. `None` limits the scan to the home folder.
    pub disk_used: Option<u64>,
    /// The user let this program read data of other programs.
    pub full_access: bool,
    /// Set only together with [`Machine::disk_used`].
    pub scratch: Scratch,
}

impl Machine {
    /// Reads the facts for the current user.
    ///
    /// # Errors
    /// Fails when `home` does not exist.
    pub fn current(home: &Path, check_docker: bool) -> io::Result<Self> {
        let home = dunce::canonicalize(home)?;
        let apps = installed_apps(&home);
        Ok(Self {
            now: now(),
            programs: installed_programs(&home, &apps),
            apps: apps
                .iter()
                .filter(|a| a.extension().is_some_and(|e| e == "app" || e == "desktop"))
                .filter_map(|a| {
                    Some(App {
                        name: a.file_stem()?.to_string_lossy().into_owned(),
                        id: bundle_identifier(a),
                        path: a.clone(),
                    })
                })
                .collect(),
            open: open_paths(check_docker),
            ask_about_files: cfg!(windows),
            check_docker,
            disk_used: is_main_home(&home)
                .then(|| space(&home).map(|s| s.total - s.free))
                .transpose()?,
            full_access: has_full_access(&home),
            scratch: if is_main_home(&home) {
                Scratch::current()
            } else {
                Scratch::default()
            },
            home,
        })
    }

    pub fn usage(&self, path: &Path) -> Usage {
        match &self.open {
            None => Usage::NotChecked,
            Some(open) => {
                let mut by: Vec<String> = open
                    .iter()
                    .filter(|o| o.path.starts_with(path) || o.holds_around(path))
                    .filter(|o| !is_name_of_program(&o.path))
                    .map(|o| o.program.clone())
                    .collect();
                by.sort();
                by.dedup();
                if by.is_empty() {
                    Usage::Idle
                } else {
                    Usage::InUse { by }
                }
            }
        }
    }

    /// Like [`Machine::usage`], and asks the system about every file when there is no list.
    /// What takes longer than until `deadline` stays unknown.
    pub fn ask_usage(&self, path: &Path, deadline: Instant) -> Usage {
        #[cfg(windows)]
        if self.ask_about_files {
            return crate::holders::usage(path, deadline);
        }
        let _ = deadline;
        self.usage(path)
    }

    /// Whether a container can reach `path` through a folder mounted in it.
    pub fn is_in_container(&self, path: &Path) -> bool {
        self.open.iter().flatten().any(|o| o.holds_around(path))
    }

    /// Reads again what changes from minute to minute.
    pub fn refresh(&mut self) {
        self.now = now();
        self.open = open_paths(self.check_docker);
    }

    /// Full days since `time`. A time in the future counts as today.
    pub(crate) fn days_since(&self, time: i64) -> u32 {
        u32::try_from((self.now - time) / 86_400).unwrap_or(0)
    }

    pub(crate) fn has_program(&self, name: &str) -> bool {
        self.programs.contains(&normalise(name))
    }
}

/// macOS keeps the translated names of programs open to show them in notifications and
/// lists. A program that runs has much more open than this.
fn is_name_of_program(path: &Path) -> bool {
    path.ends_with("InfoPlist.strings")
        && path.components().any(|c| {
            Path::new(c.as_os_str())
                .extension()
                .is_some_and(|e| e == "app")
        })
}

/// A home folder in its usual place. Any other one, such as in a test, is looked at alone.
fn is_main_home(home: &Path) -> bool {
    cfg!(target_os = "macos") && home.parent() == Some(Path::new("/Users"))
}

/// Tries a file that macOS opens only for programs with Full Disk Access. The attempt
/// shows no prompt and puts this program on the list in System Settings.
fn has_full_access(home: &Path) -> bool {
    let guarded = home.join("Library/Application Support/com.apple.TCC/TCC.db");
    !cfg!(target_os = "macos") || fs::File::open(guarded).is_ok()
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// First word of a name: `pi` for both `Pi` and `Pi Roam.app`.
pub(crate) fn first_word(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .find(|w| !w.is_empty())
        .unwrap_or_default()
        .to_lowercase()
}

pub(crate) fn normalise(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn names_in(dir: &Path) -> Vec<PathBuf> {
    // A missing or unreadable program folder simply adds no names. The effect is
    // a question to the user, never an automatic removal.
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

fn installed_apps(home: &Path) -> Vec<PathBuf> {
    let mut apps = vec![];
    for dir in [
        PathBuf::from("/Applications"),
        "/System/Applications".into(),
        "/usr/share/applications".into(),
        "/usr/local/share/applications".into(),
        "/var/lib/flatpak/exports/share/applications".into(),
        "/var/lib/snapd/desktop/applications".into(),
        home.join("Applications"),
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
    ]
    .into_iter()
    .chain(windows_programs(home))
    {
        for path in names_in(&dir) {
            if path.extension().is_none() {
                apps.extend(names_in(&path));
            }
            apps.push(path);
        }
    }
    apps
}

/// Folders with programs, the Start menu and links made by package managers.
fn windows_programs(home: &Path) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec![];
    }
    let shared = [
        ("ProgramFiles", ""),
        ("ProgramFiles(x86)", ""),
        ("ProgramData", "Microsoft/Windows/Start Menu/Programs"),
        ("ProgramData", "chocolatey/bin"),
    ]
    .into_iter()
    .filter_map(|(name, inside)| Some(PathBuf::from(env::var_os(name)?).join(inside)));
    let own = [
        "AppData/Local/Programs",
        "AppData/Local/Microsoft/WindowsApps",
        "AppData/Roaming/Microsoft/Windows/Start Menu/Programs",
        "scoop/apps",
        "scoop/shims",
    ]
    .map(|path| home.join(path));
    shared.chain(own).collect()
}

fn installed_programs(home: &Path, apps: &[PathBuf]) -> HashSet<String> {
    // An app started from the desktop gets a short PATH, so add the usual places.
    let mut bins: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    bins.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    bins.extend(
        [
            ".local/bin",
            ".cargo/bin",
            ".bun/bin",
            ".deno/bin",
            ".dotnet",
            ".volta/bin",
            "go/bin",
        ]
        .map(|p| home.join(p)),
    );
    bins.extend(
        names_in(&home.join(".nvm/versions/node"))
            .into_iter()
            .map(|p| p.join("bin")),
    );

    let identifiers: Vec<String> = apps
        .iter()
        .filter_map(|app| bundle_identifier(app))
        .flat_map(|id| {
            // `com.google.Chrome` owns folders named after itself and after `Google`.
            let mut names: Vec<_> = id.split('.').skip(1).map(normalise).collect();
            names.push(normalise(&id));
            names
        })
        .collect();
    // Named after the whole identifier. Programs without a window have no launcher.
    bins.extend([
        "/var/lib/flatpak/app".into(),
        home.join(".local/share/flatpak/app"),
    ]);
    let launchers = apps
        .iter()
        .filter(|a| a.extension().is_some_and(|e| e == "desktop"))
        .flat_map(|a| launcher_names(a));
    bins.iter()
        .flat_map(|dir| names_in(dir))
        .chain(apps.iter().cloned())
        .flat_map(|p| {
            // `org.gimp.GIMP` is a whole name, not a file with an ending.
            [p.file_stem(), p.file_name()]
                .into_iter()
                .flatten()
                .map(|n| normalise(&n.to_string_lossy()))
                .collect::<Vec<_>>()
        })
        .chain(identifiers)
        .chain(launchers)
        .filter(|n| !n.is_empty())
        .collect()
}

/// Every name under which a Linux program may keep its data: `gedit` for
/// `org.gnome.gedit.desktop`, its command and its name on screen.
fn launcher_names(launcher: &Path) -> Vec<String> {
    let stem = launcher.file_stem().unwrap_or_default().to_string_lossy();
    let mut names: Vec<_> = stem.split('.').skip(1).map(normalise).collect();
    // Without the text the name of the file still tells something.
    for line in fs::read_to_string(launcher).unwrap_or_default().lines() {
        match line.split_once('=') {
            Some(("Name" | "StartupWMClass", name)) => names.push(normalise(name)),
            Some(("Exec" | "TryExec", command)) => {
                let program = command.split_whitespace().next().unwrap_or_default();
                let program = Path::new(program.trim_matches('"')).file_name();
                names.extend(program.map(|p| normalise(&p.to_string_lossy())));
            }
            _ => {}
        }
    }
    names
}

/// `None` for anything that is not a macOS application.
fn bundle_identifier(app: &Path) -> Option<String> {
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).ok()?;
    Some(
        info.as_dictionary()?
            .get("CFBundleIdentifier")?
            .as_string()?
            .to_owned(),
    )
}

/// Every file the user's processes have open, with their working directories,
/// executables and loaded libraries.
#[cfg(target_os = "macos")]
fn open_paths(_check_docker: bool) -> Option<Vec<OpenPath>> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command, time::Duration};

    // The exit code is non-zero whenever any process could not be read, so it says
    // nothing about the rest. An empty list does mean failure.
    let (_, out) = crate::process::output(
        Command::new("/usr/sbin/lsof")
            .args(["-w", "-n", "-P", "-F", "pcn"])
            .env("LC_ALL", "en_US.UTF-8")
            .current_dir("/"),
        Duration::from_secs(20),
    )
    .ok()?;
    let own = std::process::id().to_string();
    let (mut is_own, mut program) = (false, String::new());
    let mut paths = vec![];
    for line in out.split(|b| *b == b'\n') {
        match line.split_first() {
            Some((b'p', pid)) => is_own = pid == own.as_bytes(),
            Some((b'c', name)) => program = String::from_utf8_lossy(name).into_owned(),
            Some((b'n', path)) if !is_own && !is_spotlight(&program) && path.starts_with(b"/") => {
                paths.push(OpenPath {
                    path: OsStr::from_bytes(path).into(),
                    program: program.clone(),
                    whole: false,
                });
            }
            _ => {}
        }
    }
    (!paths.is_empty()).then_some(paths)
}

/// Spotlight reads every new file for a moment to index it.
#[cfg(target_os = "macos")]
fn is_spotlight(program: &str) -> bool {
    matches!(
        program,
        "mds" | "mds_stores" | "mdworker" | "mdworker_shared"
    )
}

/// There is no such list, see [`Machine::ask_about_files`].
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn open_paths(_check_docker: bool) -> Option<Vec<OpenPath>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_launcher_tells_all_names_of_its_program() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = dir.path().join("org.gnome.TextEditor.desktop");
        let text = "[Desktop Entry]\nName=Text Editor\nExec=/usr/bin/gnome-text-editor %U\n";
        fs::write(&launcher, text).unwrap();
        assert_eq!(
            launcher_names(&launcher),
            ["gnome", "texteditor", "texteditor", "gnometexteditor"]
        );
    }
}
