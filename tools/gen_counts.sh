#!/bin/sh
# Rewrites the generated app counts (<!--n:KEY-->N<!--/n-->) in README.md, CLAUDE.md and docs/*.md from the manifests.
# The same check runs in `cargo test` (docs_audit::tests::the_app_counts_in_the_docs_are_generated_and_current).
cd "$(dirname "$0")/.." || exit 1
PORTAMAX_WRITE_COUNTS=1 cargo test --release --bin portamax-sim docs_audit::tests::the_app_counts_in_the_docs_are_generated_and_current
