//! Puts the lines that several patterns found in order.

use std::collections::BTreeMap;

use crate::{
    protocol::WorkspacePath,
    tools::{SearchHit, SearchResult},
};

/// The most lines of one file, so that one file cannot crowd out the others.
const MOST_OF_A_FILE: usize = 5;

struct Found {
    hit: SearchHit,
    /// How many patterns found it.
    patterns: usize,
    /// The first pattern that did. Patterns come with the best first.
    first: usize,
}

/// The lines most patterns found come first, then those of better patterns. `results` has one result for each pattern.
pub(super) fn best_first(results: Vec<SearchResult>) -> Vec<SearchHit> {
    let mut found: BTreeMap<(WorkspacePath, u32), Found> = BTreeMap::new();
    for (first, result) in results.into_iter().enumerate() {
        for hit in result.hits {
            let line = found.entry((hit.path.clone(), hit.line));
            line.or_insert(Found {
                hit,
                patterns: 0,
                first,
            })
            .patterns += 1;
        }
    }
    let mut found: Vec<_> = found.into_values().collect();
    // Lines that are equally good stay in the order of the files.
    found.sort_by_key(|found| (usize::MAX - found.patterns, found.first));
    let mut of_file: BTreeMap<WorkspacePath, usize> = BTreeMap::new();
    found.retain(|found| {
        let count = of_file.entry(found.hit.path.clone()).or_default();
        *count += 1;
        *count <= MOST_OF_A_FILE
    });
    found.into_iter().map(|found| found.hit).collect()
}
