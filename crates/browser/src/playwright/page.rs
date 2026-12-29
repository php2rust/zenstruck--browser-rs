//! Upstream: playwright-php/playwright-symfony src/Client/PlaywrightKernelClient.php src/Client/BrowserSession.php

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the browser, its driver and its cookies share the page; a failed test must not stop \
              the others"
)]

use std::fmt;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Handle, PhpArray, Thrown, Value};
use playwright_rs::protocol::{
    BrowserContext, ConsoleMessage, Page as PlaywrightPage, Route, WaitForFunctionOptions,
};
use playwright_rs::{Error, FulfillOptions};
use symfony_browser_kit::Response;
use symfony_framework_bundle::kernel_browser::KernelBrowserMethods;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use tokio::sync::oneshot;

use super::error::{is_context_destroyed, is_navigation, is_timeout, playwright, thrown};
use super::kernel::{self, PageRequest, REDIRECTING};
use super::options::PlaywrightOptions;
use super::runtime;
use crate::Result;
use crate::error::logic;

/// How long a new page can take.
pub const NAVIGATION_TIMEOUT: Duration = Duration::from_secs(30);

/// How many times a page can become another page while the test waits for it.
const NEW_PAGES: usize = 5;

/// What the threads of Playwright give to the thread of the test.
enum Event {
    /// A request for the kernel, and where the answer goes.
    Request(Box<PageRequest>, oneshot::Sender<FulfillOptions>),
    /// The end of the action with this number.
    Done(u64),
}

/// The page before the target of a redirect: the page that the redirect came
/// from.
struct Redirect {
    referer: Option<String>,
}

#[derive(Default)]
struct State {
    actions: u64,
    follows_redirects: bool,
    /// The target of a redirect that the browser did not follow.
    pending_redirect: Option<String>,
    redirect: Option<Redirect>,
    redirects: u64,
    response: Option<Response>,
    profile: Option<Value>,
    /// What the kernel threw while nothing could take it.
    thrown: Option<Thrown>,
}

/// What the page wrote.
#[derive(Default)]
struct Console {
    messages: Vec<Value>,
    errors: Vec<Value>,
}

struct Inner {
    client: SharedClient,
    options: PlaywrightOptions,
    context: BrowserContext,
    page: PlaywrightPage,
    sender: Sender<Event>,
    events: Mutex<Receiver<Event>>,
    state: Handle<State>,
    console: Handle<Console>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Ok(runtime) = runtime::runtime() {
            let context = self.context.clone();
            runtime.spawn(async move { context.close().await });
        }
    }
}

/// A page of the browser, whose requests the kernel answers.
///
/// A clone is the same page.
#[derive(Clone)]
pub struct Page(Arc<Inner>);

impl fmt::Debug for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page").finish_non_exhaustive()
    }
}

/// A value for the console log, as `json_encode()` and the var dumper take it.
fn entry(kind: &str, text: &str, location: PhpArray) -> Value {
    let mut entry = PhpArray::new();
    entry.insert("type", Value::string(kind));
    entry.insert("text", Value::string(text));
    entry.insert("location", Value::Array(location));

    Value::Array(entry)
}

fn message(message: &ConsoleMessage) -> Value {
    let place = message.location();
    let mut location = PhpArray::new();
    location.insert("url", Value::string(place.url.as_str()));
    location.insert("lineNumber", Value::Int(place.line_number.into()));
    location.insert("columnNumber", Value::Int(place.column_number.into()));

    entry(message.type_(), message.text(), location)
}

/// Gives a request to the kernel, to a file or to the network.
async fn answer(
    route: Route,
    options: Arc<PlaywrightOptions>,
    sender: Sender<Event>,
) -> playwright_rs::Result<()> {
    let request = route.request();
    let url = request.url();
    let parts = parse_url(url.as_bytes()).unwrap_or_default();
    let text =
        |part: Option<Vec<u8>>| String::from_utf8_lossy(&part.unwrap_or_default()).into_owned();
    if !options.intercepts(&text(parts.host), parts.port) {
        return route.fallback(None).await;
    }
    let method = request.method();
    if let Some(file) = options.assets.answer(&method, &text(parts.path)) {
        return route.fulfill(file).await;
    }
    let request = PageRequest {
        method,
        url,
        headers: request.headers(),
        body: request.post_data_buffer().unwrap_or_default(),
        resource_type: request.resource_type().to_owned(),
    };
    let (reply, answer) = oneshot::channel();
    // Without a test, there is no answer.
    let _ = sender.send(Event::Request(Box::new(request), reply));
    match answer.await {
        Ok(answer) => route.fulfill(answer).await,
        Err(_) => route.abort(None).await,
    }
}

