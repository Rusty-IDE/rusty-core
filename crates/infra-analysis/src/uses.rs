//! Which file uses which folder or file: modules of Terraform, and units of Terragrunt with what they include and read.
//!
//! Terragrunt works out paths while it runs. The usual functions for that are understood here. What is written in any
//! other way is left out, and never guessed.
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    doc::hcl::{Attr, Hcl},
    graph::{dir_of, include_target, join, strings, strip_comments},
};

/// What each file uses, by its path. A folder stands for the module or unit in it.
pub type Uses = BTreeMap<String, BTreeSet<String>>;

const READS: &str = "read_terragrunt_config(";

/// The modules in this repository that a file of Terraform calls.
pub(crate) fn of_terraform(path: &str, file: &Hcl) -> BTreeSet<String> {
    let calls = file.body.blocks_of("module");
    let sources = calls.filter_map(|call| call.body.attr("source"));
    sources
        .filter_map(|source| local_folder(dir_of(path), source.literal()?))
        .collect()
}

/// What a unit of Terragrunt uses. `texts` has the text and the content of every Terragrunt file.
///
/// An included file is worked out as if its lines were in the unit, because Terragrunt does that too.
pub(crate) fn of_unit(
    path: &str,
    includes: &[String],
    texts: &BTreeMap<&str, (&str, Hcl)>,
    all: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut used: BTreeSet<_> = includes.iter().cloned().collect();
    let files = std::iter::once(path).chain(includes.iter().map(String::as_str));
    for file in files {
        let Some((text, content)) = texts.get(file) else {
            continue;
        };
        let place = Place {
            unit: path,
            top: includes.first().map_or(path, String::as_str),
            all,
        };
        used.extend(place.folders(content));
        used.extend(place.files_read(text));
    }
    used.remove(path);
    used
}

/// Where paths of Terragrunt begin.
struct Place<'a> {
    unit: &'a str,
    /// The file that the unit includes.
    top: &'a str,
    all: &'a BTreeSet<String>,
}

impl Place<'_> {
    /// The modules and units it names.
    fn folders(&self, content: &Hcl) -> Vec<String> {
        let blocks = |kind, name| {
            let blocks = content.body.blocks_of(kind);
            blocks.filter_map(move |block| block.body.attr(name))
        };
        let one = blocks("terraform", "source").chain(blocks("dependency", "config_path"));
        let one = one.filter_map(|attr: &Attr| self.resolve(attr.value.trim().trim_matches('"')));
        let several = blocks("dependencies", "paths").flat_map(|attr| strings(&attr.value));
        one.chain(several.filter_map(|path| self.resolve(&path)))
            .collect()
    }

    /// The files whose values it reads, such as `region.hcl`.
    fn files_read(&self, text: &str) -> Vec<String> {
        let code = strip_comments(text);
        let calls = code.split(READS).skip(1);
        let targets = calls.filter_map(|call| {
            let line = call.lines().next()?.trim_start();
            if line.starts_with("find_in_parent_folders(") {
                return include_target(self.unit, line, self.all);
            }
            self.resolve(line.strip_prefix('"')?.split('"').next()?)
        });
        targets.filter(|file| self.all.contains(file)).collect()
    }

    /// A path of the repository, when the written one leads there.
    fn resolve(&self, written: &str) -> Option<String> {
        let after = |start: &str| written.strip_prefix(start);
        if let Some(rest) = after("${get_repo_root()}") {
            return local_folder("", &format!("./{rest}"));
        }
        if let Some(rest) = after("${get_terragrunt_dir()}") {
            return local_folder(dir_of(self.unit), &format!("./{rest}"));
        }
        if let Some(rest) = after("${get_parent_terragrunt_dir()}") {
            return local_folder(dir_of(self.top), &format!("./{rest}"));
        }
        if let Some((search, rest)) = after("${dirname(").and_then(|rest| rest.split_once(")}")) {
            let file = include_target(self.unit, search, self.all)?;
            return local_folder(dir_of(&file), &format!("./{rest}"));
        }
        local_folder(dir_of(self.unit), written)
    }
}

/// `None` for a source that is fetched, and for one that is only known while it runs.
fn local_folder(from: &str, written: &str) -> Option<String> {
    let is_local = written.starts_with("./") || written.starts_with("../");
    // Two slashes say which part of the source is copied. The path stays the same.
    let is_plain = !written.contains('$') && !written.contains("::");
    (is_local && is_plain).then(|| join(from, written))?
}
