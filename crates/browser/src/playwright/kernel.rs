//! Upstream: playwright-php/playwright-symfony src/Client/PlaywrightKernelClient.php src/Client/RequestConverter.php src/Client/ResponseConverter.php

use std::collections::HashMap;

use php2rs_compatibility_tools::value::url::urldecode;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use playwright_rs::FulfillOptions;
use symfony_browser_kit::{Cookie, RequestOptions, Response};
use symfony_dom_crawler::UriResolver;
use symfony_framework_bundle::kernel_browser::KernelBrowserMethods;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_foundation::sapi::{self, CgiRequest, Ini};

use crate::Result;
use crate::error::{browser_kit, dom_crawler, runtime};

/// A request of the page.
#[derive(Clone, Debug)]
pub struct PageRequest {
    pub method: String,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    pub resource_type: String,
}

impl PageRequest {
    pub fn is_document(&self) -> bool {
        self.resource_type == "document"
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The URL to which `response` sends the browser, if the browser goes
    /// there by itself.
    pub fn redirect(&self, response: &Response) -> Result<Option<String>> {
        let status = response.get_status_code();
        let follows = matches!(status, 301..=303)
            || (matches!(status, 307 | 308)
                && (self.method == "GET" || self.resource_type == "fetch"));
        let Some(location) = response
            .get_header("location")
            .filter(|location| follows && !location.is_empty())
        else {
            return Ok(None);
        };

        UriResolver::resolve(&location, Some(&self.url))
            .map(Some)
            .map_err(dom_crawler)
    }

    /// The cookies, as they are in the header.
    fn cookies(&self) -> Vec<Cookie> {
        self.header("cookie")
            .unwrap_or_default()
            .split(';')
            .filter_map(|pair| {
                let pair = pair.trim();
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));

                (!name.is_empty()).then(|| {
                    let value = urldecode(value.as_bytes());
                    Cookie::new(name, Some(&String::from_utf8_lossy(&value)))
                })
            })
            .collect()
    }

    /// `convertToSymfonyRequest($playwrightRequest)`: what the client gives
    /// to the kernel.
    fn options(&self) -> Result<RequestOptions> {
        let mut server = PhpArray::new();
        for (name, value) in &self.headers {
            let name = name.to_uppercase().replace('-', "_");
            let name = match name.as_str() {
                "COOKIE" | "HOST" => continue,
                "CONTENT_TYPE" | "CONTENT_LENGTH" | "CONTENT_MD5" => name,
                _ => format!("HTTP_{name}"),
            };
            server.insert(name, Value::string(value.as_str()));
        }
        let mut options = RequestOptions {
            server,
            change_history: false,
            ..RequestOptions::default()
        };
        if !self.body.is_empty() {
            let content_type = self.header("content-type").unwrap_or_default();
            let param = |name: &str, value: &str| (PhpString::from(name), PhpString::from(value));
            let started = sapi::start(
                &CgiRequest {
                    params: vec![
                        param("REQUEST_METHOD", "POST"),
                        param("CONTENT_TYPE", content_type),
                        param("CONTENT_LENGTH", &self.body.len().to_string()),
                    ],
                    stdin: self.body.clone(),
                    ..CgiRequest::default()
                },
                &Ini::default(),
            )
            .map_err(|error| runtime(format!("Cannot read the request: {error}")))?;
            options.parameters = started.globals.post;
            options.files = started.globals.files;
            options.content = Some(PhpString::from(self.body.as_slice()));
        }

        Ok(options)
    }
}

/// `$profiler->$method()`, if the application has a profiler.
fn call_profiler(client: &SharedClient, method: &str) -> Result<Value> {
    let container = client
        .with(KernelBrowserMethods::get_container)
        .map_err(browser_kit)?;
    if !container.has("profiler").map_err(browser_kit)? {
        return Ok(Value::Null);
    }
    let profiler = container.get("profiler").map_err(browser_kit)?;

    Ok(profiler
        .as_object()
        .and_then(|profiler| profiler.call_method(method, &[]))
        .transpose()?
        .unwrap_or_default())
}

