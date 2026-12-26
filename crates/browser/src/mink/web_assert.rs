//! Upstream: behat/mink src/WebAssert.php

use php2rs_compatibility_tools::regex::{Pcre, preg_quote};
use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Thrown, Value};

use super::element::{DocumentElement, NodeElement, TraversableElement};
use super::exception::{element_html, element_not_found, element_text, expectation, response_text};
use super::selector::{Locator, Selector};
use crate::Result;
use crate::error::{invalid_argument, logic};
use crate::session::Session;

/// Assertions about the page of a session.
///
/// Each method gives an `ExpectationException` when the page is not as
/// expected, or the exception when there is no page.
#[derive(Clone, Debug)]
pub struct WebAssert {
    session: Session,
}

/// `preg_match($pattern, $subject)`.
fn matches(pattern: &str, subject: &str) -> Result<bool> {
    let regex =
        Pcre::new(pattern.as_bytes()).map_err(|error| invalid_argument(error.to_string()))?;

    Ok(regex.is_match(subject.as_bytes()).unwrap_or(false))
}

/// Whether `actual` contains `text`, without the case of the letters.
fn contains(actual: &str, text: &str) -> Result<bool> {
    let text = preg_quote(text.as_bytes(), Some(b'/'));

    matches(&format!("/{}/ui", String::from_utf8_lossy(&text)), actual)
}

/// `stripos($actual, $text) !== false`.
fn contains_ascii(actual: &[u8], text: &str) -> bool {
    let text = text.as_bytes();

    text.is_empty()
        || actual
            .windows(text.len())
            .any(|part| part.eq_ignore_ascii_case(text))
}

/// `preg_replace('/\s+/u', ' ', $text)`.
fn normalize(text: &str) -> String {
    Pcre::new(b"/\\s+/u")
        .ok()
        .and_then(|regex| regex.replace(text.as_bytes(), b" ").ok())
        .map_or_else(
            || text.to_owned(),
            |text| String::from_utf8_lossy(&text).into_owned(),
        )
}

fn check(condition: bool, message: impl FnOnce() -> Thrown) -> Result<()> {
    if condition { Ok(()) } else { Err(message()) }
}

/// `getMatchingElementRepresentation($selectorType, $selector, $plural)`.
fn representation(selector: Selector, locator: &Locator, plural: bool) -> String {
    let plural = if plural { "s" } else { "" };
    match (selector, locator) {
        (
            Selector::Named | Selector::NamedExact | Selector::NamedPartial,
            Locator::Named(name, locator),
        ) => format!("{name}{plural} matching locator \"{locator}\""),
        _ => format!(
            "element{plural} matching {} \"{}\"",
            selector.name(),
            locator.text()
        ),
    }
}

/// `cleanUrl($url)`.
fn clean_url(url: &str) -> Result<String> {
    let parts = parse_url(url.as_bytes()).unwrap_or_default();
    let part = |part: Option<Vec<u8>>| {
        part.filter(|part| !matches!(part.as_slice(), b"" | b"0"))
            .map(|part| String::from_utf8_lossy(&part).into_owned())
    };
    let fragment = part(parts.fragment).map_or_default(|fragment| format!("#{fragment}"));
    let path = part(parts.path).unwrap_or_else(|| "/".to_owned());
    let regex = Pcre::new(b"/^\\/[^\\.\\/]+\\.php\\//")
        .map_err(|error| invalid_argument(error.to_string()))?;
    let path = regex
        .replace(path.as_bytes(), b"/")
        .unwrap_or_else(|_| path.clone().into_bytes());

    Ok(format!("{}{fragment}", String::from_utf8_lossy(&path)))
}

#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
impl WebAssert {
    pub(crate) const fn new(session: Session) -> Self {
        Self { session }
    }

    fn page(&self) -> DocumentElement {
        self.session.get_page()
    }

