use std::fs;

use killall_agent::{definition, runtime};
use rig_agent::AgentBuilder;
use rig_core::test_utils::{MockCompletionModel, MockTurn};

#[tokio::test]
async fn definition_resources_reach_the_model_without_changing_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let definitions = directory.path().join("definitions");
    let workspace = directory.path().join("workspace");
    fs::create_dir_all(definitions.join("skills/explain")).unwrap();
    fs::create_dir(&workspace).unwrap();
    fs::write(
        definitions.join("instructions.md"),
        "Explain the reasoning first.",
    )
    .unwrap();
    fs::write(
        definitions.join("skills/explain/SKILL.md"),
        "---\nname: explain\ndescription: Explain unfamiliar code\n---\nUse a concrete example.\n",
    )
    .unwrap();
    let path = definitions.join("agent.yaml");
    fs::write(
        &path,
        "name: code-reader\nmodel: test/model\ntools: [Read]\nagentfile: instructions.md\nskills: [file://skills]\n",
    )
    .unwrap();
    let definition = definition::load(&path).unwrap();
    let resources = runtime::load(&definition, &definitions, &workspace).unwrap();
    let model = MockCompletionModel::from_turns([MockTurn::text("Ready")]);
    let agent = AgentBuilder::new(model.clone())
        .tool_server_handle(resources.tools)
        .preamble(resources.instructions)
        .build();

    agent.prompt("Explain this code").await.unwrap();

    let requests = model.requests();
    let request = &requests[0];
    assert_eq!(
        request
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>(),
        ["read"]
    );
    let instructions = request.system_instructions().unwrap();
    assert!(instructions.contains("code-reader"));
    assert!(instructions.contains("Explain the reasoning first."));
    assert!(instructions.contains("Use a concrete example."));
    assert!(instructions.contains("read-only"));
    assert!(
        instructions.find("Explain the reasoning first.").unwrap()
            < instructions.find("Use a concrete example.").unwrap()
    );
    assert!(workspace.read_dir().unwrap().next().is_none());
}

#[test]
fn missing_agent_instructions_report_the_underlying_io_error() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("agent.yaml");
    fs::write(
        &path,
        "name: reader\nmodel: test/model\nagentfile: missing.md\n",
    )
    .unwrap();
    let definition = definition::load(&path).unwrap();

    let error = runtime::load(&definition, directory.path(), directory.path())
        .err()
        .unwrap();

    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::NotFound
    );
}
