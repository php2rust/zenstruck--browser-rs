# Differences from PHP

This is the complete list of the known differences between `php2rs-zenstruck-browser` and
`zenstruck/browser` 1.16.0, with the parts that it uses of `behat/mink`, `zenstruck/assert`,
`mtdowling/jmespath.php` and `justinrainbow/json-schema`. Each one has its reason, and the
test that fixes the behaviour of the port where there is one.

Review: the ported code and tests compared with the PHP source on 2026-12-26, and random JSON
cases and random steps on pages compared with PHP 8.4.27. Approved by the owner on 2026-12-26.

| No. | In PHP | In this port | Reason | Test |
|---|---|---|---|---|
| 1 | `PantherBrowser` and `PlaywrightBrowser` control a real browser. | `PlaywrightBrowser` is ported, with the feature `playwright`. It uses the crate `playwright-rs`, and the kernel handles the requests on the thread of the test, without a server. `PlaywrightOptions` has the options of `PlaywrightBundle`. The methods of the cookie jar that use its own state (for example `allValues()`) work on a copy of the cookies, and PHP throws. `PantherBrowser` is not ported ([issue 5](https://github.com/php2rust/zenstruck--browser-rs/issues/5)). | The PHP client of Playwright is a client of the same Node.js program. `PantherBrowser` is deprecated since 1.11. | `playwright_browser_test.rs`, `turbo_playwright_browser_test.rs`, `playwright_waiting_tests.rs` |
| 2 | A method throws an exception, and PHPUnit counts a failed assertion. | A method gives a `Result`. A failed assertion is an error of the class `Zenstruck\Assert\AssertionFailed` with the message of PHP. | Rust has no exceptions, and there is no PHPUnit. | `pages_test.rs`, `json_vectors_test.rs` |
| 3 | PHPUnit adds a comparison of the expected and the actual value to the message of a failure. | The message has the text `Expected: ...` and `Actual: ...` where PHPUnit has its comparison. | The comparison is code of PHPUnit. | `json_vectors_test.rs` |
| 4 | An assertion takes its own message as the last argument. | `Expectation::message()` sets it before the assertion. | Rust has no optional arguments. | `json_test.rs` |
| 5 | The other optional arguments have default values. | There is a second method where the argument is not usual, for example `attach_file()` and `attach_files()`. `browser()` always takes the options and the server variables. | Same reason. | `browser_tests.rs` |
| 6 | The message of a `TypeError` ends with the place of the call (`called in ... on line ...`). | It does not have the place. | There is no PHP file. | `json_vectors_test.rs`, `pages_test.rs` |
| 7 | The message of the JMESPath error `type mismatch in sequence` has the two types in the order in which `usort()` compared them. | The order can be different. | The order of the comparisons is a detail of PHP's sort. | `json_vectors_test.rs` |
| 8 | `HttpOptions` takes an array of options, and an application can extend the class. | Each option has a method. An application's type gives its options with `impl From<YourOptions> for HttpOptions`. | The compiler checks the names and the types of the options. | `http_options_test.rs`, `configure_browser_test.rs` |
| 9 | `use()` reads the types of the parameters of a callback, and a wrong type is a `TypeError`. | The method is `using()`, because `use` is a word of Rust. A wrong type is an error of the compiler. A callback has at most 6 parameters. | Rust reads the types when it compiles. | `browser_tests.rs` |
| 10 | An application extends the browser classes, and `KERNEL_BROWSER_CLASS` and `API_BROWSER_CLASS` name the classes. | An application's browser is a type around `Core`. `declare_class()` gives its PHP name and its parent, so that the variables can name it. | Rust has no class inheritance and no autoloader. | `configure_browser_test.rs`, `api_browser_test.rs` |
| 11 | `HtmlBrowser` has no methods of an HTTP client or JSON assertions of its own: they are the deprecated methods of `KernelBrowser`. | They are in the trait `KernelBrowserMethods`, and give the same deprecations. | Rust has no class inheritance. | `kernel_browser_tests.rs` |
| 12 | `expectException()` and the assertions on an exception know the parents of each PHP class. | The parents of an exception of the application come from its `program`. A class that is not declared there is an `Exception`. | A Rust program has no PHP classes. | `browser_tests.rs` |
| 13 | PHPUnit starts `BrowserExtension`, and the extension prints the list of the saved files. | The test harness calls its methods, and `execute_after_last_test()` gives the list as text. | There is no PHPUnit. | `normalization_test.rs` |
| 14 | The extension has the browsers of the process, and calls `saveCurrentState()` of an application's class. | It has the browsers of the thread, and calls the method of this port. | Tests of a Rust program run in more than one thread, and there is no class inheritance. | `normalization_test.rs` |
| 15 | `actingAs()` takes also an object of `zenstruck/foundry` (`Factory`, `Proxy`). | It takes a user of the security component. | The port of foundry does not need to be a dependency: make the object first. | None |
| 16 | The message for a data collector that is not available has the PHP class. | It has the name of the Rust type. | The parameter is a Rust type. | None |
| 17 | The string form of Mink's `ExpectationException` has the text of the page. | It has only the message. | The browser shows only the message. | None |
| 18 | Mink gives a deprecation for a locator that is already escaped, and an application can register selectors. | There is no such deprecation, and the selectors are `css`, `xpath` and the named ones. | The browser does not use these parts. | None |
| 19 | The driver keeps the values of a form with the line number, the path and the text of the form. | It uses the path and the text. The path is different for each form of a page, so the behaviour is the same. | The HTML parser of the port keeps no line numbers. | `pages_test.rs` |
| 20 | A JSON schema can name a schema at an HTTP address. | The error is `JSON schema not found at ...`. Files and the schemas that the validator has are read. | A test must not need a network, and the port has no HTTP client. | None |
| 21 | JSON schemas whose `$ref` name each other without an end stop PHP with an error of its memory. | The port stops after 100 references with an error. | A Rust program must not end in a full stack. | None |
| 22 | `Json` throws when the package for JMESPath, JSONPath or JSON schemas is not installed. | The three are always there. `JsonPathMissingDependencyTest` is not ported. | They are parts or dependencies of the port. | `json_test.rs`, `json_path_test.rs` |
| 23 | `HasBrowser` throws when the class is not a `KernelTestCase`. | The trait `HasBrowser` is there only for the two test cases. | The compiler checks it. `InvalidTestCaseTest` is not ported. | None |