    /// The path and the fragment of the URL are those of `page`.
    pub fn address_equals(&self, page: &str) -> Result<()> {
        let (expected, actual) = (clean_url(page)?, self.current_path()?);
        check(actual == expected, || {
            expectation(format!(
                "Current page is \"{actual}\", but \"{expected}\" expected."
            ))
        })
    }

    /// The path or the fragment of the URL are not those of `page`.
    pub fn address_not_equals(&self, page: &str) -> Result<()> {
        let (expected, actual) = (clean_url(page)?, self.current_path()?);
        check(actual != expected, || {
            expectation(format!("Current page is \"{actual}\", but should not be."))
        })
    }

    /// The path and the fragment of the URL match `regex`.
    pub fn address_matches(&self, regex: &str) -> Result<()> {
        let actual = self.current_path()?;
        check(matches(regex, &actual)?, || {
            expectation(format!(
                "Current page \"{actual}\" does not match the regex \"{regex}\"."
            ))
        })
    }

    /// The cookie has the value `value`.
    pub fn cookie_equals(&self, name: &str, value: &str) -> Result<()> {
        self.cookie_exists(name)?;
        let actual = self.session.get_cookie(name)?.unwrap_or_default();
        check(
            loose_equals(&Value::string(actual.as_str()), &Value::string(value)),
            || {
                expectation(format!(
                    "Cookie \"{name}\" value is \"{actual}\", but should be \"{value}\"."
                ))
            },
        )
    }

    /// The cookie is set.
    pub fn cookie_exists(&self, name: &str) -> Result<()> {
        check(self.session.get_cookie(name)?.is_some(), || {
            expectation(format!("Cookie \"{name}\" is not set, but should be."))
        })
    }

    /// The status code of the response is `code`.
    pub fn status_code_equals(&self, code: i64) -> Result<()> {
        let actual = self.session.get_status_code()?;
        check(actual == code, || {
            expectation(format!(
                "Current response status code is {actual}, but {code} expected."
            ))
        })
    }

    /// The status code of the response is not `code`.
    pub fn status_code_not_equals(&self, code: i64) -> Result<()> {
        let actual = self.session.get_status_code()?;
        check(actual != code, || {
            expectation(format!(
                "Current response status code is {actual}, but should not be."
            ))
        })
    }

    /// The response header is `value`.
    pub fn response_header_equals(&self, name: &str, value: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?;
        check(actual.as_deref() == Some(value), || {
            let actual = actual.unwrap_or_default();
            expectation(format!(
                "Current response header \"{name}\" is \"{actual}\", but \"{value}\" expected."
            ))
        })
    }

    /// The response header is not `value`.
    pub fn response_header_not_equals(&self, name: &str, value: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?;
        check(actual.as_deref() != Some(value), || {
            let actual = actual.unwrap_or_default();
            expectation(format!(
                "Current response header \"{name}\" is \"{actual}\", but should not be."
            ))
        })
    }

    /// The response header contains `value`.
    pub fn response_header_contains(&self, name: &str, value: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?.unwrap_or_default();
        check(contains_ascii(actual.as_bytes(), value), || {
            expectation(format!(
                "The text \"{value}\" was not found anywhere in the \"{name}\" response header."
            ))
        })
    }

    /// The response header does not contain `value`.
    pub fn response_header_not_contains(&self, name: &str, value: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?.unwrap_or_default();
        check(!contains_ascii(actual.as_bytes(), value), || {
            expectation(format!(
                "The text \"{value}\" was found in the \"{name}\" response header, but it should \
                 not."
            ))
        })
    }

    /// The response header matches `regex`.
    pub fn response_header_matches(&self, name: &str, regex: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?.unwrap_or_default();
        check(matches(regex, &actual)?, || {
            expectation(format!(
                "The pattern \"{regex}\" was not found anywhere in the \"{name}\" response header."
            ))
        })
    }

    /// The response header does not match `regex`.
    pub fn response_header_not_matches(&self, name: &str, regex: &str) -> Result<()> {
        let actual = self.session.get_response_header(name)?.unwrap_or_default();
        check(!matches(regex, &actual)?, || {
            expectation(format!(
                "The pattern \"{regex}\" was found in the text of the \"{name}\" response header, \
                 but it should not."
            ))
        })
    }

