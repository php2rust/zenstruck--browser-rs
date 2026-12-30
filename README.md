<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# zenstruck--browser-rs

## Purpose

The main purpose of php2rust is to support the migration of applications
built on PHP's Symfony framework to Rust. The long-term goal is to replace
all non-Rust code in those applications while preserving application behavior.

Dependencies are ported as separate projects to keep the code modular,
reduce complexity, and make each component easier to develop and maintain.

**These ports are migration components, not drop-in replacements for PHP
packages.** They provide building blocks for converting applications to Rust;
they are not intended to be installed in an existing PHP application as
package substitutes. Supported behavior is limited to each project's
documented scope.

An unofficial Rust port of [zenstruck/browser](https://github.com/zenstruck/browser) 1.16.0: a fluent interface to test the pages and the API of a Symfony application through its kernel. It has the HTML browser and the API browser, the assertions on pages, forms, responses, headers and JSON documents, the HTTP options, the components, the callbacks with their arguments, the test case methods, and the extension that saves the state of a browser when a test fails. It also has the parts that the browser uses of [behat/mink](https://github.com/minkphp/Mink), [zenstruck/assert](https://github.com/zenstruck/assert), [mtdowling/jmespath.php](https://github.com/jmespath/jmespath.php) and [justinrainbow/json-schema](https://github.com/jsonrainbow/json-schema). It builds on [php2rust/symfony--symfony-rs](https://github.com/php2rust/symfony--symfony-rs). The upstream revisions are pinned in `parity/packages.tsv` and `upstream.tsv`; `parity/classes/` lists every upstream file and whether it is ported.

The feature `playwright` adds `PlaywrightBrowser`, which controls a real browser. It has parts of [playwright-php/playwright-symfony](https://github.com/playwright-php/playwright-symfony), and uses the crate [playwright-rs](https://crates.io/crates/playwright-rs). `PantherBrowser`, which is deprecated since 1.11, is not ported.

## Status

| Package | Tests | Ported | n/a | Pending |
|---|---:|---:|---:|---:|
| zenstruck/browser | 500 | 488 | 12 | 0 |
| **Total** | 500 | 488 | 12 | 0 |

## Differences from upstream

[docs/differences.md](docs/differences.md) lists the differences from PHP, each with its
reason and its test.

## Tests

- The tests in the files with the name of an upstream test class are upstream's.
- `crates/browser/tests/data/*.json` is recorded from PHP by `scripts/record.sh`: the test
  kernel and its answers (`kernel`), random JSON documents with JMESPath expressions, JSON
  schemas and assertions (`json`), and random steps of the browser on upstream's pages and on
  random pages (`pages`). The variables `CASES` and `SEED` make other random cases.
- `parity/zenstruck/browser.tsv` has one line for each upstream test, with the reason when
  it is not ported.

## Checks

There is no hosted CI. Run every gate locally, from any directory:

```sh
python scripts/port_check.py
```

It runs `cargo +nightly fmt --check` (rustfmt.toml has nightly-only options),
clippy with `-D warnings` with and without `--all-features`,
`cargo test --workspace --all-features`, the script tests and the sources,
parity and classes checks. It reuses `dev_check.py full`. Every check runs
even after a failure; the failures are listed at the end.

The tests need no server. The tests of `PlaywrightBrowser` need a real browser, so the checks
only compile them. To run them with an installed Chrome:

```sh
PLAYWRIGHT_CHANNEL=chrome cargo test --features playwright -- --ignored
```

Not affiliated with or endorsed by the authors of zenstruck/browser. See LICENSE, LICENSE-UPSTREAM and NOTICE for copyright and license notices.
