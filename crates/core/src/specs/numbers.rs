//! The numbers of requirements and criteria.

use std::collections::BTreeSet;

/// A range that is longer is a mistake.
const LONGEST_RANGE: u32 = 200;

/// The numbers behind this letter, such as 1, 2, 3 and 7 in `C1–C3, C7`.
pub(super) fn numbers_in(text: &str, letter: char) -> BTreeSet<u32> {
    let mut found = BTreeSet::new();
    let mut before: Option<u32> = None;
    for word in text.split(|sign: char| sign.is_whitespace() || ",;:.()`*/".contains(sign)) {
        // All kinds of dashes are written in a range.
        for (place, part) in word.split(['-', '–', '—']).enumerate() {
            let number = part.strip_prefix(letter).or((place > 0).then_some(part));
            let Some(number) = number.and_then(|number| number.parse::<u32>().ok()) else {
                before = None;
                continue;
            };
            let first = before
                .filter(|first| place > 0 && *first < number && number - first < LONGEST_RANGE);
            found.extend(first.unwrap_or(number)..=number);
            before = Some(number);
        }
        before = None;
    }
    found
}

/// What is wrong with the numbers of one kind. They may stand in any order, because one that is added later gets the next
/// number.
pub(super) fn problems(letter: char, numbers: &[u32]) -> Vec<String> {
    let all: BTreeSet<_> = numbers.iter().copied().collect();
    let last = all.last().copied().unwrap_or(0);
    let is_twice = |number: &&u32| numbers.iter().filter(|other| other == number).count() > 1;
    let twice: BTreeSet<_> = numbers.iter().filter(is_twice).collect();
    let twice = twice
        .into_iter()
        .map(|number| format!("{letter}{number} is there twice."));
    let missing = (1..=last).filter(|number| !all.contains(number));
    let missing = missing
        .map(|number| format!("{letter}{number} is missing. The numbers go on without gaps."));
    // A wrong number such as C1000 would name hundreds.
    twice.chain(missing.take(5)).collect()
}
