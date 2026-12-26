//! Upstream: behat/mink src/Selector/Xpath/Escaper.php src/Selector/Xpath/Manipulator.php src/Selector/CssSelector.php src/Selector/ExactNamedSelector.php src/Selector/NamedSelector.php src/Selector/PartialNamedSelector.php src/Selector/SelectorInterface.php src/Selector/SelectorsHandler.php

use php2rs_compatibility_tools::value::Thrown;
use symfony_css_selector::CssSelectorConverter;

use crate::Result;
use crate::assert::translate;
use crate::error::invalid_argument;

/// The characters that `trim()` removes.
const SPACES: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

/// The parts of the named expressions, with their names.
const REPLACEMENTS: &[(&str, &str)] = &[
    // simple replacements
    (
        "%lowercaseType%",
        "translate(./@type, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')",
    ),
    (
        "%lowercaseRole%",
        "translate(./@role, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')",
    ),
    (
        "%tagTextMatch%",
        "contains(normalize-space(string(.)), %locator%)",
    ),
    ("%labelTextMatch%", "./@id = //label[%tagTextMatch%]/@for"),
    ("%idMatch%", "./@id = %locator%"),
    ("%valueMatch%", "contains(./@value, %locator%)"),
    ("%idOrValueMatch%", "(%idMatch% or %valueMatch%)"),
    ("%idOrNameMatch%", "(%idMatch% or ./@name = %locator%)"),
    ("%placeholderMatch%", "./@placeholder = %locator%"),
    ("%titleMatch%", "contains(./@title, %locator%)"),
    ("%altMatch%", "contains(./@alt, %locator%)"),
    ("%relMatch%", "contains(./@rel, %locator%)"),
    ("%labelAttributeMatch%", "contains(./@label, %locator%)"),
    (
        "%inputTypeWithoutPlaceholderFilter%",
        "%lowercaseType% = 'radio' or %lowercaseType% = 'checkbox' or %lowercaseType% = 'file'",
    ),
    (
        "%fieldFilterWithPlaceholder%",
        "self::input[not(%inputTypeWithoutPlaceholderFilter%)] | self::textarea",
    ),
    (
        "%fieldMatchWithPlaceholder%",
        "(%idOrNameMatch% or %labelTextMatch% or %placeholderMatch%)",
    ),
    (
        "%fieldMatchWithoutPlaceholder%",
        "(%idOrNameMatch% or %labelTextMatch%)",
    ),
    (
        "%fieldFilterWithoutPlaceholder%",
        "self::input[%inputTypeWithoutPlaceholderFilter%] | self::select",
    ),
    (
        "%buttonTypeFilter%",
        "%lowercaseType% = 'submit' or %lowercaseType% = 'image' or %lowercaseType% = 'button' or %lowercaseType% = 'reset'",
    ),
    (
        "%notFieldTypeFilter%",
        "not(%buttonTypeFilter% or %lowercaseType% = 'hidden')",
    ),
    (
        "%buttonMatch%",
        "%idOrNameMatch% or %valueMatch% or %titleMatch%",
    ),
    (
        "%linkMatch%",
        "(%idMatch% or %tagTextMatch% or %titleMatch% or %relMatch%)",
    ),
    ("%imgAltMatch%", ".//img[%altMatch%]"),
];

/// The parts that are different for an exact match.
const EXACT_REPLACEMENTS: &[(&str, &str)] = &[
    ("%tagTextMatch%", "normalize-space(string(.)) = %locator%"),
    ("%valueMatch%", "./@value = %locator%"),
    ("%titleMatch%", "./@title = %locator%"),
    ("%altMatch%", "./@alt = %locator%"),
    ("%relMatch%", "./@rel = %locator%"),
    ("%labelAttributeMatch%", "./@label = %locator%"),
];

