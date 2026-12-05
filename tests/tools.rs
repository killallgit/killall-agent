use killall_agent::tools;
use rig_agent::{AgentBuilder, tool::server::ToolServerHandle};
use rig_core::test_utils::{MockCompletionModel, MockTurn};
use serde_json::{Value, json};

async fn run_tool(
    server: ToolServerHandle,
    name: &str,
    args: Value,
    expected_tools: &[&str],
) -> String {
    let model = MockCompletionModel::from_turns([
        MockTurn::tool_call("tool-call", name, args),
        MockTurn::text("Inspection complete"),
    ]);
    let agent = AgentBuilder::new(model.clone())
        .tool_server_handle(server)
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
        expected_tools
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

    let output = run_tool(
        tools::load(workspace.path()).unwrap(),
        "read",
        json!({"path": "sample.txt"}),
        &["read", "list", "search"],
    )
    .await;

    assert!(output.contains("workspace content"), "{output}");
}

#[tokio::test]
async fn list_returns_workspace_entries_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "content\n").unwrap();

    let output = run_tool(
        tools::load(workspace.path()).unwrap(),
        "list",
        json!({"path": "."}),
        &["read", "list", "search"],
    )
    .await;

    assert!(output.contains("sample.txt"), "{output}");
}

#[tokio::test]
async fn search_returns_workspace_matches_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "distinctive needle\n").unwrap();
    std::fs::write(workspace.path().join("unrelated.txt"), "no match here\n").unwrap();

    let output = run_tool(
        tools::load(workspace.path()).unwrap(),
        "search",
        json!({"pattern": "needle", "path": "."}),
        &["read", "list", "search"],
    )
    .await;

    assert!(output.contains("sample.txt"), "{output}");
    assert!(output.contains("distinctive needle"), "{output}");
    assert!(!output.contains("unrelated.txt"), "{output}");
}

#[tokio::test]
async fn selected_tools_are_the_only_tools_exposed_to_the_model() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("sample.txt"), "workspace content\n").unwrap();

    for (name, args, expected) in [
        ("read", json!({"path": "sample.txt"}), "workspace content"),
        ("list", json!({"path": "."}), "sample.txt"),
        (
            "search",
            json!({"pattern": "content", "path": "."}),
            "workspace content",
        ),
    ] {
        let output = run_tool(
            tools::select(workspace.path(), &[name.to_uppercase()]).unwrap(),
            name,
            args,
            &[name],
        )
        .await;

        assert!(output.contains(expected), "{name}: {output}");
    }
}

#[tokio::test]
async fn selected_tools_report_workspace_escape_errors_to_the_model() {
    let parent = tempfile::tempdir().unwrap();
    let workspace = parent.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    std::fs::write(parent.path().join("outside.txt"), "private content\n").unwrap();

    for (name, args) in [
        ("read", json!({"path": "../outside.txt"})),
        ("list", json!({"path": ".."})),
        ("search", json!({"pattern": "private", "path": ".."})),
    ] {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call("escape", name, args),
            MockTurn::text("Access refused"),
        ]);
        let agent = AgentBuilder::new(model.clone())
            .tool_server_handle(tools::select(&workspace, &[name.into()]).unwrap())
            .default_max_turns(2)
            .build();

        assert_eq!(
            agent
                .prompt("Inspect the parent directory")
                .await
                .unwrap()
                .to_string(),
            "Access refused"
        );
        let requests = model.requests();
        let results = requests[1]
            .chat_history
            .iter()
            .flat_map(|message| message.results())
            .collect::<Vec<_>>();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_error, "{name}: {:?}", results[0]);
        assert!(
            results[0]
                .content
                .iter()
                .all(|content| !content.to_text("image").contains("private content")),
            "{name}: {:?}",
            results[0]
        );
    }
}
