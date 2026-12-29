//! The words of a request that can stand in code. Used when no small model helps.

/// The shortest word that says something.
const SHORTEST: usize = 4;

/// Words that say nothing about where to look.
const COMMON: &[&str] = &[
    "about",
    "also",
    "around",
    "between",
    "code",
    "current",
    "does",
    "each",
    "every",
    "file",
    "find",
    "focusing",
    "from",
    "function",
    "functions",
    "have",
    "implementation",
    "include",
    "including",
    "into",
    "line",
    "lines",
    "need",
    "needed",
    "read",
    "relevant",
    "show",
    "that",
    "their",
    "them",
    "there",
    "these",
    "this",
    "those",
    "what",
    "when",
    "where",
    "which",
    "while",
    "with",
    "without",
];

/// At most `most` words, each once. The longest come first, because they are the rarest in code.
pub(super) fn words_of(request: &str, most: usize) -> Vec<String> {
    let is_in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut words: Vec<_> = request
        .split(|letter| !is_in_word(letter))
        .map(str::to_lowercase)
        .filter(|word| word.chars().count() >= SHORTEST && !COMMON.contains(&word.as_str()))
        .collect();
    words.sort_by(|one, other| other.len().cmp(&one.len()).then(one.cmp(other)));
    words.dedup();
    words.truncate(most);
    words
}