const SELECTORS: &[(&str, &str)] = &[
    (
        "fieldset",
        ".//fieldset\n[(%idMatch% or .//legend[%tagTextMatch%])]",
    ),
    (
        "field",
        ".//*\n[%fieldFilterWithPlaceholder%][%notFieldTypeFilter%][%fieldMatchWithPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//*[%fieldFilterWithPlaceholder%][%notFieldTypeFilter%]\n|\n.//*\n[%fieldFilterWithoutPlaceholder%][%notFieldTypeFilter%][%fieldMatchWithoutPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//*[%fieldFilterWithoutPlaceholder%][%notFieldTypeFilter%]",
    ),
    (
        "link",
        ".//a\n[./@href][(%linkMatch% or %imgAltMatch%)]\n|\n.//*\n[%lowercaseRole% = 'link'][(%idOrValueMatch% or %titleMatch% or %tagTextMatch%)]",
    ),
    (
        "button",
        ".//input\n[%buttonTypeFilter%][(%buttonMatch%)]\n|\n.//input\n[%lowercaseType% = 'image'][%altMatch%]\n|\n.//button\n[(%buttonMatch% or %tagTextMatch%)]\n|\n.//*\n[%lowercaseRole% = 'button'][(%buttonMatch% or %tagTextMatch%)]",
    ),
    (
        "link_or_button",
        ".//a\n[./@href][(%linkMatch% or %imgAltMatch%)]\n|\n.//input\n[%buttonTypeFilter%][(%idOrValueMatch% or %titleMatch%)]\n|\n.//input\n[%lowercaseType% = 'image'][%altMatch%]\n|\n.//button\n[(%idOrValueMatch% or %titleMatch% or %tagTextMatch%)]\n|\n.//*\n[(%lowercaseRole% = 'button' or %lowercaseRole% = 'link')][(%idOrValueMatch% or %titleMatch% or %tagTextMatch%)]",
    ),
    ("content", "./descendant-or-self::*\n[%tagTextMatch%]"),
    (
        "select",
        ".//select\n[%fieldMatchWithoutPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//select",
    ),
    (
        "checkbox",
        ".//input\n[%lowercaseType% = 'checkbox'][%fieldMatchWithoutPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//input[%lowercaseType% = 'checkbox']",
    ),
    (
        "radio",
        ".//input\n[%lowercaseType% = 'radio'][%fieldMatchWithoutPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//input[%lowercaseType% = 'radio']",
    ),
    (
        "file",
        ".//input\n[%lowercaseType% = 'file'][%fieldMatchWithoutPlaceholder%]\n|\n.//label[%tagTextMatch%]//.//input[%lowercaseType% = 'file']",
    ),
    ("optgroup", ".//optgroup\n[%labelAttributeMatch%]"),
    (
        "option",
        ".//option\n[(./@value = %locator% or %tagTextMatch%)]",
    ),
    (
        "table",
        ".//table\n[(%idMatch% or .//caption[%tagTextMatch%])]",
    ),
    ("id", ".//*[%idMatch%]"),
    ("id_or_name", ".//*[%idOrNameMatch%]"),
];

/// What an element is found by: a text, or the name of a kind of element
/// with a text of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Locator {
    /// A CSS selector or an `XPath` expression.
    Text(String),
    /// `array($name, $locator)`, such as `("button", "Save")`.
    Named(String, String),
}

impl From<&str> for Locator {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Locator {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<(&str, &str)> for Locator {
    fn from((name, locator): (&str, &str)) -> Self {
        Self::Named(name.to_owned(), locator.to_owned())
    }
}

impl Locator {
    /// `implode(' ', $locator)`.
    pub(super) fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Named(name, locator) => format!("{name} {locator}"),
        }
    }
}

/// `escapeLiteral($s)`: `text` as an `XPath` literal.
pub fn escape_literal(text: &str) -> String {
    if !text.contains('\'') {
        return format!("'{text}'");
    }
    if !text.contains('"') {
        return format!("\"{text}\"");
    }
    let parts: Vec<_> = text.split('\'').map(|part| format!("'{part}'")).collect();

    format!("concat({})", parts.join(",\"'\","))
}

/// `prepend($xpath, $prefix)`: `xpath` below the elements of `prefix`.
pub fn prepend(xpath: &str, prefix: &str) -> String {
    // If the xpath prefix contains a union we need to wrap it in parentheses.
    let prefix = if has_union(prefix) {
        format!("({prefix})")
    } else {
        prefix.to_owned()
    };

    // Split any unions into individual expressions.
    let expressions: Vec<_> = union_parts(xpath)
        .into_iter()
        .map(|expression| {
            let expression = expression.trim_matches(SPACES);
            // If the union is inside some braces, we need to preserve the opening braces and apply
            // the prefix only inside it.
            let rest = expression.trim_start_matches(|character: char| {
                matches!(character, '(' | '*' | ' ' | '\t'..='\r')
            });
            let parenthesis = &expression[..expression.len() - rest.len()];
            // add prefix before element selector
            let slash = if rest.starts_with('/') { "" } else { "/" };

            format!("{parenthesis}{prefix}{slash}{rest}")
        })
        .collect();

    expressions.join(" | ")
}

/// Whether `xpath` has a `|` that no `]` follows without a `[` before it.
fn has_union(xpath: &str) -> bool {
    xpath.match_indices('|').any(|(position, _)| {
        xpath[position..]
            .chars()
            .find(|c| matches!(c, '[' | ']'))
            .is_none_or(|c| c != ']')
    })
}

