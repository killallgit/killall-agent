#![cfg(unix)]

use std::{
    fs,
    net::TcpListener,
    process::{Command, Stdio},
};

use serde_json::json;

#[test]
fn signals_end_a_run_through_its_normal_cleanup() {
    for signal in ["INT", "TERM", "HUP"] {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".pi/agent")).unwrap();
        let definition = home.path().join("agent.yaml");
        fs::write(&definition, "name: waiting\nmodel: mock/model\n").unwrap();
        let silent_model = TcpListener::bind("127.0.0.1:0").unwrap();
        fs::write(
            home.path().join(".pi/agent/models.json"),
            json!({"providers": {"mock": {
                "baseUrl": format!("http://{}/v1", silent_model.local_addr().unwrap()),
                "api": "openai-completions", "apiKey": "test-key", "models": [{"id": "model"}]
            }}})
            .to_string(),
        )
        .unwrap();
        let agent = Command::new(env!("CARGO_BIN_EXE_killall-agent"))
            .env("HOME", home.path())
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .arg("--agent")
            .arg(&definition)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _unanswered_request = silent_model.accept().unwrap();

        let sent = Command::new("kill")
            .args(["-s", signal, &agent.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());

        let output = agent.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{signal}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("Interrupted"));
    }
}
