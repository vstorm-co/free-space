//! Space used by Docker, as reported by its own command line.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use freespace_verdict::{Doubt, Evidence, Restore, Usage};
use serde::{Deserialize, Serialize};

use crate::{Candidate, Kind, Location, Machine, Topic, time::day_of};

/// Docker measures every volume, which takes a while.
const LIMIT: Duration = Duration::from_secs(30);
/// Enough for a list of containers. Removal asks for it twice per item.
#[cfg(target_os = "linux")]
const SHORT_LIMIT: Duration = Duration::from_secs(10);
const REMOVAL_LIMIT: Duration = Duration::from_secs(600);
const SMALLEST: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    BuildCache,
    Image(String),
    Volume(String),
    Container(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DockerStatus {
    Checked,
    NotInstalled,
    /// Installed but not answering, so its space is missing from the report.
    NotRunning,
    /// The active context points to another computer.
    Remote,
    Skipped,
}

pub(crate) struct Found {
    pub status: DockerStatus,
    pub candidates: Vec<Candidate>,
    /// The file or folder on this disk that holds everything Docker has.
    pub store: Option<PathBuf>,
}

impl From<DockerStatus> for Found {
    fn from(status: DockerStatus) -> Self {
        Self {
            status,
            candidates: vec![],
            store: None,
        }
    }
}

/// Everything from `docker system df --verbose`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Details {
    images: Vec<Image>,
    containers: Vec<Container>,
    volumes: Vec<Volume>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Image {
    #[serde(rename = "ID")]
    id: String,
    repository: String,
    tag: String,
    created_at: String,
    /// Without layers that other images need too.
    unique_size: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    #[serde(rename = "ID")]
    id: String,
    names: String,
    image: String,
    created_at: String,
    state: String,
    /// Names separated by commas.
    mounts: String,
    size: String,
}

impl Container {
    /// Docker loses the name when removing a container was interrupted.
    fn name(&self) -> String {
        if self.names.is_empty() {
            self.id.clone()
        } else {
            self.names.clone()
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    name: String,
    labels: String,
    links: String,
    size: String,
}

/// One line of `docker system df`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    #[serde(rename = "Type")]
    kind: String,
    /// Such as `8.395GB (95%)`: what nothing uses.
    reclaimable: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Created {
    name: String,
    created_at: Option<String>,
}

pub(crate) fn find(machine: &Machine) -> Found {
    if !machine.check_docker {
        return DockerStatus::Skipped.into();
    }
    if !machine.has_program("docker") {
        return DockerStatus::NotInstalled.into();
    }
    let docker = |args: &[&str]| ask(args, LIMIT);
    let Some(host) = host(LIMIT) else {
        return DockerStatus::NotRunning.into();
    };
    if !is_local(&host) {
        return DockerStatus::Remote.into();
    }
    let read = || {
        let cache = build_cache(&docker(&["system", "df", "--format", "json"])?)?;
        let details = docker(&["system", "df", "--verbose", "--format", "json"])?;
        let details: Details = serde_json::from_str(&details).ok()?;
        let mut args = vec!["volume", "inspect"];
        args.extend(details.volumes.iter().map(|v| v.name.as_str()));
        // Ages are only a hint, so the rest of the report does not depend on them.
        let created: Vec<Created> = docker(&args)
            .and_then(|out| serde_json::from_str(&out).ok())
            .unwrap_or_default();
        let mut candidates = sort_out(&details, &created, machine)?;
        candidates.extend(cache);
        Some(candidates)
    };
    match read() {
        Some(candidates) => Found {
            status: DockerStatus::Checked,
            candidates,
            store: store(&host, &machine.home),
        },
        None => DockerStatus::NotRunning.into(),
    }
}

/// `None` when Docker failed or did not answer in time.
fn ask(args: &[&str], limit: Duration) -> Option<String> {
    crate::process::output(crate::process::command("docker").args(args), limit)
        .ok()
        .filter(|(success, _)| *success)
        .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
}

/// Address of the Docker that the command line talks to.
fn host(limit: Duration) -> Option<String> {
    let format = "{{.Endpoints.docker.Host}}";
    ask(&["context", "inspect", "--format", format], limit)
}

fn is_local(host: &str) -> bool {
    ["unix://", "npipe://"]
        .iter()
        .any(|p| host.trim().starts_with(p))
}

/// A running container and the folders of this computer that it works on.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Running {
    pub id: String,
    pub name: String,
    pub folders: Vec<PathBuf>,
}

/// `None` when Docker does not answer or is on another computer.
#[cfg(target_os = "linux")]
pub(crate) fn running() -> Option<Vec<Running>> {
    if !is_local(&host(SHORT_LIMIT)?) {
        return None;
    }
    let ids = ask(&["ps", "--no-trunc", "--quiet"], SHORT_LIMIT)?;
    if ids.trim().is_empty() {
        return Some(vec![]);
    }
    // Only these three fields: the rest includes passwords given to the container.
    let format = r#"{"Id":{{json .Id}},"Name":{{json .Name}},"Mounts":{{json .Mounts}}}"#;
    let mut args = vec!["inspect", "--type", "container", "--format", format];
    args.extend(ids.split_whitespace());
    mounted(&ask(&args, SHORT_LIMIT)?)
}

/// One line per container. `None` when any of them is not understood.
#[cfg(any(target_os = "linux", test))]
fn mounted(out: &str) -> Option<Vec<Running>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Inspected {
        id: String,
        name: String,
        mounts: Vec<Mounted>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Mounted {
        #[serde(rename = "Type")]
        kind: String,
        #[serde(default)]
        source: String,
    }

    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let container: Inspected = serde_json::from_str(line).ok()?;
            let folders = container
                .mounts
                .into_iter()
                // Memory has no folder on the disk.
                .filter(|m| m.kind != "tmpfs")
                .map(|m| m.source.starts_with('/').then(|| m.source.into()))
                .collect::<Option<_>>()?;
            Some(Running {
                id: container.id,
                name: container.name.trim_start_matches('/').to_owned(),
                folders,
            })
        })
        .collect()
}

