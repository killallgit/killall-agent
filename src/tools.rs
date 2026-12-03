use std::path::Path;

use anyhow::{Context, Result, ensure};
use rig_agent::tool::server::{ToolServer, ToolServerHandle};
use rig_tools::{List, Read, Search, workspace::Root};

pub fn load(workspace: &Path) -> Result<ToolServerHandle> {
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

    Ok(ToolServer::new()
        .tool(Read {
            root: root.clone(),
            ..Read::default()
        })
        .tool(List { root: root.clone() })
        .tool(Search { root })
        .run())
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
        let tools = load(&workspace).unwrap().toolset();

        for (name, args) in [
            ("read", json!({"path": "../outside.txt"})),
            ("list", json!({"path": ".."})),
            ("search", json!({"path": "..", "pattern": "private"})),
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
