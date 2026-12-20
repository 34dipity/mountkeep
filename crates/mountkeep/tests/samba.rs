//! Runs the real program against a real server in a container, and unmounts only what each test mounted.
#![cfg(target_os = "macos")]
#![cfg(test)]

use std::fs;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const IMAGE: &str = "mountkeep-samba";
const PROGRAM: &str = env!("CARGO_BIN_EXE_mountkeep");
const MOUNT: [&str; 2] = ["mount", "--wait=60"];

/// A server on a port that tells its mounts from all others.
struct Server {
    port: u16,
    container: String,
}

impl Server {
    fn planned() -> Self {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        let container = format!("{IMAGE}-{port}");
        Self { port, container }
    }

    fn started() -> Self {
        let server = Self::planned();
        server.start();
        server
    }

    fn start(&self) {
        let publication = format!("127.0.0.1:{}:445", self.port);
        let options = ["--detach", "--rm", "--publish", &publication];
        let name = ["--name", &self.container, IMAGE];
        docker(&[&["run"][..], &options, &name].concat());
    }

    fn pause(&self) {
        docker(&["pause", &self.container]);
    }

    fn resume(&self) {
        docker(&["unpause", &self.container]);
    }

    fn url(&self, login: &str, share: &str) -> String {
        format!("smb://{login}@127.0.0.1:{}/{share}", self.port)
    }

    /// The points of this server's mounts, as the system's own command lists them.
    fn mounts(&self) -> Vec<PathBuf> {
        let output = finished(Command::new("/sbin/mount").args(["-t", "smbfs"]));
        let server = format!("@127.0.0.1:{}/", self.port);
        String::from_utf8(output.stdout)
            .expect("a text listing")
            .lines()
            .filter(|line| line.contains(&server))
            .filter_map(|line| line.split_once(" on ")?.1.rsplit_once(" ("))
            .map(|(point, _)| point.into())
            .collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        for point in self.mounts() {
            let _unmounted = Command::new("/sbin/umount").arg(point).status();
        }
        let _removed = Command::new("docker")
            .args(["rm", "--force", &self.container])
            .output();
    }
}

fn docker(arguments: &[&str]) {
    let output = finished(Command::new("docker").args(arguments));
    let problem = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "docker: {problem}");
}

fn finished(command: &mut Command) -> Output {
    command.output().expect("a command that runs")
}

/// Kept after the test, because a recursive cleanup would descend into a share that failed to unmount.
fn directory() -> PathBuf {
    let kept = tempfile::tempdir().expect("a temporary directory").keep();
    kept.canonicalize().expect("a real path")
}

fn start(url: &str, arguments: &[&str]) -> Child {
    launch(&format!("url = \"{url}\""), arguments)
}

fn start_at(place: &Path, url: &str, arguments: &[&str]) -> Child {
    let place = place.display();
    launch(
        &format!("url = \"{url}\"\nmount_point = \"{place}\""),
        arguments,
    )
}

fn launch(share: &str, arguments: &[&str]) -> Child {
    let config = directory().join("config.toml");
    let text = format!("[[share]]\nname = \"it\"\n{share}\n");
    fs::write(&config, text).expect("a written configuration");
    Command::new(PROGRAM)
        .arg("--config")
        .arg(config)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("a started program")
}

fn assert_report(program: Child, code: i32, line: &str) {
    let output = program.wait_with_output().expect("a finished program");
    let bytes = [output.stderr, output.stdout].concat();
    let report = String::from_utf8(bytes).expect("a text report");
    assert_eq!(report.lines().last(), Some(line));
    assert_eq!(output.status.code(), Some(code));
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_share_with_a_japanese_name_is_recognized() {
    let server = Server::started();
    let url = server.url("guest", "mountkeep-バックアップ ガ");
    let mounted = "it: mounted at /Volumes/mountkeep-バックアップ ガ";
    assert_report(start(&url, &MOUNT), 0, mounted);
    assert_report(start(&url, &["status"]), 0, mounted);
    assert_eq!(server.mounts().len(), 1);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_chosen_place_is_created_and_holds_the_share() {
    let server = Server::started();
    let place = directory().join("new/place");
    let url = server.url("guest", "mountkeep-place");
    let mounted = format!("it: mounted at {}", place.display());
    assert_report(start_at(&place, &url, &MOUNT), 0, &mounted);
    assert!(place.join("hello").is_file());
    assert_eq!(server.mounts(), [place]);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_share_mounted_elsewhere_is_not_mounted_again() {
    let server = Server::started();
    let (place, other) = (directory(), directory());
    let url = server.url("guest", "mountkeep-place");
    let mounted = format!("it: mounted at {}", place.display());
    assert_report(start_at(&place, &url, &MOUNT), 0, &mounted);
    let elsewhere = format!("{mounted} instead of {}", other.display());
    assert_report(start_at(&other, &url, &MOUNT), 1, &elsewhere);
    assert_eq!(server.mounts(), [place]);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_taken_place_is_never_mounted_over() {
    let (server, place) = (Server::started(), directory());
    let at = place.display();
    let first = server.url("guest", "mountkeep-place");
    let mounted = format!("it: mounted at {at}");
    assert_report(start_at(&place, &first, &MOUNT), 0, &mounted);
    let rival = server.url("guest", "mountkeep-rival");
    let source = format!("//guest:@127.0.0.1:{}/mountkeep-place", server.port);
    let taken = format!("it: {at} is taken by {source}");
    assert_report(start_at(&place, &rival, &MOUNT), 1, &taken);
    assert_eq!(server.mounts(), [place]);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn refused_credentials_end_the_wait_and_mount_nothing() {
    let server = Server::started();
    let url = server.url("mountkeep-nobody", "mountkeep-private");
    let refused = "it: 127.0.0.1 refused the saved password; connect once in Finder and save it in the Keychain";
    assert_report(start(&url, &MOUNT), 1, refused);
    assert_eq!(server.mounts().len(), 0);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn two_programs_at_once_mount_a_share_once() {
    let server = Server::started();
    let url = server.url("guest", "mountkeep-twice");
    for program in [(); 2].map(|()| start(&url, &MOUNT)) {
        assert_report(program, 0, "it: mounted at /Volumes/mountkeep-twice");
    }
    assert_eq!(server.mounts().len(), 1);
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_status_never_waits_for_the_server_of_a_mounted_share() {
    let server = Server::started();
    let url = server.url("guest", "mountkeep-silent");
    let mounted = "it: mounted at /Volumes/mountkeep-silent";
    assert_report(start(&url, &MOUNT), 0, mounted);
    server.pause();
    let asked = Instant::now();
    let status = start(&url, &["status"]).wait_with_output();
    let answered = asked.elapsed();
    server.resume();
    let report = status.expect("a finished program").stdout;
    assert_eq!(String::from_utf8_lossy(&report).trim_end(), mounted);
    assert!(answered < Duration::from_secs(2));
}

#[test]
#[ignore = "needs Docker and the mountkeep-samba image"]
fn a_late_server_is_awaited_and_its_share_stays_mounted() {
    let server = Server::planned();
    let url = server.url("guest", "mountkeep-late");
    let mut waiting = start(&url, &MOUNT);
    std::thread::sleep(Duration::from_secs(2));
    let ended = waiting.try_wait().expect("a known state");
    assert_eq!(ended, None);
    server.start();
    let mounted = "it: mounted at /Volumes/mountkeep-late";
    assert_report(waiting, 0, mounted);
    assert_report(start(&url, &["mount"]), 0, mounted);
    assert_eq!(server.mounts(), [Path::new("/Volumes/mountkeep-late")]);
}
