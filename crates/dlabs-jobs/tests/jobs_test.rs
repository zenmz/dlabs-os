#![allow(clippy::unwrap_used)]

use dlabs_db::TestDatabase;
use dlabs_jobs::{init_jobs_table, EnqueueOptions, JobQueue, WorkerPool};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

async fn setup_test_queue() -> (JobQueue, TestDatabase) {
    let test_db = TestDatabase::create("", None).await.unwrap();
    init_jobs_table(test_db.pool()).await.unwrap();
    (JobQueue::new(test_db.pool().clone()), test_db)
}

#[tokio::test]
async fn test_job_enqueue_claim_and_complete() {
    let (queue, _db) = setup_test_queue().await;

    let id = queue
        .enqueue(
            "send_email",
            r#"{"to": "alice@example.com"}"#,
            EnqueueOptions::default(),
        )
        .await
        .unwrap()
        .unwrap();

    assert!(id > 0);

    // Claim
    let job = queue.claim("default", 60).await.unwrap().unwrap();
    assert_eq!(job.id, id);
    assert_eq!(job.job_type, "send_email");
    assert_eq!(job.attempts, 1);
    assert_eq!(job.status, "reserved");

    // Complete
    queue.complete(job.id).await.unwrap();

    let fetched = queue.get_job(job.id).await.unwrap().unwrap();
    assert_eq!(fetched.status, "completed");

    // No more pending jobs
    let next = queue.claim("default", 60).await.unwrap();
    assert!(next.is_none());
}

#[tokio::test]
async fn test_job_retry_backoff_and_permanent_failure() {
    let (queue, _db) = setup_test_queue().await;

    let id = queue
        .enqueue(
            "process_data",
            r#"{"items": 5}"#,
            EnqueueOptions {
                max_attempts: Some(2),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

    // First attempt fails -> retried
    let job1 = queue.claim("default", 60).await.unwrap().unwrap();
    assert_eq!(job1.attempts, 1);

    let will_retry = queue.fail(id, "network error", 2).await.unwrap();
    assert!(will_retry);

    let job_state1 = queue.get_job(id).await.unwrap().unwrap();
    assert_eq!(job_state1.status, "pending");
    assert_eq!(job_state1.last_error.as_deref(), Some("network error"));

    // Advance time or set available_at to 0 to simulate backoff elapse
    sqlx::query("UPDATE core_jobs SET available_at = 0 WHERE id = ?")
        .bind(id)
        .execute(queue.pool().inner())
        .await
        .unwrap();

    // Second attempt fails -> max_attempts reached -> permanent failure
    let job2 = queue.claim("default", 60).await.unwrap().unwrap();
    assert_eq!(job2.attempts, 2);

    let will_retry2 = queue.fail(id, "fatal error", 2).await.unwrap();
    assert!(!will_retry2);

    let job_state2 = queue.get_job(id).await.unwrap().unwrap();
    assert_eq!(job_state2.status, "failed");
    assert_eq!(job_state2.last_error.as_deref(), Some("fatal error"));
}

#[tokio::test]
async fn test_job_unique_key_deduplication() {
    let (queue, _db) = setup_test_queue().await;

    let id1 = queue
        .enqueue(
            "sync_peer",
            r#"{"peer": "node-1"}"#,
            EnqueueOptions {
                unique_key: Some("sync:node-1".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

    // Duplicate enqueue with same key while pending returns existing id
    let id2 = queue
        .enqueue(
            "sync_peer",
            r#"{"peer": "node-1"}"#,
            EnqueueOptions {
                unique_key: Some("sync:node-1".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();

    assert_eq!(id1, id2);

    let stats = queue.get_stats().await.unwrap();
    assert_eq!(stats.total, 1);
    assert_eq!(stats.pending, 1);
}

#[tokio::test]
async fn test_worker_crash_visibility_timeout_recovery() {
    let (queue, _db) = setup_test_queue().await;

    let id = queue
        .enqueue("heavy_task", "{}", EnqueueOptions::default())
        .await
        .unwrap()
        .unwrap();

    // Worker 1 claims job with 1 second visibility timeout
    let job = queue.claim("default", 1).await.unwrap().unwrap();
    assert_eq!(job.id, id);
    assert_eq!(job.attempts, 1);

    // Immediately claiming should yield nothing because it is reserved
    let nothing = queue.claim("default", 1).await.unwrap();
    assert!(nothing.is_none());

    // Worker 1 simulated crash: process died, never called complete or fail.
    // Artificially age the reserved_at to simulate timeout passing
    sqlx::query("UPDATE core_jobs SET reserved_at = reserved_at - 10 WHERE id = ?")
        .bind(id)
        .execute(queue.pool().inner())
        .await
        .unwrap();

    // Worker 2 (or restarted server) claims: visibility timeout expired -> successfully re-claimed!
    let reclaimed = queue.claim("default", 1).await.unwrap().unwrap();
    assert_eq!(reclaimed.id, id);
    assert_eq!(reclaimed.attempts, 2);

    queue.complete(id).await.unwrap();
}

#[tokio::test]
async fn test_worker_pool_execution() {
    let (queue, _db) = setup_test_queue().await;
    let pool = WorkerPool::new(queue.clone());

    let counter = Arc::new(AtomicUsize::new(0));
    let counter_clone = counter.clone();

    pool.register_fn("increment", move |_job| {
        let c = counter_clone.clone();
        async move {
            c.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    })
    .await;

    for _ in 0..5 {
        queue
            .enqueue("increment", "{}", EnqueueOptions::default())
            .await
            .unwrap();
    }

    let handles = pool.start(2, Duration::from_millis(20));

    tokio::time::sleep(Duration::from_millis(300)).await;
    pool.stop();

    for h in handles {
        h.abort();
    }

    assert_eq!(counter.load(Ordering::SeqCst), 5);

    let stats = queue.get_stats().await.unwrap();
    assert_eq!(stats.completed, 5);
    assert_eq!(stats.pending, 0);
}

#[tokio::test]
async fn test_admin_list_and_stats() {
    let (queue, _db) = setup_test_queue().await;

    let id1 = queue.enqueue("task-1", "{}", EnqueueOptions::default()).await.unwrap().unwrap();
    let _id2 = queue.enqueue("task-2", "{}", EnqueueOptions::default()).await.unwrap().unwrap();
    let claimed = queue.claim("default", 60).await.unwrap().unwrap();
    assert_eq!(claimed.id, id1);
    queue.complete(id1).await.unwrap();

    let list = queue.list_jobs(10, 0).await.unwrap();
    assert_eq!(list.len(), 2);

    let stats = queue.get_stats().await.unwrap();
    assert_eq!(stats.total, 2);
    assert_eq!(stats.completed, 1);
    assert_eq!(stats.pending, 1);
}
