//! Upstream: zenstruck/browser src/Browser/Session/Driver.php src/Browser/Session/Driver/BrowserKitDriver.php
//! Upstream: behat/mink src/Driver/CoreDriver.php src/Driver/DriverInterface.php

use std::fmt;

use php2rs_compatibility_tools::value::string::trim;
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Handle, Key, PhpArray, PhpString, Thrown, Value};
use symfony_browser_kit::{Cookie, RequestOptions, Response};
use symfony_dom_crawler::field::{FileFormField, FormField};
use symfony_dom_crawler::form_field_registry::Entry;
use symfony_dom_crawler::{Crawler, DomNode, Form};
use symfony_framework_bundle::kernel_browser::KernelBrowserMethods;
use symfony_framework_bundle::test::web_test_case::SharedClient;

use crate::assert::{ExpectedException, throws};
use crate::error::{browser_kit, dom_crawler, invalid_argument, is_a};
use crate::mink::{NodeElement, driver as driver_exception, unsupported};
use crate::{HttpOptions, Result};

const CLASS: &str = "Zenstruck\\Browser\\Session\\Driver\\BrowserKitDriver";

/// The form of a node: a form keeps its values until the next page.
type FormId = (String, Option<String>);

#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "upstream's flags")]
struct State {
    started: bool,
    expected_exception: Option<(ExpectedException, Option<String>)>,
    ignores_exceptions: bool,
    threw_expected_exception: bool,
    forms: Vec<(FormId, Form)>,
    server_parameters: PhpArray,
}

/// The driver of a client of `BrowserKit`: the links, the buttons and the
/// forms of the page.
///
/// A clone is the same driver.
#[derive(Clone)]
pub struct BrowserKitDriver {
    client: SharedClient,
    state: Handle<State>,
}

impl fmt::Debug for BrowserKitDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserKitDriver").finish_non_exhaustive()
    }
}

/// Each method gives an error when there is no page, or when the page does
/// not have the element.
#[expect(
    clippy::missing_errors_doc,
    reason = "the errors are the same for each method"
)]
impl BrowserKitDriver {
    /// `new BrowserKitDriver($client)`.
    #[must_use]
    pub fn new(client: SharedClient) -> Self {
        Self {
            client,
            state: Handle::new(State::default()),
        }
    }

    /// The client that makes the requests.
    #[must_use]
    pub const fn client(&self) -> &SharedClient {
        &self.client
    }

    /// `start()`.
    pub fn start(&self) {
        self.state.with_mut(|state| state.started = true);
    }

