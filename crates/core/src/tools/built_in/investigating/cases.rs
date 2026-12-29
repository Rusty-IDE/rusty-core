//! Keeps the cases of a project on the disk.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{case::Case, case_text::for_people, steps::Draft};
use crate::tools::files::write_whole;

const FOLDER: &str = ".rusty/investigations";

/// The most of an output that is kept, in characters.
const LONGEST_OUTPUT: usize = 200_000;

/// How long the title in an id can be.
const LONGEST_NAME: usize = 48;

/// The cases of a project.
pub struct Cases(PathBuf);

impl Cases {
    /// Those of the project in this folder.
    pub fn of(project: &Path) -> Self {
        Self(project.join(FOLDER))
    }

    /// Reads a case.
    pub fn load(&self, id: &str) -> Result<Case, String> {
        let is_plain =
            |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '-';
        let text = if !id.is_empty() && id.chars().all(is_plain) {
            fs::read_to_string(self.0.join(id).join("case.json"))
        } else {
            Err(io::ErrorKind::NotFound.into())
        };
        match text {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|problem| format!("The case \"{id}\" cannot be read: {problem}.")),
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => {
                Err(format!("There is no case \"{id}\"."))
            }
            Err(problem) => Err(format!("The case \"{id}\" cannot be read: {problem}.")),
        }
    }

    /// Every case that can be read, the latest first.
    pub fn all(&self) -> Vec<Case> {
        let entries = fs::read_dir(&self.0).into_iter().flatten().flatten();
        let read = |entry: fs::DirEntry| self.load(entry.file_name().to_str()?).ok();
        let mut cases: Vec<_> = entries.filter_map(read).collect();
        cases.sort_by(|one, other| other.updated_at.cmp(&one.updated_at));
        cases
    }

    /// An id for a new case, such as `20261228-login-hangs`.
    pub fn new_id(&self, day: &str, title: &str) -> String {
        let is_word = |sign: char| sign.is_ascii_alphanumeric();
        let words = title.split(|sign| !is_word(sign));
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let name: String = words.join("-").chars().take(LONGEST_NAME).collect();
        let name = format!("{day}-{}", name.to_lowercase());
        let name = name.trim_end_matches('-');
        let others = (2..).map(|number| format!("{name}-{number}"));
        let mut names = std::iter::once(name.to_owned()).chain(others);
        let free = names.find(|name| !self.0.join(name).exists());
        free.unwrap_or_else(|| name.to_owned())
    }

    /// Saves a case with its outputs. Git ignores the folder, because outputs can hold anything.
    pub fn save(&self, draft: &Draft) -> io::Result<()> {
        let folder = self.0.join(&draft.case.id);
        fs::create_dir_all(&folder)?;
        let ignore = self.0.join(".gitignore");
        if !ignore.exists() {
            fs::write(ignore, "# Investigations stay on this machine.\n*\n")?;
        }
        for (file, output) in &draft.outputs {
            let output: String = output.chars().take(LONGEST_OUTPUT).collect();
            write_whole(&folder.join(file), output.as_bytes())?;
        }
        let json = serde_json::to_vec_pretty(&draft.case)?;
        write_whole(&folder.join("case.json"), &json)?;
        write_whole(&folder.join("case.md"), for_people(&draft.case).as_bytes())
    }
}
