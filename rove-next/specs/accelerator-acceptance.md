# Accelerator acceptance

From rove-next run:

    python3 tools/dsp_smoke.py --full

This exercises version discovery, a disposable Git fixture, the pinned-blob
ScanCode audit, Faust Rust/JSON generation, a separate Cargo compile check,
and the existing supplemental pipeline and protected workspace diagnostics.
Without --full it runs metadata checks instead. --offline requests cached
Cargo dependencies for the external Faust check.

The Faust compile command can also be used independently:

    python3 tools/faust_compile.py /tmp/rove-faust-gain /tmp/rove-faust-check --reviewed-input

It verifies the source and raw Rust fingerprints and compiler version, uses
the installed Faust rust/minimal.rs architecture, generates a fresh external
Cargo project and lockfile, and runs cargo check --locked. The compiler's
architecture is not copied into the ROVE repository. It may have license
obligations and external dependencies. The check is not execution, real-time
qualification, a ROVE Processor adapter, or an OS security sandbox. Review
all sources and dependencies before invoking it.

For full tool acceptance, also run the existing benchmark, fuzz, coverage,
nextest and tree-sitter commands. Tree-sitter needs configured grammars;
bacon is an interactive watcher. The smoke command does not claim to
exercise those workflows. All outputs remain outside the repository except
normal existing workspace build artifacts.
