//! Redis storage of the current status of each job.

use chrono::Utc;
use contracts::NotificationStatus;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use uuid::Uuid;

use crate::common::error::Result;
use crate::modules::jobs::service::{CLAIM_LEASE_MS, Claim, JobStore};

/// Seconds a job's status key lives after its last update.
const TTL_SECS: i64 = 86_400;

/// Creates the record if missing. ARGV: now_ms, ttl_secs, lease_ms, updated_at.
/// Returns 0 when created, 1 when it exists, is not enqueued and its claim is older than the
/// lease, 2 when enqueued, 3 when not enqueued but the claim is still within the lease.
const CLAIM_LUA: &str = r#"
if redis.call('EXISTS', KEYS[1]) == 0 then
  redis.call('HSET', KEYS[1], 'status', 'queued', 'attempt', '1', 'updated_at', ARGV[4], 'enqueued', '0', 'claimed_at', ARGV[1])
  redis.call('EXPIRE', KEYS[1], ARGV[2])
  return 0
end
if redis.call('HGET', KEYS[1], 'enqueued') == '1' then
  return 2
end
local claimed = tonumber(redis.call('HGET', KEYS[1], 'claimed_at')) or 0
if tonumber(ARGV[1]) - claimed < tonumber(ARGV[3]) then
  return 3
end
return 1
"#;

/// Re-queues an unstarted job: only when status is queued and attempt is 1, refreshes claimed_at
/// (ARGV[1]) and updated_at (ARGV[2]). Returns 1 when applied, 0 when the job has moved on.
const REQUEUE_LUA: &str = r#"
if redis.call('HGET', KEYS[1], 'status') == 'queued' and redis.call('HGET', KEYS[1], 'attempt') == '1' then
  redis.call('HSET', KEYS[1], 'claimed_at', ARGV[1], 'updated_at', ARGV[2])
  return 1
end
return 0
"#;

/// Resets a queued record for attempt ARGV[1] back to running for attempt ARGV[2]; only applies
/// while the record is still queued at ARGV[1]. Returns 1 when applied, 0 otherwise.
const RESET_LUA: &str = r#"
if redis.call('HGET', KEYS[1], 'status') == 'queued' and redis.call('HGET', KEYS[1], 'attempt') == ARGV[1] then
  redis.call('HSET', KEYS[1], 'status', 'running', 'attempt', ARGV[2], 'updated_at', ARGV[3])
  return 1
end
return 0
"#;

/// Moves the record to running for attempt ARGV[1] unless terminal or a later attempt is stored.
/// Returns 1 when claimed, 0 otherwise.
const BEGIN_RUN_LUA: &str = r#"
local st = redis.call('HGET', KEYS[1], 'status')
if st == 'succeeded' or st == 'failed' then
  return 0
end
local stored = tonumber(redis.call('HGET', KEYS[1], 'attempt')) or 0
if stored > tonumber(ARGV[1]) then
  return 0
end
redis.call('HSET', KEYS[1], 'status', 'running', 'attempt', ARGV[1], 'updated_at', ARGV[2])
redis.call('EXPIRE', KEYS[1], ARGV[3])
return 1
"#;

/// Job status stored as hash `notification:job:<job_id>` with `status`, `attempt`, `updated_at`.
#[derive(Clone)]
pub struct RedisJobStore {
    conn: ConnectionManager,
}

impl RedisJobStore {
    /// Wraps an auto-reconnecting Redis connection.
    pub fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

/// Redis key holding the status hash of `job_id`.
pub fn key(job_id: Uuid) -> String {
    format!("notification:job:{job_id}")
}

/// Stored text for `status`.
pub fn status_str(status: NotificationStatus) -> &'static str {
    match status {
        NotificationStatus::Queued => "queued",
        NotificationStatus::Running => "running",
        NotificationStatus::Succeeded => "succeeded",
        NotificationStatus::Failed => "failed",
        NotificationStatus::Unknown => "unknown",
    }
}

