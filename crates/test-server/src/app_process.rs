//! A sample app started with a boot variant, its two output streams read while it runs.

use std::borrow::Cow;
use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use camino::Utf8Path;

use crate::boot_expectation::BootVariant;

/// The environment variable a sample app reads the variant it starts as from.
pub const BOOT_VARIANT_VARIABLE: &str = "SEAMPACT_SUITE_BOOT_VARIANT";

/// How long a start may take: a whole boot, or a variant app until it serves.
pub const DEFAULT_APP_TIMEOUT: Duration = Duration::from_secs(60);

/// A failed start is told by the end of the output, where the app prints the cause.
const QUOTED_OUTPUT_UNITS: usize = 1500;
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// How long an app asked to stop may take before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// How long the output of an exited app may stay open, held by a process it left behind.
const OUTPUT_GRACE: Duration = Duration::from_secs(1);

/// The command that starts the sample app.
#[derive(Debug, Clone, Copy)]
pub struct AppCommand<'run> {
    /// The program to run.
    pub program: &'run str,
    /// Its arguments.
    pub arguments: &'run [String],
    /// Where it runs.
    pub working_directory: &'run Utf8Path,
    /// How long one start may take.
    pub start_timeout: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputStream {
    Stdout,
    Stderr,
}

/// One line an app wrote, its line end included.
#[derive(Debug)]
pub(crate) struct OutputLine {
    pub(crate) stream: OutputStream,
    pub(crate) bytes: Vec<u8>,
}

/// How watching an app ended.
#[derive(Debug)]
pub(crate) enum AppEvent<Found> {
    /// A line answered what the watcher looked for.
    Found(Found),
    /// The app exited, its output read to the end.
    Exited(ExitStatus),
    /// Neither, in time.
    TimedOut,
}

/// A started app; [`AppProcess::stop`] ends it.
#[derive(Debug)]
pub(crate) struct AppProcess {
    child: Child,
    output: Receiver<io::Result<OutputLine>>,
}

impl AppProcess {
    pub(crate) fn start(command: &AppCommand<'_>, variant: BootVariant) -> io::Result<Self> {
        let mut child = Command::new(command.program)
            .args(command.arguments)
            .current_dir(command.working_directory)
            .env(BOOT_VARIANT_VARIABLE, variant.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (sender, output) = mpsc::channel();
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            child.kill()?;
            child.wait()?;

            return Err(io::Error::other("the app's output streams are not piped"));
        };

        forward_lines(stdout, OutputStream::Stdout, sender.clone());
        forward_lines(stderr, OutputStream::Stderr, sender);

        Ok(Self { child, output })
    }

    /// Hands each line to `on_line` until it finds something, the app exits or `deadline` passes.
    pub(crate) fn watch<Found>(
        &mut self,
        deadline: Instant,
        mut on_line: impl FnMut(OutputLine) -> Option<Found>,
    ) -> io::Result<AppEvent<Found>> {
        let mut exit_seen_at = None;

        loop {
            let output_closed = loop {
                match self.output.try_recv() {
                    Ok(line) => {
                        if let Some(found) = on_line(line?) {
                            return Ok(AppEvent::Found(found));
                        }
                    }
                    Err(TryRecvError::Empty) => break false,
                    Err(TryRecvError::Disconnected) => break true,
                }

                if Instant::now() >= deadline {
                    break false;
                }
            };

            if let Some(status) = self.child.try_wait()? {
                let exit_seen_at = *exit_seen_at.get_or_insert_with(Instant::now);

                if output_closed || exit_seen_at.elapsed() >= OUTPUT_GRACE {
                    return Ok(AppEvent::Exited(status));
                }
            }

            if Instant::now() >= deadline {
                return Ok(AppEvent::TimedOut);
            }

            thread::sleep(POLL_INTERVAL);
        }
    }

    /// Asks the app to stop, kills it when it has not within the grace, and reaps it.
    pub(crate) fn stop(mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }

        if asked_to_stop(&self.child) {
            let deadline = Instant::now() + STOP_GRACE;

            while Instant::now() < deadline {
                if self.child.try_wait()?.is_some() {
                    return Ok(());
                }

                thread::sleep(POLL_INTERVAL);
            }
        }

        self.child.kill()?;
        self.child.wait()?;

        Ok(())
    }
}

/// Sends SIGTERM, which a package runner forwards to the app it wraps; `false` where it cannot be
/// sent, and the app is killed.
#[cfg(unix)]
fn asked_to_stop(child: &Child) -> bool {
    // The `kill` of the shell: the standard library only sends SIGKILL.
    Command::new("sh")
        .args(["-c", "kill \"$1\"", "sh", &child.id().to_string()])
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(not(unix))]
fn asked_to_stop(_child: &Child) -> bool {
    false
}

fn forward_lines(
    source: impl Read + Send + 'static,
    stream: OutputStream,
    sender: Sender<io::Result<OutputLine>>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(source);

        loop {
            let mut bytes = Vec::new();
            let line = match reader.read_until(b'\n', &mut bytes) {
                Ok(0) => return,
                Ok(_) => Ok(OutputLine { stream, bytes }),
                Err(error) => Err(error),
            };
            let failed = line.is_err();

            // Once nobody listens the stream is still read, so the app never blocks on a full pipe.
            let _ = sender.send(line);

            if failed {
                return;
            }
        }
    });
}

/// The end of `output` a failure quotes, counted in UTF-16 code units as `text.slice(-n)` does; a
/// cut inside a surrogate pair writes U+FFFD.
pub(crate) fn output_tail(output: &str) -> Cow<'_, str> {
    let mut kept_units = 0;

    for (offset, character) in output.char_indices().rev() {
        kept_units += character.len_utf16();

        if kept_units > QUOTED_OUTPUT_UNITS {
            let Some(rest) = output.get(offset + character.len_utf8()..) else {
                return Cow::Borrowed(output);
            };

            if kept_units - character.len_utf16() < QUOTED_OUTPUT_UNITS {
                return Cow::Owned(format!("{}{rest}", char::REPLACEMENT_CHARACTER));
            }

            return Cow::Borrowed(rest);
        }
    }

    Cow::Borrowed(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_quotes_the_last_utf16_units_of_the_output() {
        let long = format!("start{}", "x".repeat(QUOTED_OUTPUT_UNITS));
        let cut_pair = format!("\u{1F600}{}", "x".repeat(QUOTED_OUTPUT_UNITS - 1));

        assert_eq!(output_tail("short"), "short");
        assert_eq!(output_tail(&long), "x".repeat(QUOTED_OUTPUT_UNITS));
        assert_eq!(
            output_tail(&cut_pair),
            format!("\u{FFFD}{}", "x".repeat(QUOTED_OUTPUT_UNITS - 1))
        );
    }
}
