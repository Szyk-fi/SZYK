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
