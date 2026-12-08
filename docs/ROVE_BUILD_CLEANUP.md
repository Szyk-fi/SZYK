# Automatic simulator build cleanup (macOS / Linux)

Use the managed command from the RK3588 migration worktree:

```sh
python3 tools/rove_build.py -- --view pixel-perfect
python3 tools/rove_build.py -- --view compact
python3 tools/rove_build.py -- --gpu-lab --view large
python3 tools/rove_build.py --build-only
```

The wrapper uses the worktree's own target directory and Cargo release example build. Only after a successful compilation does it identify the current slint_home_live executable and matching hash artifact, then unlink superseded regular executable files matching Cargo's exact slint_home_live-<16 hex digits> naming convention in target/release/examples. It also prunes superseded debug hashes if the current debug build can be identified. It refuses symlinked release output directories and skips pruning if it cannot identify the current hash. Failed builds perform no cleanup. The current release and debug executables, dependencies, other examples, project files, saves, presets, audio libraries and Git history are not deleted. Cargo may keep fingerprints, object files and debug symbol bundles; reported reclaimed space is nominal, not guaranteed filesystem savings. The lock serializes managed build invocations; do not run a separate raw Cargo build in the same worktree concurrently. Old running processes are not terminated.

Raw cargo run/build already replaces the stable executable but bypasses extra pruning. Cargo build.rs runs before the final link and is deliberately not used to delete prior successful builds. Use this wrapper for automatic post-success cleanup. No scheduled tasks or self-deleting application process are installed.

For older independent checkouts, inspect their target directories separately. A deliberate cargo clean --target-dir /absolute/path/to/old/target removes the entire specified Cargo output directory, including its reusable dependencies. Do not use it on a current/shared target. The managed command never scans or deletes from other worktrees.

Tests (isolated temporary build fixtures, no real repo cleanup):
```sh
python3 -m unittest discover -s tools -p test_rove_build.py
```