/// Where Docker keeps its data, `None` when that is not known.
fn store(host: &str, home: &Path) -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        // Can be read only by the administrator.
        return Some("/var/lib/docker".into());
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    Some(home.join(if host.contains("/.colima/") {
        ".colima"
    } else {
        "Library/Containers/com.docker.docker"
    }))
}

/// Removes build cache that no running build uses. Images and volumes stay.
///
/// # Errors
/// Fails when Docker refuses or does not finish in ten minutes.
pub fn prune_build_cache() -> std::io::Result<()> {
    let mut command = crate::process::command("docker");
    command.args(["builder", "prune", "--all", "--force"]);
    match crate::process::output(&mut command, REMOVAL_LIMIT)? {
        (true, _) => Ok(()),
        (false, _) => Err(std::io::Error::other("docker builder prune failed")),
    }
}

/// Asks Docker to delete one volume or image, never with force, so it refuses when any
/// container needs it. `false` means that it refused and nothing changed.
///
/// # Errors
/// Fails when Docker cannot be asked or does not answer in ten minutes, and for other
/// resources.
pub fn remove(resource: &Resource) -> std::io::Result<bool> {
    let (kind, name) = match resource {
        Resource::Volume(name) => ("volume", name),
        Resource::Image(id) => ("image", id),
        Resource::BuildCache | Resource::Container(_) => {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
    };
    let mut command = crate::process::command("docker");
    command.args([kind, "rm", "--", name]);
    crate::process::output(&mut command, REMOVAL_LIMIT).map(|(done, _)| done)
}

/// `None` when any line is not understood, so a format change is not read as "empty".
fn build_cache(out: &str) -> Option<Option<Candidate>> {
    let rows: Vec<Row> = out
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| serde_json::from_str(line).ok())
        .collect::<Option<_>>()?;
    let row = rows.iter().find(|r| r.kind == "Build Cache")?;
    let bytes = bytes(row.reclaimable.split_whitespace().next()?)?;
    // Docker counts here only what no build uses, hence `Idle`.
    let evidence = Evidence::new(Restore::Command("docker build".into()), Usage::Idle);
    Some((bytes > 0).then(|| {
        candidate(
            Resource::BuildCache,
            Topic::Containers,
            "Docker build cache".into(),
            bytes,
            evidence,
        )
    }))
}

