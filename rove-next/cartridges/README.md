# Starter cartridges

Four data-only packages backed by the trusted ROVE Next DSP registry. From the rove-next workspace, use a dedicated test store:

```sh
cargo run --locked -p rove-runtime -- cartridge install ./test-cartridge-store cartridges/adsr.roveapp
cargo run --locked -p rove-runtime -- cartridge list ./test-cartridge-store
cargo run --locked -p rove-runtime -- cartridge inspect ./test-cartridge-store adsr 1
cargo run --locked -p rove-runtime -- cartridge remove ./test-cartridge-store adsr 1
```

Install any other starter package in the same way. Installation does not change compiled code or the original ROVE. A package can provide a different title, built-in icon and valid factory settings under a new ID/version, without rebuilding the host. This CLI manages packages only; it is not an interactive audio or visual launcher. See specs/cartridge.md for the V1 limits.
