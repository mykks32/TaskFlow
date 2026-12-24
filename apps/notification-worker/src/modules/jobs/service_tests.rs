//! Unit tests for `service.rs`; compiled only by `cargo test`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;
use crate::modules::jobs::entity::KIND_TASK_ASSIGNED;
use crate::modules::notifier::service::{FailFirst, LogNotifier};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Sent {
    Job(u32),
    Delayed(u32, Duration),
    Status(NotificationStatus, u32, Option<String>),
}

#[derive(Debug, Clone, Copy)]
struct Rec {
    status: NotificationStatus,
    attempt: u32,
    enqueued: bool,
    claimed_ms: u64,
}

#[derive(Default, Clone)]
struct Fake {
    sent: Arc<Mutex<Vec<Sent>>>,
    store: Arc<Mutex<HashMap<Uuid, Rec>>>,
    fail_publish_job: Arc<Mutex<bool>>,
    now_ms: Arc<Mutex<u64>>,
}

impl Fake {
    fn advance(&self, ms: u64) {
        *self.now_ms.lock().unwrap() += ms;
    }

    fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }

    fn statuses(&self) -> Vec<(NotificationStatus, u32, Option<String>)> {
        self.sent()
            .into_iter()
            .filter_map(|s| match s {
                Sent::Status(a, b, c) => Some((a, b, c)),
                _ => None,
            })
            .collect()
    }
}

impl JobBroker for Fake {
    async fn publish_job(&self, job: &NotificationJob) -> Result<()> {
        if *self.fail_publish_job.lock().unwrap() {
            return Err(AppError::Broker("down".into()));
        }
        self.sent.lock().unwrap().push(Sent::Job(job.attempt));
        Ok(())
    }
    async fn publish_delayed(&self, job: &NotificationJob, delay: Duration) -> Result<()> {
        self.sent
            .lock()
            .unwrap()
            .push(Sent::Delayed(job.attempt, delay));
        Ok(())
    }
    async fn publish_status(&self, e: &NotificationJobEvent) -> Result<()> {
        self.sent
            .lock()
            .unwrap()
            .push(Sent::Status(e.status, e.attempt, e.error.clone()));
        Ok(())
    }
}