/// `None` when any size is not understood.
fn sort_out(details: &Details, created: &[Created], machine: &Machine) -> Option<Vec<Candidate>> {
    let created: HashMap<&str, &str> = created
        .iter()
        .filter_map(|c| Some((c.name.as_str(), c.created_at.as_deref()?)))
        .collect();
    let age = |text: &str| day_of(text).map(|time| machine.days_since(time));
    let mut found = vec![];
    for volume in &details.volumes {
        // Volumes made by plugins have no size.
        let Some(size) = bytes(&volume.size) else {
            continue;
        };
        let users = details
            .containers
            .iter()
            .filter(|c| c.mounts.split(',').any(|m| m == volume.name));
        let mut evidence = used_by(users);
        // Docker sees a container that the list above does not show.
        if volume.links != "0" && evidence.doubts.is_empty() && evidence.usage == Usage::Idle {
            evidence.usage = Usage::NotChecked;
        }
        if let Some(engine) = engine(&volume.name) {
            evidence.doubts.push(Doubt::LooksLikeDatabase {
                engine: engine.into(),
            });
        }
        let unnamed = volume.labels.contains("com.docker.volume.anonymous");
        if unnamed {
            evidence.doubts.push(Doubt::Unnamed);
        }
        if let Some(project) = label(&volume.labels, "com.docker.compose.project") {
            evidence.doubts.push(Doubt::LeftByProject {
                project: project.into(),
            });
        }
        if let Some(days) = created.get(volume.name.as_str()).and_then(|text| age(text)) {
            evidence.doubts.push(Doubt::CreatedAgo { days });
        }
        let name = if unnamed {
            format!("volume {}", volume.name.get(..12).unwrap_or(&volume.name))
        } else {
            volume.name.clone()
        };
        let resource = Resource::Volume(volume.name.clone());
        found.push(candidate(resource, Topic::Volumes, name, size, evidence));
    }
    for image in &details.images {
        let name = format!("{}:{}", image.repository, image.tag);
        let users = details
            .containers
            .iter()
            .filter(|c| c.image == name || image.id.contains(&c.image));
        let mut evidence = used_by(users);
        evidence.restore = Restore::Command(format!("docker pull {name}"));
        evidence.doubts.push(Doubt::Costly {
            reason: "a public image can be pulled again, your own cannot without its Dockerfile"
                .into(),
        });
        if let Some(days) = age(&image.created_at) {
            evidence.doubts.push(Doubt::CreatedAgo { days });
        }
        let resource = Resource::Image(image.id.clone());
        let size = bytes(&image.unique_size)?;
        found.push(candidate(resource, Topic::Images, name, size, evidence));
    }
    for container in &details.containers {
        // The list says `4.1kB` or `4.1kB (virtual 41.9MB)`.
        let size = bytes(container.size.split_whitespace().next()?)?;
        let mut evidence = used_by([container].into_iter());
        // It is itself the stopped container.
        evidence.doubts.clear();
        if let Some(days) = age(&container.created_at) {
            evidence.doubts.push(Doubt::CreatedAgo { days });
        }
        let resource = Resource::Container(container.id.clone());
        let name = container.name();
        found.push(candidate(
            resource,
            Topic::StoppedContainers,
            name,
            size,
            evidence,
        ));
    }
    found.retain(|c| c.allocated >= SMALLEST);
    Some(found)
}

fn used_by<'a>(containers: impl Iterator<Item = &'a Container>) -> Evidence {
    let (stopped, running): (Vec<_>, Vec<_>) =
        containers.partition(|c| matches!(c.state.as_str(), "exited" | "created" | "dead"));
    let names =
        |list: Vec<&Container>| -> Vec<String> { list.into_iter().map(Container::name).collect() };
    let usage = if running.is_empty() {
        Usage::Idle
    } else {
        Usage::InUse { by: names(running) }
    };
    let mut evidence = Evidence::new(Restore::NotKnown, usage);
    if !stopped.is_empty() {
        evidence.doubts.push(Doubt::UsedByStopped {
            containers: names(stopped),
        });
    }
    evidence
}

