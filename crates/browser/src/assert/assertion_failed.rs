//! Upstream: zenstruck/assert src/Assert/AssertionFailed.php

use php2rs_compatibility_tools::value::compare::loose_equals;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value};
use symfony_var_exporter::VarExporter;

/// The longest text that a message shows whole.
const MAX_SHORT_LENGTH: usize = 100;

/// The failure of an assertion, the object of its [`Thrown`].
#[derive(Clone, Debug)]
pub struct AssertionFailed {
    message: String,
    context: PhpArray,
}

impl AssertionFailed {
    /// The class of the exception.
    pub const CLASS: &'static str = "Zenstruck\\Assert\\AssertionFailed";

    /// `new AssertionFailed($message, $context)`: `message` with the values
    /// of `context`, a list for `%s` and names for `{name}`.
    ///
    /// The PHPUnit handler of PHP adds a comparison of `compare_expected` and
    /// `compare_actual` to the message. Here the two values follow it.
    pub(super) fn thrown(message: &str, context: &PhpArray) -> Thrown {
        let context = denormalize(context);
        let mut message = create_message(message, &context);
        let get = |name: &str| context.get(&Key::from(name)).cloned().unwrap_or_default();
        let (expected, actual) = (get("compare_expected"), get("compare_actual"));
        if !loose_equals(&expected, &actual) {
            message = format!(
                "{message}\nExpected: {}\nActual: {}",
                export(&expected),
                export(&actual)
            );
        }
        let failure = Self {
            message: message.clone(),
            context,
        };

        let thrown = Thrown::new(Self::CLASS, message, 0);
        match Value::new_object(failure) {
            Value::Object(object) => thrown.with_object(object),
            _ => thrown,
        }
    }

    /// The failure that `thrown` is, if it is one.
    pub fn of(thrown: &Thrown) -> Option<&Self> {
        thrown.object.as_ref()?.downcast_ref()
    }

    /// `context()`: the values that the message can name.
    pub const fn context(&self) -> &PhpArray {
        &self.context
    }
}

impl PhpObject for AssertionFailed {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        vec!["getMessage".to_owned(), "context".to_owned()]
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        match name.to_ascii_lowercase().as_str() {
            "getmessage" => Some(Ok(Value::string(self.message.as_str()))),
            "context" => Some(Ok(Value::Array(self.context.clone()))),
            _ => None,
        }
    }

    fn instance_of(&self, class: &str) -> bool {
        ["RuntimeException", "Exception", "Throwable", "Stringable"]
            .iter()
            .any(|parent| parent.eq_ignore_ascii_case(class))
    }
}

fn export(value: &Value) -> String {
    VarExporter::export(value).unwrap_or_else(|_| normalize(value))
}

/// The names of the context without their braces.
fn denormalize(context: &PhpArray) -> PhpArray {
    let mut result = PhpArray::new();
    for (key, value) in context.iter() {
        let name = key.bytes();
        match name
            .strip_prefix(b"{")
            .and_then(|name| name.strip_suffix(b"}"))
        {
            Some(name) if !name.is_empty() => result.insert(Key::from_bytes(name), value.clone()),
            _ => result.insert(key.clone(), value.clone()),
        }
    }

    result
}

fn create_message(template: &str, context: &PhpArray) -> String {
    if context.is_empty() {
        return template.to_owned();
    }
    if context.is_list() {
        let mut parts = template.split("%s");
        let mut message = parts.next().unwrap_or_default().to_owned();
        let mut values = context.values();
        for part in parts {
            message.push_str(&values.next().map_or_default(normalize));
            message.push_str(part);
        }
        return message.replace("%%", "%");
    }
    let values: Vec<_> = context
        .iter()
        .map(|(key, value)| {
            (
                format!("{{{}}}", String::from_utf8_lossy(&key.bytes())),
                normalize(value),
            )
        })
        .collect();

    translate(template, &values)
}

/// `strtr($text, $pairs)`: the longest name wins, and what replaces a name is
/// not looked at again.
pub fn translate(text: &str, pairs: &[(String, String)]) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let found = pairs
            .iter()
            .filter(|(from, _)| !from.is_empty() && rest.starts_with(from.as_str()))
            .max_by_key(|(from, _)| from.len());
        if let Some((from, to)) = found {
            result.push_str(to);
            rest = &rest[from.len()..];
        } else {
            result.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }

    result
}

/// `normalizeContextValue()`: a short text for a value.
fn normalize(value: &Value) -> String {
    let text = match value {
        Value::Object(object) => return object.class().to_owned(),
        Value::Array(array) if array.is_empty() => return "(array:empty)".to_owned(),
        Value::Array(array) if array.is_list() => return "(array:list)".to_owned(),
        Value::Array(_) => return "(array:assoc)".to_owned(),
        Value::Bool(value) => return format!("({value})"),
        Value::Null | Value::Resource(_) => return format!("({})", value.debug_type()),
        value => value.to_php_string().unwrap_or_default(),
    };
    let text = collapse_whitespace(&text.to_string_lossy());
    let characters: Vec<_> = text.chars().collect();
    if characters.len() <= MAX_SHORT_LENGTH {
        return text;
    }
    let start: String = characters[..MAX_SHORT_LENGTH - 40 - 3].iter().collect();
    let end: String = characters[characters.len() - 40..].iter().collect();

    // shorten to max
    format!("{start}...{end}")
}

/// `preg_replace('/\s+/', ' ', $text)`.
fn collapse_whitespace(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut space = false;
    for character in text.chars() {
        let is_space = matches!(character, ' ' | '\t'..='\r');
        if !is_space {
            result.push(character);
        } else if !space {
            result.push(' ');
        }
        space = is_space;
    }

    result
}
