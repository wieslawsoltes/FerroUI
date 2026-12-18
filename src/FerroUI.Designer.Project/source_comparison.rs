//! Read the Git side of an authored XAML or RSX source comparison.
use crate::{git_review, require, ProjectError, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_SOURCE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub workspace: PathBuf,
    pub path: PathBuf,
    pub reference: String,
    pub current: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SourceComparison {
    /// Path relative to the Git worktree containing the authored file.
    pub path: String,
    pub reference: String,
    pub commit: String,
    /// A missing historical blob represents a newly added source file.
    pub previous: Option<String>,
    pub current: String,
}

pub fn compare(request: Request) -> Result<SourceComparison> {
    let reference = request.reference.trim();
    require(
        !reference.is_empty() && reference.len() <= 512 && !reference.chars().any(char::is_control),
        "Choose a local Git branch, tag, or commit",
    )?;
    require(
        request.current.len() <= MAX_SOURCE_BYTES,
        "The current source exceeds 1 MiB",
    )?;
    let workspace = request.workspace.canonicalize()?;
    let file = request.path.canonicalize()?;
    require(
        workspace.is_dir() && file.is_file() && file.starts_with(&workspace),
        "Choose a source file inside the current workspace",
    )?;
    require(
        file.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("xaml") || extension.eq_ignore_ascii_case("rs")
        }),
        "Choose a FerroUI XAML or Rust file",
    )?;
    let directory = file.parent().expect("canonical source file has a parent");
    let root = git_review::worktree(directory)
        .map_err(|_| ProjectError("Source comparison needs a local Git worktree".into()))?;
    let commit = git_review::commit(directory, reference).map_err(|_| {
        ProjectError(format!(
            "Git reference {reference:?} is unavailable locally"
        ))
    })?;
    let path = git_review::relative_path(&root, &file)?;
    let previous = git_review::blob(&root, &commit, &path, MAX_SOURCE_BYTES as u64)?
        .map(String::from_utf8)
        .transpose()
        .map_err(|_| ProjectError("The Git source must be UTF-8".into()))?;
    Ok(SourceComparison {
        path,
        reference: reference.into(),
        commit,
        previous,
        current: request.current,
    })
}
