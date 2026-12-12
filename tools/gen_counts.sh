#!/bin/sh
# Rewrites the generated app counts (<!--n:KEY-->N<!--/n-->) in README.md, CLAUDE.md and docs/*.md from the manifests.
# The same check runs in `cargo test` (docs_audit::tests::the_app_counts_in_the_docs_are_generated_and_current).
cd "$(dirname "$0")/.." || exit 1
PORTAMAX_WRITE_COUNTS=1 cargo test --release --lib docs_audit::tests::the_app_counts_in_the_docs_are_generated_and_current
# The architecture map (docs/ARCH_MAP.md, docs/arch_map.html) lists every app and its buses: keep it current too.
python3 tools/gen_arch_map.py
