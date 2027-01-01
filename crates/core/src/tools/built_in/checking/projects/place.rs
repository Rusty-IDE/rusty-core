//! One folder, as a description looks at it.

use std::path::Path;

use ignore::overrides::OverrideBuilder;
use regex::Regex;

use crate::{
    protocol::{RunScope, WorkspacePath},
    tools::{FileError, Files, ListQuery},
};

/// A folder with files that show a technology.
pub struct Place<'a> {
    files: &'a dyn Files,
    scope: &'a RunScope,
    /// Where it is.
    pub folder: WorkspacePath,
    /// The files that show the technology.
    found: Vec<WorkspacePath>,
    /// What they hold.
    pub text: String,
}

impl<'a> Place<'a> {
    /// Reads the files that show the technology. One that cannot be read counts as empty.
    pub async fn read(
        files: &'a dyn Files,
        scope: &'a RunScope,
        folder: &WorkspacePath,
        found: Vec<WorkspacePath>,
    ) -> Self {
        let mut text = String::new();
        for path in &found {
            let content = files.read(path).await;
            text += &content.map_or_else(|_| String::new(), |content| content.text);
            text.push('\n');
        }
        Self {
            files,
            scope,
            folder: folder.clone(),
            found,
            text,
        }
    }

    /// Whether one of these is a file here or a word in the files that were found.
    pub async fn has(&self, wanted: &[String]) -> bool {
        for wanted in wanted {
            let is_found = self
                .found
                .iter()
                .any(|path| fits(std::slice::from_ref(wanted), path));
            if is_found || holds_word(&self.text, wanted) || self.exists(&self.folder, wanted).await
            {
                return true;
            }
        }
        false
    }

    /// Whether one of these files is in this folder or one above.
    pub async fn has_above(&self, wanted: &[String]) -> bool {
        let mut folder = self.folder.clone();
        loop {
            for wanted in wanted {
                if self.exists(&folder, wanted).await {
                    return true;
                }
            }
            if folder == WorkspacePath::default() {
                return false;
            }
            folder = folder.folder();
        }
    }

    async fn exists(&self, folder: &WorkspacePath, file: &str) -> bool {
        match folder.join(file) {
            Ok(path) if file.ends_with('/') => self.is_folder(path).await,
            Ok(path) => exists(self.files, &path).await,
            Err(_) => false,
        }
    }

    async fn is_folder(&self, folder: WorkspacePath) -> bool {
        let query = ListQuery {
            folder,
            levels: 1,
            only: Vec::new(),
            limit: 1,
        };
        self.files.list(&query, self.scope).await.is_ok()
    }
}

/// Whether there is such a file, text or not.
pub async fn exists(files: &dyn Files, path: &WorkspacePath) -> bool {
    match files.read(path).await {
        Ok(_) | Err(FileError::NotText | FileError::TooLarge) => true,
        Err(
            FileError::NotFound
            | FileError::OutOfDate
            | FileError::Outside
            | FileError::BelongsToGit
            | FileError::NotAllowed(_)
            | FileError::BadPattern(_)
            | FileError::Library(_)
            | FileError::Cancelled
            | FileError::Unavailable(_),
        ) => false,
    }
}

/// Whether a path fits one of these patterns, such as `*.csproj` or `**/tests/*.rs`. A later pattern that begins with
/// `!` takes paths out again.
pub fn fits(patterns: &[String], path: &WorkspacePath) -> bool {
    let mut builder = OverrideBuilder::new("");
    for pattern in patterns {
        if builder.add(pattern).is_err() {
            return false;
        }
    }
    builder.build().is_ok_and(|built| {
        built
            .matched(Path::new(path.as_str()), false)
            .is_whitelist()
    })
}

/// Whether the text holds this, and not only as a piece of a longer word.
pub fn holds_word(text: &str, word: &str) -> bool {
    let is_letter = |letter: Option<char>| letter.is_some_and(|letter| letter.is_alphanumeric());
    let edge = |letter| if is_letter(letter) { r"\b" } else { "" };
    let (start, end) = (edge(word.chars().next()), edge(word.chars().last()));
    let pattern = format!("{start}{}{end}", regex::escape(word));
    Regex::new(&pattern).is_ok_and(|pattern| pattern.is_match(text))
}
