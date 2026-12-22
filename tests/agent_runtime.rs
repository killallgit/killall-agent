use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

fn request_from_cli(overrides: &[&str]) -> Value {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    let workspace = directory.path().join("workspace");
    let definitions = directory.path().join("definitions");
    fs::create_dir_all(home.join(".pi/agent")).unwrap();
    fs::create_dir_all(workspace.join("guide")).unwrap();
    fs::create_dir_all(definitions.join("guide")).unwrap();
    fs::write(definitions.join("instructions.md"), "YAML instructions.").unwrap();
    fs::write(workspace.join("override.md"), "CLI instructions.").unwrap();
    fs::write(
        definitions.join("guide/SKILL.md"),
        "---\nname: yaml-skill\ndescription: Test YAML loading\n---\nYAML skill instructions.\n",
    )
    .unwrap();
    fs::write(
        workspace.join("guide/SKILL.md"),
        "---\nname: cli-skill\ndescription: Test CLI loading\n---\nCLI skill instructions.\n",
    )
    .unwrap();
    let definition = definitions.join("agent.yaml");
    fs::write(&definition, "name: yaml-agent\nmodel: mock/model\ntools: [Read]\nagentfile: instructions.md\nskills: [file://guide]\n").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    fs::write(
        home.join(".pi/agent/models.json"),
        json!({
            "providers": {"mock": {
                "baseUrl": format!("http://{}/v1", listener.local_addr().unwrap()),
                "api": "openai-completions", "apiKey": "test-key", "models": [{"id": "model"}]
            }}
        })
        .to_string(),
    )
    .unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        let (mut socket, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "CLI never contacted the model");
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("Could not accept model request: {error}"),
            }
        };
        // macOS hands the listener's non-blocking mode to accepted sockets.
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "POST /v1/chat/completions HTTP/1.1\r\n");
        let mut length = 0;
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let request: Value = serde_json::from_slice(&body).unwrap();
        let response = json!({
            "id": "chat-1", "object": "chat.completion", "created": 0, "model": "model",
            "choices": [{"index": 0, "finish_reason": "stop",
                "message": {"role": "assistant", "content": "Ready"}}]
        })
        .to_string();
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
        request
    });
    let output = Command::new(env!("CARGO_BIN_EXE_killall-agent"))
        .current_dir(&workspace)
        .env("HOME", &home)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .arg("--agent")
        .arg(definition)
        .args(["--prompt", "Inspect this project"])
        .args(overrides)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "Ready");
    server.join().unwrap()
}

fn tool_names(request: &Value) -> Vec<&str> {
    request["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect()
}

#[test]
#[ignore = "fetches a public GitHub repository"]
fn github_skill_instructions_reach_the_actual_model_request() {
    let request = request_from_cli(&[
        "--skills",
        "github://killallgit/killall-skills/skills/rust-app",
    ]);

    let instructions = request["messages"][0]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(instructions.contains("- rust-app: "));
    assert!(!instructions.contains("yaml-skill"));
}

#[test]
fn yaml_resources_are_present_in_the_actual_model_request() {
    let request = request_from_cli(&[]);

    let instructions = request["messages"][0]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(instructions.contains("yaml-agent"));
    assert!(instructions.contains("YAML instructions."));
    assert!(instructions.contains("- yaml-skill: Test YAML loading"));
    assert!(!instructions.contains("YAML skill instructions."));
    assert_eq!(tool_names(&request), ["read", "skill"]);
}

#[test]
fn cli_resource_overrides_replace_yaml_resources_in_the_actual_model_request() {
    let request = request_from_cli(&[
        "--name",
        "cli-agent",
        "--tools",
        "Search",
        "--agentfile",
        "override.md",
        "--skills",
        "file://guide",
    ]);

    let instructions = request["messages"][0]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(instructions.contains("cli-agent"));
    assert!(instructions.contains("CLI instructions."));
    assert!(instructions.contains("- cli-skill: Test CLI loading"));
    assert!(!instructions.contains("YAML"));
    assert_eq!(tool_names(&request), ["search", "skill"]);
}

#[test]
fn an_agent_without_skills_is_offered_no_skill_tool() {
    let request = request_from_cli(&["--skills"]);

    let instructions = request["messages"][0]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(!instructions.contains("# Skills"));
    assert_eq!(tool_names(&request), ["read"]);
}
