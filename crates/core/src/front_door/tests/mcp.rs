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
