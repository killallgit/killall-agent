use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use tempfile::TempDir;

/// Above any reasonable instruction file, and small enough not to flood the model's context.
pub const MAX_FILE_BYTES: usize = 128 * 1024;

#[derive(Debug)]
pub struct Skill {
    pub name: String,
    /// On a single line.
    pub description: String,
    /// Where its `SKILL.md` and the files that refers to are.
    pub directory: PathBuf,
}

#[derive(Debug, Default)]
pub struct Skills {
    pub entries: Vec<Skill>,
    /// Dropping a checkout deletes the files of the skills fetched into it.
    checkouts: Vec<TempDir>,
}

pub fn load(sources: &[String], base: &Path) -> Result<Skills> {
    load_with_fetch(sources, base, clone_repository)
}

fn load_with_fetch(
    sources: &[String],
    base: &Path,
    mut fetch: impl FnMut(&str, &Path) -> Result<()>,
) -> Result<Skills> {
    let mut skills = Skills::default();
    let mut names = HashSet::new();
    for source in sources {
        let path = if let Some(relative) = source.strip_prefix("file://") {
            ensure!(!relative.trim().is_empty(), "Empty file skill source");
            base.join(relative)
        } else if let Some(repository) = source.strip_prefix("github://") {
            let (url, subpath) = github_source(repository)?;
            let checkout =
                tempfile::tempdir().context("Could not create skill checkout directory")?;
            let root = checkout.path().join("repository");
            fetch(&url, &root).with_context(|| format!("Could not fetch skill source {source}"))?;
            let root = root.canonicalize()?;
            check_fetched_links(&root, &root)?;
            skills.checkouts.push(checkout);
            root.join(subpath)
        } else {
            anyhow::bail!("Unsupported skill source: {source}");
        };
        for path in discover(&path)? {
            let skill =
                read_skill(&path).with_context(|| format!("Invalid skill {}", path.display()))?;
            ensure!(
                names.insert(skill.name.clone()),
                "Duplicate skill name: {}",
                skill.name
            );
            skills.entries.push(skill);
        }
    }
    Ok(skills)
}

fn github_source(repository: &str) -> Result<(String, PathBuf)> {
    ensure!(
        !repository
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '?' | '#' | '@' | ':' | '%')),
        "Unsafe GitHub skill source"
    );
    let parts: Vec<_> = repository.split('/').collect();
    ensure!(parts.len() >= 2, "GitHub source requires owner/repo");
    let owner = parts[0];
    let repo = parts[1];
    ensure!(
        !owner.is_empty()
            && owner.len() <= 39
            && owner
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && !owner.starts_with('-')
            && !owner.ends_with('-')
            && !owner.contains("--"),
        "Invalid GitHub owner"
    );
    ensure!(
        !repo.is_empty()
            && repo.len() <= 100
            && repo != "."
            && repo != ".."
            && repo
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')),
        "Invalid GitHub repository"
    );
    ensure!(
        parts[2..]
            .iter()
            .all(|part| !part.is_empty() && *part != "." && *part != ".."),
        "Unsafe GitHub subdirectory"
    );
    Ok((
        format!("https://github.com/{owner}/{repo}.git"),
        parts[2..].iter().collect(),
    ))
}

fn clone_repository(url: &str, destination: &Path) -> Result<()> {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "http.lowSpeedLimit=1",
            "-c",
            "http.lowSpeedTime=30",
            "clone",
            "--depth",
            "1",
            "--no-local",
            "--no-recurse-submodules",
            "--template=",
            "--",
        ])
        .arg(url)
        .arg(destination)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
        .env_remove("SSH_ASKPASS_REQUIRE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_COUNT", "0")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_IMPLICIT_WORK_TREE")
        .env_remove("GIT_GRAFT_FILE")
        .env_remove("GIT_NO_REPLACE_OBJECTS")
        .env_remove("GIT_REPLACE_REF_BASE")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_SHALLOW_FILE")
        .output()
        .context("Could not run git clone")?;
    ensure!(
        output.status.success(),
        "git clone failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

fn check_fetched_links(root: &Path, directory: &Path) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_symlink() {
            let target = path
                .canonicalize()
                .with_context(|| format!("Could not resolve fetched symlink {}", path.display()))?;
            ensure!(
                target.starts_with(root),
                "Symlink {} escapes fetched repository",
                path.display()
            );
        } else if kind.is_dir() {
            check_fetched_links(root, &path)?;
        }
    }
    Ok(())
}

