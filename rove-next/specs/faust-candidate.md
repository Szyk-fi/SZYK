# Faust candidate generation

From rove-next, create an output directory that does not already exist:

    python3 tools/faust_candidate.py /path/to/reviewed/gain.dsp /tmp/rove-faust-gain --reviewed-input

The tool stages the DSP source outside ROVE, runs the installed Faust compiler
with Rust and JSON output, retains the compiler log, and produces
adapter-plan.json. The plan contains channel counts, grouped control paths,
numeric bounds and defaults, step sizes, widget metadata, read-only meters,
unsupported widgets, compiler version and SHA-256 fingerprints.

The reviewed-input flag confirms the operator trusts the source and imports
for local compilation. It is not a license approval. The external directory
is not an OS sandbox. Only standalone sources and imports resolvable by the
installed Faust compiler are supported initially. Dependency provenance,
architecture wrapper, generated Rust compilation and real-time safety remain
separate review steps. No generated code is added to the production runtime.

Faust compiler options: https://faustdoc.grame.fr/manual/options/
The production ROVE harness is unchanged. The supplemental DSP pipeline
runs the new normalization and command-contract tests.
