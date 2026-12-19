//! Finding the files that could hold secrets.
//!
//! [`candidates`] only *lists* files, by name. It never opens one. Reading a source is a
//! separate step the caller takes on the user's behalf, per source, because Veilbridge
//! indexes only with the user's permission, source by source.

use std::path::{Path, PathBuf};

use crate::formats::{self, Entry};

/// The kind of credential file a path is, which decides how it is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    DotEnv,
    Npmrc,
    /// `.pypirc` and `~/.aws/credentials`.
    Ini,
    GitCredentials,
    DockerConfig,
    Kubeconfig,
    TerraformVars,
    TerraformState,
}

impl SourceKind {
    pub(crate) fn parse(self, text: &str) -> Vec<Entry> {
        match self {
            SourceKind::DotEnv => formats::parse_dotenv(text),
            SourceKind::Npmrc => formats::parse_npmrc(text),
            SourceKind::Ini => formats::parse_ini(text),
            SourceKind::GitCredentials => formats::parse_git_credentials(text),
            SourceKind::DockerConfig => formats::parse_docker_config(text),
            SourceKind::Kubeconfig => formats::parse_kubeconfig(text),
            SourceKind::TerraformVars => formats::parse_tfvars(text),
            SourceKind::TerraformState => formats::parse_tfstate(text),
        }
    }

    /// Largest file read for this kind. State files are big; the rest are small.
    pub(crate) fn max_bytes(self) -> u64 {
        match self {
            SourceKind::TerraformState => 8 * 1024 * 1024,
            _ => 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub kind: SourceKind,
}

impl Source {
    /// Work out the kind from a path's name, or `None` if it is not a known credential file.
    pub fn detect(path: &Path) -> Option<Source> {
        let name = path.file_name()?.to_str()?;
        let parent = path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("");
        let kind = if name == ".env" || (name.starts_with(".env.") && !is_template(name)) {
            SourceKind::DotEnv
        } else if name == ".npmrc" {
            SourceKind::Npmrc
        } else if name == ".pypirc" || (name == "credentials" && parent == ".aws") {
            SourceKind::Ini
        } else if name == ".git-credentials" {
            SourceKind::GitCredentials
        } else if name == "config.json" && parent == ".docker" {
            SourceKind::DockerConfig
        } else if name == "config" && parent == ".kube" {
            SourceKind::Kubeconfig
        } else if name.ends_with(".tfvars") {
            SourceKind::TerraformVars
        } else if name == "terraform.tfstate" {
            SourceKind::TerraformState
        } else {
            return None;
        };
        Some(Source { path: path.to_path_buf(), kind })
    }
}

/// `.env.example` and friends hold placeholders by convention, not real values.
fn is_template(name: &str) -> bool {
    ["example", "sample", "template", "dist", "defaults"].iter().any(|s| name.ends_with(s))
}

/// Directories never worth descending into.
const SKIP_DIRS: [&str; 9] = ["node_modules", ".git", "target", "vendor", ".venv", "venv", "dist", "build", ".next"];
const MAX_DEPTH: usize = 4;

/// Credential files that could be sources: those in `project_root` (up to four levels
/// down, skipping dependency and build folders) and the usual ones in `home`.
///
/// Symlinks are not followed and not listed. The list is sorted, so it is stable.
pub fn candidates(project_root: &Path, home: Option<&Path>) -> Vec<Source> {
    let mut out = Vec::new();
    walk(project_root, 0, &mut out);
    if let Some(home) = home {
        for rel in [".npmrc", ".pypirc", ".git-credentials", ".docker/config.json", ".aws/credentials", ".kube/config"] {
            let path = home.join(rel);
            if is_regular_file(&path)
                && let Some(s) = Source::detect(&path)
            {
                out.push(s);
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Source>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            let name = entry.file_name();
            if depth < MAX_DEPTH && !SKIP_DIRS.iter().any(|s| name == *s) {
                walk(&path, depth + 1, out);
            }
        } else if ft.is_file()
            && let Some(s) = Source::detect(&path)
        {
            out.push(s);
        }
    }
}

fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x=1").unwrap();
    }

    #[test]
    fn detects_kinds_by_name_and_folder() {
        let kind = |p: &str| Source::detect(Path::new(p)).map(|s| s.kind);
        assert_eq!(kind("/p/.env"), Some(SourceKind::DotEnv));
        assert_eq!(kind("/p/.env.local"), Some(SourceKind::DotEnv));
        assert_eq!(kind("/p/.env.example"), None, "templates hold placeholders");
        assert_eq!(kind("/p/.env.sample"), None);
        assert_eq!(kind("/h/.npmrc"), Some(SourceKind::Npmrc));
        assert_eq!(kind("/h/.aws/credentials"), Some(SourceKind::Ini));
        assert_eq!(kind("/h/credentials"), None, "only inside .aws");
        assert_eq!(kind("/h/.docker/config.json"), Some(SourceKind::DockerConfig));
        assert_eq!(kind("/p/config.json"), None, "only inside .docker");
        assert_eq!(kind("/h/.kube/config"), Some(SourceKind::Kubeconfig));
        assert_eq!(kind("/p/prod.tfvars"), Some(SourceKind::TerraformVars));
        assert_eq!(kind("/p/terraform.tfstate"), Some(SourceKind::TerraformState));
        assert_eq!(kind("/p/README.md"), None);
    }

    #[test]
    fn lists_project_and_home_files_and_skips_dependency_folders() {
        let dir = tempfile::tempdir().unwrap();
        let (project, home) = (dir.path().join("project"), dir.path().join("home"));
        for f in [".env", "api/.env.production", "infra/prod.tfvars", "node_modules/pkg/.env", "target/debug/.env", ".git/.env", ".env.example", "README.md"] {
            touch(&project, f);
        }
        for f in [".npmrc", ".aws/credentials", ".docker/config.json", ".bashrc"] {
            touch(&home, f);
        }
        let found: Vec<String> = candidates(&project, Some(&home))
            .iter()
            .map(|s| s.path.strip_prefix(dir.path()).unwrap().display().to_string().replace('\\', "/"))
            .collect();
        assert_eq!(
            found,
            vec!["home/.aws/credentials", "home/.docker/config.json", "home/.npmrc", "project/.env", "project/api/.env.production", "project/infra/prod.tfvars"]
        );
    }

    #[test]
    fn listing_does_not_read_the_files() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), ".env");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path().join(".env"), std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        assert_eq!(candidates(dir.path(), None).len(), 1, "an unreadable file is still listed, because listing never opens it");
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_neither_followed_nor_listed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        touch(outside.path(), ".env");
        let project = dir.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::os::unix::fs::symlink(outside.path().join(".env"), project.join(".env")).unwrap();
        std::os::unix::fs::symlink(outside.path(), project.join("linked")).unwrap();
        assert!(candidates(&project, None).is_empty());
    }

    #[test]
    fn depth_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "a/b/c/d/.env");
        touch(dir.path(), "a/b/c/d/e/.env");
        assert_eq!(candidates(dir.path(), None).len(), 1);
    }
}
