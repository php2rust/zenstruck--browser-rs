# Instructions for agents

This repository is the Rust port of zenstruck/browser (https://github.com/zenstruck/browser), pinned in `parity/packages.tsv`. It holds that one Composer package, and the parts that it uses of behat/mink, zenstruck/assert, mtdowling/jmespath.php and justinrainbow/json-schema (pinned in `upstream.tsv`): match upstream's repository and package boundaries, and organise the code inside the crate the Rust way; every module names the upstream files it ports in its `//! Upstream:` line. The kernel, the client, the crawler and the container come from php2rust/symfony--symfony-rs, as pinned git dependencies. Behaviour is learned from real PHP 8.4.27 (`oracle/`, `scripts/record.sh`).

Keep the MIT licences and the copyright notices of upstream and of the packages in NOTICE, avoid unsafe code and publish = false until the owner decides to publish. No wording that suggests that the authors of these packages endorse this work. Run `python scripts/port_check.py` before a merge: `cargo +nightly fmt --check`, clippy `-D warnings`, `cargo test --workspace --all-features`, the script tests and the sources, parity and classes checks (it reuses `dev_check.py full`). Small commits named after the PHP file (`feat(HttpOptions.php): ...`). Use upstream's message texts; never reword one.

## Binary files

Never add or commit binary files. No exceptions.

This rule covers all tracked files, including executables, libraries, build
output, archives, databases, raster images, fonts, media, and test fixtures.
Use text SVG source for icons. Generate binary test data from source during
tests and keep the generated files ignored. Do not use Git LFS or encode a
binary file merely to bypass this rule.

The rule applies to repository contents. Local builds and tests may create
ignored binary output; never stage or commit that output.
