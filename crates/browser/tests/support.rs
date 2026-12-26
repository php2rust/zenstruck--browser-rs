//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the handler of the var dumper is an Arc"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Handle, Thrown, Value};
use php2rs_zenstruck_browser::Result;
use php2rs_zenstruck_browser::assert::AssertionFailed;
use symfony_var_dumper::var_dumper::set_handler;

/// `result` is the exception of `class`, with `message` in its message.
#[track_caller]
pub fn assert_throws<T>(result: Result<T>, class: &str, message: &str) -> Thrown {
    let Err(error) = result else {
        panic!("no {class}");
    };
    assert_eq!(error.class, class, "{error:?}");
    let text = error.message.to_string_lossy();
    assert!(
        text.contains(message),
        "\"{text}\" does not contain \"{message}\""
    );

    error
}

/// `result` is the failure of an assertion, with `message` in its message.
#[track_caller]
pub fn assert_fails<T>(result: Result<T>, message: &str) {
    assert_throws(result, AssertionFailed::CLASS, message);
}

/// `catchVarDumperOutput($callback)`: the values that `callback` dumps.
pub fn catch_var_dumper_output(callback: impl FnOnce() -> Result<()>) -> Result<Vec<Value>> {
    let output = Handle::new(Vec::new());
    let sink = output.clone();
    let previous = set_handler(Some(Arc::new(move |value: &Value, _: Option<&str>| {
        sink.with_mut(|values| values.push(value.clone()));

        Ok(Value::Null)
    })));
    let result = callback();
    set_handler(previous);

    result.map(|()| output.replace(Vec::new()))
}
