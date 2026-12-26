//! The part of behat/mink that the browser uses: selectors, the elements of a
//! page and the assertions about a page.
//!
//! behat/mink source copyright (c) 2011-2015 Konstantin Kudryashov;
//! distributed under MIT.
//!
//! Upstream: none

mod element;
mod exception;
mod selector;
mod web_assert;

pub use element::{DocumentElement, NodeElement, TraversableElement};
pub(crate) use exception::{
    DRIVER_EXCEPTION, EXPECTATION_EXCEPTION, MINK_PARENTS, driver, element_not_found, unsupported,
};
pub use selector::{ExactNamedSelector, Locator, NamedSelector, Selector, escape_literal, prepend};
pub use web_assert::WebAssert;
