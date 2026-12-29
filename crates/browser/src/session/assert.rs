//! Upstream: zenstruck/browser src/Browser/Session/Assert.php

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};

use crate::assert::{self, Expect, fail, is_true};
use crate::error::is_a;
use crate::mink::{EXPECTATION_EXCEPTION, Selector, WebAssert};
use crate::{Result, Session};

/// The assertions of [`WebAssert`], whose failures are those of an assertion.
#[derive(Clone, Debug)]
pub struct Assert {
    web_assert: WebAssert,
    session: Session,
}

/// The failure for an `ExpectationException`.
fn failure(error: Thrown) -> Thrown {
    if is_a(&error, EXPECTATION_EXCEPTION) {
        fail(&error.message.to_string_lossy(), &PhpArray::new())
    } else {
        error
    }
}

impl Assert {
    /// `new Assert(new WebAssert($session))`.
    #[must_use]
    pub fn new(session: Session) -> Self {
        Self {
            web_assert: WebAssert::new(session.clone()),
            session,
        }
    }

    /// Makes the assertions of `assertion`: again while they fail and the
    /// page can still change.
    ///
    /// # Errors
    ///
    /// The failure, or the exception of the assertion.
    pub fn run<T>(&self, assertion: impl Fn(&WebAssert) -> Result<T>) -> Result<T> {
        self.session.eventually(|_| self.run_once(&assertion))
    }

    /// Makes the assertions of `assertion` one time.
    ///
    /// # Errors
    ///
    /// The failure, or the exception of the assertion.
    pub fn run_once<T>(&self, assertion: impl FnOnce(&WebAssert) -> Result<T>) -> Result<T> {
        assertion(&self.web_assert).map_err(failure)
    }

    /// The value of the field, or one of its values, is `expected`; not so
    /// when `negated`.
    ///
    /// # Errors
    ///
    /// The failure.
    pub fn field_value_contains(
        &self,
        selector: &str,
        expected: &str,
        negated: bool,
    ) -> Result<()> {
        self.session.eventually(|_| {
            let value = self
                .run_once(|assert| assert.field_exists(selector))?
                .get_value()?;
            let values = match value {
                Value::Array(values) => values,
                Value::Null => PhpArray::new(),
                value => PhpArray::list([value]),
            };
            let assertion = assert::that(values);
            if negated {
                assertion.does_not_contain(expected)?;
            } else {
                assertion.contains(expected)?;
            }

            Ok(())
        })
    }

    /// The element is visible; not so when `negated`.
    ///
    /// # Errors
    ///
    /// The failure.
    pub fn element_visible(&self, selector: &str, negated: bool) -> Result<()> {
        self.session.eventually(|_| {
            let element = match self.web_assert.element_exists(Selector::Css, selector) {
                Err(error) if negated && is_a(&error, EXPECTATION_EXCEPTION) => return Ok(()),
                element => element.map_err(failure)?,
            };

            is_true(
                element.is_visible()? != negated,
                if negated {
                    "Expected element \"%s\" to not be visible but it is."
                } else {
                    "Expected element \"%s\" to be visible but it isn't."
                },
                &PhpArray::list([Value::string(selector)]),
            )
        })
    }
}
