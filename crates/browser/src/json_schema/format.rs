//! Upstream: justinrainbow/json-schema src/JsonSchema/Constraints/FormatConstraint.php src/JsonSchema/Rfc3339.php

use std::ops;

use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::date_create::create_from_format;
use php2rs_compatibility_tools::value::filter::{
    FILTER_FLAG_IPV4, FILTER_FLAG_IPV6, FILTER_NULL_ON_FAILURE, FILTER_VALIDATE_EMAIL,
    FILTER_VALIDATE_IP, FILTER_VALIDATE_URL, filter_var,
};

use super::node::Node;
use super::pointer::JsonPointer;
use super::{Errors, error};

const COLORS: &[&str] = &[
    "aqua", "black", "blue", "fuchsia", "gray", "green", "lime", "maroon", "navy", "olive",
    "orange", "purple", "red", "silver", "teal", "white", "yellow",
];

fn matches(pattern: &str, subject: &str) -> bool {
    Pcre::new(pattern.as_bytes())
        .is_ok_and(|pattern| pattern.is_match(subject.as_bytes()).unwrap_or(false))
}

fn filter(value: &str, filter: i64, flags: i64) -> bool {
    filter_var(
        &Value::string(value),
        filter,
        &Value::Int(FILTER_NULL_ON_FAILURE | flags),
    )
    .is_ok_and(|value| !value.is_null())
}

pub fn check(element: &Node, schema: &Node, path: &JsonPointer) -> Errors {
    let Some(format) = schema.set("format") else {
        return Errors::new();
    };
    let text = element.text();
    let is_text = matches!(element, Node::Text(_));

    let message = match format.text().as_str() {
        "date" if !(is_text && is_date(&text)) => {
            format!(
                "Invalid date {}, expected format YYYY-MM-DD",
                element.json()
            )
        }
        "time" if !(is_text && matches("/^([01]\\d|2[0-3]):[0-5]\\d:[0-5]\\d$/D", &text)) => {
            format!("Invalid time {}, expected format hh:mm:ss", element.json())
        }
        "date-time" if !is_rfc3339(&text) => format!(
            "Invalid date-time {}, expected format YYYY-MM-DDThh:mm:ssZ or \
             YYYY-MM-DDThh:mm:ss+hh:mm",
            element.json()
        ),
        "utc-millisec" if !(is_text && is_timestamp(&text)) => {
            format!(
                "Invalid time {}, expected integer of milliseconds since Epoch",
                element.json()
            )
        }
        "regex" if Pcre::new(format!("/{text}/u").as_bytes()).is_err() => {
            format!("Invalid regex format {text}")
        }
        "color" if !is_color(&text) => "Invalid color".to_owned(),
        "style" if !is_style(&text) => "Invalid style".to_owned(),
        "phone" if !matches("/^\\+?(\\(\\d{3}\\)|\\d{3}) \\d{3} \\d{4}$/", &text) => {
            "Invalid phone number".to_owned()
        }
        "uri" if !filter(&text, FILTER_VALIDATE_URL, 0) => "Invalid URL format".to_owned(),
        "uriref" | "uri-reference" if !is_uri_reference(&text) => "Invalid URL format".to_owned(),
        "email" if !is_email(&text) => "Invalid email".to_owned(),
        "ip-address" | "ipv4" if !filter(&text, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4) => {
            "Invalid IP address".to_owned()
        }
        "ipv6" if !filter(&text, FILTER_VALIDATE_IP, FILTER_FLAG_IPV6) => {
            "Invalid IP address".to_owned()
        }
        "host-name" | "hostname" if !is_hostname(&text) => "Invalid hostname".to_owned(),
        _ => return Errors::new(),
    };

    vec![error(path, message, "format", Some(format))]
}

/// `createFromFormat('Y-m-d', $text)`, which must give the same text again.
fn is_date(text: &str) -> bool {
    if !matches("/^\\d{4}-\\d{2}-\\d{2}$/D", text) {
        return false;
    }
    let part = |range: ops::Range<usize>| -> u32 {
        text.get(range)
            .and_then(|part| part.parse().ok())
            .unwrap_or_default()
    };
    let (year, month, day) = (part(0..4), part(5..7), part(8..10));
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => 0,
    };

    (1..=days).contains(&day)
}

