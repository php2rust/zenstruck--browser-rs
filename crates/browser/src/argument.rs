//! The parameters of the callbacks of [`Browser::using`].
//!
//! PHP reads the types of the parameters of a callable. Here the types of
//! the parameters of a closure implement [`Argument`], and a type that a
//! browser cannot give is an error of the compiler.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the profile shares its collectors, and a failed test must not stop the others"
)]

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, PoisonError};
use std::{any, fmt};

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_dom_crawler::Crawler;
use symfony_framework_bundle::kernel_browser::BrowserContainer;
use symfony_framework_bundle::test::web_test_case::SharedClient;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::profiler::{Collector, ProfiledCollector};

use crate::api_browser::json;
use crate::assert::fail;
use crate::browser::{container, http_session, profile};
use crate::class::KERNEL_BROWSER;
use crate::error::browser_kit;
use crate::kernel_browser::deprecated_method;
use crate::{Browser, Component, CookieJar, Json, Result};

/// What a browser `B` gives to a parameter of a callback.
///
/// The browser itself, the [`Crawler`] of the response, the [`CookieJar`], the client,
/// the container, the session, the [`Json`] document, a new component
/// ([`New`]) or a data collector ([`Collected`]).
pub trait Argument<B>: Sized {
    /// The argument.
    ///
    /// # Errors
    ///
    /// The browser cannot give it.
    fn resolve(browser: &B) -> Result<Self>;
}

impl<B: Browser> Argument<Self> for B {
    fn resolve(browser: &B) -> Result<Self> {
        Ok(browser.clone())
    }
}

impl<B: Browser> Argument<B> for Crawler {
    fn resolve(browser: &B) -> Result<Self> {
        browser
            .client()
            .with(|client| client.get_crawler().cloned())
            .map_err(browser_kit)
    }
}

impl<B: Browser> Argument<B> for CookieJar {
    fn resolve(browser: &B) -> Result<Self> {
        Ok(Self::new(browser.client().clone()))
    }
}

impl<B: Browser> Argument<B> for SharedClient {
    fn resolve(browser: &B) -> Result<Self> {
        Ok(browser.client().clone())
    }
}

impl<B: Browser> Argument<B> for BrowserContainer {
    fn resolve(browser: &B) -> Result<Self> {
        container(browser.core())
    }
}

impl<B: Browser> Argument<B> for Arc<dyn SessionInterface> {
    fn resolve(browser: &B) -> Result<Self> {
        http_session(browser.core())
    }
}

impl<B: Browser> Argument<B> for Json {
    fn resolve(browser: &B) -> Result<Self> {
        if browser.is_instance(KERNEL_BROWSER) {
            deprecated_method("json");
        }
        json(browser)
    }
}

/// A new [`Component`] of the browser.
#[derive(Debug)]
pub struct New<C>(pub C);

impl<C> Deref for New<C> {
    type Target = C;

    fn deref(&self) -> &C {
        &self.0
    }
}

impl<C> DerefMut for New<C> {
    fn deref_mut(&mut self) -> &mut C {
        &mut self.0
    }
}

impl<C: Component> Argument<C::Browser> for New<C> {
    fn resolve(browser: &C::Browser) -> Result<Self> {
        C::create(browser.clone()).map(Self)
    }
}

/// The data collector of the type `T`, of the profile of the last request.
pub struct Collected<T> {
    collector: Collector,
    kind: PhantomData<fn() -> T>,
}

impl<T> fmt::Debug for Collected<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Collected").finish_non_exhaustive()
    }
}

impl<T: ProfiledCollector> Collected<T> {
    /// What `callback` gives for the data collector.
    ///
    /// # Errors
    ///
    /// The failure, when the profile does not have the data collector.
    pub fn with<R>(&self, callback: impl FnOnce(&T) -> R) -> Result<R> {
        let collector = self
            .collector
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        collector
            .as_ref()
            .as_any()
            .downcast_ref::<T>()
            .map(callback)
            .ok_or_else(unavailable::<T>)
    }
}

fn unavailable<T>() -> Thrown {
    fail(
        "DataCollector %s is not available for this request.",
        &PhpArray::list([Value::string(any::type_name::<T>())]),
    )
}

impl<B: Browser, T: ProfiledCollector> Argument<B> for Collected<T> {
    fn resolve(browser: &B) -> Result<Self> {
        let is_kind = |collector: &Collector| {
            collector
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .as_any()
                .is::<T>()
        };

        profile(browser.core())?
            .get_collectors()
            .into_iter()
            .map(|(_, collector)| collector)
            .find(is_kind)
            .map(|collector| Self {
                collector,
                kind: PhantomData,
            })
            .ok_or_else(unavailable::<T>)
    }
}

/// What a callback of [`Browser::using`] gives: nothing, or a failure.
pub trait Outcome {
    /// The result.
    ///
    /// # Errors
    ///
    /// The failure.
    fn into_result(self) -> Result<()>;
}

impl Outcome for () {
    fn into_result(self) -> Result<()> {
        Ok(())
    }
}

impl<T> Outcome for Result<T> {
    fn into_result(self) -> Result<()> {
        self.map(drop)
    }
}

/// A callback of [`Browser::using`]: a closure with up to six parameters.
pub trait Callback<B, Arguments> {
    /// Calls the callback with the arguments that `browser` gives.
    ///
    /// # Errors
    ///
    /// The browser cannot give an argument, or the failure of the callback.
    fn call(self, browser: &B) -> Result<()>;
}

macro_rules! callback {
    ($($argument:ident),*) => {
        impl<B, F, O, $($argument),*> Callback<B, ($($argument,)*)> for F
        where
            F: FnOnce($($argument),*) -> O,
            O: Outcome,
            $($argument: Argument<B>,)*
        {
            fn call(self, _browser: &B) -> Result<()> {
                self($($argument::resolve(_browser)?),*).into_result()
            }
        }
    };
}

callback!();
callback!(A1);
callback!(A1, A2);
callback!(A1, A2, A3);
callback!(A1, A2, A3, A4);
callback!(A1, A2, A3, A4, A5);
callback!(A1, A2, A3, A4, A5, A6);
