//! Upstream: zenstruck/browser tests/NormalizationTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the test reads what the browser saved"
)]

use std::cell::RefCell;
use std::rc::Rc;

use php2rs_zenstruck_browser::Result;
use php2rs_zenstruck_browser::test::{BrowserExtension, RegisteredBrowser};
use rstest::rstest;
use symfony_framework_bundle::test::web_test_case::SharedClient;

struct Browser {
    saved: Rc<RefCell<Vec<String>>>,
}

impl RegisteredBrowser for Browser {
    fn client(&self) -> Option<&SharedClient> {
        None
    }

    fn save_current_state(&self, filename: &str) -> Result<()> {
        self.saved.borrow_mut().push(filename.to_owned());

        Ok(())
    }

    fn saved_artifacts(&self) -> Vec<(String, Vec<String>)> {
        Vec::new()
    }
}

const NAMES: &str = "Zenstruck\\Browser\\Tests\\NormalizationTest::namesProvider";
const NAMES_OUTPUT: &str = "error_Zenstruck-Browser-Tests-NormalizationTest__namesProvider";
const EDGE: &str = "Zenstruck\\Browser\\Tests\\NormalizationTest::edgeCaseTestNames";
const EDGE_OUTPUT: &str = "error_Zenstruck-Browser-Tests-NormalizationTest__edgeCaseTestNames";

#[rstest]
#[case::test_name_without_datasets(NAMES, "", NAMES_OUTPUT, "__0")]
#[case::phpunit_10_alpha(
    NAMES,
    r#" with data set "test set""#,
    NAMES_OUTPUT,
    "__data-set-test-set__0"
)]
#[case::phpunit_10_numeric(NAMES, " with data set #0", NAMES_OUTPUT, "__data-set-0__0")]
#[case::legacy_alpha(
    NAMES,
    r#" with data set "test set" (test set)"#,
    NAMES_OUTPUT,
    "__data-set-test-set__0"
)]
#[case::legacy_numeric(NAMES, " with data set #0 (test set)", NAMES_OUTPUT, "__data-set-0__0")]
#[case::self_within_moustache(
    EDGE,
    r#" with data set "te{{self}}st" (test set)"#,
    EDGE_OUTPUT,
    "__data-set-te-self-st__0"
)]
#[case::double_quoted_with_space(
    EDGE,
    r#" with data set "_self.env.setCache("uri://host.net:2121") _self.env.loadTemplate("other-host")" (test set)"#,
    EDGE_OUTPUT,
    "__data-set-_self-env-setCache-uri-host-net-2121-_self-env-loadTemplate-other-host-__0"
)]
#[case::double_quotes_in_moustache(
    EDGE,
    r#" with data set "te{{_self.env.registerUndefinedFilterCallback("exec")}}{{_self.env.getFilter("id")}}st""#,
    EDGE_OUTPUT,
    "__data-set-te-_self-env-registerUndefinedFilterCallback-exec-_self-env-getFilter-id-st__0"
)]
#[case::escaped_simple_quote(
    EDGE,
    r#" with data set "te{{'/etc/passwd'|file_excerpt(1,30)}}st""#,
    EDGE_OUTPUT,
    "__data-set-te-etc-passwd-file_excerpt-1-30-st__0"
)]
#[case::single_quote_for_array_index_access(
    EDGE,
    r#" with data set "te{{['id']|filter('system')}}st""#,
    EDGE_OUTPUT,
    "__data-set-te-id-filter-system-st__0"
)]
#[case::numeric_array_access(
    EDGE,
    r#" with data set "te{{[0]|reduce('system','id')}}st""#,
    EDGE_OUTPUT,
    "__data-set-te-0-reduce-system-id-st__0"
)]
fn can_normalize_test_names(
    #[case] method: &str,
    #[case] data_set: &str,
    #[case] prefix: &str,
    #[case] suffix: &str,
) {
    let test_name = format!("{method}{data_set}");
    let saved = Rc::new(RefCell::new(Vec::new()));

    let extension = BrowserExtension::new();
    extension.execute_before_first_test();
    extension.execute_before_test(&test_name);
    BrowserExtension::register_browser(Browser {
        saved: Rc::clone(&saved),
    });
    extension.execute_after_test_error(&test_name, "");

    assert_eq!(*saved.borrow(), [format!("{prefix}{suffix}")]);
}
