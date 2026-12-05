use std::path::Path;

use anyhow::{Context, Result, ensure};
use rig_agent::tool::server::{ToolServer, ToolServerHandle};
use rig_tools::{List, Read, Search, workspace::Root};

pub fn load(workspace: &Path) -> Result<ToolServerHandle> {
    select(workspace, &[])
}

pub fn select(workspace: &Path, names: &[String]) -> Result<ToolServerHandle> {
    let registered = ["read", "list", "search"];
    let mut selected = [names.is_empty(); 3];
    for name in names {
        if name.eq_ignore_ascii_case("all") {
            selected.fill(true);
        } else if let Some(index) = registered
            .iter()
            .position(|registered| name.eq_ignore_ascii_case(registered))
        {
            selected[index] = true;
        } else {
            anyhow::bail!("Unknown tool: {name}");
        }
    }

    let base = workspace
        .canonicalize()
        .with_context(|| format!("Cannot resolve workspace {}", workspace.display()))?;
    ensure!(
        base.is_dir(),
        "Workspace is not a directory: {}",
        base.display()
    );
    let root = Root {
        base: Some(base),
        confine: true,
        ..Root::default()
    };

    let mut server = ToolServer::new();
    if selected[0] {
        server = server.tool(Read {
            root: root.clone(),
            ..Read::default()
        });
    }
    if selected[1] {
        server = server.tool(List { root: root.clone() });
    }
    if selected[2] {
        server = server.tool(Search { root });
    }
    Ok(server.run())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig_core::tool::{ToolContext, ToolErrorKind};
    use serde_json::json;

    #[test]
    fn registers_only_read_list_and_search() {
        let workspace = tempfile::tempdir().unwrap();
        let tools = load(workspace.path()).unwrap().toolset();

        assert_eq!(
            tools.names().collect::<Vec<_>>(),
            ["read", "list", "search"]
        );
    }

    #[test]
    fn selects_a_subset_in_registered_order() {
        let workspace = tempfile::tempdir().unwrap();
        let tools = select(workspace.path(), &["search".into(), "read".into()])
            .unwrap()
            .toolset();

        assert_eq!(tools.names().collect::<Vec<_>>(), ["read", "search"]);
    }

    #[test]
    fn empty_selection_and_all_preserve_every_registered_tool() {
        let workspace = tempfile::tempdir().unwrap();
        for names in [
            vec![],
            vec!["ALL".into()],
            vec!["search".into(), "aLl".into()],
        ] {
            let tools = select(workspace.path(), &names).unwrap().toolset();
            assert_eq!(
                tools.names().collect::<Vec<_>>(),
                ["read", "list", "search"]
            );
        }
    }

    #[test]
    fn selection_is_case_insensitive_and_deduplicated() {
        let workspace = tempfile::tempdir().unwrap();
        let tools = select(
            workspace.path(),
            &["LiSt".into(), "READ".into(), "list".into(), "Read".into()],
        )
        .unwrap()
        .toolset();

        assert_eq!(tools.names().collect::<Vec<_>>(), ["read", "list"]);
    }

    #[test]
    fn rejects_unknown_names_even_when_mixed_with_all() {
        let workspace = tempfile::tempdir().unwrap();
        for names in [
            vec!["unknown".into()],
            vec!["ALL".into(), "unknown".into()],
            vec!["unknown".into(), "ALL".into()],
        ] {
            let error = select(workspace.path(), &names).err().unwrap();
            assert_eq!(error.to_string(), "Unknown tool: unknown");
        }
    }

    #[test]
    fn rejects_a_missing_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        assert!(load(&workspace.path().join("missing")).is_err());
    }

    #[test]
    fn rejects_a_file_as_the_workspace() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(load(file.path()).is_err());
    }

    #[tokio::test]
    async fn refuses_paths_outside_the_workspace_for_each_tool() {
        let parent = tempfile::tempdir().unwrap();
        let workspace = parent.path().join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        std::fs::write(parent.path().join("outside.txt"), "private\n").unwrap();
        for (name, args) in [
            ("read", json!({"path": "../outside.txt"})),
            ("list", json!({"path": ".."})),
            ("search", json!({"path": "..", "pattern": "private"})),
        ] {
            for tools in [
                load(&workspace).unwrap().toolset(),
                select(&workspace, &[name.into()]).unwrap().toolset(),
            ] {
                let result = tools
                    .get(name)
                    .unwrap()
                    .execute(args.to_string(), &mut ToolContext::default())
                    .await;
                assert!(
                    result.is_error_kind(ToolErrorKind::PermissionDenied),
                    "{name}: {result:?}"
                );
            }
        }
    }
}