    /// `isStarted()`.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.state.with(|state| state.started)
    }

    /// `stop()`.
    pub fn stop(&self) {
        self.reset();
        self.state.with_mut(|state| state.started = false);
    }

    /// `reset()`.
    pub fn reset(&self) {
        self.client
            .with_mut(symfony_browser_kit::AbstractBrowser::restart);
        self.state.with_mut(|state| {
            state.threw_expected_exception = false;
            state.forms.clear();
            state.server_parameters = PhpArray::new();
        });
    }

    /// `expectException($expectedException, $expectedMessage)`.
    pub fn expect_exception(&self, expected: ExpectedException, message: Option<&str>) {
        let message = message.map(str::to_owned);
        self.state
            .with_mut(|state| state.expected_exception = Some((expected, message)));
    }

    /// `catchExceptions($catch)`.
    pub fn catch_exceptions(&self, catch: bool) {
        self.client
            .with_mut(|client| client.catch_exceptions(catch));
        self.state
            .with_mut(|state| state.ignores_exceptions = !catch);
    }

    /// `lastRequestThrewExpectedException()`.
    #[must_use]
    pub fn last_request_threw_expected_exception(&self) -> bool {
        self.state.with(|state| state.threw_expected_exception)
    }

    /// `wrapRequest($callback)`: makes a request, which must throw the
    /// expected exception, if there is one.
    fn wrap_request(&self, callback: impl FnOnce() -> Result<()>) -> Result<()> {
        let expected = self.state.with_mut(|state| {
            state.threw_expected_exception = false;
            state.expected_exception.take()
        });
        let Some((expected, message)) = expected else {
            return callback();
        };

        self.client
            .with_mut(|client| client.catch_exceptions(false));
        let result = throws(callback, expected, message.as_deref());
        let catch = self.state.with_mut(|state| {
            state.threw_expected_exception = result.is_ok();
            !state.ignores_exceptions
        });
        self.client
            .with_mut(|client| client.catch_exceptions(catch));

        result
    }

    fn navigate(&self, callback: impl FnOnce() -> Result<()>) -> Result<()> {
        self.wrap_request(callback)?;
        self.state.with_mut(|state| state.forms.clear());

        Ok(())
    }

    /// `request($method, $url, $options)`.
    pub fn request(&self, method: &str, url: &str, options: HttpOptions) -> Result<()> {
        let server = self.state.with(|state| state.server_parameters.clone());
        let options = options.merge(HttpOptions::new().with_server(server));

        self.wrap_request(|| {
            let url = options.add_query_to_url(url)?;
            let content = options.body()?.and_then(|body| body.to_php_string());
            let request = RequestOptions {
                parameters: options.parameters(),
                files: options.files().clone(),
                server: options.server(),
                content,
                ..RequestOptions::default()
            };
            self.client
                .with_mut(|client| client.request(method, &url, request))
                .map(drop)
                .map_err(browser_kit)
        })
    }

    /// `getCurrentUrl()`.
    pub fn get_current_url(&self) -> Result<String> {
        self.client
            .with(|client| {
                client
                    .get_internal_request()
                    .map(|request| request.get_uri().to_owned())
            })
            .map_err(|_| driver_exception("Unable to access the request before visiting a page"))
    }

    /// `reload()`.
    pub fn reload(&self) -> Result<()> {
        self.navigate(|| {
            self.client
                .with_mut(symfony_browser_kit::AbstractBrowser::reload)
                .map(drop)
                .map_err(browser_kit)
        })
    }

    /// `forward()`.
    pub fn forward(&self) -> Result<()> {
        self.navigate(|| {
            self.client
                .with_mut(symfony_browser_kit::AbstractBrowser::forward)
                .map(drop)
                .map_err(browser_kit)
        })
    }

    /// `back()`.
    pub fn back(&self) -> Result<()> {
        self.navigate(|| {
            self.client
                .with_mut(symfony_browser_kit::AbstractBrowser::back)
                .map(drop)
                .map_err(browser_kit)
        })
    }

    /// `setBasicAuth($user, $password)`, with no user for PHP's `false`.
    pub fn set_basic_auth(&self, user: Option<&str>, password: &str) {
        self.state.with_mut(|state| {
            if let Some(user) = user {
                state
                    .server_parameters
                    .insert("PHP_AUTH_USER", Value::string(user));
                state
                    .server_parameters
                    .insert("PHP_AUTH_PW", Value::string(password));
            } else {
                state.server_parameters.remove(&Key::from("PHP_AUTH_USER"));
                state.server_parameters.remove(&Key::from("PHP_AUTH_PW"));
            }
        });
    }

    /// `setRequestHeader($name, $value)`.
    pub fn set_request_header(&self, name: &str, value: &str) {
        let mut name = name.to_uppercase().replace('-', "_");
        // CONTENT_* are not prefixed with HTTP_ in PHP when building $_SERVER
        if !matches!(
            name.as_str(),
            "CONTENT_LENGTH" | "CONTENT_MD5" | "CONTENT_TYPE"
        ) {
            name = format!("HTTP_{name}");
        }
        self.state.with_mut(|state| {
            state
                .server_parameters
                .insert(name.as_str(), Value::string(value));
        });
    }

    /// `getResponseHeaders()`.
    pub fn get_response_headers(&self) -> Result<PhpArray> {
        self.response(|response| response.get_headers().clone())
    }

    /// `setCookie($name, $value)`.
    pub fn set_cookie(&self, name: &str, value: Option<&str>) -> Result<()> {
        let Some(value) = value else {
            return self.delete_cookie(name);
        };
        let cookie = Cookie::new(name, Some(value));
        self.client
            .with_mut(|client| client.get_cookie_jar().set(cookie));

        Ok(())
    }

    /// `getCookie($name)`.
    pub fn get_cookie(&self, name: &str) -> Result<Option<String>> {
        let url = self.get_current_url()?;
        let values = self
            .client
            .with_mut(|client| client.get_cookie_jar().all_values(&url));

        Ok(values
            .get(&Key::from(name))
            .and_then(Value::to_php_string)
            .map(|value| value.to_string_lossy().into_owned()))
    }

    /// `getStatusCode()`.
    pub fn get_status_code(&self) -> Result<i64> {
        self.response(Response::get_status_code)
    }

    /// `getContent()`.
    pub fn get_content(&self) -> Result<PhpString> {
        self.response(|response| response.get_content().clone())
    }

    /// `find($xpath)`: the elements of the page.
    pub fn find(&self, xpath: &str) -> Result<Vec<NodeElement>> {
        let count = self
            .crawler()?
            .filter_xpath(xpath)
            .map_err(dom_crawler)?
            .count();

        Ok((1..=count)
            .map(|position| NodeElement::new(format!("({xpath})[{position}]"), self.clone()))
            .collect())
    }

    /// `getTagName($xpath)`.
    pub fn get_tag_name(&self, xpath: &str) -> Result<String> {
        Ok(self.node(xpath)?.node_name())
    }

    /// `getText($xpath)`.
    pub fn get_text(&self, xpath: &str) -> Result<String> {
        let text = self
            .filtered(xpath)?
            .text(None, true)
            .map_err(dom_crawler)?;

        Ok(String::from_utf8_lossy(trim(text.as_bytes())).into_owned())
    }

    /// `getHtml($xpath)`.
    pub fn get_html(&self, xpath: &str) -> Result<String> {
        self.filtered(xpath)?.html(None).map_err(dom_crawler)
    }

    /// `getOuterHtml($xpath)`.
    pub fn get_outer_html(&self, xpath: &str) -> Result<String> {
        self.filtered(xpath)?.outer_html().map_err(dom_crawler)
    }

    /// `getAttribute($xpath, $name)`.
    pub fn get_attribute(&self, xpath: &str, name: &str) -> Result<Option<String>> {
        let node = self.node(xpath)?;

        Ok(node.has_attribute(name).then(|| node.get_attribute(name)))
    }

    /// `getValue($xpath)`.
    pub fn get_value(&self, xpath: &str) -> Result<Value> {
        let attribute = || -> Result<Value> {
            Ok(self
                .get_attribute(xpath, "value")?
                .map_or(Value::Null, Value::string))
        };
        if matches!(
            self.get_attribute(xpath, "type")?.as_deref(),
            Some("submit" | "image" | "button")
        ) {
            return attribute();
        }

        let node = self.node(xpath)?;
        if node.node_name() == "option" {
            return Ok(Value::string(option_value(&node)));
        }

        let value = match self.with_field(xpath, |field| Ok(field.get_value().clone())) {
            Err(error) if is_a(&error, "InvalidArgumentException") => return attribute(),
            value => value?,
        };
        if node.node_name() == "select" && value.is_null() {
            // symfony/dom-crawler returns null as value for a non-multiple select without
            // options but we want an empty string to match browsers.
            return Ok(Value::string(""));
        }

        Ok(value)
    }

    /// `setValue($xpath, $value)`.
    pub fn set_value(&self, xpath: &str, value: &Value) -> Result<()> {
        self.with_field(xpath, |field| field.set_value(value).map_err(dom_crawler))
    }

    /// `check($xpath)`.
    pub fn check(&self, xpath: &str) -> Result<()> {
        self.with_field(xpath, |field| {
            let field = field.as_choice_mut().ok_or_else(|| not_a_checkbox(xpath))?;
            field.tick().map_err(dom_crawler)
        })
    }

    /// `uncheck($xpath)`.
    pub fn uncheck(&self, xpath: &str) -> Result<()> {
        self.with_field(xpath, |field| {
            let field = field.as_choice_mut().ok_or_else(|| not_a_checkbox(xpath))?;
            field.untick().map_err(dom_crawler)
        })
    }

    /// `selectOption($xpath, $value, $multiple)`.
    pub fn select_option(&self, xpath: &str, value: &str, multiple: bool) -> Result<()> {
        self.with_field(xpath, |field| {
            let field = field.as_choice_mut().ok_or_else(|| {
                driver_exception(format!(
                    "Impossible to select an option on the element with XPath \"{xpath}\" as it is \
                     not a select or radio input"
                ))
            })?;
            let mut value = Value::string(value);
            if multiple {
                let mut values = match FormField::Choice(field.clone()).get_value() {
                    Value::Array(values) => values.clone(),
                    Value::Null => PhpArray::new(),
                    value => PhpArray::list([value.clone()]),
                };
                drop(values.push(value));
                value = Value::Array(values);
            }
            field.select(&value).map_err(dom_crawler)
        })
    }

    /// `isSelected($xpath)`.
    pub fn is_selected(&self, xpath: &str) -> Result<bool> {
        let option = Value::string(option_value(&self.node(xpath)?));
        let select = format!("({xpath})/ancestor-or-self::*[local-name()=\"select\"]");

        self.with_field(&select, |field| {
            Ok(match field.get_value() {
                Value::Array(values) => values.values().any(|value| value.identical(&option)),
                value => value.identical(&option),
            })
        })
    }

    /// `isVisible($xpath)`.
    pub fn is_visible(&self, xpath: &str) -> Result<bool> {
        self.filtered(xpath)?; // just check that the element exists

        Ok(true)
    }

    /// `click($xpath)`.
    pub fn click(&self, xpath: &str) -> Result<()> {
        let crawler = self.filtered(xpath)?;
        let node = first_node(&crawler)?;
        let name = node.node_name();
        let kind = node
            .has_attribute("type")
            .then(|| node.get_attribute("type"));
        let kind = kind.as_deref();

        if name == "a" {
            let link = crawler.link("GET").map_err(dom_crawler)?;
            return self.navigate(|| {
                self.client
                    .with_mut(|client| client.click(link, PhpArray::new()))
                    .map(drop)
                    .map_err(browser_kit)
            });
        }
        let is_submit = (name == "input" && matches!(kind, Some("submit" | "image")))
            || (name == "button" && matches!(kind, None | Some("submit")));
        if is_submit {
            return self.submit(crawler.form(None, None).map_err(dom_crawler)?);
        }
        if matches!(name.as_str(), "input" | "button") && kind == Some("reset") {
            let id = form_id(&form_node(&node)?);
            self.state
                .with_mut(|state| state.forms.retain(|(known, _)| *known != id));
            return Ok(());
        }

        Err(unsupported(
            &format!(
                "%s supports clicking on links and submit or reset buttons only. But \"{name}\" \
                 provided"
            ),
            CLASS,
        ))
    }

    /// `isChecked($xpath)`.
    pub fn is_checked(&self, xpath: &str) -> Result<bool> {
        let radio = self.node(xpath)?;
        self.with_field(xpath, |field| {
            let choice = field
                .as_choice()
                .filter(|choice| choice.get_type() != "select");
            let choice = choice.ok_or_else(|| {
                driver_exception(format!(
                    "Impossible to get the checked state of the element with XPath \"{xpath}\" as \
                     it is not a checkbox or radio input"
                ))
            })?;
            if choice.get_type() == "checkbox" {
                return Ok(choice.has_value());
            }

            Ok(Value::string(radio.get_attribute("value")).identical(field.get_value()))
        })
    }

    /// `attachFile($xpath, $path)`.
    pub fn attach_file(&self, xpath: &str, path: &str) -> Result<()> {
        let path = Value::string(path);
        let is_first = self.with_field(xpath, |field| {
            let file = field.as_file_mut().is_some();
            if !file {
                return Err(driver_exception(format!(
                    "Impossible to attach a file on the element with XPath \"{xpath}\" as it is \
                     not a file input"
                )));
            }
            if !field.get_value().identical(&empty_file()) {
                return Ok(false);
            }
            // first file
            if let Some(field) = field.as_file_mut() {
                field.upload(&path).map_err(dom_crawler)?;
            }
            Ok(true)
        })?;
        if is_first {
            return Ok(());
        }

        let node = self.node(xpath)?;
        if !node.has_attribute("multiple") {
            return Err(invalid_argument(
                "Cannot attach multiple files to a non-multiple file field.",
            ));
        }

        // field has values, so append
        self.with_form(&node, |form| {
            let mut field = FileFormField::new(node.clone()).map_err(dom_crawler)?;
            field.upload(&path).map_err(dom_crawler)?;
            form.set(FormField::File(field));
            Ok(())
        })
    }

    /// `submitForm($xpath)`.
    pub fn submit_form(&self, xpath: &str) -> Result<()> {
        let form = self
            .filtered(xpath)?
            .form(None, None)
            .map_err(dom_crawler)?;

        self.submit(form)
    }

    fn response<T>(&self, read: impl FnOnce(&Response) -> T) -> Result<T> {
        self.client
            .with(|client| client.get_internal_response().map(read))
            .map_err(|_| driver_exception("Unable to access the response before visiting a page"))
    }

    /// The crawler of the response.
    pub(crate) fn crawler(&self) -> Result<Crawler> {
        self.client
            .with(|client| client.get_crawler().cloned())
            .map_err(|error| {
                let mut exception = driver_exception(
                    "Unable to access the response content before visiting a page",
                );
                exception.previous = Some(Box::new(browser_kit(error)));
                exception
            })
    }

    fn filtered(&self, xpath: &str) -> Result<Crawler> {
        let crawler = self.crawler()?.filter_xpath(xpath).map_err(dom_crawler)?;
        if crawler.count() == 0 {
            return Err(driver_exception(format!(
                "There is no element matching XPath \"{xpath}\""
            )));
        }

        Ok(crawler)
    }

    fn node(&self, xpath: &str) -> Result<DomNode> {
        first_node(&self.filtered(xpath)?)
    }

    /// Gives the form of `node` to `callback`, with the values that were set
    /// on this page.
    fn with_form<T>(
        &self,
        node: &DomNode,
        callback: impl FnOnce(&mut Form) -> Result<T>,
    ) -> Result<T> {
        let form_node = form_node(node)?;
        let id = form_id(&form_node);
        let known = self.state.with_mut(|state| {
            let position = state.forms.iter().position(|(known, _)| *known == id)?;
            Some(state.forms.swap_remove(position).1)
        });
        let mut form = match known {
            Some(form) => form,
            None => Form::new(form_node, Some(&self.get_current_url()?), None, None)
                .map_err(dom_crawler)?,
        };
        let result = callback(&mut form);
        self.state.with_mut(|state| state.forms.push((id, form)));

        result
    }

    /// Gives the field of the element to `callback`.
    fn with_field<T>(
        &self,
        xpath: &str,
        callback: impl FnOnce(&mut FormField) -> Result<T>,
    ) -> Result<T> {
        let node = self.node(xpath)?;
        let name = node.get_attribute("name").replace("[]", "");
        let position = self.field_position(&node)?;

        self.with_form(&node, |form| {
            let entry = match form.get(&name).map_err(dom_crawler)? {
                Entry::Field(_) => form.get_mut(&name).map_err(dom_crawler)?,
                Entry::Group(_) => form.get_mut(&format!("{name}[{position}]")).map_err(|_| {
                    let message = format!("Warning: Undefined array key {position}");

                    Thrown::new("ErrorException", message, 0)
                })?,
            };

            callback(entry.as_field_mut().ok_or_else(|| {
                Thrown::new(
                    "TypeError",
                    format!(
                        "{CLASS}::getFormField(): Return value must be of type \
                     Symfony\\Component\\DomCrawler\\Field\\FormField, array returned"
                    ),
                    0,
                )
            })?)
        })
    }

    fn field_position(&self, node: &DomNode) -> Result<i64> {
        let xpath = format!("//*[@name='{}']", node.get_attribute("name"));
        let elements = self.crawler()?.filter_xpath(&xpath).map_err(dom_crawler)?;
        let position = elements
            .iter()
            .position(|element| element.is_same_node(node));

        Ok(position
            .and_then(|position| i64::try_from(position).ok())
            .unwrap_or(0))
    }

    fn delete_cookie(&self, name: &str) -> Result<()> {
        let url = self.get_current_url()?;
        let path = parse_url(url.as_bytes())
            .and_then(|url| url.path)
            .unwrap_or_default();
        let path = String::from_utf8_lossy(&path).into_owned();
        // `dirname()`
        let path = path.trim_end_matches('/');
        let parent = path
            .rsplit_once('/')
            .map_or("", |(parent, _)| parent.trim_end_matches('/'));
        let mut path = if parent.is_empty() { "/" } else { parent };

        self.client.with_mut(|client| {
            let jar = client.get_cookie_jar();
            while !path.is_empty() {
                if jar.get(name, path, None).is_some() {
                    jar.expire(name, Some(path), None);
                }
                path = path
                    .char_indices()
                    .next_back()
                    .map_or("", |(last, _)| &path[..last]);
            }
        });

        Ok(())
    }

    fn submit(&self, submitted: Form) -> Result<()> {
        let id = form_id(submitted.get_form_node());
        let known = self.state.with(|state| {
            state
                .forms
                .iter()
                .find_map(|(known, form)| (*known == id).then(|| form.clone()))
        });
        let mut form = match known {
            Some(mut form) => {
                add_buttons(&submitted, &mut form);
                form
            }
            None => submitted,
        };

        // remove empty file fields from request
        for (name, field) in form.get_files().iter() {
            let is_empty = |part: &str| {
                let value = field
                    .as_array()
                    .and_then(|field| field.get(&Key::from(part)));
                !value.is_some_and(Value::is_truthy)
            };
            if is_empty("name") && is_empty("tmp_name") {
                form.remove(&String::from_utf8_lossy(&name.bytes()));
            }
        }

        let server = self.state.with(|state| state.server_parameters.clone());
        self.navigate(|| {
            self.client
                .with_mut(|client| client.submit(form, &PhpArray::new(), server))
                .map(drop)
                .map_err(browser_kit)
        })
    }
}

