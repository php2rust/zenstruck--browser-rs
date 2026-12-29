//! Upstream: behat/mink src/Element/DocumentElement.php src/Element/Element.php src/Element/ElementFinder.php src/Element/ElementInterface.php src/Element/NodeElement.php src/Element/TraversableElement.php

use std::thread::sleep;
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::string::trim;
use php2rs_compatibility_tools::value::{PhpString, Value};

use super::exception::{driver as driver_exception, element_not_found};
use super::selector::{Locator, Selector, prepend};
use crate::Result;
use crate::session::SharedDriver;

/// An element that can have other elements: the page, or a node of it.
///
/// Each method gives an error when the element is not on the page.
pub trait TraversableElement: Sized {
    /// The `XPath` expression of the element.
    fn xpath(&self) -> &str;

    /// The driver of the page.
    fn driver(&self) -> &SharedDriver;

    /// Whether the element has an element for `locator`.
    fn has(&self, selector: Selector, locator: impl Into<Locator>) -> Result<bool> {
        Ok(self.find(selector, locator)?.is_some())
    }

    /// Whether the page still has the element.
    fn is_valid(&self) -> Result<bool> {
        Ok(self.driver().find_element_xpaths(self.xpath())?.len() == 1)
    }

    /// Calls `callback` until it gives a value or `timeout` is over.
    fn wait_for<T>(
        &self,
        timeout: Duration,
        mut callback: impl FnMut(&Self) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        let start = Instant::now();
        loop {
            if let Some(value) = callback(self)? {
                return Ok(Some(value));
            }
            sleep(Duration::from_millis(10));
            if start.elapsed() >= timeout {
                return Ok(None);
            }
        }
    }

    /// The first element for `locator`.
    fn find(&self, selector: Selector, locator: impl Into<Locator>) -> Result<Option<NodeElement>> {
        Ok(self.find_all(selector, locator)?.into_iter().next())
    }

    /// The elements for `locator`.
    fn find_all(
        &self,
        selector: Selector,
        locator: impl Into<Locator>,
    ) -> Result<Vec<NodeElement>> {
        let locator = locator.into();
        if selector == Selector::Named {
            let items = self.find_all(Selector::NamedExact, locator.clone())?;
            if !items.is_empty() {
                return Ok(items);
            }
            return self.find_all(Selector::NamedPartial, locator);
        }

        let xpaths = self
            .driver()
            .find_element_xpaths(&prepend(&selector.to_xpath(&locator)?, self.xpath()))?;

        Ok(xpaths
            .into_iter()
            .map(|xpath| NodeElement::new(xpath, self.driver().clone()))
            .collect())
    }

    /// The text of the element.
    fn get_text(&self) -> Result<String> {
        self.driver().get_text(self.xpath())
    }

    /// The HTML in the element.
    fn get_html(&self) -> Result<String> {
        self.driver().get_html(self.xpath())
    }

    /// The HTML of the element.
    fn get_outer_html(&self) -> Result<String> {
        self.driver().get_outer_html(self.xpath())
    }

    /// The element with the id `id`.
    fn find_by_id(&self, id: &str) -> Result<Option<NodeElement>> {
        self.find(Selector::Named, ("id", id))
    }

    /// Whether [`Self::find_link`] finds a link.
    fn has_link(&self, locator: &str) -> Result<bool> {
        Ok(self.find_link(locator)?.is_some())
    }

    /// The link with an id, a title, a text or the text of an image.
    fn find_link(&self, locator: &str) -> Result<Option<NodeElement>> {
        self.find(Selector::Named, ("link", locator))
    }

    /// Clicks the link of [`Self::find_link`].
    fn click_link(&self, locator: &str) -> Result<()> {
        let link = self.find_link(locator)?;
        link.ok_or_else(|| element_not_found("link", "id|title|alt|text", locator))?
            .click()
    }

