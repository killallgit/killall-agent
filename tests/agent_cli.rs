use std::process::{Command, Output};

fn run_with_definition(model_override: Option<&str>) -> Output {
    let home = tempfile::tempdir().unwrap();
    let config_dir = home.path().join(".pi/agent");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("models.json"), r#"{"providers":{}}"#).unwrap();
    let definition = home.path().join("agent.yaml");
    std::fs::write(&definition, "name: test\nmodel: from-yaml/model\n").unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_killall-agent"));
    command
        .env("HOME", home.path())
        .arg("--agent")
        .arg(definition);
    if let Some(model) = model_override {
        command.args(["--model", model]);
    }
    command.output().unwrap()
}

#[test]
fn resolves_the_model_from_the_yaml_definition() {
    let output = run_with_definition(None);

    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Provider from-yaml is not configured")
    );
}

#[test]
fn explicit_model_overrides_the_yaml_model() {
    let output = run_with_definition(Some("from-cli/model"));

    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Provider from-cli is not configured")
    );
}

#[test]
fn reports_a_missing_definition_before_loading_provider_configuration() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("missing.yaml");
    let output = Command::new(env!("CARGO_BIN_EXE_killall-agent"))
        .env("HOME", home.path())
        .arg("--agent")
        .arg(&missing)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains(&format!(
        "Could not read agent definition {}",
        missing.display()
    )));
}
