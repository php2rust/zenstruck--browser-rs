<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# php2rs-zenstruck-browser

A port of [zenstruck/browser](https://github.com/zenstruck/browser) 1.16.0 to Rust: a fluent
interface to test the pages and the API of a Symfony application through its kernel, with the
behaviour of the PHP package. It is a component to migrate PHP applications to Rust.

## Use

`HasBrowser` gives browsers to a `KernelTestCase` or a `WebTestCase` of the port of Symfony's
FrameworkBundle:

```rust,ignore
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use php2rs_zenstruck_browser::test::HasBrowser as _;
use php2rs_zenstruck_browser::{ApiMethods as _, Browser as _, Htmlable as _, HttpOptions};

let none = PhpArray::new();

case.browser(&none, &none)?
    .visit("/login")?
    .fill_field("Username", "kevin")?
    .fill_field("Password", "pass")?
    .click("Log in")?
    .assert_on("/page1")?
    .assert_see_in("h1", "h1 title")?;

case.api_browser(&none, &none)?
    .post("/api/posts", HttpOptions::json(php_array!["title" => "A post"]))?
    .assert_status(201)?
    .assert_json_matches("title", "A post")?;
```

A failed assertion is an `Err`, with the message of PHP.

## A real browser

The feature `playwright` adds `PlaywrightBrowser`, which controls Chromium, Firefox or WebKit
with [playwright-rs](https://crates.io/crates/playwright-rs). The kernel handles the requests
of the page in the process of the test, so that no server is necessary:

```rust,ignore
case.playwright_browser()?
    .visit("/page1")?
    .click("Open")?
    .wait_until_visible("#dialog")?
    .take_screenshot("dialog.png")?;
```

The build script of `playwright-rs` downloads the Playwright driver (a Node.js program) into the
cache folder of the user. `PLAYWRIGHT_SKIP_DRIVER_DOWNLOAD` stops this, and
`PLAYWRIGHT_DRIVER_PATH` names another driver. These variables of the environment select the
browser: `PLAYWRIGHT_BROWSER` (`chromium`, `firefox`, `webkit`), `PLAYWRIGHT_CHANNEL` (an
installed browser, such as `chrome`), `PLAYWRIGHT_HEADLESS` and `PLAYWRIGHT_WS_ENDPOINT`.
`playwright_browser_with()` takes the other options of PHP's `PlaywrightBundle`, such as the
folders with the assets.

[The differences from PHP](https://github.com/php2rust/zenstruck--browser-rs/blob/main/docs/differences.md) are in the repository.

Unofficial; not affiliated with or endorsed by the authors of zenstruck/browser. MIT License,
as upstream: see [LICENSE](LICENSE), [LICENSE-UPSTREAM](LICENSE-UPSTREAM) and
[NOTICE](NOTICE).
