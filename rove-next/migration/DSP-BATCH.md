# Reviewed DSP batch implementation

The bulk intake queue identifies source-file work packages, not licensed,
implemented, or qualified DSP kernels. The runner consumes that queue and
a separate, explicitly approved implementation plan. It does not transform
upstream C/C++ into Rust, execute upstream checkouts, infer licenses, generate
fake kernels, or automatically approve any package.

## Prepare a batch

1. Inspect the scanner evidence and pinned source files for a selected package.
   Confirm that the algorithm is useful, not an already implemented duplicate,
   and that its exact file-level terms and required notices permit the intended
   implementation. Record the review (including attribution and any obligations).
   A scanner's permissive-evidence tag is not approval.
2. Author a native Rust implementation, a behavioral regression test, and new
   unqualified inventory rows in a disposable checkout of the intended base.
   Review the patch. This runner accepts pure DSP kernel batches only:
   source files under `crates/rove-dsp/src/`, **new** Rust tests under
   `crates/rove-dsp/tests/`, and additive rows in
   `migration/recent-dsp-integration.tsv`. Existing rows must be preserved.
   No deletes, existing test edits, manifest/lockfile/harness changes, executable
   files, symlinks, or adapter changes are permitted. Integration into the
   audio/runtime/catalog layers is a separately reviewed change. Do not use
   this runner if license obligations require additional files outside its scope.
3. Stage those changes in the disposable authoring checkout and export
   `git diff --cached --binary > /absolute/external/path/kernel.patch`.
   Multiple patches must apply in order to the same pinned base and must
   each contain a test and an inventory addition. Patches are Git-root relative
   (paths must include `rove-next/`).
4. Have the responsible reviewer create the review plan outside the repository.
   Use actual source checkout paths, pinned identifiers from the queue, and
   SHA-256 digests of the queue and patch files. On macOS, use
   `shasum -a 256 queue.json kernel.patch`; get the app base using
   `git rev-parse HEAD` in the authoring checkout before staging changes.

Illustrative plan (placeholder values cannot pass preflight):

```json
{
  "schema": 1,
  "base": "FULL_40_HEX_ROVE_BASE_COMMIT",
  "queue_sha256": "SHA256_OF_IMPLEMENTATION_QUEUE",
  "packages": [
    {
      "library": "EXACT_QUEUE_LIBRARY",
      "module": "EXACT_QUEUE_MODULE",
      "revision": "EXACT_40_HEX_UPSTREAM_REVISION",
      "source_checkout": "/absolute/path/to/upstream/git/checkout",
      "approved": true,
      "reviewer": "RESPONSIBLE_REVIEWER",
      "license_evidence": "Exact terms, notice locations and review decision",
      "implementation_notes": "Algorithm, behavior, test and provenance review",
      "patch": "kernel.patch",
      "patch_sha256": "SHA256_OF_PATCH"
    }
  ]
}
```

The runner matches the exact library/module/revision tuple, verifies the
queue digest, reads the source Git blobs at the pinned revision without
executing them, checks every source digest, and verifies the reviewed patch
bytes. Source checkouts can be absolute paths or relative to the plan file;
patch paths must be relative to and contained in the plan's directory.
Explicit approval is taken from the **separate** plan, never the intake queue.
This is a review record, not a cryptographic signature.

## Execute on the Mac

From ROVE Next:

```sh
RUN="$HOME/.cache/rove-dsp-bulk/runs/20261217-102108"
PLAN="$RUN/reviewed-plan.json"

# Preflight only (no modifications to the repository).
python3 tools/dsp_batch.py "$RUN/implementation-queue.json" "$PLAN"

# Apply in an isolated worktree, then run the unchanged checks.
python3 tools/dsp_batch.py "$RUN/implementation-queue.json" "$PLAN" \
  --run "$RUN/native-batch-001"
```

The output directory must be new; nothing is overwritten. The worktree is
detached at the reviewed ROVE base, so the primary checkout may have unrelated
dirty changes. All selected patches are staged in order. Each patch's scope is
checked against its before and after Git trees before any checks run.
The runner stops on the first failure. It runs inventory validation, the
protected fast gate, and the protected full gate (which also includes fast
checks) once per complete batch. It never substitutes weaker checks.
The report is checkpointed atomically between stages.

Successful status is `validated-unqualified`, never hardware-qualified.
Inspect `report.json`, gate logs, and the actual staged changes:

```sh
git -C "$RUN/native-batch-001/worktree" diff --cached --stat
git -C "$RUN/native-batch-001/worktree" diff --cached
cat "$RUN/native-batch-001/report.json"
```

A failure may leave partial staged changes in the *isolated* worktree.
Inspect that worktree and the report; do not promote an unsuccessful run.
Fix the reviewed patch, update the plan digest, then choose a **new** output
directory. This initial version checkpoints evidence but does not resume a
partial patch sequence. Nothing is committed, pushed, or merged automatically.

This is isolation from other work, **not an execution sandbox**. The protected
checks compile and execute reviewed Rust code. Use only patches and base
commits you trust, and run in a proper disposable execution environment when
more isolation is needed. A passing batch still needs independent review,
reference-render/performance evidence, and actual target hardware measurement
before qualification.

## Tool tests

```sh
python3 -B tools/test_dsp_batch.py
```

The tests use disposable Git repositories and fixture gate scripts for orchestration
behavior; they are not evidence that ROVE's real Rust quality gate passed.

## Development work log — 2026-12-17

ChatGPT: added explicit reviewed-patch batch execution for native DSP.
No upstream library or kernel has been approved, imported, or qualified by this
change. The protected quality policy and Cargo files remain unchanged.