/// `handleInternalRequest($playwrightRequest)`: the response of the kernel,
/// and its profile if there is one.
pub fn handle(client: &SharedClient, request: &PageRequest) -> Result<(Response, Option<Value>)> {
    let options = request.options()?;
    let was_enabled = call_profiler(client, "isEnabled")?;
    let result = client.with_mut(|client| {
        let jar = client.get_cookie_jar();
        jar.clear();
        for cookie in request.cookies() {
            jar.set(cookie);
        }
        client.follow_redirects(false);
        client.request(&request.method, &request.url, options)?;
        // The browser has the cookies.
        client.get_cookie_jar().clear();

        Ok((
            client.get_internal_response()?.clone(),
            client.get_profile()?,
        ))
    });
    // Only one request has a profile, unless the application makes one for
    // each request.
    if !was_enabled.is_truthy() {
        call_profiler(client, "disable")?;
    }

    result.map_err(browser_kit)
}

/// The headers of `response` for the browser: one text for each name.
fn headers(response: &Response) -> HashMap<String, String> {
    response
        .get_headers()
        .iter()
        .filter_map(|(name, values)| {
            let name = String::from_utf8_lossy(&name.bytes()).to_lowercase();
            // The browser gets the whole body at one time.
            if matches!(name.as_str(), "content-length" | "transfer-encoding") {
                return None;
            }
            let single = PhpArray::list([values.clone()]);
            let values = values
                .as_array()
                .unwrap_or(&single)
                .values()
                .filter(|value| !value.is_null())
                .filter_map(Value::to_php_string)
                .map(|value| value.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            let separator = if name == "set-cookie" { "\n" } else { ", " };

            Some((name, values.join(separator)))
        })
        .collect()
}

fn answer(status: i64, headers: HashMap<String, String>, body: Vec<u8>) -> FulfillOptions {
    FulfillOptions::builder()
        .status(u16::try_from(status).unwrap_or(500))
        .headers(headers)
        .body(body)
        .build()
}

/// `prepareFulfillOptions($response)`.
pub fn fulfill(response: &Response) -> FulfillOptions {
    answer(
        response.get_status_code(),
        headers(response),
        response.get_content().as_bytes().to_vec(),
    )
}

/// An answer that keeps the browser on its page.
pub fn no_content() -> FulfillOptions {
    answer(204, HashMap::new(), Vec::new())
}

/// An empty page in place of a redirect that the browser does not follow. The
/// body of the redirect would send the browser away.
pub fn stop_at_redirect(response: &Response) -> FulfillOptions {
    let mut headers = headers(response);
    headers.remove("location");

    answer(200, headers, Vec::new())
}

/// An answer to `fetch()`, for `fetch_redirect.js`.
pub fn redirect_fetch(response: &Response, target: &str) -> FulfillOptions {
    let mut headers = headers(response);
    headers.remove("location");
    headers.insert("x-playwright-redirect".to_owned(), target.to_owned());
    headers.insert(
        "x-playwright-redirect-status".to_owned(),
        response.get_status_code().to_string(),
    );

    answer(200, headers, Vec::new())
}

/// The name of the variable that a page of [`redirect_page`] has.
pub const REDIRECTING: &str = "__playwrightRedirecting";

/// A page that sends the browser to the target of a redirect.
///
/// Playwright gives only the first request of a redirect to a handler; the
/// request for the target would go to the network. A new navigation goes to
/// the kernel. It takes the place of this page in the history, as a redirect
/// does.
pub fn redirect_page(response: &Response, target: &str) -> FulfillOptions {
    let mut kept = HashMap::from([
        ("content-type".to_owned(), "text/html".to_owned()),
        ("cache-control".to_owned(), "no-store".to_owned()),
    ]);
    if let Some(cookies) = headers(response).remove("set-cookie") {
        kept.insert("set-cookie".to_owned(), cookies);
    }
    // A JSON text is a text of JavaScript, but the HTML must not end there.
    let target = serde_json::Value::from(target)
        .to_string()
        .replace('<', "\\u003c");

    answer(
        200,
        kept,
        format!(
            "<!DOCTYPE html><script>window.{REDIRECTING} = true; location.replace({target});\
             </script>"
        )
        .into_bytes(),
    )
}
