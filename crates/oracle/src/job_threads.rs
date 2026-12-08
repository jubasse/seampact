//! Independent jobs run on a few threads, their results given in job order so a run's output never
//! depends on thread timing.

use std::env::{self, VarError};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::OracleError;

/// The variable that sets how many tools run at the same time.
pub(crate) const THREADS_VARIABLE: &str = "SEAMPACT_ORACLE_THREADS";

/// The threads a run uses without [`THREADS_VARIABLE`]: the machine is shared with other builds.
const DEFAULT_THREADS: usize = 4;

/// The thread cap `setting` (the value of [`THREADS_VARIABLE`]) names, the default when absent.
///
/// # Errors
///
/// A usage error when the setting is not a whole number of at least one.
pub(crate) fn thread_cap(setting: Option<&str>) -> Result<usize, OracleError> {
    let Some(text) = setting else {
        return Ok(DEFAULT_THREADS);
    };

    match text.trim().parse::<usize>() {
        Ok(cap) if cap > 0 => Ok(cap),
        _ => Err(OracleError::Usage {
            problem: format!(
                "{THREADS_VARIABLE} is {text:?}: set it to a whole number of at least 1, or unset it"
            ),
        }),
    }
}

/// The thread cap of the process environment.
///
/// # Errors
///
/// A usage error when [`THREADS_VARIABLE`] is not UTF-8 or not a whole number of at least one.
pub(crate) fn thread_cap_from_environment() -> Result<usize, OracleError> {
    match env::var(THREADS_VARIABLE) {
        Ok(setting) => thread_cap(Some(&setting)),
        Err(VarError::NotPresent) => thread_cap(None),
        Err(VarError::NotUnicode(_)) => Err(OracleError::Usage {
            problem: format!(
                "{THREADS_VARIABLE} is not UTF-8: set it to a whole number or unset it"
            ),
        }),
    }
}

/// Runs `run` on every job with at most `thread_cap` threads, claiming jobs in order, and gives
/// the results in job order.
///
/// # Errors
///
/// When a thread cannot be started or a job panicked.
pub(crate) fn run_in_job_order<Job, Output>(
    jobs: &[Job],
    thread_cap: usize,
    run: impl Fn(&Job) -> Output + Sync,
) -> Result<Vec<Output>, OracleError>
where
    Job: Sync,
    Output: Send,
{
    let next_job = AtomicUsize::new(0);
    let worker_count = thread_cap.min(jobs.len());

    let finished_by_worker: Vec<Vec<(usize, Output)>> = thread::scope(|scope| {
        let workers = (0..worker_count)
            .map(|_| {
                thread::Builder::new()
                    .name("oracle-tool".to_owned())
                    .spawn_scoped(scope, || {
                        let mut finished = Vec::new();

                        while let Some((index, job)) = claim(jobs, &next_job) {
                            finished.push((index, run(job)));
                        }

                        finished
                    })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|source| OracleError::Thread { source })?;

        workers
            .into_iter()
            .map(|worker| worker.join().map_err(|_| OracleError::WorkerPanicked))
            .collect::<Result<Vec<_>, _>>()
    })?;

    let mut finished: Vec<(usize, Output)> = finished_by_worker.into_iter().flatten().collect();

    finished.sort_by_key(|(index, _)| *index);

    Ok(finished.into_iter().map(|(_, output)| output).collect())
}

/// The next unclaimed job and its index, `None` once every job is claimed.
fn claim<'jobs, Job>(jobs: &'jobs [Job], next_job: &AtomicUsize) -> Option<(usize, &'jobs Job)> {
    let index = next_job.fetch_add(1, Ordering::Relaxed);

    jobs.get(index).map(|job| (index, job))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_cap_defaults_and_reads_a_whole_number() {
        assert_eq!(thread_cap(None).unwrap(), DEFAULT_THREADS);
        assert_eq!(thread_cap(Some("2")).unwrap(), 2);
        assert_eq!(thread_cap(Some(" 8 ")).unwrap(), 8);
    }

    #[test]
    fn the_cap_refuses_zero_and_text_with_the_variable_name() {
        for setting in ["0", "", "many", "-1", "2.5"] {
            let error = thread_cap(Some(setting)).unwrap_err();

            assert!(error.is_usage(), "setting {setting:?}");
            assert!(
                error.to_string().contains(THREADS_VARIABLE),
                "setting {setting:?}: {error}"
            );
        }
    }

    #[test]
    fn results_come_back_in_job_order_whatever_finishes_first() {
        let jobs: Vec<u64> = (0..12).collect();

        // The first jobs sleep longest, so they finish last.
        let results = run_in_job_order(&jobs, 4, |job| {
            thread::sleep(Duration::from_millis((12 - job) * 3));

            job * 10
        })
        .unwrap();

        let expected: Vec<u64> = jobs.iter().map(|job| job * 10).collect();

        assert_eq!(results, expected);
    }

    #[test]
    fn a_cap_above_the_job_count_and_no_job_both_run() {
        let jobs = [1_u8, 2];

        assert_eq!(run_in_job_order(&jobs, 16, |job| *job).unwrap(), vec![1, 2]);
        assert_eq!(
            run_in_job_order(&[] as &[u8], 4, |job| *job).unwrap(),
            Vec::<u8>::new()
        );
    }
}
