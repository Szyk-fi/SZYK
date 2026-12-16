# ROVE Development Accelerator

Optional host-side tools. The production workspace, dependency lockfile,
architecture and mandatory quality harness are unchanged. No tool runs on
ROVE's audio thread. No generated source is automatically trusted or imported.

## Mac setup

From the rove-next directory:

    python3 tools/dsp_accelerator.py install
    python3 tools/dsp_accelerator.py install --apply
    python3 tools/dsp_accelerator.py doctor

The first command prints the installation plan without running it. The second
explicitly uses existing Homebrew and rustup, with ScanCode isolated via pipx.
If pipx's executable directory is not on PATH, use pipx ensurepath and restart
the shell. A native executable in `~/.venvs/scancode/bin/scancode` is also
recognized without shell activation when ScanCode is absent from PATH.
Set `ROVE_SCANCODE_BACKEND=native` and `ROVE_SCANCODE_EXECUTABLE` to an
absolute executable path for a different isolated installation. Setup downloads packages and is not pinned to specific tool
releases; doctor records installed versions. Review package source and
versions before using in a release qualification environment. Linux users
install equivalent tools with their preferred package manager; no automatic
Linux setup is attempted. Tree-sitter requires installed matching language
grammars/configuration. Run these commands only on reviewed code in a trusted
development environment; this wrapper is not a security sandbox.

## Tool commands

| Tool | Command |
|---|---|
| Faust | python3 tools/dsp_accelerator.py faust /path/to/algorithm.dsp |
| Tree-sitter | python3 tools/dsp_accelerator.py parse /path/to/file.cpp |
| ScanCode | python3 tools/dsp_accelerator.py scan /path/to/reviewed-source |
| Nextest + sccache | python3 tools/dsp_accelerator.py fast --cache |
| sccache stats | python3 tools/dsp_accelerator.py cache-stats |
| Bacon | python3 tools/dsp_accelerator.py watch |
| LLVM coverage | python3 tools/dsp_accelerator.py coverage |
| Criterion | python3 tools/dsp_accelerator.py bench /tmp/rove-lab |
| cargo-fuzz | python3 tools/dsp_accelerator.py fuzz /tmp/rove-lab --seconds 60 |

Faust emits candidate Rust in a fresh temporary report directory. Its
architecture, generated code, dependencies, licenses, state size and
real-time properties must be reviewed before integration. Tree-sitter
syntax parsing does not prove semantic compatibility. ScanCode provides
license/copyright findings, not permission to redistribute. Scans are
explicitly scoped to the supplied source. The optional cache wrapper is
process-local and disables incremental compilation for cacheability; measure
whether it improves local builds. Nextest is supplemental; the actual
workspace cargo test and Clippy gates are still required. Bacon runs in
the foreground until the operator exits.

## Isolated benchmark and fuzz lab

Choose a NEW directory outside the repository. Review generated manifests
before downloading dependencies. The lab uses the exact local workspace
source via path dependencies, not a copied production build.

    python3 tools/dsp_accelerator.py lab-init /tmp/rove-lab
    python3 tools/dsp_accelerator.py lab-lock /tmp/rove-lab
    python3 tools/dsp_accelerator.py bench /tmp/rove-lab
    python3 tools/dsp_accelerator.py fuzz /tmp/rove-lab --seconds 60

Criterion 0.5.1 measures processing of 128-frame stereo blocks for each
registered small effect at 48 and 96 kHz; preparation is outside timing.
This is a desktop throughput benchmark, not device deadline, allocation,
memory or sound-quality qualification. The external lab owns its own
dependency lockfiles and fuzz corpus/artifacts. cargo-fuzz uses nightly and
libfuzzer-sys and requires a compatible host compiler. The target checks
bounded control changes, finite outputs and block-partition invariance.
These templates are development candidates awaiting compiled validation;
they do not authorize any change to the protected workspace manifests.
Report logs and generated candidates are written to fresh temporary folders.

## Mandatory verification

    python3 tools/test_dsp_accelerator.py
    python3 tools/dsp_accelerator.py validate --cache

The second command invokes the existing DSP pipeline with sccache enabled.
Run without --cache if the cache is unavailable. The shared harness remains
independent and unchanged. No automatic qualification, publishing, push,
upstream cloning or self-hosted CI provisioning occurs.
