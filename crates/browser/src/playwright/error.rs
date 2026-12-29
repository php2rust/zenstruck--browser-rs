//! The exceptions of playwright-php/playwright.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::Thrown;
use playwright_rs::Error;

use crate::error::is_a;

const PLAYWRIGHT_EXCEPTION: &str = "Playwright\\Exception\\PlaywrightException";
const TIMEOUT_EXCEPTION: &str = "Playwright\\Exception\\TimeoutException";

/// The classes with their parents.
pub const PLAYWRIGHT_PARENTS: &[(&str, &str)] = &[
    (TIMEOUT_EXCEPTION, PLAYWRIGHT_EXCEPTION),
    (PLAYWRIGHT_EXCEPTION, "RuntimeException"),
];

pub fn playwright(message: impl Into<String>) -> Thrown {
    Thrown::new(PLAYWRIGHT_EXCEPTION, message.into(), 0)
}

/// What Playwright gave instead of a result.
pub fn thrown(error: &Error) -> Thrown {
    let message = error.to_string();
    if matches!(error, Error::Timeout(_) | Error::NavigationTimeout { .. })
        || (message.contains("Timeout ") && message.contains("ms exceeded"))
    {
        return Thrown::new(TIMEOUT_EXCEPTION, message, 0);
    }

    playwright(message)
}

pub fn is_timeout(error: &Thrown) -> bool {
    error.class == TIMEOUT_EXCEPTION
}

/// Whether the page changed during the action.
pub fn is_context_destroyed(error: &Thrown) -> bool {
    error
        .message
        .to_string_lossy()
        .contains("Execution context was destroyed")
}

/// Whether the page changed while Playwright read it.
pub fn is_navigation(error: &Thrown) -> bool {
    let message = error.message.to_string_lossy();

    is_a(error, PLAYWRIGHT_EXCEPTION)
        && (is_context_destroyed(error)
            || message.contains("navigating")
            || message.contains("interrupted by another navigation"))
}
