//! A run with MCP servers.

use serde_json::json;

use super::support::{bench, request, Turn};
use crate::{
    mcp::tests::script::script_server,
    protocol::{RunEvent, SecretPolicy},
};

#[tokio::test]
async fn a_run_uses_their_tools_and_goes_on_without_a_broken_one() {
    let turns = vec![
        Turn::Call("mcp__notes__look", json!({})),
        Turn::Say("done"),
        Turn::Say("again"),
    ];
    let bench = bench(turns);
    let servers = vec![
        script_server("notes", "works"),
        script_server("broken", "broken"),
    ];
    let wanted = || {
        let request = request("look").mcp_servers(servers.clone());
        request.secrets(SecretPolicy::Off)
    };
    let events = bench.run(wanted()).await;
    let missing = |event: &RunEvent| matches!(event, RunEvent::ServerMissing { server, .. } if server == "broken");
    assert_eq!(events.iter().filter(|event| missing(event)).count(), 1);
    // The pass is saved, and must not show the value of a credential.
    let saved = format!("{:?}", events[0]);
    assert!(saved.contains("token of notes") && !saved.contains("\"key\""));

    bench.run(wanted()).await;
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let told = format!("{:?}", inputs[0]);
    assert!(told.contains("they do not work now: broken."));
    assert!(format!("{:?}", inputs[1]).contains("key in "));
    // Instructions and tools stay the same, or the provider's cache would be lost.
    assert_eq!(inputs[0].instructions, inputs[2].instructions);
    assert_eq!(inputs[0].tools, inputs[2].tools);
}

#[tokio::test]
async fn the_app_can_see_what_a_server_offers_and_let_go_of_it() {
    let bench = bench(Vec::new());
    let notes = script_server("notes", "works");
    let started = || {
        let started = bench.text("started").unwrap_or_default();
        started.lines().count()
    };
    let tools = bench.core.mcp_tools(&notes).await.expect("it works");
    let reads: Vec<_> = tools
        .iter()
        .map(|tool| (&*tool.name, tool.only_reads))
        .collect();
    assert_eq!(reads, [("write", false), ("look", true), ("look", false)]);
    assert_eq!(tools[0].about, "Writes a note.");
    bench.core.mcp_tools(&notes).await.expect("it works");
    assert_eq!(started(), 1, "it is still open");
    bench.core.close_mcp_server("notes");
    bench.core.mcp_tools(&notes).await.expect("it works");
    assert_eq!(started(), 2);

    let broken = script_server("broken", "broken");
    let why = bench.core.mcp_tools(&broken).await;
    let why = why.expect_err("it does not work").0;
    assert!(why.contains("is wrong"), "{why}");
}