/// `createFromFormat('U', $text)`, which must give the same text again.
fn is_timestamp(text: &str) -> bool {
    text.parse::<i64>()
        .is_ok_and(|time| time.to_string() == text)
}

/// `Rfc3339::createFromString($string)`.
fn is_rfc3339(text: &str) -> bool {
    let text = text.to_ascii_uppercase();
    let pattern = b"/^(\\d{4}-\\d{2}-\\d{2}[T ]{1}\\d{2}:\\d{2}:\\d{2})(\\.\\d+)?(Z|([+-]\\d{2}):?(\\d{2}))$/";
    let Ok(pattern) = Pcre::new(pattern) else {
        return false;
    };
    let Ok(Some(captures)) = pattern.captures_from(text.as_bytes(), 0) else {
        return false;
    };
    let group = |index: usize| {
        let range = captures.get(index).copied().flatten();
        range
            .and_then(|(start, end)| text.get(start..end))
            .unwrap_or_default()
    };
    let fraction = Some(group(2)).filter(|text| !text.is_empty());
    let zone = if group(3) == "Z" {
        "+00:00".to_owned()
    } else {
        format!("{}:{}", group(4), group(5))
    };
    let date = group(1);
    let format: &[u8] = if date.contains('T') {
        b"Y-m-d\\TH:i:s.uP"
    } else {
        b"Y-m-d H:i:s.uP"
    };
    let date = format!("{date}{}{zone}", fraction.unwrap_or(".000000"));

    create_from_format(format, date.as_bytes(), None).is_ok_and(|date| date.is_some())
}

fn is_color(text: &str) -> bool {
    COLORS.contains(&text.to_ascii_lowercase().as_str())
        || matches("/^#([a-f0-9]{3}|[a-f0-9]{6})$/i", text)
}

fn is_style(text: &str) -> bool {
    text.trim_end_matches(';')
        .split(';')
        .all(|entry| matches("/^\\s*[-a-z]+\\s*:\\s*.+$/i", entry))
}

fn is_hostname(text: &str) -> bool {
    matches(
        "/^(([a-zA-Z0-9]|[a-zA-Z0-9][a-zA-Z0-9\\-]*[a-zA-Z0-9])\\.)*([A-Za-z0-9]|[A-Za-z0-9][A-Za-z0-9\\-]*[A-Za-z0-9])$/i",
        text,
    )
}

/// `FILTER_VALIDATE_EMAIL` with `FILTER_FLAG_EMAIL_UNICODE`: the local part
/// can also have the letters and the numbers of Unicode, but not after a
/// backslash. The rules come from the answers of PHP 8.4.27.
fn is_email(text: &str) -> bool {
    // PHP ignores the case: these are an "s" and a "k".
    let folded = text.replace('\u{17f}', "s").replace('\u{212a}', "k");
    let (local, domain) = folded.rsplit_once('@').unwrap_or((&folded, ""));
    let Ok(letter) = Pcre::new(b"/^[\\p{L}\\p{N}]$/Du") else {
        return false;
    };
    let mut ascii = String::new();
    let mut is_escaped = false;
    for character in local.chars() {
        let is_letter = !character.is_ascii()
            && !is_escaped
            && letter
                .is_match(character.to_string().as_bytes())
                .unwrap_or(false);
        ascii.push(if is_letter { 'a' } else { character });
        is_escaped = character == '\\' && !is_escaped;
    }

    // PHP counts the characters of the local part, but the bytes of the text.
    text.len() <= 254 && filter(&format!("{ascii}@{domain}"), FILTER_VALIDATE_EMAIL, 0)
}

/// `FILTER_VALIDATE_URL` does not conform to RFC 3986, and cannot handle
/// relative URLs, so they get the missing parts.
fn is_uri_reference(text: &str) -> bool {
    let is_url = |url: &str| filter(url, FILTER_VALIDATE_URL, 0);
    if is_url(text) {
        return true;
    }
    if text.starts_with("//") {
        // network-path reference
        is_url(&format!("scheme:{text}"))
    } else if text.starts_with('/') {
        // absolute-path reference
        is_url(&format!("scheme://host{text}"))
    } else {
        // relative-path reference
        let first = text.split('/').next().unwrap_or_default();
        !text.is_empty() && !first.contains(':') && is_url(&format!("scheme://host/{text}"))
    }
}
