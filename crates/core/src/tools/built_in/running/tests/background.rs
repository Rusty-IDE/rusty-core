//! Commands in the background.

use std::time::Duration;

use serde_json::json;

use super::support::{bench, printed};
use crate::protocol::{JobInfo, JobKind, ToolOutcome};

#[tokio::test]
async fn the_model_goes_on_and_the_result_follows() {
    let mut bench = bench(Some(printed("built")));
    let arguments = json!({ "program": "make", "arguments": ["all"], "background": "ends" });
    let text = bench.read("run_command", arguments).await;
    assert!(
        text.starts_with("Job 1 runs in the background: make all\nYou are given its result"),
        "{text}"
    );

    let result = bench.ended.recv().await.expect("the job ends");
    let label = "make all".into();
    let (job, kind) = (result.info.job, JobKind::Ends);
    assert_eq!(result.info, JobInfo { job, label, kind });
    let ToolOutcome::Done { text, facts } = result.outcome else {
        panic!("it did not work: {:?}", result.outcome)
    };
    assert_eq!((text.as_str(), facts.len()), ("exit code 0\nbuilt", 1));

    let text = bench.read("background_job", json!({ "job": 1 })).await;
    assert_eq!(text, "Job 1 has ended.\nexit code 0\nbuilt");
}

#[tokio::test]
async fn a_slow_command_gets_an_hour_and_a_server_no_limit() {
    let mut bench = bench(Some(printed("")));
    let hour = Duration::from_secs(3_600);
    let table = [
        (json!({ "program": "x", "background": "ends" }), Some(hour)),
        (
            json!({ "program": "x", "background": "ends", "time_limit_seconds": 9_000 }),
            Some(hour),
        ),
        (
            json!({ "program": "x", "background": "until_stopped", "time_limit_seconds": 5 }),
            None,
        ),
    ];
    for (arguments, expected) in table {
        bench.call("run_command", arguments).await;
        bench.ended.recv().await.expect("the job ends");
        let ran = bench.ran();
        let limits = ran.last().expect("it ran").limits;
        assert_eq!(limits.map(|limits| limits.total), expected);
    }
}

#[tokio::test]
async fn a_server_can_be_seen_and_stopped() {
    let bench = bench(None);
    let arguments =
        json!({ "program": "npm", "arguments": ["run", "dev"], "background": "until_stopped" });
    let text = bench.read("run_command", arguments).await;
    assert!(
        text.contains("npm run dev\nIt is stopped when your work ends."),
        "{text}"
    );

    let text = bench.read("background_job", json!({ "job": 1 })).await;
    assert!(text.starts_with("Job 1 has printed nothing yet."), "{text}");
    let text = bench.read("background_job", json!({ "job": 7 })).await;
    assert!(
        text.starts_with("There is no job 7. These run: 1 (npm run dev)."),
        "{text}"
    );

    let stop = json!({ "job": 1, "stop": true });
    let text = bench.read("background_job", stop).await;
    assert_eq!(text, "Job 1 does not run any more.");
    let text = bench.read("background_job", json!({ "job": 1 })).await;
    assert_eq!(text, "Job 1 has ended.\nIt was stopped before it was done.");
    let text = bench.read("background_job", json!({ "job": 7 })).await;
    assert!(text.contains("No job runs."), "{text}");
}