    /// Whether [`Self::find_button`] finds a button.
    fn has_button(&self, locator: &str) -> Result<bool> {
        Ok(self.find_button(locator)?.is_some())
    }

    /// The button with an id, a name, a value, a title or a text.
    fn find_button(&self, locator: &str) -> Result<Option<NodeElement>> {
        self.find(Selector::Named, ("button", locator))
    }

    /// Clicks the button of [`Self::find_button`].
    fn press_button(&self, locator: &str) -> Result<()> {
        let button = self.find_button(locator)?;
        button
            .ok_or_else(|| element_not_found("button", "id|name|title|alt|value", locator))?
            .press()
    }

    /// Whether [`Self::find_field`] finds a field.
    fn has_field(&self, locator: &str) -> Result<bool> {
        Ok(self.find_field(locator)?.is_some())
    }

    /// The form field with an id, a name, a label or a placeholder.
    fn find_field(&self, locator: &str) -> Result<Option<NodeElement>> {
        self.find(Selector::Named, ("field", locator))
    }

    /// Sets the value of a field.
    fn fill_field(&self, locator: &str, value: impl Into<Value>) -> Result<()> {
        let field = self.find_field(locator)?;
        field
            .ok_or_else(|| {
                element_not_found("form field", "id|name|label|value|placeholder", locator)
            })?
            .set_value(value)
    }

    /// Whether a field is there and is checked.
    fn has_checked_field(&self, locator: &str) -> Result<bool> {
        self.find_field(locator)?
            .map_or(Ok(false), |field| field.is_checked())
    }

    /// Whether a field is there and is not checked.
    fn has_unchecked_field(&self, locator: &str) -> Result<bool> {
        self.find_field(locator)?
            .map_or(Ok(false), |field| Ok(!field.is_checked()?))
    }

    /// Checks a checkbox.
    fn check_field(&self, locator: &str) -> Result<()> {
        required_field(self, locator)?.check()
    }

    /// Unchecks a checkbox.
    fn uncheck_field(&self, locator: &str) -> Result<()> {
        required_field(self, locator)?.uncheck()
    }

    /// Whether the element has a select with an id, a name or a label.
    fn has_select(&self, locator: &str) -> Result<bool> {
        self.has(Selector::Named, ("select", locator))
    }

    /// Selects an option of a select or a radio button.
    fn select_field_option(&self, locator: &str, value: &str, multiple: bool) -> Result<()> {
        required_field(self, locator)?.select_option(value, multiple)
    }

    /// Whether the element has a table with an id or a caption.
    fn has_table(&self, locator: &str) -> Result<bool> {
        self.has(Selector::Named, ("table", locator))
    }

    /// Sets the file of a file field.
    fn attach_file_to_field(&self, locator: &str, path: &str) -> Result<()> {
        required_field(self, locator)?.attach_file(path)
    }
}

fn required_field(element: &impl TraversableElement, locator: &str) -> Result<NodeElement> {
    let field = element.find_field(locator)?;

    field.ok_or_else(|| element_not_found("form field", "id|name|label|value", locator))
}

/// The page.
#[derive(Clone, Debug)]
pub struct DocumentElement {
    driver: SharedDriver,
}

impl DocumentElement {
    pub(crate) const fn new(driver: SharedDriver) -> Self {
        Self { driver }
    }

    /// The content of the response, without the space around it.
    ///
    /// # Errors
    ///
    /// The exception when there is no response.
    pub fn get_content(&self) -> Result<PhpString> {
        Ok(PhpString::from(trim(self.driver.get_content()?.as_bytes())))
    }

    /// Whether an element of the page contains `content`.
    ///
    /// # Errors
    ///
    /// The exception when there is no response.
    pub fn has_content(&self, content: &str) -> Result<bool> {
        self.has(Selector::Named, ("content", content))
    }
}

impl TraversableElement for DocumentElement {
    fn xpath(&self) -> &'static str {
        "//html"
    }

    fn driver(&self) -> &SharedDriver {
        &self.driver
    }
}

