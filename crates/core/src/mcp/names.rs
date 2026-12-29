//! The names of the tools of a server.

use crate::protocol::ToolName;

/// What providers accept.
const LONGEST: usize = 64;

/// `mcp__server__tool`, so that two servers can have a tool with the same name.
///
/// Providers allow only letters, digits, `_` and `-`. A name that had to be changed for that, or cut, ends with a number made
/// from the original, so that two different ones stay different.
pub(super) fn tool_name(server: &str, tool: &str) -> ToolName {
    let wanted = format!("mcp__{server}__{tool}");
    let allowed = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
    let mut name = wanted.replace(|letter| !allowed(letter), "_");
    if name != wanted || name.len() > LONGEST {
        let ending = format!("_{:08x}", number_of(&wanted));
        name.truncate(LONGEST - ending.len());
        name += &ending;
    }
    ToolName(name)
}

/// Always the same for a text (FNV-1a), because a new name would make the provider forget its cache.
fn number_of(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |number, byte| {
        (number ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
