//! The tests of the port.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test code: a panic is a test failure"
)]

mod api_browser_test;
mod browser_tests;
mod configure_browser_test;
mod fixture;
mod http_options_test;
mod json_engine_test;
mod json_path_test;
mod json_test;
mod json_vectors_test;
mod kernel_browser_tests;
mod kernel_test;
mod navigation_tests;
mod normalization_test;
mod pages_test;
mod playwright_browser_test;
mod playwright_waiting_tests;
mod support;
mod turbo_playwright_browser_test;
