use std::path::Path;

use killall_agent::tools;
use rig_agent::AgentBuilder;
use rig_core::test_utils::{MockCompletionModel, MockTurn};
use serde_json::{Value, json};

async fn run_tool(workspace: &Path, name: &str, args: Value) -> String {
    let model = MockCompletionModel::from_turns([
        MockTurn::tool_call("tool-call", name, args),
        MockTurn::text("Inspection complete"),
    ]);
    let agent = AgentBuilder::new(model.clone())
        .tool_server_handle(tools::load(workspace).unwrap())
        .default_max_turns(2)
        .build();

    let response = agent.prompt("Inspect the workspace").await.unwrap();
    assert_eq!(response.to_string(), "Inspection complete");

    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0]
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        ["read", "list", "search"]
    );
    let results = requests[1]
        .chat_history
        .iter()
        .flat_map(|message| message.results())
        .collect::<Vec<_>>();
    assert_eq!(results.len(), 1);
    let result = results[0];
    assert_eq!(result.call.to_string(), "tool-call");
    assert_eq!(result.name.as_str(), name);
    assert!(!result.is_error, "{result:?}");
    result
        .content
        .iter()
        .map(|content| content.to_text("image"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn read_returns_workspace_file_contents_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "workspace content\n").unwrap();

    let output = run_tool(workspace.path(), "read", json!({"path": "sample.txt"})).await;

    assert!(output.contains("workspace content"), "{output}");
}

#[tokio::test]
async fn list_returns_workspace_entries_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "content\n").unwrap();

    let output = run_tool(workspace.path(), "list", json!({"path": "."})).await;

    assert!(output.contains("sample.txt"), "{output}");
}

#[tokio::test]
async fn search_returns_workspace_matches_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "distinctive needle\n").unwrap();
    std::fs::write(workspace.path().join("unrelated.txt"), "no match here\n").unwrap();

    let output = run_tool(
        workspace.path(),
        "search",
        json!({"pattern": "needle", "path": "."}),
    )
    .await;

    assert!(output.contains("sample.txt"), "{output}");
    assert!(output.contains("distinctive needle"), "{output}");
    assert!(!output.contains("unrelated.txt"), "{output}");
}
