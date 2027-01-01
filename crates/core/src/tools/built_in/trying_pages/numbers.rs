//! The short names of elements.

use std::collections::HashMap;

use crate::tools::ElementId;

/// Gives each element a number, such as 3 for `e3`.
#[derive(Default)]
pub struct Numbers {
    /// Those of the document that is open.
    given: HashMap<ElementId, u32>,
    /// It goes on over documents, so an old name never means something new.
    last: u32,
}

impl Numbers {
    /// The number of an element, which it keeps.
    pub fn of(&mut self, element: ElementId) -> u32 {
        let last = &mut self.last;
        *self.given.entry(element).or_insert_with(|| {
            *last += 1;
            *last
        })
    }

    /// The element that was given this number, if its document is still open.
    pub fn element(&self, number: u32) -> Option<ElementId> {
        let mut given = self.given.iter();
        given
            .find(|(_, has)| **has == number)
            .map(|(element, _)| *element)
    }

    /// Another document is open.
    pub fn forget(&mut self) {
        self.given.clear();
    }
}
