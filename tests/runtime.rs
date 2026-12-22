use std::fs;

use killall_agent::{definition, runtime};
use rig_agent::AgentBuilder;
use rig_core::test_utils::{MockCompletionModel, MockTurn};
use serde_json::json;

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
        "name: code-reader\nmodel: test/model\ntools: [Read]\nsystem_prompt: Answer in French.\nagentfile: instructions.md\nskills: [file://skills]\n",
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
        ["read", "skill"]
    );
    let instructions = request.system_instructions().unwrap();
    assert!(instructions.contains("code-reader"));
    assert!(instructions.contains("Explain the reasoning first."));
    assert!(instructions.contains("- explain: Explain unfamiliar code"));
    assert!(!instructions.contains("Use a concrete example."));
    assert!(instructions.contains("read-only"));
    assert!(
        instructions.find("Answer in French.").unwrap()
            < instructions.find("Explain the reasoning first.").unwrap()
    );
    assert!(
        instructions.find("Explain the reasoning first.").unwrap()
            < instructions.find("- explain:").unwrap()
    );
    assert!(workspace.read_dir().unwrap().next().is_none());
}

#[tokio::test]
async fn the_model_loads_a_skill_and_its_reference_from_outside_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    let skill = directory.path().join("explain");
    fs::create_dir(&workspace).unwrap();
    fs::create_dir(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: explain\ndescription: Explain code\n---\nFollow style.md.\n",
    )
    .unwrap();
    fs::write(skill.join("style.md"), "Use a concrete example.\n").unwrap();
    let path = directory.path().join("agent.yaml");
    fs::write(
        &path,
        "name: reader\nmodel: test/model\nskills: [file://explain]\n",
    )
    .unwrap();
    let definition = definition::load(&path).unwrap();
    let resources = runtime::load(&definition, directory.path(), &workspace).unwrap();
    let model = MockCompletionModel::from_turns([
        MockTurn::tool_call("1", "skill", json!({"name": "explain"})),
        MockTurn::tool_call("2", "skill", json!({"name": "explain", "path": "style.md"})),
        MockTurn::text("Ready"),
    ]);
    let agent = AgentBuilder::new(model.clone())
        .tool_server_handle(resources.tools)
        .default_max_turns(3)
        .preamble(resources.instructions)
        .build();

    agent.prompt("Explain this code").await.unwrap();

    let history = |request: usize| format!("{:?}", model.requests()[request].chat_history);
    assert!(!history(0).contains("Follow style.md."));
    assert!(history(1).contains("Follow style.md."));
    assert!(history(2).contains("Use a concrete example."));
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
