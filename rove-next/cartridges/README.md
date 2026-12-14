# Starter cartridges

Four data-only packages backed by the trusted ROVE Next DSP registry. From the rove-next workspace, use a dedicated test store:

```sh
cargo run --locked -p rove-runtime -- cartridge install ./test-cartridge-store cartridges/adsr.roveapp
cargo run --locked -p rove-runtime -- cartridge list ./test-cartridge-store
cargo run --locked -p rove-runtime -- cartridge inspect ./test-cartridge-store adsr 1
cargo run --locked -p rove-runtime -- cartridge remove ./test-cartridge-store adsr 1
```

Install any other starter package in the same way. Installation does not change compiled code or the original ROVE. A package can provide a different title, built-in icon and valid factory settings under a new ID/version, without rebuilding the host. This CLI manages packages only; it is not an interactive audio or visual launcher. See specs/cartridge.md for the V1 limits.

## FM Six and the patch catalog

`fm_six.roveapp` is the editable six-operator instrument. Factory selection
and parameter overrides affect subsequent notes; held notes retain their
original patch. Imported voices have explicit numeric overrides.

Export a selected factory voice or a checksum-verified library entry directly
to an independent cartridge, without first creating an intermediate SysEx file:

```sh
cargo run --locked -p rove-runtime -- fm factory list
cargo run --locked -p rove-runtime -- fm factory cartridge 4 my_fm ./my_fm.roveapp
cargo run --locked -p rove-runtime -- fm library search ./fm-library glass
cargo run --locked -p rove-runtime -- fm library cartridge ./fm-library BANK CHECKSUM INDEX my_import ./my_import.roveapp
cargo run --locked -p rove-runtime -- cartridge install ./test-cartridge-store ./my_fm.roveapp
```

Replace BANK, CHECKSUM and INDEX with the exact catalog search result (index is
zero-based). Export uses the existing independent audition gate and creates
a new file only. It never replaces a cartridge or installs it automatically.
Numeric patch data is preserved; the cartridge title carries the imported name.
This is a control-plane CLI workflow, not yet a graphical library browser.