    /// The text of the page contains `text`.
    pub fn page_text_contains(&self, text: &str) -> Result<()> {
        let actual = normalize(&self.page().get_text()?);
        check(contains(&actual, text)?, || {
            response_text(format!(
                "The text \"{text}\" was not found anywhere in the text of the current page."
            ))
        })
    }

    /// The text of the page does not contain `text`.
    pub fn page_text_not_contains(&self, text: &str) -> Result<()> {
        let actual = normalize(&self.page().get_text()?);
        check(!contains(&actual, text)?, || {
            response_text(format!(
                "The text \"{text}\" appears in the text of this page, but it should not."
            ))
        })
    }

    /// The text of the page matches `regex`.
    pub fn page_text_matches(&self, regex: &str) -> Result<()> {
        check(matches(regex, &self.page().get_text()?)?, || {
            response_text(format!(
                "The pattern {regex} was not found anywhere in the text of the current page."
            ))
        })
    }

    /// The text of the page does not match `regex`.
    pub fn page_text_not_matches(&self, regex: &str) -> Result<()> {
        check(!matches(regex, &self.page().get_text()?)?, || {
            response_text(format!(
                "The pattern {regex} was found in the text of the current page, but it should not."
            ))
        })
    }

    /// The content of the response contains `text`.
    pub fn response_contains(&self, text: &str) -> Result<()> {
        check(
            contains_ascii(self.page().get_content()?.as_bytes(), text),
            || {
                expectation(format!(
                    "The string \"{text}\" was not found anywhere in the HTML response of the current \
                 page."
                ))
            },
        )
    }

    /// The content of the response does not contain `text`.
    pub fn response_not_contains(&self, text: &str) -> Result<()> {
        check(
            !contains_ascii(self.page().get_content()?.as_bytes(), text),
            || {
                expectation(format!(
                    "The string \"{text}\" appears in the HTML response of this page, but it should \
                 not."
                ))
            },
        )
    }

    /// The content of the response matches `regex`.
    pub fn response_matches(&self, regex: &str) -> Result<()> {
        check(
            matches(regex, &self.page().get_content()?.to_string_lossy())?,
            || {
                expectation(format!(
                    "The pattern {regex} was not found anywhere in the HTML response of the page."
                ))
            },
        )
    }

    /// The content of the response does not match `regex`.
    pub fn response_not_matches(&self, regex: &str) -> Result<()> {
        check(
            !matches(regex, &self.page().get_content()?.to_string_lossy())?,
            || {
                expectation(format!(
                    "The pattern {regex} was found in the HTML response of the page, but it should \
                 not."
                ))
            },
        )
    }

    /// The page has `count` elements for `locator`.
    pub fn elements_count(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        count: usize,
    ) -> Result<()> {
        elements_count(&self.page(), selector, &locator.into(), count)
    }

