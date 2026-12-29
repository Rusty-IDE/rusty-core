//! Reading one page.
//!
//! `web_fetch.rs` is the tool, `page_reader.rs` gets the page, `public_address.rs` says which computers it may reach, and
//! `page_text.rs` makes text of it.

mod page_reader;
mod page_text;
mod public_address;
mod web_fetch;

pub(super) use page_reader::PageReader;
pub(super) use public_address::is_public;
pub(super) use web_fetch::WebFetch;