fn candidate(
    resource: Resource,
    topic: Topic,
    name: String,
    size: u64,
    evidence: Evidence,
) -> Candidate {
    Candidate {
        allocated: size,
        exclusive: Some(size),
        topic: Some(topic),
        ..Candidate::new(Kind::Docker, name, Location::Docker(resource), evidence)
    }
}

/// `a` for `key=a` in text such as `other=1,key=a`.
fn label<'a>(labels: &'a str, key: &str) -> Option<&'a str> {
    labels
        .split(',')
        .filter_map(|l| l.split_once('='))
        .find_map(|(name, value)| (name == key).then_some(value))
}

/// A guess from the name of a volume.
fn engine(volume: &str) -> Option<&'static str> {
    let name = volume.to_lowercase();
    [
        ("postgres", "PostgreSQL"),
        ("pgdata", "PostgreSQL"),
        ("mongo", "MongoDB"),
        ("mysql", "MySQL"),
        ("mariadb", "MariaDB"),
        ("mssql", "SQL Server"),
        ("qdrant", "Qdrant"),
        ("milvus", "Milvus"),
        ("redis", "Redis"),
        ("elastic", "Elasticsearch"),
    ]
    .into_iter()
    .find_map(|(word, engine)| name.contains(word).then_some(engine))
}

