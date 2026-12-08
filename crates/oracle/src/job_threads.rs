//! Independent jobs run on a few threads, their results given in job order so a run's output never
//! depends on thread timing.

use std::env::{self, VarError};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, ScopedJoinHandle};

use crate::OracleError;

/// The variable that sets how many threads an oracle run uses.
pub const THREADS_VARIABLE: &str = "SEAMPACT_ORACLE_THREADS";

/// The threads a run uses without [`THREADS_VARIABLE`]: the machine is shared with other builds.
const DEFAULT_THREADS: NonZeroUsize = NonZeroUsize::new(4).unwrap();

/// The stack of a worker thread: the tools ran on the 8 MiB main thread before, and a spawned
/// thread has 2 MiB by default, too little for the deepest tool in a debug build.
pub const WORKER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// The thread cap `setting` (the value of [`THREADS_VARIABLE`]) names, the default when absent.
///
/// # Errors
///
/// A usage error when the setting is not a whole number of at least one.
pub(crate) fn thread_cap(setting: Option<&str>) -> Result<NonZeroUsize, OracleError> {
    let Some(text) = setting else {
        return Ok(DEFAULT_THREADS);
    };

    match text.trim().parse::<NonZeroUsize>() {
        Ok(cap) => Ok(cap),
        Err(_) => Err(OracleError::Usage {
            problem: format!(
                "{THREADS_VARIABLE} is {text:?}: set it to a whole number of at least 1, or unset it"
            ),
        }),
    }
}

/// The thread cap of the process environment: [`THREADS_VARIABLE`], 4 when it is not set.
///
/// # Errors
///
/// A usage error when [`THREADS_VARIABLE`] is not UTF-8 or not a whole number of at least one.
pub fn thread_cap_from_environment() -> Result<NonZeroUsize, OracleError> {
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

/// Runs `run` on every job with at most `thread_cap` threads and gives the results in job order.
///
/// Threads claim the jobs by ascending `start_rank` (ties in job order), so the slowest jobs can
/// start first.
///
/// # Errors
///
/// When a thread cannot be started or a job panicked.
pub(crate) fn run_in_job_order<Job, Output>(
    jobs: &[Job],
    thread_cap: NonZeroUsize,
    start_rank: impl Fn(&Job) -> usize,
    run: impl Fn(&Job) -> Output + Sync,
) -> Result<Vec<Output>, OracleError>
where
    Job: Sync,
    Output: Send,
{
    let mut claim_order: Vec<(usize, &Job)> = jobs.iter().enumerate().collect();

    claim_order.sort_by_key(|(_, job)| start_rank(job));

    let next_claim = AtomicUsize::new(0);
    let worker_count = thread_cap.get().min(jobs.len());

    let finished_by_worker: Vec<Vec<(usize, Output)>> = thread::scope(|scope| {
        let workers = (0..worker_count)
            .map(|_| {
                thread::Builder::new()
                    .name("oracle-tool".to_owned())
                    .stack_size(WORKER_STACK_BYTES)
                    .spawn_scoped(scope, || {
                        let mut finished = Vec::new();

                        while let Some((index, job)) = claim(&claim_order, &next_claim) {
                            finished.push((index, run(job)));
                        }

                        finished
                    })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|source| OracleError::Thread { source })?;

        // Every worker is joined before the first panic is reported: a handle dropped unjoined
        // after a panic would make the scope itself panic.
        let joined: Vec<_> = workers.into_iter().map(ScopedJoinHandle::join).collect();

        joined
            .into_iter()
            .map(|worker| worker.map_err(|_| OracleError::WorkerPanicked))
            .collect::<Result<Vec<_>, _>>()
    })?;

    let mut finished: Vec<(usize, Output)> = finished_by_worker.into_iter().flatten().collect();

    finished.sort_by_key(|(index, _)| *index);

    Ok(finished.into_iter().map(|(_, output)| output).collect())
}

/// The next unclaimed job and its index in the job list, `None` once every job is claimed.
fn claim<'jobs, Job>(
    claim_order: &[(usize, &'jobs Job)],
    next_claim: &AtomicUsize,
) -> Option<(usize, &'jobs Job)> {
    let position = next_claim.fetch_add(1, Ordering::Relaxed);

    claim_order.get(position).copied()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    fn cap(threads: usize) -> NonZeroUsize {
        NonZeroUsize::new(threads).unwrap()
    }

    #[test]
    fn the_cap_defaults_and_reads_a_whole_number() {
        assert_eq!(thread_cap(None).unwrap(), DEFAULT_THREADS);
        assert_eq!(thread_cap(Some("2")).unwrap().get(), 2);
        assert_eq!(thread_cap(Some(" 8 ")).unwrap().get(), 8);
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
        let results = run_in_job_order(
            &jobs,
            cap(4),
            |_| 0,
            |job| {
                thread::sleep(Duration::from_millis((12 - job) * 3));

                job * 10
            },
        )
        .unwrap();

        let expected: Vec<u64> = jobs.iter().map(|job| job * 10).collect();

        assert_eq!(results, expected);
    }

    #[test]
    fn a_single_thread_claims_the_lowest_rank_first_and_still_answers_in_job_order() {
        let jobs = [30_u8, 10, 20];
        let claimed = Mutex::new(Vec::new());

        let results = run_in_job_order(
            &jobs,
            cap(1),
            |job| usize::from(*job),
            |job| {
                claimed.lock().unwrap().push(*job);

                *job
            },
        )
        .unwrap();

        assert_eq!(*claimed.lock().unwrap(), vec![10, 20, 30]);
        assert_eq!(results, vec![30, 10, 20]);
    }

    #[test]
    fn a_cap_above_the_job_count_and_no_job_both_run() {
        let jobs = [1_u8, 2];

        assert_eq!(
            run_in_job_order(&jobs, cap(16), |_| 0, |job| *job).unwrap(),
            vec![1, 2]
        );
        assert_eq!(
            run_in_job_order(&[] as &[u8], cap(4), |_| 0, |job| *job).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn panicking_jobs_give_an_error_even_when_several_workers_panic() {
        let jobs: Vec<u8> = (0..6).collect();

        let result = run_in_job_order(&jobs, cap(3), |_| 0, |_| -> u8 { panic!("a job fails") });

        assert!(
            matches!(result, Err(OracleError::WorkerPanicked)),
            "{result:?}"
        );
    }
}
