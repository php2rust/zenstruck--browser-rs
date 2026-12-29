//! Upstream: zenstruck/browser src/Browser/Htmlable.php src/Browser/Session/Playwright/Selectors.php

use std::path::Path;

use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::assert::fail;
use crate::error::invalid_argument;
use crate::mink::{NodeElement, Selector, TraversableElement as _, WebAssert, element_not_found};
use crate::{Browser, HttpOptions, Result, Session};

/// The actions and the assertions of a browser for pages.
///
/// A `selector` of a field is its id, its name, its label or its value; that
/// of an element is a CSS selector.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
pub trait Htmlable: Browser {
    /// Goes to the URL.
    fn visit(self, uri: &str) -> Result<Self> {
        self.session().request("GET", uri, HttpOptions::new())?;

        Ok(self)
    }

    /// The response is HTML.
    fn assert_html(self) -> Result<Self> {
        self.assert_content_type("html")
    }

    /// The page shows the text.
    fn assert_see(self, expected: &str) -> Result<Self> {
        run(self, |assert| assert.page_text_contains(expected))
    }

    /// The page does not show the text.
    fn assert_not_see(self, expected: &str) -> Result<Self> {
        run(self, |assert| assert.page_text_not_contains(expected))
    }

    /// The element shows the text.
    fn assert_see_in(self, selector: &str, expected: &str) -> Result<Self> {
        run(self, |assert| {
            assert.element_text_contains(Selector::Css, selector, expected)
        })
    }

    /// The element does not show the text.
    fn assert_not_see_in(self, selector: &str, expected: &str) -> Result<Self> {
        run(self, |assert| {
            assert.element_text_not_contains(Selector::Css, selector, expected)
        })
    }

    /// The page has the element.
    fn assert_see_element(self, selector: &str) -> Result<Self> {
        run(self, |assert| {
            assert.element_exists(Selector::Css, selector).map(drop)
        })
    }

    /// The page does not have the element.
    fn assert_not_see_element(self, selector: &str) -> Result<Self> {
        run(self, |assert| {
            assert.element_not_exists(Selector::Css, selector)
        })
    }

    /// The page has the number of elements.
    fn assert_element_count(self, selector: &str, count: usize) -> Result<Self> {
        run(self, |assert| {
            assert.elements_count(Selector::Css, selector, count)
        })
    }

    /// The attribute of the element contains the text.
    fn assert_element_attribute_contains(
        self,
        selector: &str,
        attribute: &str,
        expected: &str,
    ) -> Result<Self> {
        run(self, |assert| {
            assert.element_attribute_contains(Selector::Css, selector, attribute, expected)
        })
    }

    /// The attribute of the element does not contain the text.
    fn assert_element_attribute_not_contains(
        self,
        selector: &str,
        attribute: &str,
        expected: &str,
    ) -> Result<Self> {
        run(self, |assert| {
            assert.element_attribute_not_contains(Selector::Css, selector, attribute, expected)
        })
    }

    /// Sets the value of the field.
    fn fill_field(self, selector: &str, value: &str) -> Result<Self> {
        self.get_field(selector)?.set_value(value)?;

        Ok(self)
    }

    /// Selects the checkbox or the radio button.
    fn check_field(self, selector: &str) -> Result<Self> {
        let field = self.get_field(selector)?;
        let is_radio = field
            .get_attribute("type")?
            .is_some_and(|kind| kind.to_lowercase() == "radio");
        if is_radio {
            field.select_option(&field.get_attribute("value")?.unwrap_or_default(), false)?;
        } else {
            field.check()?;
        }

        Ok(self)
    }

    /// Clears the checkbox.
    fn uncheck_field(self, selector: &str) -> Result<Self> {
        self.get_field(selector)?.uncheck()?;

        Ok(self)
    }

    /// Selects the field: a checkbox or a radio button for a null, an option
    /// for a text, some options for an array.
    fn select_field(self, selector: &str, value: impl Into<Value>) -> Result<Self> {
        match value.into() {
            Value::Array(values) => {
                let values = values
                    .values()
                    .filter_map(Value::to_php_string)
                    .map(|value| value.to_string_lossy().into_owned())
                    .collect::<Vec<_>>();

                self.select_field_options(selector, &values)
            }
            Value::String(value) => self.select_field_option(selector, &value.to_string_lossy()),
            _ => self.check_field(selector),
        }
    }