/// Docker prints decimal units.
fn bytes(text: &str) -> Option<u64> {
    let split = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(split);
    let scale = match unit {
        "B" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    number
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|n| (n * scale) as u64)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use freespace_verdict::{Hold, Verdict};

    use super::*;

    const DETAILS: &str = r#"{"Images":[
        {"ID":"sha256:aa","Repository":"postgres","Tag":"16","CreatedAt":"2026-12-16 03:25:10 +0100 CET","UniqueSize":"426.4MB"},
        {"ID":"sha256:bb","Repository":"redis","Tag":"7","CreatedAt":"2026-11-01 03:25:10 +0100 CET","UniqueSize":"50MB"}],
      "Containers":[
        {"ID":"c1","Names":"shop-db","Image":"postgres:16","CreatedAt":"2026-12-25 16:58:40 +0100 CET","State":"running","Mounts":"shop_postgres","Size":"20kB"},
        {"ID":"c2","Names":"old-cache","Image":"redis:7","CreatedAt":"2026-12-20 16:58:40 +0100 CET","State":"exited","Mounts":"left,other","Size":"3MB (virtual 40MB)"}],
      "Volumes":[
        {"Name":"shop_postgres","Labels":"","Links":"1","Size":"2GB"},
        {"Name":"left","Labels":"","Links":"1","Size":"30MB"},
        {"Name":"blog_mongo","Labels":"com.docker.compose.version=5,com.docker.compose.project=blog","Links":"0","Size":"1.5GB"},
        {"Name":"0123456789abcdef","Labels":"com.docker.volume.anonymous=","Links":"0","Size":"5MB"},
        {"Name":"unseen","Labels":"","Links":"2","Size":"5MB"},
        {"Name":"empty","Labels":"","Links":"0","Size":"0B"}]}"#;

    fn found() -> Vec<Candidate> {
        let machine = Machine {
            home: "/home/me".into(),
            now: day_of("2026-12-29").unwrap(),
            programs: HashSet::new(),
            apps: vec![],
            open: None,
            ask_about_files: false,
            check_docker: true,
            disk: None,
            full_access: false,
            scratch: crate::Scratch::default(),
        };
        let created = [Created {
            name: "blog_mongo".into(),
            created_at: Some("2026-12-09T10:00:00Z".into()),
        }];
        sort_out(&serde_json::from_str(DETAILS).unwrap(), &created, &machine).unwrap()
    }

    fn verdict(name: &str) -> Verdict {
        let found = found();
        found
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .verdict
            .clone()
    }

    #[test]
    fn volumes_and_images_are_never_safe() {
        let found = found();
        assert_eq!(found.len(), 8);
        assert!(
            !found
                .iter()
                .any(|c| matches!(c.verdict, Verdict::Safe { .. }))
        );
    }

    #[test]
    fn what_a_running_container_uses_stays() {
        let hold = Hold::InUse {
            by: vec!["shop-db".into()],
        };
        for name in ["shop_postgres", "postgres:16"] {
            assert_eq!(
                verdict(name),
                Verdict::Keep {
                    holds: vec![hold.clone()]
                },
                "{name}"
            );
        }
    }

    #[test]
    fn a_question_says_what_is_known_about_a_volume() {
        assert_eq!(
            verdict("blog_mongo"),
            Verdict::Decide {
                doubts: vec![
                    Doubt::LooksLikeDatabase {
                        engine: "MongoDB".into()
                    },
                    Doubt::LeftByProject {
                        project: "blog".into()
                    },
                    Doubt::CreatedAgo { days: 20 },
                    Doubt::CannotBeRestored,
                ]
            }
        );
        let Verdict::Decide { doubts } = verdict("left") else {
            panic!("a stopped container may be started again");
        };
        assert_eq!(
            doubts[0],
            Doubt::UsedByStopped {
                containers: vec!["old-cache".into()]
            }
        );
        let Verdict::Decide { doubts } = verdict("unseen") else {
            panic!("linked, so not free to go");
        };
        assert!(doubts.contains(&Doubt::UsageNotChecked));
        assert!(matches!(
            verdict("volume 0123456789ab"),
            Verdict::Decide { .. }
        ));
    }

    #[test]
    fn the_build_cache_is_safe() {
        let out = r#"{"Reclaimable":"8.395GB (95%)","Type":"Images"}
{"Reclaimable":"2.617GB","Type":"Build Cache"}"#;
        let cache = build_cache(out).unwrap().unwrap();
        assert!(matches!(cache.verdict, Verdict::Safe { .. }));
        assert_eq!(cache.allocated, 2_617_000_000);
    }

    #[test]
    fn folders_of_running_containers_are_read() {
        let out = r#"{"Id":"aa","Name":"/shop","Mounts":[{"Type":"bind","Source":"/home/me/my shop","Destination":"/work","RW":false},{"Type":"tmpfs","Source":"","Destination":"/t"}]}
{"Id":"bb","Name":"/db","Mounts":[{"Type":"volume","Name":"data","Source":"/var/lib/docker/volumes/data/_data","Driver":"local"}]}
{"Id":"cc","Name":"/plain","Mounts":[]}
"#;
        let running = |id: &str, name: &str, folders: &[&str]| Running {
            id: id.into(),
            name: name.into(),
            folders: folders.iter().map(PathBuf::from).collect(),
        };
        assert_eq!(
            mounted(out).unwrap(),
            [
                running("aa", "shop", &["/home/me/my shop"]),
                running("bb", "db", &["/var/lib/docker/volumes/data/_data"]),
                running("cc", "plain", &[]),
            ]
        );
    }

    #[test]
    fn a_container_that_is_not_understood_leaves_all_folders_unknown() {
        let good = r#"{"Id":"aa","Name":"/shop","Mounts":[]}"#;
        for bad in [
            "Error: something",
            r#"{"Id":"bb","Name":"/db"}"#,
            r#"{"Id":"bb","Name":"/db","Mounts":null}"#,
            r#"{"Id":"bb","Name":"/db","Mounts":[{"Type":"bind"}]}"#,
            r#"{"Id":"bb","Name":"/db","Mounts":[{"Type":"bind","Source":"C:\\work"}]}"#,
            r#"{"Id":"bb","Name":"/db","Mounts":[{"Type":"new","Source":""}]}"#,
        ] {
            assert_eq!(mounted(&format!("{good}\n{bad}")), None, "{bad}");
        }
    }

    #[test]
    fn docker_on_another_computer_is_not_local() {
        assert!(is_local("unix:///var/run/docker.sock\n"));
        assert!(!is_local("ssh://me@server") && !is_local("tcp://10.0.0.1:2375"));
    }

    #[test]
    fn an_unknown_format_is_not_read_as_empty() {
        assert!(build_cache("REPOSITORY  TAG").is_none());
        assert!(build_cache("").is_none());
        assert!(bytes("3 bananas").is_none());
    }
}
