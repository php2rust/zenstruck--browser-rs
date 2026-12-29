//! The classes of browsers, by their PHP names: an environment variable
//! names the class that a test uses.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_methods,
    reason = "a failed test must not stop the others"
)]

use std::sync::{PoisonError, RwLock};

/// The class `Zenstruck\Browser`.
pub const BROWSER: &str = "Zenstruck\\Browser";
/// The class of [`KernelBrowser`](crate::KernelBrowser).
pub const KERNEL_BROWSER: &str = "Zenstruck\\Browser\\KernelBrowser";
/// The class of [`HtmlBrowser`](crate::HtmlBrowser).
pub const HTML_BROWSER: &str = "Zenstruck\\Browser\\HtmlBrowser";
/// The class of [`ApiBrowser`](crate::ApiBrowser).
pub const API_BROWSER: &str = "Zenstruck\\Browser\\ApiBrowser";

/// The class of [`PlaywrightBrowser`](crate::PlaywrightBrowser).
#[cfg(feature = "playwright")]
pub const PLAYWRIGHT_BROWSER: &str = "Zenstruck\\Browser\\PlaywrightBrowser";

/// Whether a class can have objects.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClassKind {
    /// `class`.
    Concrete,
    /// `abstract class`.
    Abstract,
}

#[derive(Clone, Debug)]
struct Class {
    name: String,
    parent: String,
    kind: ClassKind,
}

static CLASSES: RwLock<Vec<Class>> = RwLock::new(Vec::new());

const OWN: &[(&str, &str, ClassKind)] = &[
    (BROWSER, "", ClassKind::Abstract),
    (KERNEL_BROWSER, BROWSER, ClassKind::Abstract),
    (HTML_BROWSER, KERNEL_BROWSER, ClassKind::Concrete),
    (API_BROWSER, BROWSER, ClassKind::Concrete),
    #[cfg(feature = "playwright")]
    (PLAYWRIGHT_BROWSER, BROWSER, ClassKind::Concrete),
];

/// Declares the class of an application's browser, so that the variables
/// `KERNEL_BROWSER_CLASS` and `API_BROWSER_CLASS` can name it.
///
/// PHP finds the class with its autoloader. A second declaration of a class
/// changes nothing.
pub fn declare_class(name: &str, parent: &str, kind: ClassKind) {
    if find(name).is_none() {
        CLASSES
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Class {
                name: normalize(name).to_owned(),
                parent: normalize(parent).to_owned(),
                kind,
            });
    }
}

fn normalize(name: &str) -> &str {
    name.trim_start_matches('\\')
}

fn find(name: &str) -> Option<Class> {
    let name = normalize(name);
    if let Some((name, parent, kind)) = OWN
        .iter()
        .find(|(known, ..)| known.eq_ignore_ascii_case(name))
    {
        return Some(Class {
            name: (*name).to_owned(),
            parent: (*parent).to_owned(),
            kind: *kind,
        });
    }

    CLASSES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|class| class.name.eq_ignore_ascii_case(name))
        .cloned()
}

/// `is_a($class, $parent, true)`.
pub fn is_a(class: &str, parent: &str) -> bool {
    let parent = normalize(parent);
    let mut current = find(class);
    while let Some(class) = current {
        if class.name.eq_ignore_ascii_case(parent) {
            return true;
        }
        current = find(&class.parent);
    }

    false
}

/// The declared name of `class`, if it is a concrete class below `parent`.
pub fn concrete(class: &str, parent: &str) -> Option<String> {
    find(class)
        .filter(|class| class.kind == ClassKind::Concrete && is_a(&class.name, parent))
        .map(|class| class.name)
}
