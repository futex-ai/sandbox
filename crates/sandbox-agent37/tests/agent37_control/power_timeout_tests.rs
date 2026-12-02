//! Sleep and start request timeouts with a held provider reply.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use tokio::{
    sync::Notify,
    time::{Instant, advance, sleep},
};

use super::{
    resumable_transition_tests::{ID, SLEEP, START, change, read},
    support::{Fixture, INSTANCE_ID, Reply, assertions::assert_requests, manual_time_from_start},
};

#[tokio::test(start_paused = true)]
async fn power_requests_wait_120_seconds_for_a_held_reply() {
    manual_time_from_start(async {
        for (route, source, goal) in [
            (SLEEP, "running", "sleeping"),
            (START, "sleeping", "running"),
        ] {
            let fixture = Fixture::start().await;
            fixture.server.reply(read(source));
            let disconnected = Arc::new(Notify::new());
            fixture.server.reply(
                Reply::json(200, json!({"id": INSTANCE_ID, "status": goal}))
                    .after(Some(Arc::new(Notify::new())))
                    .report_disconnect(Some(disconnected.clone())),
            );
            fixture.pacer.hold_waits();
            let started_at = Instant::now();
            let before = sleep(Duration::from_millis(119_999));
            let limit = sleep(Duration::from_secs(120));
            let operation = change(&fixture, route);
            tokio::pin!(operation);
            tokio::select! {
                result = &mut operation => panic!("{route} settled before its request: {result:?}"),
                () = fixture.server.wait_requests(2) => {}
            }
            assert_eq!(
                Instant::now(),
                started_at,
                "{route} started after virtual time zero"
            );

            advance(Duration::from_millis(119_999)).await;
            before.await;
            assert!(
                futures_util::poll!(&mut operation).is_pending(),
                "{route} settled before 120 seconds"
            );
            assert!(
                fixture.pacer.waits().is_empty(),
                "{route} ended its exchange before 120 seconds"
            );

            advance(Duration::from_millis(1)).await;
            limit.await;
            assert!(
                futures_util::poll!(&mut operation).is_pending(),
                "{route} settled at the request timeout"
            );
            assert_eq!(
                fixture.pacer.waits(),
                [Duration::from_secs(2)],
                "{route} kept its exchange past 120 seconds"
            );
            disconnected.notified().await;
            assert_requests(&fixture, &[("GET", ID), ("POST", route)]);
        }
    })
    .await;
}
