//! Upstream: zenstruck/browser src/Browser/Component.php

use crate::{Htmlable, Result};

/// A part of a page, with its own actions and assertions, over a browser.
///
/// A callback of [`Browser::using`](crate::Browser::using) gets a new one
/// for a parameter of the type [`New`](crate::New).
pub trait Component: Sized {
    /// The browser of the component.
    type Browser: Htmlable;

    /// The component of `browser`, before [`Self::pre_actions`].
    fn new(browser: Self::Browser) -> Self;

    /// The browser.
    fn browser(&self) -> &Self::Browser;

    /// Makes actions before the first use, such as to go to a page.
    ///
    /// # Errors
    ///
    /// The failure of an action.
    fn pre_actions(&mut self) -> Result<()> {
        Ok(())
    }

    /// Makes assertions before the first use, such as that the page is the
    /// correct one.
    ///
    /// # Errors
    ///
    /// The failure of an assertion.
    fn pre_assertions(&mut self) -> Result<()> {
        Ok(())
    }

    /// `new Component($browser)`.
    ///
    /// # Errors
    ///
    /// The failure of [`Self::pre_actions`] or [`Self::pre_assertions`].
    fn create(browser: Self::Browser) -> Result<Self> {
        let mut component = Self::new(browser);
        component.pre_actions()?;
        component.pre_assertions()?;

        Ok(component)
    }
}
