//! The Spring Boot app: the configured jar built by the app's own Gradle build, then booted. Its
//! http suite and boot variants are the night run's.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use camino::Utf8Path;

use super::app_run::{AppRun, run_step};

pub const ASSEMBLE: &str = "scripts/consumers/targets/spring-boot/assemble.sh";

/// javac with every lint, and the redaction test, over what the app generated.
pub const SPRING_STATIC_CHECKS: &str = "scripts/consumers/targets/spring-boot/static-checks.sh";

/// The control route `scripts/consumers/served-app.ts` waits on.
const READY_PATH: &str = "/__seampact/hook-calls";

const READY_TIMEOUT: Duration = Duration::from_secs(120);
const READY_POLL: Duration = Duration::from_millis(250);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// How much of the server's output a failed boot quotes; the cause is at its end.
const QUOTED_LOG_LINES: usize = 60;

/// Assembles the app, runs its own tests and builds its jar, checks the generated code, then boots
/// the jar.
pub fn run_spring(run: &AppRun<'_>) -> anyhow::Result<()> {
    let version = binary_version(run)?;
    let app = run.work.join("app");
    let mut assemble = run.script(ASSEMBLE);

    // No variant: the configured app.
    assemble.arg(&app).args(["", "gradle"]);
    run_step("assemble the app", &mut assemble)?;

    let mut build = run.command(app.join("gradlew"));

    build
        .args(["--no-daemon", "test", "bootJar"])
        .arg(format!("-PseampactJvm={}", run.repository.join("jvm")))
        .arg(format!("-PseampactBinary={}", run.binary))
        .arg(format!("-Pversion={version}"))
        .current_dir(&app);
    run_step("gradlew test bootJar", &mut build)?;
    run.check_statically(SPRING_STATIC_CHECKS, &app, &["--no-daemon"])?;

    boot(run, &app.join("build/libs/consumer.jar"))
}

/// The version the app's build asks of the `jvm/` modules.
fn binary_version(run: &AppRun<'_>) -> anyhow::Result<String> {
    let binary = &run.binary;
    let output = run
        .command(binary)
        .arg("--version")
        .output()
        .with_context(|| format!("cannot start {binary}"))?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();

    if !output.status.success() || version.is_empty() {
        anyhow::bail!(
            "`{binary} --version` printed no version ({})",
            output.status
        );
    }

    Ok(version)
}

/// Starts the jar on a free port, waits until its control route answers, then stops it.
fn boot(run: &AppRun<'_>, jar: &Utf8Path) -> anyhow::Result<()> {
    let port = free_port().context("no free port for the jar")?;
    let log_path = run.work.join("consumer.log");
    let log = File::create(&log_path).with_context(|| format!("cannot create {log_path}"))?;
    let errors = log
        .try_clone()
        .with_context(|| format!("cannot share {log_path}"))?;
    let mut server = run
        .command("java")
        .args(["-jar", jar.as_str()])
        .arg(format!("--server.port={port}"))
        .arg("--server.address=127.0.0.1")
        .stdout(log)
        .stderr(errors)
        .spawn()
        .context("cannot start java")?;

    println!("ci app: boot {jar} on port {port}");

    let ready = wait_until_ready(&mut server, port);

    server.kill().context("cannot stop the jar")?;
    server.wait().context("cannot wait for the stopped jar")?;

    ready.with_context(|| format!("the end of its output:\n{}", end_of(&log_path)))?;

    println!("ci app: the jar answers {READY_PATH}");

    Ok(())
}

fn free_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;

    Ok(listener.local_addr()?.port())
}

fn wait_until_ready(server: &mut Child, port: u16) -> anyhow::Result<()> {
    let deadline = Instant::now() + READY_TIMEOUT;
    let mut last_problem = String::from("never asked");

    while Instant::now() < deadline {
        if let Some(status) = server.try_wait().context("cannot read the jar's state")? {
            anyhow::bail!("the jar stopped ({status}) before it answered {READY_PATH}");
        }

        match ask_control_route(port) {
            Ok(()) => return Ok(()),
            Err(problem) => last_problem = problem,
        }

        thread::sleep(READY_POLL);
    }

    anyhow::bail!(
        "the jar did not answer {READY_PATH} within {} s: {last_problem}",
        READY_TIMEOUT.as_secs()
    )
}

/// One request of the control route; the problem says why it is not yet a 200.
fn ask_control_route(port: u16) -> Result<(), String> {
    let status_line = status_line(port).map_err(|error| error.to_string())?;

    if status_line.split(' ').nth(1) == Some("200") {
        return Ok(());
    }

    Err(format!("it answered `{}`", status_line.trim_end()))
}

fn status_line(port: u16) -> std::io::Result<String> {
    let mut connection = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;

    connection.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    write!(
        connection,
        "GET {READY_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;

    let mut line = String::new();

    BufReader::new(connection).read_line(&mut line)?;

    Ok(line)
}

fn end_of(log: &Utf8Path) -> String {
    let bytes = match fs::read(log) {
        Ok(bytes) => bytes,
        Err(error) => return format!("cannot read {log}: {error}"),
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let first_quoted = lines.len().saturating_sub(QUOTED_LOG_LINES);

    lines
        .iter()
        .skip(first_quoted)
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serves one request with `status_line`, and answers the port.
    fn answering_once(status_line: &'static str) -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();

        thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();

            // The whole request, up to its empty line: closing on unread bytes breaks the client's pipe.
            let request = BufReader::new(&connection);
            let _headers = request
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .count();

            write!(connection, "{status_line}\r\nContent-Length: 0\r\n\r\n").unwrap();
        });

        port
    }

    #[test]
    fn only_a_200_of_the_control_route_is_ready() {
        let ready = ask_control_route(answering_once("HTTP/1.1 200 OK"));
        let failing = ask_control_route(answering_once("HTTP/1.1 503 Unavailable"));

        assert_eq!(ready, Ok(()));
        assert_eq!(
            failing,
            Err("it answered `HTTP/1.1 503 Unavailable`".to_owned())
        );
    }
}
