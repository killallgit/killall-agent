#[test]
fn sandbox_definition_changes_trigger_ci_for_pull_requests_and_pushes() {
    let workflow: yaml_serde::Value =
        yaml_serde::from_str(include_str!("../.github/workflows/ci.yml")).unwrap();

    for event in ["pull_request", "push"] {
        let paths = workflow["on"][event]["paths"].as_sequence().unwrap();
        assert!(
            paths.iter().any(|path| path.as_str() == Some("sandbox/**")),
            "{event} must run CI for sandbox definitions"
        );
    }
}