/// `new PlaywrightKernelClient(...)`: a page in a new context.
async fn open(
    context: &BrowserContext,
    options: PlaywrightOptions,
    sender: Sender<Event>,
    console: Handle<Console>,
) -> playwright_rs::Result<PlaywrightPage> {
    let page = context.new_page().await?;
    let messages = console.clone();
    page.on_console(move |found| {
        messages.with_mut(|console| console.messages.push(message(&found)));

        async { Ok(()) }
    })
    .await?;
    page.expose_function("__playwrightPageError", move |arguments| {
        let text = arguments.first().and_then(|text| text.as_str());
        let error = entry("pageerror", text.unwrap_or_default(), PhpArray::new());
        console.with_mut(|console| console.errors.push(error));

        async { serde_json::Value::Null }
    })
    .await?;
    page.add_init_script(include_str!("page_errors.js")).await?;
    page.add_init_script(include_str!("fetch_redirect.js"))
        .await?;
    let options = Arc::new(options);
    context
        .route("**/*", move |route| {
            answer(route, Arc::clone(&options), sender.clone())
        })
        .await?;

    Ok(page)
}

impl Page {
    pub fn new(client: SharedClient, options: PlaywrightOptions) -> Result<Self> {
        // The kernel of a browser stays the same, as with a web server.
        client.with_mut(KernelBrowserMethods::disable_reboot);
        let browser = runtime::browser(&options)?;
        let (sender, events) = channel();
        let console = Handle::new(Console::default());
        let (opened, result) = channel();
        let (to_open, to_console, for_page) = (options.clone(), console.clone(), sender.clone());
        runtime::runtime()?.spawn(async move {
            let result = async {
                let context = browser.new_context().await?;
                let page = open(&context, to_open, for_page, to_console).await?;

                playwright_rs::Result::Ok((context, page))
            };
            // The test waits for the page.
            let _ = opened.send(result.await);
        });
        let (context, page) = result
            .recv_timeout(NAVIGATION_TIMEOUT)
            .map_err(|_| playwright("Playwright did not open a page."))?
            .map_err(|error| thrown(&error))?;

        Ok(Self(Arc::new(Inner {
            client,
            options,
            context,
            page,
            sender,
            events: Mutex::new(events),
            state: Handle::new(State {
                follows_redirects: true,
                ..State::default()
            }),
            console,
        })))
    }

    pub fn client(&self) -> &SharedClient {
        &self.0.client
    }

    pub fn playwright(&self) -> &PlaywrightPage {
        &self.0.page
    }

    pub fn context(&self) -> &BrowserContext {
        &self.0.context
    }

    pub fn base_url(&self) -> &str {
        &self.0.options.base_url
    }

    /// `getLastSymfonyResponse()`.
    pub fn response(&self) -> Option<Response> {
        self.0.state.with(|state| state.response.clone())
    }

    pub fn profile(&self) -> Option<Value> {
        self.0.state.with(|state| state.profile.clone())
    }

    pub fn follow_redirects(&self, follow: bool) {
        self.0
            .state
            .with_mut(|state| state.follows_redirects = follow);
    }

    pub fn is_following_redirects(&self) -> bool {
        self.0.state.with(|state| state.follows_redirects)
    }

    /// The messages of the page, then its errors.
    pub fn console(&self) -> Vec<Value> {
        self.0
            .console
            .with(|console| [console.messages.as_slice(), &console.errors].concat())
    }

    /// The next action gives this exception.
    pub fn defer(&self, error: Thrown) {
        self.0.state.with_mut(|state| state.thrown = Some(error));
    }