/// Parses stored status text; `None` for anything unrecognized.
pub fn parse_status(s: &str) -> Option<NotificationStatus> {
    match s {
        "queued" => Some(NotificationStatus::Queued),
        "running" => Some(NotificationStatus::Running),
        "succeeded" => Some(NotificationStatus::Succeeded),
        "failed" => Some(NotificationStatus::Failed),
        _ => None,
    }
}

impl JobStore for RedisJobStore {
    async fn claim(&self, job_id: Uuid) -> Result<Claim> {
        let mut conn = self.conn.clone();
        let code: i64 = redis::Script::new(CLAIM_LUA)
            .key(key(job_id))
            .arg(Utc::now().timestamp_millis())
            .arg(TTL_SECS)
            .arg(CLAIM_LEASE_MS)
            .arg(Utc::now().to_rfc3339())
            .invoke_async(&mut conn)
            .await?;
        Ok(match code {
            0 => Claim::Created,
            1 => Claim::Pending,
            3 => Claim::InProgress,
            _ => Claim::Enqueued,
        })
    }

    async fn requeue_if_unstarted(&self, job_id: Uuid) -> Result<bool> {
        let mut conn = self.conn.clone();
        let applied: i64 = redis::Script::new(REQUEUE_LUA)
            .key(key(job_id))
            .arg(Utc::now().timestamp_millis())
            .arg(Utc::now().to_rfc3339())
            .invoke_async(&mut conn)
            .await?;
        Ok(applied == 1)
    }

    async fn reset_if_queued(
        &self,
        job_id: Uuid,
        queued_attempt: u32,
        running_attempt: u32,
    ) -> Result<bool> {
        let mut conn = self.conn.clone();
        let applied: i64 = redis::Script::new(RESET_LUA)
            .key(key(job_id))
            .arg(queued_attempt)
            .arg(running_attempt)
            .arg(Utc::now().to_rfc3339())
            .invoke_async(&mut conn)
            .await?;
        Ok(applied == 1)
    }

    async fn mark_enqueued(&self, job_id: Uuid) -> Result<()> {
        let mut conn = self.conn.clone();
        let key = key(job_id);
        redis::pipe()
            .atomic()
            .hset(&key, "enqueued", "1")
            .ignore()
            .expire(&key, TTL_SECS)
            .ignore()
            .query_async::<()>(&mut conn)
            .await?;
        Ok(())
    }

    async fn begin_run(&self, job_id: Uuid, attempt: u32) -> Result<bool> {
        let mut conn = self.conn.clone();
        let claimed: i64 = redis::Script::new(BEGIN_RUN_LUA)
            .key(key(job_id))
            .arg(attempt)
            .arg(Utc::now().to_rfc3339())
            .arg(TTL_SECS)
            .invoke_async(&mut conn)
            .await?;
        Ok(claimed == 1)
    }

    async fn set_status(
        &self,
        job_id: Uuid,
        status: NotificationStatus,
        attempt: u32,
    ) -> Result<()> {
        let mut conn = self.conn.clone();
        let key = key(job_id);
        let fields = [
            ("status", status_str(status).to_owned()),
            ("attempt", attempt.to_string()),
            ("updated_at", Utc::now().to_rfc3339()),
        ];
        redis::pipe()
            .atomic()
            .hset_multiple(&key, &fields)
            .ignore()
            .expire(&key, TTL_SECS)
            .ignore()
            .query_async::<()>(&mut conn)
            .await?;
        Ok(())
    }

    async fn clear(&self, job_id: Uuid) -> Result<()> {
        let mut conn = self.conn.clone();
        let _: () = conn.del(key(job_id)).await?;
        Ok(())
    }

    async fn get_status(&self, job_id: Uuid) -> Result<Option<(NotificationStatus, u32)>> {
        let mut conn = self.conn.clone();
        let (status, attempt): (Option<String>, Option<u32>) = redis::cmd("HMGET")
            .arg(key(job_id))
            .arg("status")
            .arg("attempt")
            .query_async(&mut conn)
            .await?;
        Ok(status
            .as_deref()
            .and_then(parse_status)
            .map(|st| (st, attempt.unwrap_or(0))))
    }
}

#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