    /// `container` has `count` elements for `locator`.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn elements_count_in(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        count: usize,
        container: &impl TraversableElement,
    ) -> Result<()> {
        elements_count(container, selector, &locator.into(), count)
    }

    /// The page has an element for `locator`.
    pub fn element_exists(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
    ) -> Result<NodeElement> {
        element_exists(&self.page(), selector, &locator.into())
    }

    /// `container` has an element for `locator`.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn element_exists_in(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        container: &impl TraversableElement,
    ) -> Result<NodeElement> {
        element_exists(container, selector, &locator.into())
    }

    /// The page has no element for `locator`.
    pub fn element_not_exists(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
    ) -> Result<()> {
        element_not_exists(&self.page(), selector, &locator.into())
    }

    /// `container` has no element for `locator`.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn element_not_exists_in(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        container: &impl TraversableElement,
    ) -> Result<()> {
        element_not_exists(container, selector, &locator.into())
    }

    /// The text of the element contains `text`.
    pub fn element_text_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        text: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let actual = element_exists(&self.page(), selector, &locator)?.get_text()?;
        check(contains(&actual, text)?, || {
            element_text(format!(
                "The text \"{text}\" was not found in the text of the {}.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The text of the element does not contain `text`.
    pub fn element_text_not_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        text: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let actual = element_exists(&self.page(), selector, &locator)?.get_text()?;
        check(!contains(&actual, text)?, || {
            element_text(format!(
                "The text \"{text}\" appears in the text of the {}, but it should not.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The HTML in the element contains `html`.
    pub fn element_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        html: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let actual = element_exists(&self.page(), selector, &locator)?.get_html()?;
        check(contains(&actual, html)?, || {
            element_html(format!(
                "The string \"{html}\" was not found in the HTML of the {}.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The HTML in the element does not contain `html`.
    pub fn element_not_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        html: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let actual = element_exists(&self.page(), selector, &locator)?.get_html()?;
        check(!contains(&actual, html)?, || {
            element_html(format!(
                "The string \"{html}\" appears in the HTML of the {}, but it should not.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The element has the attribute.
    pub fn element_attribute_exists(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        attribute: &str,
    ) -> Result<NodeElement> {
        let locator = locator.into();
        let element = element_exists(&self.page(), selector, &locator)?;
        check(element.has_attribute(attribute)?, || {
            element_html(format!(
                "The attribute \"{attribute}\" was not found in the {}.",
                representation(selector, &locator, false)
            ))
        })?;

        Ok(element)
    }

    /// The element does not have the attribute.
    pub fn element_attribute_not_exists(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        attribute: &str,
    ) -> Result<NodeElement> {
        let locator = locator.into();
        let element = element_exists(&self.page(), selector, &locator)?;
        check(!element.has_attribute(attribute)?, || {
            element_html(format!(
                "The attribute \"{attribute}\" was found in the {}.",
                representation(selector, &locator, false)
            ))
        })?;

        Ok(element)
    }

    /// The attribute of the element contains `text`.
    pub fn element_attribute_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        attribute: &str,
        text: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let element = self.element_attribute_exists(selector, locator.clone(), attribute)?;
        let actual = element.get_attribute(attribute)?.unwrap_or_default();
        check(contains(&actual, text)?, || {
            element_html(format!(
                "The text \"{text}\" was not found in the attribute \"{attribute}\" of the {}.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The attribute of the element does not contain `text`.
    pub fn element_attribute_not_contains(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
        attribute: &str,
        text: &str,
    ) -> Result<()> {
        let locator = locator.into();
        let element = self.element_attribute_exists(selector, locator.clone(), attribute)?;
        let actual = element.get_attribute(attribute)?.unwrap_or_default();
        check(!contains(&actual, text)?, || {
            element_html(format!(
                "The text \"{text}\" was found in the attribute \"{attribute}\" of the {}.",
                representation(selector, &locator, false)
            ))
        })
    }

    /// The page has the field.
    pub fn field_exists(&self, field: &str) -> Result<NodeElement> {
        field_exists(&self.page(), field)
    }

    /// `container` has the field.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn field_exists_in(
        &self,
        field: &str,
        container: &impl TraversableElement,
    ) -> Result<NodeElement> {
        field_exists(container, field)
    }

    /// The page does not have the field.
    pub fn field_not_exists(&self, field: &str) -> Result<()> {
        self.field_not_exists_in(field, &self.page())
    }

    /// `container` does not have the field.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn field_not_exists_in(
        &self,
        field: &str,
        container: &impl TraversableElement,
    ) -> Result<()> {
        check(container.find_field(field)?.is_none(), || {
            expectation(format!(
                "A field \"{field}\" appears on this page, but it should not."
            ))
        })
    }

    /// The value of the field is `value`, without the case of the letters.
    pub fn field_value_equals(&self, field: &str, value: &str) -> Result<()> {
        self.field_value_equals_in(field, value, &self.page())
    }

    /// As [`Self::field_value_equals`], for a field of `container`.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn field_value_equals_in(
        &self,
        field: &str,
        value: &str,
        container: &impl TraversableElement,
    ) -> Result<()> {
        let actual = field_value(container, field)?;
        check(is_value(&actual, value)?, || {
            expectation(format!(
                "The field \"{field}\" value is \"{actual}\", but \"{value}\" expected."
            ))
        })
    }

    /// The value of the field is not `value`.
    pub fn field_value_not_equals(&self, field: &str, value: &str) -> Result<()> {
        self.field_value_not_equals_in(field, value, &self.page())
    }

    /// As [`Self::field_value_not_equals`], for a field of `container`.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn field_value_not_equals_in(
        &self,
        field: &str,
        value: &str,
        container: &impl TraversableElement,
    ) -> Result<()> {
        let actual = field_value(container, field)?;
        check(!is_value(&actual, value)?, || {
            expectation(format!(
                "The field \"{field}\" value is \"{actual}\", but it should not be."
            ))
        })
    }

    /// The checkbox is checked.
    pub fn checkbox_checked(&self, field: &str) -> Result<()> {
        self.checkbox_checked_in(field, &self.page())
    }

    /// The checkbox of `container` is checked.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn checkbox_checked_in(
        &self,
        field: &str,
        container: &impl TraversableElement,
    ) -> Result<()> {
        check(field_exists(container, field)?.is_checked()?, || {
            expectation(format!(
                "Checkbox \"{field}\" is not checked, but it should be."
            ))
        })
    }

    /// The checkbox is not checked.
    pub fn checkbox_not_checked(&self, field: &str) -> Result<()> {
        self.checkbox_not_checked_in(field, &self.page())
    }

    /// The checkbox of `container` is not checked.
    #[expect(clippy::unused_self, reason = "the method of a session, as in PHP")]
    pub fn checkbox_not_checked_in(
        &self,
        field: &str,
        container: &impl TraversableElement,
    ) -> Result<()> {
        check(!field_exists(container, field)?.is_checked()?, || {
            expectation(format!(
                "Checkbox \"{field}\" is checked, but it should not be."
            ))
        })
    }

    fn current_path(&self) -> Result<String> {
        clean_url(&self.session.get_current_url()?)
    }
}

fn elements_count(
    container: &impl TraversableElement,
    selector: Selector,
    locator: &Locator,
    count: usize,
) -> Result<()> {
    let actual = container.find_all(selector, locator.clone())?.len();
    check(actual == count, || {
        expectation(format!(
            "{actual} {} found on the page, but should be {count}.",
            representation(selector, locator, actual != 1)
        ))
    })
}

fn element_exists(
    container: &impl TraversableElement,
    selector: Selector,
    locator: &Locator,
) -> Result<NodeElement> {
    container
        .find(selector, locator.clone())?
        .ok_or_else(|| element_not_found("element", selector.name(), &locator.text()))
}

fn element_not_exists(
    container: &impl TraversableElement,
    selector: Selector,
    locator: &Locator,
) -> Result<()> {
    check(container.find(selector, locator.clone())?.is_none(), || {
        expectation(format!(
            "An {} appears on this page, but it should not.",
            representation(selector, locator, false)
        ))
    })
}

fn field_exists(container: &impl TraversableElement, field: &str) -> Result<NodeElement> {
    container
        .find_field(field)?
        .ok_or_else(|| element_not_found("form field", "id|name|label|value", field))
}

/// The text of the value of a field.
fn field_value(container: &impl TraversableElement, field: &str) -> Result<String> {
    let value = field_exists(container, field)?.get_value()?;
    if value.as_array().is_some() {
        return Err(logic(
            "Field value assertions cannot be used for multi-select fields as they have multiple \
             values.",
        ));
    }

    Ok(value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned())
}

fn is_value(actual: &str, value: &str) -> Result<bool> {
    let value = preg_quote(value.as_bytes(), Some(b'/'));

    matches(
        &format!("/^{}$/ui", String::from_utf8_lossy(&value)),
        actual,
    )
}
