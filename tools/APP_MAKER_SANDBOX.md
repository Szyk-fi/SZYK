# App Maker: sandbox and saved applications

App Maker Desktop is a separate development process. It defaults to a dedicated
workspace, not the current ROVE project's saves or SD app directory. No generated
executable code is loaded; cartridges contain validated engine/layout data.

On macOS:

    ~/Library/Application Support/SZYK/ROVE App Maker/
      Sandbox/
        apps/       # working cartridges (SAVE TO SANDBOX)
        saves/      # briefs, research, model configuration
        skills/     # local learning notes
      App Library/
        made_example/
          v0001/    # manifest, engine data, UI design, optional WAV, receipt
          v0002/    # independent newer snapshot
      Build/        # independent Cargo target used by installer

On Linux the workspace is under ~/.local/share/SZYK/ROVE App Maker.

## Workflow

1. Generate, audition and refine an app in Desktop.
2. Keep any edits you want, then SAVE TO SANDBOX. The Instrument Workshop
   also labels its install row SAVE TO SANDBOX.
3. SAVE TO APP LIBRARY: choose the working cartridge folder. Each save creates a
   new immutable-by-convention numbered revision. It copies data; no moving,
   linking or updating previous revisions. A receipt records SHA-256 checksums.
4. OPEN APP LIBRARY to browse or back up saved revisions.
5. IMPORT SAVED APP: select a revision folder, choose the existing ROVE build
   root, and confirm the explicit copy into its saves/apps directory.
6. Restart a compatible ROVE build to discover the new cartridge. Imported data
   does not replace existing IDs or built-in apps. A newer revision of an
   already-installed ID is rejected; upgrading/removing the old app is a separate
   operation, not an automatic overwrite.

The App Library command-line tool needs Python 3.11 or newer.

    python3 tools/app_maker_library.py paths
    python3 tools/app_maker_library.py save --app "/path/to/Sandbox/apps/made_example"
    python3 tools/app_maker_library.py import --package "/path/to/App Library/made_example/v0001" --build "/path/to/existing-rove-build"

For a build whose SD apps path is customized, specify --apps-dir "/path/to/SD/apps"
on import. The GUI importer targets the default saves/apps path only.

Older builds may not support typed Maker cartridges, particular algorithms or
new layout schemas. The importer performs conservative source checks; it
cannot prove that the running binary matches its source. Update/rebuild the
target runtime first when necessary. Atlas patches use Atlas and typed apps
use maker_cartridge. No source, arbitrary scripts or executables are imported.
Checksums detect changed package contents; they are not signatures or a DSP
certification. Review/test generated data before importing.

## Build and verification

    bash tools/install_app_maker_mac.sh
    open "$HOME/Applications/ROVE App Maker.app"

The installer uses a dedicated Cargo target in Build/. For manual development,
avoid sharing the main ROVE target:

    export CARGO_TARGET_DIR="$HOME/Library/Application Support/SZYK/ROVE App Maker/Build"
    cargo test --lib maker_cartridge
    cargo test --lib app_maker
    cargo test --example app_maker_desktop
    cargo check --release --example app_maker_desktop
    cargo check --release --example slint_home_live
    python3 tools/test_app_maker_library.py

The desktop audition is an isolated app/runtime with its own audio buses and
mixer; it does not launch or edit the main simulator. Startup overrides inherited
storage paths, checks path overlap and rejects symlinks/hard links in workspace
trees. This is application-level isolation, not an operating-system security
sandbox for arbitrary code. It can still share physical audio hardware, CPU,
memory and the explicitly configured Ollama server with other processes.
Do not run arbitrary code in it. The standalone desktop and DSP Rust tests
still require compilation/runtime verification before merging or shipping.