fn discover(path: &Path) -> Result<Vec<PathBuf>> {
    let metadata = fs::metadata(path)
        .with_context(|| format!("Could not inspect skill source {}", path.display()))?;
    if metadata.is_file() {
        ensure!(
            path.file_name().is_some_and(|name| name == "SKILL.md"),
            "Skill file must be named SKILL.md"
        );
        return Ok(vec![path.to_owned()]);
    }
    ensure!(
        metadata.is_dir(),
        "Skill source must be a file or directory"
    );
    if path.join("SKILL.md").try_exists()? {
        return Ok(vec![path.join("SKILL.md")]);
    }
    let mut paths = Vec::new();
    for directory in [path.to_owned(), path.join("skills")] {
        if !directory.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&directory)? {
            let child = entry?.path();
            if child.is_dir() && child.join("SKILL.md").try_exists()? {
                paths.push(child.join("SKILL.md"));
            }
        }
    }
    paths.sort();
    ensure!(!paths.is_empty(), "No skills found in {}", path.display());
    Ok(paths)
}

fn read_skill(path: &Path) -> Result<Skill> {
    #[derive(Deserialize)]
    struct Metadata {
        name: String,
        description: String,
    }

    let instructions = fs::read_to_string(path)
        .with_context(|| format!("Could not read skill {}", path.display()))?;
    ensure!(
        instructions.len() <= MAX_FILE_BYTES,
        "Skill file is larger than {} KB",
        MAX_FILE_BYTES / 1024
    );
    let mut lines = instructions.lines();
    ensure!(
        lines.next() == Some("---"),
        "Skill requires YAML frontmatter"
    );
    let mut frontmatter = Vec::new();
    loop {
        let line = lines.next().context("Unclosed skill frontmatter")?;
        if line == "---" {
            break;
        }
        frontmatter.push(line);
    }
    let metadata: Metadata = yaml_serde::from_str(&frontmatter.join("\n"))?;
    ensure!(
        !metadata.name.trim().is_empty(),
        "Skill name must not be empty"
    );
    ensure!(
        !metadata.description.trim().is_empty(),
        "Skill description must not be empty"
    );
    ensure!(
        lines.any(|line| !line.trim().is_empty()),
        "Skill body must not be empty"
    );
    Ok(Skill {
        name: metadata.name,
        description: metadata
            .description
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        directory: path
            .parent()
            .context("Skill file has no directory")?
            .canonicalize()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_skill(root: &Path, relative: &str, name: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            format!(
                "---\nname: {name}\ndescription: A useful skill\n---\nFollow these instructions.\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn discovers_collection_children_in_lexical_path_order() {
        let base = tempfile::tempdir().unwrap();
        write_skill(base.path(), "collection/z/SKILL.md", "first-name");
        write_skill(base.path(), "collection/a/SKILL.md", "last-name");
        write_skill(base.path(), "collection/deeper/nested/SKILL.md", "ignored");
        let skills = load(&["file://collection".into()], base.path()).unwrap();
        assert_eq!(
            skills
                .entries
                .iter()
                .map(|skill| skill.name.as_str())
                .collect::<Vec<_>>(),
            ["last-name", "first-name"]
        );
    }

    #[test]
    fn loads_a_skill_directory_from_an_absolute_path() {
        let base = tempfile::tempdir().unwrap();
        write_skill(base.path(), "SKILL.md", "direct");
        let skills = load(
            &[format!("file://{}", base.path().display())],
            Path::new("unused"),
        )
        .unwrap();
        assert_eq!(skills.entries[0].name, "direct");
    }

    #[test]
    fn discovers_the_conventional_repository_skills_directory() {
        let base = tempfile::tempdir().unwrap();
        write_skill(base.path(), "repo/skills/guide/SKILL.md", "guide");
        let skills = load(&["file://repo".into()], base.path()).unwrap();
        assert_eq!(skills.entries[0].name, "guide");
    }

    #[test]
    fn rejects_empty_unsupported_and_missing_sources() {
        let base = tempfile::tempdir().unwrap();
        assert!(load(&[], base.path()).unwrap().entries.is_empty());
        for source in [
            "",
            "file://",
            "http://example.com",
            "guide",
            "file://missing",
            "file://.",
        ] {
            assert!(load(&[source.into()], base.path()).is_err(), "{source}");
        }
        fs::write(base.path().join("notes.md"), "Not a skill").unwrap();
        assert!(load(&["file://notes.md".into()], base.path()).is_err());
    }

    #[test]
    fn rejects_duplicate_skill_names_across_sources() {
        let base = tempfile::tempdir().unwrap();
        write_skill(base.path(), "one/SKILL.md", "same");
        write_skill(base.path(), "two/SKILL.md", "same");
        let error = load(&["file://one".into(), "file://two".into()], base.path()).unwrap_err();
        assert!(error.to_string().contains("Duplicate skill name: same"));
    }

    #[test]
    fn rejects_invalid_frontmatter_and_empty_bodies() {
        let base = tempfile::tempdir().unwrap();
        let path = base.path().join("SKILL.md");
        for contents in [
            "No frontmatter",
            "---\nname: guide\n",
            "---\nname: [\n---\nBody",
            "---\nname: guide\n---\nBody",
            "---\ndescription: useful\n---\nBody",
            "---\nname: ' '\ndescription: useful\n---\nBody",
            "---\nname: guide\ndescription: ''\n---\nBody",
            "---\nname: guide\ndescription: useful\n---\n \n",
        ] {
            fs::write(&path, contents).unwrap();
            assert!(
                load(&["file://SKILL.md".into()], base.path()).is_err(),
                "{contents}"
            );
        }
    }

    #[test]
    fn preserves_underlying_skill_read_errors() {
        let base = tempfile::tempdir().unwrap();
        let error = load(&["file://missing/SKILL.md".into()], base.path()).unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
    }

    #[test]
    fn resolves_github_repositories_and_subdirectories_without_network() {
        for (source, relative) in [
            ("github://owner/repo", "skills/guide/SKILL.md"),
            ("github://owner/repo/guides", "guides/guide/SKILL.md"),
            ("github://owner/repo/guides/SKILL.md", "guides/SKILL.md"),
        ] {
            let mut fetched = None;
            let skills =
                load_with_fetch(&[source.into()], Path::new("unused"), |url, destination| {
                    assert_eq!(url, "https://github.com/owner/repo.git");
                    fetched = Some(destination.to_owned());
                    write_skill(destination, relative, "guide");
                    Ok(())
                })
                .unwrap();
            assert_eq!(skills.entries[0].name, "guide");
            assert!(skills.entries[0].directory.join("SKILL.md").is_file());
            drop(skills);
            assert!(
                !fetched.unwrap().exists(),
                "Temporary checkout must be discarded with its skills"
            );
        }
    }

    #[test]
    fn rejects_unsafe_github_sources_before_fetching() {
        for source in [
            "github://",
            "github://owner",
            "github:///repo",
            "github://owner/",
            "github://user@host/repo",
            "github://user:password@host/repo",
            "github://-owner/repo",
            "github://owner-/repo",
            "github://ow--ner/repo",
            "github://owner/..",
            "github://owner/repo/../escape",
            "github://owner/repo/./guide",
            "github://owner/repo//absolute",
            "github://owner/repo/guide/",
            "github://owner/repo\\escape",
            "github://owner/repo?ref=main",
            "github://owner/repo#main",
            "github://owner/repo/path?ref=main",
            "github://owner/repo/path#main",
            "github://owner/repo/\npath",
            "github://owner/repo/\u{7f}path",
            "github://owner/repo/%2e%2e",
            "github://owner/repo/C:/escape",
        ] {
            assert!(
                load_with_fetch(&[source.into()], Path::new("."), |_, _| panic!(
                    "Fetched unsafe source: {source}"
                ))
                .is_err(),
                "{source}"
            );
        }
    }

    #[test]
    fn propagates_fetch_failures_and_discards_partial_checkouts() {
        let mut fetched = None;
        let error = load_with_fetch(
            &["github://owner/repo".into()],
            Path::new("."),
            |_, destination| {
                write_skill(destination, "SKILL.md", "partial");
                fetched = Some(destination.to_owned());
                Err(std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "offline").into())
            },
        )
        .unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::ConnectionRefused
        );
        assert!(!fetched.unwrap().exists());
    }

    #[test]
    fn rejects_empty_fetched_repositories_and_missing_subdirectories() {
        for source in ["github://owner/repo", "github://owner/repo/missing"] {
            assert!(
                load_with_fetch(&[source.into()], Path::new("."), |_, destination| {
                    fs::create_dir_all(destination)?;
                    Ok(())
                })
                .is_err()
            );
        }
    }

    #[test]
    fn rejects_duplicate_names_within_a_fetched_collection() {
        let error = load_with_fetch(
            &["github://owner/repo".into()],
            Path::new("."),
            |_, destination| {
                write_skill(destination, "a/SKILL.md", "same");
                write_skill(destination, "b/SKILL.md", "same");
                Ok(())
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("Duplicate skill name: same"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escapes_in_fetched_files_directories_and_resources() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        write_skill(outside.path(), "SKILL.md", "outside");
        for (source, link, target) in [
            (
                "github://owner/repo",
                "guide/SKILL.md",
                outside.path().join("SKILL.md"),
            ),
            (
                "github://owner/repo/guide",
                "guide",
                outside.path().to_owned(),
            ),
            ("github://owner/repo", "resource", outside.path().to_owned()),
            (
                "github://owner/repo/.git",
                ".git",
                outside.path().to_owned(),
            ),
        ] {
            let error = load_with_fetch(&[source.into()], Path::new("."), |_, destination| {
                write_skill(destination, "SKILL.md", "inside");
                let link = destination.join(link);
                fs::create_dir_all(link.parent().unwrap())?;
                symlink(&target, link)?;
                Ok(())
            })
            .unwrap_err();
            assert!(format!("{error:#}").contains("escapes fetched repository"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn accepts_fetched_symlinks_that_stay_in_the_repository() {
        let skills = load_with_fetch(
            &["github://owner/repo/alias".into()],
            Path::new("."),
            |_, destination| {
                write_skill(destination, "guide/SKILL.md", "inside");
                std::os::unix::fs::symlink("guide", destination.join("alias"))?;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(skills.entries[0].name, "inside");
    }

    #[test]
    fn clone_helper_shallow_clones_a_disposable_local_repository() {
        use std::process::Command;
        if let Some(source) = std::env::var_os("SKILLS_TEST_CLONE_SOURCE") {
            let destination = std::env::var_os("SKILLS_TEST_CLONE_DESTINATION").unwrap();
            clone_repository(source.to_str().unwrap(), Path::new(&destination)).unwrap();
            return;
        }
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(source.path())
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_COUNT", "0")
                .env_remove("GIT_CONFIG_PARAMETERS")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "--template="]);
        write_skill(source.path(), "skills/guide/SKILL.md", "guide");
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=Skill Test",
            "-c",
            "user.email=skills@example.invalid",
            "commit",
            "-m",
            "first",
            "--no-gpg-sign",
        ]);
        let first = git(&["rev-parse", "HEAD"]);
        fs::write(
            source.path().join(".gitmodules"),
            "[submodule \"unavailable\"]\npath = unavailable\nurl = file:///not-a-repository\n",
        )
        .unwrap();
        git(&["add", ".gitmodules"]);
        git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{first},unavailable"),
        ]);
        git(&[
            "-c",
            "user.name=Skill Test",
            "-c",
            "user.email=skills@example.invalid",
            "commit",
            "-m",
            "second",
            "--no-gpg-sign",
        ]);

        fs::write(source.path().join("staged.txt"), "caller staging\n").unwrap();
        git(&["add", "staged.txt"]);
        let index = source.path().join(".git/index");
        let index_before = fs::read(&index).unwrap();
        let staging_before = git(&["diff", "--cached", "--binary"]);
        assert!(staging_before.contains("caller staging"));

        let checkout = destination.path().join("checkout");
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "skills::tests::clone_helper_shallow_clones_a_disposable_local_repository",
                "--nocapture",
            ])
            .env("SKILLS_TEST_CLONE_SOURCE", source.path())
            .env("SKILLS_TEST_CLONE_DESTINATION", &checkout)
            .env("GIT_INDEX_FILE", &index)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read(&index).unwrap(), index_before);
        assert_eq!(git(&["diff", "--cached", "--binary"]), staging_before);
        assert!(!checkout.join("staged.txt").exists());
        assert!(checkout.join(".git/shallow").is_file());
        assert!(!checkout.join("unavailable/.git").exists());
        let skills = load(&[format!("file://{}", checkout.display())], source.path()).unwrap();
        assert_eq!(skills.entries[0].name, "guide");
    }

    #[cfg(unix)]
    #[test]
    fn clone_helper_never_runs_inherited_askpass_on_http_401() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            os::unix::fs::PermissionsExt,
            process::{Command, Stdio},
            sync::mpsc::{self, TryRecvError},
            thread,
            time::{Duration, Instant},
        };

        if let Ok(url) = std::env::var("SKILLS_TEST_AUTH_URL") {
            let destination = std::env::var_os("SKILLS_TEST_CLONE_DESTINATION").unwrap();
            assert!(clone_repository(&url, Path::new(&destination)).is_err());
            return;
        }

        let directory = tempfile::tempdir().unwrap();
        let helper = directory.path().join("askpass");
        fs::write(
            &helper,
            "#!/bin/sh\nprintf invoked > \"$SKILLS_TEST_ASKPASS_MARKER\"\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let mut invoked = Vec::new();
        for variable in ["GIT_ASKPASS", "SSH_ASKPASS"] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            listener.set_nonblocking(true).unwrap();
            let (child_running, child_exited) = mpsc::channel::<()>();
            let server = thread::spawn(move || {
                let mut requests = 0;
                while child_exited.try_recv() == Err(TryRecvError::Empty) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // macOS hands the listener's non-blocking mode to accepted sockets.
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_read_timeout(Some(Duration::from_secs(1)))
                                .unwrap();
                            stream
                                .set_write_timeout(Some(Duration::from_secs(1)))
                                .unwrap();
                            let mut request = [0; 4096];
                            if stream.read(&mut request).unwrap_or(0) > 0 {
                                requests += 1;
                                let _ = stream.write_all(
                                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"skills-test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => panic!("{error}"),
                    }
                }
                requests
            });
            let marker = directory.path().join(variable);
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "skills::tests::clone_helper_never_runs_inherited_askpass_on_http_401",
                    "--nocapture",
                ])
                .env(
                    "SKILLS_TEST_AUTH_URL",
                    format!("http://{address}/repository.git"),
                )
                .env(
                    "SKILLS_TEST_CLONE_DESTINATION",
                    directory.path().join("checkout"),
                )
                .env("SKILLS_TEST_ASKPASS_MARKER", &marker)
                .env_remove("GIT_ASKPASS")
                .env_remove("SSH_ASKPASS")
                .env(variable, &helper)
                .env("SSH_ASKPASS_REQUIRE", "force")
                .env("NO_PROXY", "127.0.0.1")
                .env("no_proxy", "127.0.0.1")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            let timed_out = child.try_wait().unwrap().is_none();
            if timed_out {
                child.kill().unwrap();
            }
            let output = child.wait_with_output().unwrap();
            drop(child_running);
            assert!(server.join().unwrap() > 0, "No HTTP request for {variable}");
            assert!(!timed_out, "Clone hung with {variable}");
            assert!(
                output.status.success(),
                "{variable}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            if marker.exists() {
                invoked.push(variable);
            }
        }
        assert!(invoked.is_empty(), "Inherited askpass invoked: {invoked:?}");
    }

    #[test]
    fn clone_helper_reports_git_failures() {
        let directory = tempfile::tempdir().unwrap();
        let error = clone_repository(
            directory.path().join("missing").to_str().unwrap(),
            &directory.path().join("checkout"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("git clone failed"));
    }

    #[test]
    fn loads_relative_skill_files_against_the_definition_directory() {
        let base = tempfile::tempdir().unwrap();
        write_skill(base.path(), "guide/SKILL.md", "guide");

        let skills = load(&["file://guide/SKILL.md".into()], base.path()).unwrap();

        assert_eq!(skills.entries[0].name, "guide");
        assert_eq!(
            skills.entries[0].directory,
            base.path().join("guide").canonicalize().unwrap()
        );
    }

    #[test]
    fn rejects_a_skill_file_too_large_to_load_later() {
        let base = tempfile::tempdir().unwrap();
        let body = "x".repeat(MAX_FILE_BYTES);
        fs::write(
            base.path().join("SKILL.md"),
            format!("---\nname: guide\ndescription: useful\n---\n{body}"),
        )
        .unwrap();
        assert!(load(&["file://SKILL.md".into()], base.path()).is_err());
    }

    #[test]
    fn puts_a_multiline_description_on_one_line() {
        let base = tempfile::tempdir().unwrap();
        fs::write(
            base.path().join("SKILL.md"),
            "---\nname: guide\ndescription: |\n  Explains code.\n  Use for reviews.\n---\nBody\n",
        )
        .unwrap();

        let skills = load(&["file://SKILL.md".into()], base.path()).unwrap();

        assert_eq!(
            skills.entries[0].description,
            "Explains code. Use for reviews."
        );
    }
}
