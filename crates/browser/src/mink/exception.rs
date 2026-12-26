//! Upstream: behat/mink src/Exception/DriverException.php src/Exception/ElementHtmlException.php src/Exception/ElementNotFoundException.php src/Exception/ElementTextException.php src/Exception/Exception.php src/Exception/ExpectationException.php src/Exception/ResponseTextException.php src/Exception/UnsupportedDriverActionException.php

use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::string::ucfirst;

pub const DRIVER_EXCEPTION: &str = "Behat\\Mink\\Exception\\DriverException";
pub const EXPECTATION_EXCEPTION: &str = "Behat\\Mink\\Exception\\ExpectationException";
const UNSUPPORTED_EXCEPTION: &str = "Behat\\Mink\\Exception\\UnsupportedDriverActionException";
const NOT_FOUND_EXCEPTION: &str = "Behat\\Mink\\Exception\\ElementNotFoundException";
const HTML_EXCEPTION: &str = "Behat\\Mink\\Exception\\ElementHtmlException";
const TEXT_EXCEPTION: &str = "Behat\\Mink\\Exception\\ElementTextException";
const RESPONSE_EXCEPTION: &str = "Behat\\Mink\\Exception\\ResponseTextException";
const EXCEPTION: &str = "Behat\\Mink\\Exception\\Exception";

/// The classes with their parents.
pub const MINK_PARENTS: &[(&str, &str)] = &[
    (DRIVER_EXCEPTION, EXCEPTION),
    (EXPECTATION_EXCEPTION, EXCEPTION),
    (UNSUPPORTED_EXCEPTION, DRIVER_EXCEPTION),
    (NOT_FOUND_EXCEPTION, EXPECTATION_EXCEPTION),
    (HTML_EXCEPTION, EXPECTATION_EXCEPTION),
    (TEXT_EXCEPTION, HTML_EXCEPTION),
    (RESPONSE_EXCEPTION, EXPECTATION_EXCEPTION),
    (EXCEPTION, "Exception"),
];

pub fn driver(message: impl Into<String>) -> Thrown {
    Thrown::new(DRIVER_EXCEPTION, message.into(), 0)
}

/// `new UnsupportedDriverActionException($template, $driver)`.
pub fn unsupported(template: &str, driver: &str) -> Thrown {
    Thrown::new(UNSUPPORTED_EXCEPTION, template.replace("%s", driver), 0)
}

pub fn expectation(message: String) -> Thrown {
    Thrown::new(EXPECTATION_EXCEPTION, message, 0)
}

pub fn response_text(message: String) -> Thrown {
    Thrown::new(RESPONSE_EXCEPTION, message, 0)
}

pub fn element_html(message: String) -> Thrown {
    Thrown::new(HTML_EXCEPTION, message, 0)
}

pub fn element_text(message: String) -> Thrown {
    Thrown::new(TEXT_EXCEPTION, message, 0)
}

/// `new ElementNotFoundException($driver, $type, $selector, $locator)`.
pub fn element_not_found(kind: &str, selector: &str, locator: &str) -> Thrown {
    let kind = ucfirst(kind.as_bytes());
    let kind = String::from_utf8_lossy(&kind);
    let relation = if matches!(selector, "css" | "xpath") {
        "matching"
    } else {
        "with"
    };

    Thrown::new(
        NOT_FOUND_EXCEPTION,
        format!("{kind} {relation} {selector} \"{locator}\" not found."),
        0,
    )
}