fn union_parts(xpath: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut brackets = 0_i32;
    let mut quote = None;
    let mut start = 0;
    for (position, character) in xpath.char_indices() {
        if let Some(open) = quote {
            // Move to the end of the string literal
            if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '[' => brackets += 1,
            ']' => brackets -= 1,
            '|' if brackets == 0 => {
                parts.push(&xpath[start..position]);
                start = position + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() || brackets != 0 {
        return vec![xpath]; // The XPath expression is invalid, don't split it
    }
    parts.push(&xpath[start..]);

    parts
}

/// `NamedSelector` and `PartialNamedSelector`: the expressions for the kinds
/// of elements, by their names.
#[derive(Clone, Debug)]
pub struct NamedSelector {
    replacements: Vec<(String, String)>,
    selectors: Vec<(String, String)>,
}

impl Default for NamedSelector {
    fn default() -> Self {
        Self::with(&[])
    }
}

impl NamedSelector {
    fn with(own: &[(&str, &str)]) -> Self {
        let mut selector = Self {
            replacements: REPLACEMENTS
                .iter()
                .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
                .collect(),
            selectors: Vec::new(),
        };
        for (from, to) in own {
            selector.register_replacement(from, to);
        }
        for (from, to) in selector.replacements.clone() {
            selector.register_replacement(&from, &to);
        }
        for (name, xpath) in SELECTORS {
            selector.register_named_xpath(name, xpath);
        }

        selector
    }

    /// `registerReplacement($from, $to)`: a part for the expressions that are
    /// registered later.
    pub fn register_replacement(&mut self, from: &str, to: &str) {
        let to = translate(to, &self.replacements);
        match self
            .replacements
            .iter_mut()
            .find(|(known, _)| known == from)
        {
            Some((_, known)) => *known = to,
            None => self.replacements.push((from.to_owned(), to)),
        }
    }

    /// `registerNamedXpath($name, $xpath)`.
    pub fn register_named_xpath(&mut self, name: &str, xpath: &str) {
        let xpath = translate(xpath, &self.replacements);
        match self.selectors.iter_mut().find(|(known, _)| known == name) {
            Some((_, known)) => *known = xpath,
            None => self.selectors.push((name.to_owned(), xpath)),
        }
    }

    /// `translateToXPath($locator)`.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a name that is not registered.
    pub fn translate_to_xpath(&self, locator: &Locator) -> Result<String> {
        let (name, locator) = match locator {
            Locator::Text(name) => (name, None),
            Locator::Named(name, locator) => (name, Some(locator)),
        };
        let xpath = self
            .selectors
            .iter()
            .find_map(|(known, xpath)| (known == name).then_some(xpath));
        let Some(xpath) = xpath else {
            let names: Vec<_> = self
                .selectors
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            return Err(invalid_argument(format!(
                "Unknown named selector provided: \"{name}\". Expected one of ({})",
                names.join(", ")
            )));
        };

        Ok(locator.map_or_else(
            || xpath.clone(),
            |locator| xpath.replace("%locator%", &escape_locator(locator)),
        ))
    }
}

fn escape_locator(locator: &str) -> String {
    // If the locator looks like an escaped one, don't escape it again for BC reasons.
    let is_quoted = |quote: char| {
        locator
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            .is_some_and(|text| !text.contains(quote))
    };
    let is_escaped = is_quoted('\'')
        || (locator.contains('\'') && is_quoted('"'))
        || (locator.len() > 8 && locator.starts_with("concat(") && locator.ends_with(')'));

    if is_escaped {
        locator.to_owned()
    } else {
        escape_literal(locator)
    }
}

/// `ExactNamedSelector`: a [`NamedSelector`] for equal texts.
#[derive(Debug)]
pub struct ExactNamedSelector;

impl ExactNamedSelector {
    /// `new ExactNamedSelector()`.
    #[expect(
        clippy::new_ret_no_self,
        reason = "the class differs only in its constructor"
    )]
    #[must_use]
    pub fn new() -> NamedSelector {
        NamedSelector::with(EXACT_REPLACEMENTS)
    }
}

/// The kinds of selectors that `SelectorsHandler` has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selector {
    /// A CSS selector.
    Css,
    /// An `XPath` expression.
    Xpath,
    /// The name of a kind of element: first [`Self::NamedExact`], then
    /// [`Self::NamedPartial`].
    Named,
    /// The name of a kind of element, with an equal text.
    NamedExact,
    /// The name of a kind of element that contains a text.
    NamedPartial,
}

impl Selector {
    /// The name of the selector in Mink.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Css => "css",
            Self::Xpath => "xpath",
            Self::Named => "named",
            Self::NamedExact => "named_exact",
            Self::NamedPartial => "named_partial",
        }
    }

    /// `selectorToXpath($selector, $locator)`.
    ///
    /// # Errors
    ///
    /// The exception for a locator that is not valid.
    pub fn to_xpath(self, locator: &Locator) -> Result<String> {
        match (self, locator) {
            (Self::NamedExact, locator) => ExactNamedSelector::new().translate_to_xpath(locator),
            (Self::Named | Self::NamedPartial, locator) => {
                NamedSelector::default().translate_to_xpath(locator)
            }
            (Self::Xpath, Locator::Text(xpath)) => Ok(xpath.clone()),
            (Self::Css, Locator::Text(css)) => CssSelectorConverter::new(true)
                .to_xpath(css.as_bytes())
                .map(|xpath| String::from_utf8_lossy(&xpath).into_owned())
                .map_err(|error| {
                    let message = String::from_utf8_lossy(error.message()).into_owned();
                    Thrown::new(error.kind().class(), message, 0)
                }),
            (Self::Xpath, Locator::Named(..)) => Err(invalid_argument(
                "The xpath selector expects to get a string as locator",
            )),
            (Self::Css, Locator::Named(..)) => Err(invalid_argument(
                "The CssSelector expects to get a string as locator",
            )),
        }
    }
}
