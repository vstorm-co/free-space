//! What the user's processes hold open on Linux, read from `/proc`.
//!
//! The answer is `None` whenever a process that could matter was not seen or not read,
//! because a missing process looks exactly like an idle folder. Two groups are left out
//! on purpose:
//!
//! - processes of other users, as on macOS, unless they run in a container,
//! - helpers of the session that nobody may read and that do not work on the user's
//!   folders, see [`GUARDED`].
//!
//! A container often works on a folder of this user that was mounted into it, and what it
//! has open cannot be read. So every folder mounted in it counts as used, with all that is
//! inside. Two sources say which ones:
//!
//! - Docker, which also has to confirm that the container is one of its own. Any other
//!   container leaves usage unknown,
//! - the kernel, whose list of mounts anyone may read. Only there a folder has its present
//!   name after a rename, and only there a link or a volume made of a folder leads to it.

use std::{
    collections::{BTreeSet, HashMap},
    ffi::OsStr,
    fs, io,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Path, PathBuf},
};

use crate::{
    Disk,
    docker::{self, Running},
    machine::OpenPath,
};

/// The first process namespace of a running system, fixed in the kernel. In any other one,
/// such as in a container, programs outside are invisible although they may share folders.
const WHOLE_SYSTEM: &str = "pid:[4026531836]";

/// Programs that protect their memory, so not even their own user may read what they hold:
/// login sessions, keepers of keys and the window manager. Names as the kernel cuts them.
const GUARDED: &[&str] = &[
    "(sd-pam)",
    "systemd",
    "sshd",
    "sshd-session",
    "ssh-agent",
    "gpg-agent",
    "gnome-keyring-d",
    "kwalletd5",
    "kwalletd6",
    "kwin_wayland",
];

/// Paths held by processes that see the same mounts.
struct View {
    mounts: Vec<Mount>,
    held: HashMap<PathBuf, BTreeSet<String>>,
}

impl View {
    /// A folder with something mounted inside, or mounted elsewhere, is in use as well:
    /// deleting it would reach through the mount.
    fn new(mounts: Vec<Mount>, program: &str) -> Self {
        let mut view = Self {
            mounts: vec![],
            held: HashMap::new(),
        };
        for mount in &mounts {
            view.hold(mount.point.clone(), program);
        }
        view.mounts = mounts;
        view
    }

    fn hold(&mut self, path: PathBuf, program: &str) {
        // Sockets, pipes and the like have names that are not paths.
        if path.is_absolute() {
            let programs = self.held.entry(path).or_default();
            if !programs.contains(program) {
                programs.insert(program.to_owned());
            }
        }
    }
}

/// A process in a container that did not let itself be read.
struct Hidden {
    dir: PathBuf,
    containers: Vec<String>,
    mounts: Vec<Mount>,
}

pub(crate) fn open_paths(check_docker: bool) -> Option<Vec<OpenPath>> {
    let own = Path::new("/proc/self");
    let own_id = std::process::id();
    if fs::read_link(own).ok()? != Path::new(&own_id.to_string())
        || fs::read_link(own.join("ns/pid")).ok()? != Path::new(WHOLE_SYSTEM)
    {
        return None;
    }
    let user = fs::metadata(own).ok()?.uid();
    let own_view = fs::read_link(own.join("ns/mnt")).ok()?;
    let own_mounts = mounts(&fs::read(own.join("mountinfo")).ok()?)?;
    if !shows_every_process(&own_mounts) {
        return None;
    }

    let mut views = HashMap::from([(own_view.clone(), View::new(own_mounts, "mount"))]);
    let mut hidden = vec![];
    for entry in fs::read_dir("/proc").ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        if id == own_id {
            continue;
        }
        let dir = entry.path();
        let Some(process) = Process::read(&dir)? else {
            continue;
        };
        if collect(&dir, &process.name, &mut views).is_err() {
            // The usual reason is that it has just ended. Only one that still runs counts.
            let Some(now) = Process::read(&dir)? else {
                continue;
            };
            if now.is_harmless(user) {
                continue;
            }
            if !now.is_contained() || !check_docker {
                return None;
            }
            let Some(mounts) = fs::read(dir.join("mountinfo"))
                .ok()
                .and_then(|m| mounts(&m))
            else {
                // Fine only when it has ended in the meantime.
                if Process::read(&dir)?.is_some() {
                    return None;
                }
                continue;
            };
            hidden.push(Hidden {
                dir,
                containers: now.containers,
                mounts,
            });
        }
    }
    let mut open = on_this_side(&views, &own_view)?;
    if !hidden.is_empty() {
        let running = docker::running()?;
        // A container that ended before Docker was asked is missing from its answer.
        hidden.retain(|h| !matches!(Process::read(&h.dir), Some(None)));
        open.extend(in_containers(
            &hidden,
            &running,
            &views.get(&own_view)?.mounts,
        )?);
    }
    Some(open)
}