    /// Selects one option of the field.
    fn select_field_option(self, selector: &str, value: &str) -> Result<Self> {
        self.get_field(selector)?.select_option(value, false)?;

        Ok(self)
    }

    /// Selects some options of the field, or removes the selection when
    /// there are none.
    fn select_field_options(self, selector: &str, values: &[impl AsRef<str>]) -> Result<Self> {
        let field = self.get_field(selector)?;
        if values.is_empty() {
            field.set_value(PhpArray::new())?;
        }
        for value in values {
            field.select_option(value.as_ref(), true)?;
        }

        Ok(self)
    }

    /// Sets the file of the field.
    fn attach_file(self, selector: &str, filename: impl AsRef<Path>) -> Result<Self> {
        self.attach_files(selector, [filename])
    }

    /// Sets the files of the field.
    fn attach_files(
        self,
        selector: &str,
        filenames: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> Result<Self> {
        for filename in filenames {
            let filename = filename.as_ref();
            let name = filename.to_string_lossy();
            if !filename.exists() {
                return Err(invalid_argument(format!("File \"{name}\" does not exist.")));
            }
            self.get_field(selector)?.attach_file(&name)?;
        }

        Ok(self)
    }

    /// Clicks a button, a link or an element with a CSS selector.
    fn click(self, selector: &str) -> Result<Self> {
        self.get_clickable_element(selector)?.click()?;

        Ok(self)
    }

    /// The field has the value.
    fn assert_field_equals(self, selector: &str, expected: &str) -> Result<Self> {
        run(self, |assert| assert.field_value_equals(selector, expected))
    }

    /// The field does not have the value.
    fn assert_field_not_equals(self, selector: &str, expected: &str) -> Result<Self> {
        run(self, |assert| {
            assert.field_value_not_equals(selector, expected)
        })
    }

    /// The option of the field is selected.
    fn assert_selected(self, selector: &str, expected: &str) -> Result<Self> {
        self.session()
            .assert()?
            .field_value_contains(selector, expected, false)?;

        Ok(self)
    }

    /// The option of the field is not selected.
    fn assert_not_selected(self, selector: &str, expected: &str) -> Result<Self> {
        self.session()
            .assert()?
            .field_value_contains(selector, expected, true)?;

        Ok(self)
    }

    /// The checkbox or the radio button is selected.
    fn assert_checked(self, selector: &str) -> Result<Self> {
        run(self, |assert| assert.checkbox_checked(selector))
    }

    /// The checkbox or the radio button is not selected.
    fn assert_not_checked(self, selector: &str) -> Result<Self> {
        run(self, |assert| assert.checkbox_not_checked(selector))
    }

    /// Clicks, does not follow the redirect, and collects the data of the
    /// request.
    fn click_and_intercept(self, selector: &str) -> Result<Self> {
        self.intercept_redirects().with_profiling()?.click(selector)
    }

    /// The button, the link or the element with a CSS selector.
    fn get_clickable_element(&self, selector: &str) -> Result<NodeElement> {
        self.session().page()?;
        self.session()
            .eventually(|session| find_clickable_element(session, selector))
    }

    /// The field.
    fn get_field(&self, selector: &str) -> Result<NodeElement> {
        self.session().page()?;
        self.session().eventually(|session| {
            session
                .get_page()
                .find_field(selector)?
                .ok_or_else(|| element_not_found("form field", "id|name|label|value", selector))
        })
    }
}

fn run<B: Browser>(browser: B, assertion: impl Fn(&WebAssert) -> Result<()>) -> Result<B> {
    browser.session().assert()?.run(assertion)?;

    Ok(browser)
}

fn find_clickable_element(session: &Session, selector: &str) -> Result<NodeElement> {
    let page = session.get_page();
    let arguments = || PhpArray::list([Value::string(selector)]);
    let button = page.find_button(selector)?;
    let mut element = button.clone();
    if element.is_none() {
        element = page.find_link(selector)?;
    }
    if element.is_none() {
        element = page.find(Selector::Css, selector)?;
    }
    let element =
        element.ok_or_else(|| fail("Clickable element \"%s\" not found.", &arguments()))?;
    if !element.is_visible()? {
        return Err(fail(
            "Clickable element \"%s\" is not visible.",
            &arguments(),
        ));
    }
    if let Some(button) = button
        && !button.is_visible()?
    {
        return Err(fail("Button \"%s\" is not visible.", &arguments()));
    }

    Ok(element)
}
