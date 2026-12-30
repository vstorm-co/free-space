use std::{
    env,
    io::{self, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

/// A helper found by name. Programs started from the desktop get a short `PATH`
/// without the usual places of git and Docker.
pub(crate) fn command(name: &str) -> Command {
    let mut command = Command::new(name);
    if cfg!(unix) {
        let own = env::var_os("PATH").unwrap_or_default();
        let extra = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];
        // Docker Desktop and OrbStack installed without an administrator's password.
        let in_home = env::home_dir()
            .into_iter()
            .flat_map(|home| [".docker/bin", ".orbstack/bin"].map(|dir| home.join(dir)));
        let all = env::split_paths(&own)
            .chain(extra.map(PathBuf::from))
            .chain(in_home);
        // Fails only when a folder name holds a colon. The plain `PATH` is used then.
        if let Ok(path) = env::join_paths(all) {
            command.env("PATH", path);
        }
    }
    command
}

/// Runs a read-only helper and returns its standard output.
/// The helper is stopped when it takes longer than `limit`.
pub(crate) fn output(command: &mut Command, limit: Duration) -> io::Result<(bool, Vec<u8>)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (send, receive) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut bytes = vec![];
        let result = stdout.read_to_end(&mut bytes).map(|_| bytes);
        // The receiver is gone only after a timeout, when the output is unwanted.
        let _ = send.send(result);
    });
    let received = receive.recv_timeout(limit);
    if received.is_err() {
        child.kill()?;
    }
    let status = child.wait()?;
    let Ok(result) = received else {
        return Err(io::ErrorKind::TimedOut.into());
    };
    if reader.join().is_err() {
        return Err(io::Error::other("output reader failed"));
    }
    Ok((status.success(), result?))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn stops_a_helper_that_hangs() {
        let start = std::time::Instant::now();
        let error =
            output(Command::new("sleep").arg("20"), Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