/// Folders mounted in containers. `None` when a process belongs to a container that Docker
/// does not know, such as one of Podman or Kubernetes.
fn in_containers(
    hidden: &[Hidden],
    running: &[Running],
    ours: &[Mount],
) -> Option<BTreeSet<OpenPath>> {
    let whole = |path: PathBuf, container: &Running| OpenPath {
        path,
        program: container.name.clone(),
        whole: true,
    };
    // All of them, because one may have started after the processes were listed.
    let mut open: BTreeSet<_> = running
        .iter()
        .flat_map(|c| c.folders.iter().map(move |f| whole(f.clone(), c)))
        .collect();
    for process in hidden {
        let container = running
            .iter()
            .find(|c| process.containers.contains(&c.id))?;
        for mount in &process.mounts {
            open.extend(
                reached(mount, ours)
                    .into_iter()
                    .map(|p| whole(p, container)),
            );
        }
    }
    Some(open)
}

/// Every path as this program sees it. Containers and sandboxes have their own names for
/// the same folders, and so have folders mounted twice.
fn on_this_side(views: &HashMap<PathBuf, View>, own: &Path) -> Option<Vec<OpenPath>> {
    let ours = &views.get(own)?.mounts;
    let mut open = vec![];
    for view in views.values() {
        for (path, programs) in &view.held {
            let mut names = aliases(path, &view.mounts, ours);
            // Kept even when it leads nowhere: one path too many does no harm.
            names.push(path.clone());
            for name in names {
                open.extend(programs.iter().map(|program| OpenPath {
                    path: name.clone(),
                    program: program.clone(),
                    whole: false,
                }));
            }
        }
    }
    Some(open)
}

struct Process {
    name: String,
    /// Effective user.
    user: u32,
    /// It has a process number of its own inside a container or a sandbox.
    numbered: bool,
    /// Containers it runs in, one inside another.
    containers: Vec<String>,
    serves_files: bool,
}

impl Process {
    /// `Some(None)` when it has ended, `None` when it runs and cannot be described.
    /// Anyone may read these facts, even about processes of other users.
    #[allow(clippy::option_option)]
    fn read(dir: &Path) -> Option<Option<Self>> {
        let gone = || matches!(dir.try_exists(), Ok(false)).then_some(None);
        let Ok(status) = fs::read(dir.join("status")) else {
            return gone();
        };
        let Ok(groups) = fs::read(dir.join("cgroup")) else {
            return gone();
        };
        let title = fs::read(dir.join("cmdline")).unwrap_or_default();
        let process = Self::parse(
            &String::from_utf8_lossy(&status),
            &String::from_utf8_lossy(&groups),
            &title,
        );
        if process.is_none() { gone() } else { process }
    }

    /// The same meaning as [`Process::read`].
    #[allow(clippy::option_option)]
    fn parse(status: &str, groups: &str, title: &[u8]) -> Option<Option<Self>> {
        let field = |name: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                .map(str::trim)
        };
        // An ended process stays listed until its parent notices, and threads of the kernel
        // are listed too. Neither has memory. The first thread may end before the others.
        if field("VmSize").is_none() && field("Threads")? == "1" {
            return Some(None);
        }
        Some(Some(Self {
            name: field("Name")?.to_owned(),
            user: field("Uid")?.split_whitespace().nth(1)?.parse().ok()?,
            numbered: field("NSpid")?.split_whitespace().count() > 1,
            containers: containers(groups),
            serves_files: title.windows(13).any(|w| w == b"internal-sftp"),
        }))
    }

    /// A container started with `--pid=host` shows only in the control groups.
    fn is_contained(&self) -> bool {
        self.numbered || !self.containers.is_empty()
    }

    /// Whether nothing is lost by not knowing what this process holds.
    fn is_harmless(&self, user: u32) -> bool {
        if self.user != user {
            return !self.is_contained();
        }
        GUARDED.contains(&self.name.as_str()) && !self.serves_files && self.containers.is_empty()
    }
}