impl JobStore for Fake {
    async fn claim(&self, id: Uuid) -> Result<Claim> {
        let now = *self.now_ms.lock().unwrap();
        let mut m = self.store.lock().unwrap();
        match m.get(&id) {
            None => {
                m.insert(
                    id,
                    Rec {
                        status: NotificationStatus::Queued,
                        attempt: 1,
                        enqueued: false,
                        claimed_ms: now,
                    },
                );
                Ok(Claim::Created)
            }
            Some(r) if r.enqueued => Ok(Claim::Enqueued),
            Some(r) if now - r.claimed_ms < CLAIM_LEASE_MS => Ok(Claim::InProgress),
            Some(_) => Ok(Claim::Pending),
        }
    }
    async fn requeue_if_unstarted(&self, id: Uuid) -> Result<bool> {
        let now = *self.now_ms.lock().unwrap();
        let mut m = self.store.lock().unwrap();
        match m.get_mut(&id) {
            Some(r) if r.status == NotificationStatus::Queued && r.attempt == 1 => {
                r.claimed_ms = now;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    async fn reset_if_queued(&self, id: Uuid, queued: u32, running: u32) -> Result<bool> {
        let mut m = self.store.lock().unwrap();
        match m.get_mut(&id) {
            Some(r) if r.status == NotificationStatus::Queued && r.attempt == queued => {
                r.status = NotificationStatus::Running;
                r.attempt = running;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    async fn mark_enqueued(&self, id: Uuid) -> Result<()> {
        if let Some(r) = self.store.lock().unwrap().get_mut(&id) {
            r.enqueued = true;
        }
        Ok(())
    }
    async fn begin_run(&self, id: Uuid, attempt: u32) -> Result<bool> {
        let mut m = self.store.lock().unwrap();
        let enqueued = m.get(&id).is_some_and(|r| r.enqueued);
        if let Some(r) = m.get(&id) {
            let terminal = matches!(
                r.status,
                NotificationStatus::Succeeded | NotificationStatus::Failed
            );
            if terminal || r.attempt > attempt {
                return Ok(false);
            }
        }
        m.insert(
            id,
            Rec {
                status: NotificationStatus::Running,
                attempt,
                enqueued,
                claimed_ms: 0,
            },
        );
        Ok(true)
    }
    async fn set_status(&self, id: Uuid, s: NotificationStatus, a: u32) -> Result<()> {
        let mut m = self.store.lock().unwrap();
        let enqueued = m.get(&id).is_some_and(|r| r.enqueued);
        m.insert(
            id,
            Rec {
                status: s,
                attempt: a,
                enqueued,
                claimed_ms: 0,
            },
        );
        Ok(())
    }
    async fn clear(&self, id: Uuid) -> Result<()> {
        self.store.lock().unwrap().remove(&id);
        Ok(())
    }
    async fn get_status(&self, id: Uuid) -> Result<Option<(NotificationStatus, u32)>> {
        Ok(self
            .store
            .lock()
            .unwrap()
            .get(&id)
            .map(|r| (r.status, r.attempt)))
    }
}

fn job(attempt: u32, max_attempts: u32) -> NotificationJob {
    NotificationJob {
        job_id: Uuid::new_v4(),
        kind: KIND_TASK_ASSIGNED.into(),
        task_id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        recipient_id: Uuid::new_v4(),
        attempt,
        max_attempts,
        created_at: Utc::now(),
    }
}

fn failing(n: u32) -> FailFirst {
    FailFirst {
        inner: Arc::new(LogNotifier),
        n,
    }
}

#[tokio::test]
async fn plan_and_enqueue_announces_queued_before_publishing_the_job() {
    let f = Fake::default();
    let j = job(1, 6);
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    assert_eq!(
        f.sent(),
        vec![
            Sent::Status(NotificationStatus::Queued, 1, None),
            Sent::Job(1)
        ]
    );
}

#[tokio::test]
async fn plan_and_enqueue_skips_a_duplicate_event() {
    let f = Fake::default();
    let j = job(1, 6);
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    assert_eq!(f.sent().len(), 2);
}

#[tokio::test]
async fn run_job_succeeds_with_running_then_succeeded() {
    let f = Fake::default();
    let j = job(1, 6);
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    assert_eq!(
        f.statuses(),
        vec![
            (NotificationStatus::Running, 1, None),
            (NotificationStatus::Succeeded, 1, None)
        ]
    );
}

#[tokio::test]
async fn run_job_retries_then_succeeds_on_the_next_attempt() {
    let f = Fake::default();
    let n = failing(1);
    let j1 = job(1, 6);
    run_job(&f, &f, &n, &j1, 10).await.unwrap();
    let j2 = j1.with_attempt(2);
    run_job(&f, &f, &n, &j2, 10).await.unwrap();
    assert_eq!(
        f.sent(),
        vec![
            Sent::Status(NotificationStatus::Running, 1, None),
            Sent::Status(NotificationStatus::Queued, 2, Some("forced_failure".into())),
            Sent::Delayed(2, Duration::from_millis(10)),
            Sent::Status(NotificationStatus::Running, 2, None),
            Sent::Status(NotificationStatus::Succeeded, 2, None),
        ]
    );
}

#[tokio::test]
async fn run_job_fails_after_the_last_attempt() {
    let f = Fake::default();
    let n = failing(99);
    let j = job(3, 3);
    run_job(&f, &f, &n, &j, 10).await.unwrap();
    assert_eq!(
        f.statuses().last(),
        Some(&(
            NotificationStatus::Failed,
            3,
            Some("forced_failure".to_owned())
        ))
    );
    assert!(!f.sent().iter().any(|s| matches!(s, Sent::Delayed(..))));
}

#[tokio::test]
async fn run_job_skips_when_already_succeeded() {
    let f = Fake::default();
    let j = job(1, 6);
    f.set_status(j.job_id, NotificationStatus::Succeeded, 1)
        .await
        .unwrap();
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    assert!(f.sent().is_empty());
}

#[tokio::test]
async fn run_job_skips_when_already_failed() {
    let f = Fake::default();
    let j = job(1, 6);
    f.set_status(j.job_id, NotificationStatus::Failed, 1)
        .await
        .unwrap();
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    assert!(f.sent().is_empty());
}

#[tokio::test]
async fn plan_and_enqueue_clears_the_key_when_publish_job_fails() {
    let f = Fake::default();
    *f.fail_publish_job.lock().unwrap() = true;
    let j = job(1, 6);
    assert!(plan_and_enqueue(&f, &f, &j).await.is_err());
    assert!(f.get_status(j.job_id).await.unwrap().is_none());
    *f.fail_publish_job.lock().unwrap() = false;
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    assert!(f.sent().contains(&Sent::Job(1)));
}

#[tokio::test]
async fn plan_and_enqueue_twice_enqueues_once() {
    let f = Fake::default();
    let j = job(1, 6);
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    let jobs = f
        .sent()
        .iter()
        .filter(|s| matches!(s, Sent::Job(_)))
        .count();
    assert_eq!(jobs, 1);
}

#[tokio::test]
async fn plan_and_enqueue_publishes_again_when_record_exists_but_is_not_enqueued() {
    let f = Fake::default();
    let j = job(1, 6);
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::Created);
    f.advance(CLAIM_LEASE_MS + 1);
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    assert_eq!(
        f.sent(),
        vec![
            Sent::Status(NotificationStatus::Queued, 1, None),
            Sent::Job(1)
        ]
    );
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::Enqueued);
}

#[tokio::test]
async fn run_job_skips_a_stale_attempt_after_a_later_one_is_queued() {
    let f = Fake::default();
    let j = job(1, 6);
    f.set_status(j.job_id, NotificationStatus::Queued, 2)
        .await
        .unwrap();
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    assert!(f.sent().is_empty());
}

#[tokio::test]
async fn run_job_reruns_the_same_attempt_after_a_crash() {
    let f = Fake::default();
    let j = job(2, 6);
    f.set_status(j.job_id, NotificationStatus::Running, 2)
        .await
        .unwrap();
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    assert_eq!(
        f.statuses().last().map(|s| s.0),
        Some(NotificationStatus::Succeeded)
    );
}

#[tokio::test]
async fn run_job_resets_to_running_when_the_delayed_publish_fails() {
    #[derive(Default, Clone)]
    struct NoDelay(Fake);
    impl JobBroker for NoDelay {
        async fn publish_job(&self, j: &NotificationJob) -> Result<()> {
            self.0.publish_job(j).await
        }
        async fn publish_delayed(&self, _: &NotificationJob, _: Duration) -> Result<()> {
            Err(AppError::Broker("down".into()))
        }
        async fn publish_status(&self, e: &NotificationJobEvent) -> Result<()> {
            self.0.publish_status(e).await
        }
    }
    let b = NoDelay::default();
    let j = job(1, 6);
    assert!(run_job(&b.0, &b, &failing(1), &j, 10).await.is_err());
    // The redelivered attempt 1 is not seen as stale, so it runs again.
    assert!(b.0.begin_run(j.job_id, 1).await.unwrap());
}

#[test]
fn sanitize_caps_max_attempts_at_the_workers_limit() {
    let Checked::Valid(j) = sanitize(job(1, 1000), 6) else {
        panic!("expected a valid job");
    };
    assert_eq!(j.max_attempts, 6);
}

#[test]
fn sanitize_rejects_attempt_zero_as_invalid() {
    assert_eq!(sanitize(job(0, 6), 6), Checked::Invalid);
}

#[test]
fn sanitize_marks_an_attempt_above_the_capped_maximum_as_exhausted() {
    assert!(matches!(sanitize(job(7, 1000), 6), Checked::Exhausted(_)));
}

#[test]
fn sanitize_keeps_a_valid_job_unchanged() {
    let j = job(3, 6);
    assert_eq!(sanitize(j.clone(), 6), Checked::Valid(j));
}

#[tokio::test]
async fn fail_exhausted_announces_failed_with_retries_exhausted() {
    let f = Fake::default();
    let j = job(7, 6);
    fail_exhausted(&f, &f, &j).await.unwrap();
    assert_eq!(
        f.statuses(),
        vec![(
            NotificationStatus::Failed,
            7,
            Some("retries_exhausted".to_owned())
        )]
    );
}

#[tokio::test]
async fn fail_exhausted_skips_a_terminal_job() {
    let f = Fake::default();
    let j = job(7, 6);
    f.set_status(j.job_id, NotificationStatus::Succeeded, 1)
        .await
        .unwrap();
    fail_exhausted(&f, &f, &j).await.unwrap();
    assert!(f.sent().is_empty());
}

#[tokio::test]
async fn fresh_claim_within_the_lease_is_in_progress() {
    let f = Fake::default();
    let j = job(1, 6);
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::Created);
    f.advance(CLAIM_LEASE_MS - 1);
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::InProgress);
    let err = plan_and_enqueue(&f, &f, &j).await.unwrap_err();
    assert!(matches!(err, AppError::InProgress));
    assert!(f.sent().is_empty());
}

#[tokio::test]
async fn pending_reannounce_is_refused_after_the_job_ran() {
    let f = Fake::default();
    let j = job(1, 6);
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::Created);
    run_job(&f, &f, &LogNotifier, &j, 10).await.unwrap();
    let before = f.sent().len();
    f.advance(CLAIM_LEASE_MS + 1);
    plan_and_enqueue(&f, &f, &j).await.unwrap();
    assert_eq!(f.sent().len(), before);
    assert_eq!(f.claim(j.job_id).await.unwrap(), Claim::Enqueued);
    assert_eq!(
        f.get_status(j.job_id).await.unwrap(),
        Some((NotificationStatus::Succeeded, 1))
    );
}

#[tokio::test]
async fn conditional_reset_is_refused_when_the_record_moved_on() {
    let f = Fake::default();
    let j = job(1, 6);
    f.set_status(j.job_id, NotificationStatus::Running, 2)
        .await
        .unwrap();
    assert!(!f.reset_if_queued(j.job_id, 2, 1).await.unwrap());
    assert_eq!(
        f.get_status(j.job_id).await.unwrap(),
        Some((NotificationStatus::Running, 2))
    );
}