fn not_a_checkbox(xpath: &str) -> Thrown {
    driver_exception(format!(
        "Impossible to check the element with XPath \"{xpath}\" as it is not a checkbox"
    ))
}

/// The value of a file field without a file.
fn empty_file() -> Value {
    let mut file = PhpArray::new();
    file.insert("name", Value::string(""));
    file.insert("type", Value::string(""));
    file.insert("tmp_name", Value::string(""));
    file.insert("error", Value::Int(4));
    file.insert("size", Value::Int(0));

    Value::Array(file)
}

fn first_node(crawler: &Crawler) -> Result<DomNode> {
    crawler
        .get_node(0)
        .cloned()
        .ok_or_else(|| driver_exception("The element does not exist"))
}

fn option_value(option: &DomNode) -> String {
    if option.has_attribute("value") {
        return option.get_attribute("value");
    }

    // DomCrawler uses 1 by default if there is no text in the option
    option
        .node_value()
        .filter(|value| !matches!(value.as_str(), "" | "0"))
        .unwrap_or_else(|| "1".to_owned())
}

fn form_node(element: &DomNode) -> Result<DomNode> {
    if element.has_attribute("form") {
        let id = element.get_attribute("form");
        return element
            .owner_document()
            .get_element_by_id(&id)
            .filter(|node| node.node_name() == "form")
            .ok_or_else(|| {
                driver_exception(format!(
                    "The selected node has an invalid form attribute ({id})."
                ))
            });
    }

    let mut node = element.clone();
    loop {
        // use the ancestor form element
        node = node
            .parent_node()
            .filter(DomNode::is_element)
            .ok_or_else(|| driver_exception("The selected node does not have a form ancestor."))?;
        if node.node_name() == "form" {
            return Ok(node);
        }
    }
}

/// `getFormNodeId($form)`: the path and the text of a form.
fn form_id(form: &DomNode) -> FormId {
    let mut path = Vec::new();
    let mut current = Some(form.clone());
    while let Some(node) = current.filter(DomNode::is_element) {
        let name = node.node_name();
        let mut position = 1;
        let mut sibling = node.previous_sibling();
        while let Some(previous) = sibling {
            if previous.is_element() && previous.node_name() == name {
                position += 1;
            }
            sibling = previous.previous_sibling();
        }
        path.push(format!("{name}[{position}]"));
        current = node.parent_node();
    }
    path.reverse();

    (path.join("/"), form.node_value())
}

/// `addButtons($submitted, $cached)`: the button that submits the form.
fn add_buttons(submitted: &Form, cached: &mut Form) {
    for (_, field) in submitted.all() {
        let FormField::Input(input) = field else {
            continue;
        };
        let node = field.node();
        if node.node_name() == "button"
            || matches!(
                node.get_attribute("type").as_str(),
                "submit" | "button" | "image"
            )
        {
            cached.set(FormField::Input(input.clone()));
        }
    }
}
