# External DSP intake

Run from rove-next with a clean external Git checkout:

    python3 tools/dsp_intake.py /path/to/upstream /tmp/upstream-intake.json
    python3 tools/dsp_accelerator.py scan /path/to/upstream
    python3 -m unittest discover -s tools -p test_dsp_intake.py

Inventory reads committed Git blobs, records the revision and SHA-256,
and identifies candidate source and license evidence files. Record the
upstream repository URL separately, without credentials. It does not execute
upstream code, copy it into ROVE, infer license compatibility, or approve imports.
Submodules and symlinks are reported as skipped. Review ScanCode results,
file-specific licenses, dependencies, attribution, and redistribution obligations
separately. ScanCode's working-tree report may include ignored files and is
not proof that all dependencies are licensed. Only reviewed candidates may
proceed to adapter development and qualification.

## Combined evidence report

    python3 tools/dsp_audit.py /path/to/upstream /tmp/new-dsp-audit

The combined command builds a temporary snapshot of the selected committed blobs,
verifies their SHA-256 hashes, invokes ScanCode on the snapshot, and writes
inventory.json, scancode.json, scancode.log and review.json outside both repositories.
The output directory must be new. Candidate family tags are filename heuristics,
not proof of DSP functionality. Missing or failed scans are explicit errors;
undetected licenses remain pending, as do all detected license expressions.
See ScanCode's documented --strip-root and detected_license_expression_spdx fields:
https://scancode-toolkit.readthedocs.io/en/stable/reference/scancode-cli/cli-output-control-and-filter-options.html
https://scancode-toolkit.readthedocs.io/en/latest/tutorials/configuring-scan-detection.html

This is evidence collection, not a legal clearance or complete dependency audit.
The supplemental DSP pipeline now includes both intake and audit unit tests.
