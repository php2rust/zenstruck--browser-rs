//! The exceptions of the browser: [`Thrown`], with the class and the message
//! that PHP gives.
//!
//! Upstream: none

use std::result;

use php2rs_compatibility_tools::value::object::is_instance;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_browser_kit::Error as BrowserKitError;
use symfony_dom_crawler::Error as DomCrawlerError;
use symfony_http_kernel::program;

use crate::mink::MINK_PARENTS;
#[cfg(feature = "playwright")]
use crate::playwright::PLAYWRIGHT_PARENTS;

#[cfg(not(feature = "playwright"))]
const PLAYWRIGHT_PARENTS: &[(&str, &str)] = &[];

/// The result of the browser's methods.
pub type Result<T> = result::Result<T, Thrown>;

pub fn logic(message: impl Into<String>) -> Thrown {
    Thrown::new("LogicException", message.into(), 0)
}

pub fn runtime(message: impl Into<String>) -> Thrown {
    Thrown::new("RuntimeException", message.into(), 0)
}

pub fn invalid_argument(message: impl Into<String>) -> Thrown {
    Thrown::new("InvalidArgumentException", message.into(), 0)
}

/// What the client threw, which can be an exception of the application.
pub fn browser_kit(error: BrowserKitError) -> Thrown {
    match error {
        BrowserKitError::Thrown(thrown) => thrown,
        BrowserKitError::Json { ref message, code } => {
            Thrown::new(error.class(), message.clone(), code)
        }
        error => Thrown::new(error.class(), error.message(), 0),
    }
}

pub fn dom_crawler(error: DomCrawlerError) -> Thrown {
    browser_kit(error.into())
}

/// The parents of PHP's own exception classes.
const PARENTS: &[(&str, &str)] = &[
    ("BadFunctionCallException", "LogicException"),
    ("BadMethodCallException", "BadFunctionCallException"),
    ("DomainException", "LogicException"),
    ("InvalidArgumentException", "LogicException"),
    ("LengthException", "LogicException"),
    ("OutOfRangeException", "LogicException"),
    ("OutOfBoundsException", "RuntimeException"),
    ("OverflowException", "RuntimeException"),
    ("RangeException", "RuntimeException"),
    ("UnderflowException", "RuntimeException"),
    ("UnexpectedValueException", "RuntimeException"),
    ("LogicException", "Exception"),
    ("RuntimeException", "Exception"),
    ("ErrorException", "Exception"),
    ("JsonException", "Exception"),
    ("DOMException", "Exception"),
    ("ArithmeticError", "Error"),
    ("AssertionError", "Error"),
    ("DivisionByZeroError", "ArithmeticError"),
    ("TypeError", "Error"),
    ("ArgumentCountError", "TypeError"),
    ("ValueError", "Error"),
    ("UnhandledMatchError", "Error"),
];

/// `$thrown instanceof $class`.
///
/// An exception without its object has only a class name: its parents are
/// known for PHP's own classes, and for the classes that the application
/// declares in its [`program`].
pub fn is_a(thrown: &Thrown, class: &str) -> bool {
    let class = class.trim_start_matches('\\');
    if class.eq_ignore_ascii_case("Throwable")
        || thrown
            .object
            .as_ref()
            .is_some_and(|object| is_instance(&**object, class))
    {
        return true;
    }
    let classes = program::current().classes;
    let mut current = thrown.class.trim_start_matches('\\');
    loop {
        if current.eq_ignore_ascii_case(class) {
            return true;
        }
        let parent = PARENTS
            .iter()
            .chain(MINK_PARENTS)
            .chain(PLAYWRIGHT_PARENTS)
            .find(|(name, _)| name.eq_ignore_ascii_case(current))
            .map(|(_, parent)| *parent)
            .or_else(|| {
                let parent = classes.class(current.as_bytes())?.parent()?;
                Some(parent.trim_start_matches('\\'))
            });
        let Some(parent) = parent else {
            // An application's class is an `Exception`, unless PHP says other.
            return !matches!(current, "Exception" | "Error")
                && class.eq_ignore_ascii_case("Exception");
        };
        current = parent;
    }
}

/// The exception as a value, for the context of an assertion.
pub fn thrown_value(thrown: &Thrown) -> Value {
    thrown
        .object
        .clone()
        .map_or_else(|| Value::string(thrown.class.as_str()), Value::Object)
}
