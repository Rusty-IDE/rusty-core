//! The fixed texts a context is made of, and the user's edits of them.
//!
//! All texts are in `texts.xml`, so everything the core tells a model can be read in one place.

mod read_xml;
mod texts;

pub(super) use texts::{Chosen, Include};
pub use texts::{Fingerprint, Part, PartError, PersonalEdit, Texts};