/// A node of the page.
#[derive(Clone, Debug)]
pub struct NodeElement {
    xpath: String,
    driver: SharedDriver,
}

impl TraversableElement for NodeElement {
    fn xpath(&self) -> &str {
        &self.xpath
    }

    fn driver(&self) -> &SharedDriver {
        &self.driver
    }
}

/// Each method gives an error when the page does not have the node, or when
/// the node cannot do what the method does.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
impl NodeElement {
    pub(crate) const fn new(xpath: String, driver: SharedDriver) -> Self {
        Self { xpath, driver }
    }

    /// The parent of the node.
    pub fn get_parent(&self) -> Result<Self> {
        self.find(Selector::Xpath, "..")?.ok_or_else(|| {
            driver_exception(
                "Could not find the element parent. Maybe the element has been removed from the \
                 page.",
            )
        })
    }

    /// The name of the node, in small letters.
    pub fn get_tag_name(&self) -> Result<String> {
        Ok(self.driver.get_tag_name(&self.xpath)?.to_ascii_lowercase())
    }

    /// The value of a field: a text, an array of texts or a file.
    pub fn get_value(&self) -> Result<Value> {
        self.driver.get_value(&self.xpath)
    }

    /// Sets the value of a field.
    pub fn set_value(&self, value: impl Into<Value>) -> Result<()> {
        self.driver.set_value(&self.xpath, &value.into())
    }

    /// Whether the node has the attribute.
    pub fn has_attribute(&self, name: &str) -> Result<bool> {
        Ok(self.get_attribute(name)?.is_some())
    }

    /// The value of the attribute.
    pub fn get_attribute(&self, name: &str) -> Result<Option<String>> {
        self.driver.get_attribute(&self.xpath, name)
    }

    /// Whether the node has the CSS class.
    pub fn has_class(&self, class: &str) -> Result<bool> {
        let classes = self.get_attribute("class")?;

        Ok(classes
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|name| name == class)))
    }

    /// Clicks a link or a button.
    pub fn click(&self) -> Result<()> {
        self.driver.click(&self.xpath)
    }

    /// Clicks a button.
    pub fn press(&self) -> Result<()> {
        self.click()
    }

    /// Checks a checkbox.
    pub fn check(&self) -> Result<()> {
        self.driver.check(&self.xpath)
    }

    /// Unchecks a checkbox.
    pub fn uncheck(&self) -> Result<()> {
        self.driver.uncheck(&self.xpath)
    }

    /// Whether a checkbox or a radio button is checked.
    pub fn is_checked(&self) -> Result<bool> {
        self.driver.is_checked(&self.xpath)
    }

    /// Selects an option of a select, by its value or its text, or a radio
    /// button by its value.
    pub fn select_option(&self, option: &str, multiple: bool) -> Result<()> {
        if self.get_tag_name()? != "select" {
            return self.driver.select_option(&self.xpath, option, multiple);
        }

        let found = self.find(Selector::Named, ("option", option))?;
        let value = found
            .ok_or_else(|| element_not_found("select option", "value|text", option))?
            .get_value()?;
        let value = value.to_php_string().unwrap_or_default();

        self.driver
            .select_option(&self.xpath, &value.to_string_lossy(), multiple)
    }

    /// Whether an option is selected.
    pub fn is_selected(&self) -> Result<bool> {
        self.driver.is_selected(&self.xpath)
    }

    /// Sets the file of a file field.
    pub fn attach_file(&self, path: &str) -> Result<()> {
        self.driver.attach_file(&self.xpath, path)
    }

    /// Whether the node is visible: always, because there is no display.
    pub fn is_visible(&self) -> Result<bool> {
        self.driver.is_visible(&self.xpath)
    }

    /// Submits a form.
    pub fn submit(&self) -> Result<()> {
        self.driver.submit_form(&self.xpath)
    }
}