/// Every container engine names the control group of a container after its full number:
/// `docker-<number>.scope`, `/docker/<number>`, `libpod-<number>.scope` and so on.
fn containers(groups: &str) -> Vec<String> {
    let mut found: Vec<String> = groups
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Adds everything one process holds.
fn collect(dir: &Path, program: &str, views: &mut HashMap<PathBuf, View>) -> io::Result<()> {
    let mut paths = vec![];
    for link in ["cwd", "root", "exe"] {
        paths.push(fs::read_link(dir.join(link))?);
    }
    for file in fs::read_dir(dir.join("fd"))? {
        match fs::read_link(file?.path()) {
            Ok(path) => paths.push(path),
            // Closed since the listing.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    paths.extend(mapped(&fs::read(dir.join("maps"))?));

    let namespace = fs::read_link(dir.join("ns/mnt"))?;
    if !views.contains_key(&namespace) {
        let mounts = mounts(&fs::read(dir.join("mountinfo"))?).ok_or(io::ErrorKind::InvalidData)?;
        views.insert(namespace.clone(), View::new(mounts, program));
    }
    if let Some(view) = views.get_mut(&namespace) {
        for path in paths {
            // The kernel marks a deleted file at the end of its path. A living one may be
            // called like that too, so both readings count.
            if let Some(before) = path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
                view.hold(OsStr::from_bytes(before).into(), program);
            }
            view.hold(path, program);
        }
    }
    Ok(())
}

/// Programs, libraries and other files in the memory of a process.
fn mapped(maps: &[u8]) -> BTreeSet<PathBuf> {
    maps.split(|b| *b == b'\n')
        // No field before the path holds a slash.
        .filter_map(|line| Some(&line[line.iter().position(|b| *b == b'/')?..]))
        .map(unescape)
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
struct Mount {
    /// Number of the file system, the same in every namespace.
    device: String,
    /// Which folder of that file system is mounted.
    root: PathBuf,
    point: PathBuf,
    kind: String,
    options: String,
}

/// `None` when any line is not understood.
fn mounts(info: &[u8]) -> Option<Vec<Mount>> {
    info.split(|b| *b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.split(|b| *b == b' ');
            let text = |field: &[u8]| String::from_utf8_lossy(field).into_owned();
            let device = text(fields.nth(2)?);
            let root = unescape(fields.next()?);
            let point = unescape(fields.next()?);
            // A varying number of optional fields ends with a dash.
            fields.find(|f| *f == b"-")?;
            let kind = text(fields.next()?);
            Some(Mount {
                device,
                root,
                point,
                kind,
                options: text(fields.nth(1)?),
            })
        })
        .collect()
}

/// The disk that holds `home`, without what is mounted there from elsewhere. `None` when
/// the system does not tell what is mounted.
pub(crate) fn disk_around(home: &Path) -> Option<Disk> {
    disk_in(&mounts(&fs::read("/proc/self/mountinfo").ok()?)?, home)
}

fn disk_in(mounts: &[Mount], home: &Path) -> Option<Disk> {
    let holder = |path: &Path| {
        mounts
            .iter()
            .filter(|m| path.starts_with(&m.point))
            // The last of equally long ones covers the earlier ones.
            .max_by_key(|m| m.point.components().count())
    };
    let own = holder(home)?;
    // Btrfs keeps the system and the home folders in two parts of one disk.
    let system = holder(Path::new("/")).filter(|system| system.device == own.device);
    let root = system.unwrap_or(own).point.clone();
    let volumes: Vec<_> = (own.point != root)
        .then(|| own.point.clone())
        .into_iter()
        .collect();
    // The same files under a second name, which would count twice.
    let original = system
        .filter(|_| own.point != root)
        .and_then(|system| Some(join(&root, own.root.strip_prefix(&system.root).ok()?)));
    let exclude = mounts
        .iter()
        .filter(|m| m.device == own.device && m.point != root && m.point != own.point)
        .map(|m| m.point.clone())
        .chain(original)
        .collect();
    Some(Disk {
        used: 0,
        exclude,
        volumes,
        system: system.map(|_| root.clone()),
        root,
    })
}

/// With `hidepid` some processes, even of this user, are missing without a trace.
fn shows_every_process(mounts: &[Mount]) -> bool {
    mounts
        .iter()
        .rfind(|m| m.point == Path::new("/proc"))
        .is_some_and(|m| {
            m.kind == "proc"
                && m.options
                    .split(',')
                    .filter_map(|o| o.strip_prefix("hidepid="))
                    .all(|value| matches!(value, "0" | "off"))
        })
}

/// Names in `ours` of a path that a process sees through `theirs`.
fn aliases(path: &Path, theirs: &[Mount], ours: &[Mount]) -> Vec<PathBuf> {
    // The last of equally long ones covers the earlier ones.
    let Some((mount, rest)) = theirs
        .iter()
        .filter_map(|m| Some((m, path.strip_prefix(&m.point).ok()?)))
        .max_by_key(|(m, _)| m.point.components().count())
    else {
        return vec![];
    };
    let inside = join(&mount.root, rest);
    ours.iter()
        .filter(|m| m.device == mount.device)
        .filter_map(|m| Some(join(&m.point, inside.strip_prefix(&m.root).ok()?)))
        .collect()
}

/// Names in `ours` of everything that `mount` shows, also when it shows more than one of
/// our mounts does.
fn reached(mount: &Mount, ours: &[Mount]) -> Vec<PathBuf> {
    ours.iter()
        .filter(|m| m.device == mount.device)
        .filter_map(|m| match mount.root.strip_prefix(&m.root) {
            Ok(rest) => Some(join(&m.point, rest)),
            Err(_) => m.root.starts_with(&mount.root).then(|| m.point.clone()),
        })
        .collect()
}

/// Joining an empty path would add a slash at the end.
fn join(base: &Path, rest: &Path) -> PathBuf {
    if rest.as_os_str().is_empty() {
        base.to_path_buf()
    } else {
        base.join(rest)
    }
}

/// Undoes the `\040` notation for spaces, new lines and backslashes.
fn unescape(text: &[u8]) -> PathBuf {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((first, after)) = rest.split_first() {
        let code = after
            .get(..3)
            .filter(|_| *first == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &after[3..] } else { after };
    }
    std::ffi::OsString::from_vec(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(name: &str, user: u32, more: &str) -> String {
        format!("Name:\t{name}\nUid:\t{user}\t{user}\t{user}\t{user}\n{more}Threads:\t1\n")
    }

    fn process(name: &str, user: u32) -> Process {
        let text = status(name, user, "NSpid:\t7\nVmSize:\t9 kB\n");
        Process::parse(&text, "0::/user.slice\n", b"")
            .unwrap()
            .unwrap()
    }

    fn info(lines: &[&str]) -> Vec<Mount> {
        mounts(lines.join("\n").as_bytes()).unwrap()
    }

    #[test]
    fn ended_processes_and_kernel_threads_hold_nothing() {
        let zombie = status("node", 1000, "NSpid:\t7\n");
        assert!(matches!(Process::parse(&zombie, "", b""), Some(None)));
        // Its other threads still work.
        let leader = zombie.replace("Threads:\t1", "Threads:\t4");
        assert!(matches!(Process::parse(&leader, "", b""), Some(Some(_))));
        assert!(Process::parse("Name:\tnode\n", "", b"").is_none());
    }

    #[test]
    fn an_unread_process_of_this_user_matters() {
        assert!(!process("node", 1000).is_harmless(1000));
        assert!(process("ssh-agent", 1000).is_harmless(1000));
        let mut server = process("sshd", 1000);
        assert!(server.is_harmless(1000));
        server.serves_files = true;
        assert!(!server.is_harmless(1000));
    }

    #[test]
    fn processes_of_other_users_matter_only_in_containers() {
        let mut other = process("postgres", 999);
        assert!(other.is_harmless(1000));
        other.numbered = true;
        assert!(!other.is_harmless(1000));
        // With `--pid=host` it has no other number.
        other.numbered = false;
        other.containers = vec![number('a')];
        assert!(!other.is_harmless(1000));
        // A server in a container is not the one that let this user in.
        let mut server = process("sshd", 1000);
        server.containers = vec![number('a')];
        assert!(!server.is_harmless(1000));
    }

    fn number(digit: char) -> String {
        digit.to_string().repeat(64)
    }

    #[test]
    fn control_groups_name_the_container() {
        let (a, b) = (number('a'), number('b'));
        for groups in [
            format!("0::/system.slice/docker-{a}.scope\n"),
            format!("0::/mine.slice/docker-{a}.scope/init.scope\n"),
            format!("12:pids:/docker/{a}\n11:memory:/docker/{a}\n0::/system.slice\n"),
            format!("0::/machine.slice/libpod-{a}.scope/container\n"),
        ] {
            assert_eq!(containers(&groups), [a.as_str()], "{groups}");
        }
        let nested = format!("0::/docker/{b}/kubelet/kubepods/pod1/cri-containerd-{a}.scope\n");
        assert_eq!(containers(&nested), [a, b]);
        assert!(containers("0::/user.slice/user-1000.slice/app-org.gnome.scope\n").is_empty());
    }

    const OURS: &str = "28 1 8:1 / / rw - ext4 /dev/sda1 rw";

    fn hidden(containers: Vec<String>, mounts: &[&str]) -> Hidden {
        Hidden {
            dir: "/proc/7".into(),
            containers,
            mounts: info(mounts),
        }
    }

    fn running(id: String, folders: &[&str]) -> Running {
        Running {
            id,
            name: "shop".into(),
            folders: folders.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn folders_mounted_in_a_container_are_in_use_under_all_their_names() {
        // Docker says how the folder was called at the start, the kernel how it is now.
        let process = hidden(
            vec![number('a')],
            &[
                "90 80 0:60 / / rw - overlay overlay rw",
                "91 90 8:1 /home/me/new /work rw - ext4 /dev/sda1 rw",
            ],
        );
        let docker = [running(number('a'), &["/home/me/old"])];
        let open = in_containers(&[process], &docker, &info(&[OURS])).unwrap();
        let expected = ["/home/me/new", "/home/me/old"].map(|path| OpenPath {
            path: path.into(),
            program: "shop".into(),
            whole: true,
        });
        assert_eq!(open, BTreeSet::from(expected));
    }

    #[test]
    fn a_container_unknown_to_docker_leaves_usage_unknown() {
        let docker = [running(number('a'), &["/home/me/app"])];
        let ours = info(&[OURS]);
        let answer = |containers| in_containers(&[hidden(containers, &[])], &docker, &ours);
        assert!(answer(vec![number('a')]).is_some());
        // One container inside another is reached through the outer one.
        assert!(answer(vec![number('b'), number('a')]).is_some());
        // Podman, containerd, Kubernetes.
        assert!(answer(vec![number('b')]).is_none());
        // A namespace of its own and no number: LXC, a sandbox of another user.
        assert!(answer(vec![]).is_none());
        // One is enough, whatever the others are.
        let both = [
            hidden(vec![number('a')], &[]),
            hidden(vec![number('b')], &[]),
        ];
        assert!(in_containers(&both, &docker, &ours).is_none());
        assert!(in_containers(&both[..1], &[], &ours).is_none());
    }

    #[test]
    fn a_mount_that_shows_more_than_ours_reaches_all_of_it() {
        let ours = info(&["30 28 0:25 /@home /home rw - btrfs /dev/sda2 rw"]);
        let reach = |root: &str| {
            let mount = info(&[&format!("91 90 0:25 {root} /x rw - btrfs /dev/sda2 rw")]);
            reached(&mount[0], &ours)
        };
        assert_eq!(reach("/"), [PathBuf::from("/home")]);
        assert_eq!(reach("/@home/me"), [PathBuf::from("/home/me")]);
        assert!(reach("/@").is_empty());
    }

    #[test]
    fn hidden_processes_are_noticed() {
        let shows = |options: &str| {
            shows_every_process(&info(&[&format!(
                "23 28 0:21 / /proc rw,nosuid shared:12 - proc proc {options}"
            )]))
        };
        assert!(shows("rw") && shows("rw,hidepid=0"));
        for hidden in ["1", "2", "invisible", "ptraceable"] {
            assert!(!shows(&format!("rw,hidepid={hidden}")), "{hidden}");
        }
        assert!(!shows_every_process(&info(&[
            "1 0 8:1 / / rw - ext4 /dev/sda1 rw"
        ])));
    }

    #[test]
    fn a_path_in_a_container_leads_to_the_folder_mounted_there() {
        let ours = info(&[
            "28 1 0:25 /@ / rw shared:1 - btrfs /dev/sda2 rw,subvol=/@",
            "30 28 0:25 /@home /home rw shared:2 - btrfs /dev/sda2 rw,subvol=/@home",
        ]);
        let theirs = info(&[
            "90 80 0:60 / / rw - overlay overlay rw",
            r"91 90 0:25 /@home/me/my\040app /work rw - btrfs /dev/sda2 rw",
        ]);
        assert_eq!(
            aliases(Path::new("/work/src"), &theirs, &ours),
            [PathBuf::from("/home/me/my app/src")]
        );
        assert_eq!(
            aliases(Path::new("/work"), &theirs, &ours),
            [PathBuf::from("/home/me/my app")]
        );
        assert!(aliases(Path::new("/etc/hosts"), &theirs, &ours).is_empty());
    }

    #[test]
    fn both_ends_of_a_mount_are_in_use() {
        let ours = info(&[
            "28 1 8:1 / / rw - ext4 /dev/sda1 rw",
            "40 28 8:1 /home/me/films /home/me/app/films rw - ext4 /dev/sda1 rw",
        ]);
        let own = PathBuf::from("mnt:[1]");
        let views = HashMap::from([(own.clone(), View::new(ours, "mount"))]);
        let open = on_this_side(&views, &own).unwrap();
        for end in ["/home/me/films", "/home/me/app/films"] {
            assert!(open.iter().any(|o| o.path == Path::new(end)), "{end}");
        }
    }

    #[test]
    fn the_scan_covers_the_disk_with_the_home_folder() {
        let disk = |lines: &[&str]| disk_in(&info(lines), Path::new("/home/me")).unwrap();
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();

        let one = disk(&[
            "28 1 8:1 / / rw - ext4 /dev/sda1 rw",
            "29 28 0:5 / /proc rw - proc proc rw",
            "30 28 8:17 / /mnt/films rw - ext4 /dev/sdb1 rw",
            "31 28 8:1 /home/me/app /srv/app rw - ext4 /dev/sda1 rw",
        ]);
        assert_eq!(one.root, Path::new("/"));
        assert_eq!(one.system.as_deref(), Some(Path::new("/")));
        assert!(one.volumes.is_empty());
        assert_eq!(one.exclude, paths(&["/srv/app"]));

        // Two parts of one disk share the free space.
        let btrfs = disk(&[
            "28 1 0:25 /root / rw - btrfs /dev/sda2 rw",
            "30 28 0:25 /home /home rw - btrfs /dev/sda2 rw",
        ]);
        assert_eq!(btrfs.root, Path::new("/"));
        assert_eq!(btrfs.volumes, paths(&["/home"]));
        assert!(btrfs.exclude.is_empty());
        let whole = disk(&[
            "28 1 0:25 / / rw - btrfs /dev/sda2 rw",
            "30 28 0:25 /@home /home rw - btrfs /dev/sda2 rw",
        ]);
        assert_eq!(whole.exclude, paths(&["/@home"]));

        // Free space on the disk of the system would not help here.
        let apart = disk(&[
            "28 1 8:1 / / rw - ext4 /dev/sda1 rw",
            "30 28 8:2 / /home rw - ext4 /dev/sda2 rw",
        ]);
        assert_eq!(apart.root, Path::new("/home"));
        assert_eq!(apart.system, None);
        assert!(apart.volumes.is_empty() && apart.exclude.is_empty());
    }

    #[test]
    fn mapped_files_keep_unusual_names() {
        let maps = b"7f00-7f01 r-xp 00000000 08:01 42                 /home/me/a b/l\\012ib.so (deleted)\n\
                     7ffe-7fff rw-p 00000000 00:00 0                  [stack]\n";
        assert_eq!(
            mapped(maps).into_iter().collect::<Vec<_>>(),
            [PathBuf::from("/home/me/a b/l\nib.so (deleted)")]
        );
    }
}
