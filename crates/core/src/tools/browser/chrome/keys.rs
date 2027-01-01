//! The keys of a keyboard, as Chrome wants to be told.

use serde_json::{json, Value};

/// Keys that are no letters: what they are called, their number, and what they type.
const NAMED: [(&str, u32, &str); 15] = [
    ("Enter", 13, "\r"),
    ("Tab", 9, ""),
    ("Escape", 27, ""),
    ("Backspace", 8, ""),
    ("Delete", 46, ""),
    ("Space", 32, " "),
    ("ArrowLeft", 37, ""),
    ("ArrowUp", 38, ""),
    ("ArrowRight", 39, ""),
    ("ArrowDown", 40, ""),
    ("Home", 36, ""),
    ("End", 35, ""),
    ("PageUp", 33, ""),
    ("PageDown", 34, ""),
    ("F2", 113, ""),
];

/// What can be held down, and its bit.
const HELD: [(&str, u32); 4] = [("Alt", 1), ("Control", 2), ("Meta", 4), ("Shift", 8)];

/// What to send for a key such as `Enter`, `a` or `Control+Shift+k`. The error is for the model.
pub fn key(name: &str) -> Result<Value, String> {
    // A plus sign can be the key itself.
    let (held, last) = match name.rsplit_once('+') {
        Some((held, last)) if !last.is_empty() => (held, last),
        Some((held, _)) => (held.trim_end_matches('+'), "+"),
        None => ("", name),
    };
    let mut modifiers = 0;
    for word in held.split('+').filter(|word| !word.is_empty()) {
        let known = HELD
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(word));
        let (_, bit) = known.ok_or_else(|| unknown(name))?;
        modifiers |= bit;
    }
    let named = NAMED
        .iter()
        .find(|(name, ..)| name.eq_ignore_ascii_case(last));
    let (key, code, number, types): (String, String, u32, String) = match (named, one_letter(last))
    {
        (Some(&("Space", number, types)), _) => (" ".into(), "Space".into(), number, types.into()),
        (Some(&(name, number, types)), _) => (name.into(), name.into(), number, types.into()),
        (None, Some(letter)) => (
            last.into(),
            code_of(letter),
            number_of(letter),
            last.to_owned(),
        ),
        (None, None) => return Err(unknown(name)),
    };
    let mut pressed = json!({
        "key": key,
        "code": code,
        "windowsVirtualKeyCode": number,
        "modifiers": modifiers,
    });
    // With Control, Alt or Meta a key is a shortcut and types nothing.
    if modifiers & !8 == 0 && !types.is_empty() {
        pressed["text"] = types.into();
    }
    Ok(pressed)
}

fn one_letter(text: &str) -> Option<char> {
    let mut letters = text.chars();
    letters.next().filter(|_| letters.next().is_none())
}

fn code_of(letter: char) -> String {
    match letter {
        'a'..='z' | 'A'..='Z' => format!("Key{}", letter.to_ascii_uppercase()),
        '0'..='9' => format!("Digit{letter}"),
        _ => String::new(),
    }
}

fn number_of(letter: char) -> u32 {
    if letter.is_ascii_alphanumeric() {
        letter.to_ascii_uppercase().into()
    } else {
        0
    }
}

fn unknown(name: &str) -> String {
    let named: Vec<_> = NAMED.iter().map(|(name, ..)| *name).collect();
    format!(
        "{name} is no key. Give a letter or one of {}, and before it Control+, Shift+, Alt+ or Meta+ to hold that down.",
        named.join(", ")
    )
}