    /// The result of an action of Playwright. The kernel answers the
    /// requests of the page during the action.
    pub fn run<T: Send + 'static>(
        &self,
        action: impl Future<Output = playwright_rs::Result<T>> + Send + 'static,
    ) -> Result<T> {
        let number = self.0.state.with_mut(|state| {
            state.actions += 1;

            match state.thrown.take() {
                Some(error) => Err(error),
                None => Ok(state.actions),
            }
        })?;
        let (result, received) = channel();
        let sender = self.0.sender.clone();
        let task = runtime::runtime()?.spawn(async move {
            // The page keeps both receivers.
            let _ = result.send(action.await);
            let _ = sender.send(Event::Done(number));
        });
        let mut failure = None;
        loop {
            // After an exception, the page has a short time to end the action.
            match self.next(failure.as_ref().map(|_| Duration::from_secs(1))) {
                Some(Event::Done(done)) if done == number => break,
                Some(Event::Done(_)) => {}
                Some(Event::Request(request, reply)) => {
                    if let Err(error) = self.serve(&request, reply) {
                        failure.get_or_insert(error);
                    }
                }
                None => {
                    task.abort();
                    failure.get_or_insert_with(|| playwright("Playwright stopped."));
                    break;
                }
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }

        received
            .try_recv()
            .unwrap_or(Err(Error::ChannelClosed))
            .map_err(|error| thrown(&error))
    }

    /// Answers the requests of the page for this time.
    pub fn wait(&self, time: Duration) -> Result<()> {
        let end = Instant::now() + time;
        while let Some(rest) = end.checked_duration_since(Instant::now()) {
            if let Some(Event::Request(request, reply)) = self.next(Some(rest)) {
                self.serve(&request, reply)?;
            }
        }

        Ok(())
    }

    fn next(&self, timeout: Option<Duration>) -> Option<Event> {
        let events = self.0.events.lock().unwrap_or_else(PoisonError::into_inner);
        timeout.map_or_else(
            || events.recv().ok(),
            |timeout| events.recv_timeout(timeout).ok(),
        )
    }

    /// Answers a request of the page. When the kernel throws an exception,
    /// the browser stays on its page, and another request fails.
    fn serve(&self, request: &PageRequest, reply: oneshot::Sender<FulfillOptions>) -> Result<()> {
        let result = self.answer(request);
        let (answer, result) = match result {
            Ok(answer) => (Some(answer), Ok(())),
            Err(error) => (request.is_document().then(kernel::no_content), Err(error)),
        };
        if let Some(answer) = answer {
            // The page can be gone.
            let _ = reply.send(answer);
        }

        result
    }

    fn answer(&self, request: &PageRequest) -> Result<FulfillOptions> {
        let mut request = request.clone();
        let (redirect, follows) = self.0.state.with_mut(|state| {
            let redirect = request
                .is_document()
                .then(|| state.redirect.take())
                .flatten();
            if request.is_document() {
                state.pending_redirect = None;
            }

            (redirect, state.follows_redirects)
        });
        if let Some(redirect) = &redirect {
            request.headers.retain(|name, _| name != "referer");
            if let Some(referer) = &redirect.referer {
                request
                    .headers
                    .insert("referer".to_owned(), referer.clone());
            }
        }
        let (response, profile) = kernel::handle(&self.0.client, &request)?;
        let target = request.redirect(&response)?;
        let answer = match &target {
            Some(target) if request.is_document() && follows => {
                kernel::redirect_page(&response, target)
            }
            Some(_) if request.is_document() => kernel::stop_at_redirect(&response),
            Some(target) if request.resource_type == "fetch" => {
                kernel::redirect_fetch(&response, target)
            }
            _ => kernel::fulfill(&response),
        };
        self.0.state.with_mut(|state| {
            state.response = Some(response);
            // The other requests of a page, and those of a redirect, do not
            // remove the profile of the page.
            if profile.is_some() || (request.is_document() && redirect.is_none()) {
                state.profile = profile;
            }
            if let Some(target) = target.filter(|_| request.is_document()) {
                if follows {
                    state.redirects += 1;
                    state.redirect = Some(Redirect {
                        referer: request.headers.get("referer").cloned(),
                    });
                } else {
                    state.pending_redirect = Some(target);
                }
            }
        });

        Ok(answer)
    }

    /// Goes to the URL.
    pub fn goto(&self, url: String) -> Result<()> {
        let page = self.0.page.clone();

        self.navigate(async move { page.goto(&url, None).await.map(drop) })
    }

    /// Makes an action that can open a new page, and waits for the page.
    pub fn navigate(
        &self,
        action: impl Future<Output = playwright_rs::Result<()>> + Send + 'static,
    ) -> Result<()> {
        let redirects = || self.0.state.with(|state| state.redirects);
        let before = redirects();
        let result = self.run(action);
        let is_redirected = redirects() != before;
        match result {
            // The action opened the page too soon for Playwright.
            Err(error) if is_context_destroyed(&error) => {}
            Err(error) if !(is_redirected && is_navigation(&error)) => return Err(error),
            _ => {}
        }
        let is_redirected = is_redirected && !self.has_download();
        for _ in 0..NEW_PAGES {
            match self.wait_for_page(is_redirected) {
                Err(error) if is_context_destroyed(&error) => {}
                result => return result,
            }
        }

        Ok(())
    }

    /// Waits until the page is complete.
    fn wait_for_page(&self, is_redirected: bool) -> Result<()> {
        let page = self.0.page.clone();
        if !is_redirected {
            return self.run(async move { page.wait_for_load_state(None).await });
        }
        let ready = format!(
            "() => window.{REDIRECTING} === undefined && document.readyState === 'complete'"
        );
        let options = WaitForFunctionOptions::default().timeout(milliseconds(NAVIGATION_TIMEOUT));

        match self.run(async move { page.wait_for_function(&ready, options).await.map(drop) }) {
            Err(error) if is_timeout(&error) => Ok(()),
            result => result,
        }
    }

    /// Whether the browser saves the last response, and shows no new page.
    fn has_download(&self) -> bool {
        self.response().is_some_and(|response| {
            response
                .get_header("content-disposition")
                .is_some_and(|disposition| disposition.trim_start().starts_with("attachment"))
        })
    }

    /// `followRedirect()`.
    pub fn follow_redirect(&self) -> Result<()> {
        let target = self
            .0
            .state
            .with_mut(|state| state.pending_redirect.take())
            .ok_or_else(|| {
                logic("The last request was not a redirect the browser was stopped on.")
            })?;

        self.goto(target)
    }
}

/// A time as Playwright takes it.
pub fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}
