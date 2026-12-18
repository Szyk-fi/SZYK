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

## Reopen and refine a saved app

REOPEN SAVED APP copies the selected numbered revision into Sandbox/apps,
verifies its hashes, and opens it in the correct desktop workshop. The
original library files are never edited. Atlas apps with a saved checklist
can be remade using it; typed apps load their engine JSON, UI layout and
copied WAV asset, if present. If the original sandbox ID is occupied, the
working copy receives a fresh _work_N ID rather than replacing it.

    python3 tools/app_maker_library.py checkout --package "/path/to/App Library/made_example/v0001"

A checkout records its family, parent revision and parent file checksums in
local-only lineage.json. SAVE TO APP LIBRARY preserves that family and stable
published app ID even when the working copy was forked to a different ID.
The metadata is not copied into published app data.

Typed SAVE TO SANDBOX currently writes a new working cartridge rather than
overwriting the reopened one. For those new folders use SAVE AS REVISION:
choose the edited sandbox cartridge, then choose its original library
revision as the parent. The importer will still reject a duplicate published
ID; this operation does not upgrade the running build.

    python3 tools/app_maker_library.py save --app "/path/to/Sandbox/apps/made_new" --parent "/path/to/App Library/made_example/v0001"

APP CATALOG searches by name, ID, category or revision and shows the parent
revision and verified/invalid package integrity. It is read-only. OPEN FOLDER
opens the actual library directory. Search verifies file checksums; it is not
a DSP or executable compatibility certificate.

    python3 tools/app_maker_library.py list --query "effect_chain"

## Controlled upgrades and rollback (command line)

Normal import still refuses duplicate IDs. Use the separate deployment tool
for an explicitly approved replacement. Quit the target ROVE app and all
other writers before replacement; --offline is your confirmation, not a
process detector.

Select both the currently installed library revision and the desired revision:

    python3 tools/app_maker_deploy.py plan --build "/path/to/rove" --current "/path/to/App Library/made_example/v0001" --target "/path/to/App Library/made_example/v0002"

Plan is read-only. It requires the installed cartridge to exactly match
the selected current revision, checks source compatibility and rejects
built-in apps, extra local files, routing contract changes and conflicting
output names. The target must use its default saves/apps directory.

After reviewing the plan and stopping ROVE:

    python3 tools/app_maker_deploy.py replace --offline --build "/path/to/rove" --current "/path/to/App Library/made_example/v0001" --target "/path/to/App Library/made_example/v0002"

Rollback uses the same command with --current and --target reversed.
Every replacement retains the previous directory and a transaction receipt
in the target's saves/.app-maker-deploy/ directory, outside apps discovery.
No unrelated apps, source or general saves are replaced.

Deployment stages and verifies the new data before moving the old app.
It uses two directory renames, not a single atomic swap. A normal failure
during the second rename attempts to restore the previous directory. If
power is lost or the process is forcibly killed between renames, keep ROVE
stopped and inspect transaction.json plus the backup/ and staged/ folders.
If the installed directory is missing, verify the backup against the
previous_sha256 receipt and restore that directory to the exact installed
path. Do not delete the transaction or overwrite an existing destination.
The desktop APP CATALOG now offers UPGRADE / ROLLBACK and RECOVER DEPLOYMENT
on macOS. Upgrade selects current and desired library revisions and the target
build, runs read-only preflight, then shows a cancel-default confirmation.
Selecting an older revision performs rollback. Recovery lists verified
interrupted transactions and requests separate offline confirmation.

CLI transaction inspection is read-only:

    python3 tools/app_maker_deploy.py transactions --build "/path/to/rove"

To restore a missing app after a verified interrupted replacement:

    python3 tools/app_maker_deploy.py recover --offline --build "/path/to/rove" --transaction "/path/to/rove/saves/.app-maker-deploy/<transaction-folder>"

Recovery requires a missing installed directory, matching backup hashes,
and a verified staged replacement. Completed historical backups and altered
transactions are not automatically recovered. Recovery moves the previous
directory back and leaves the staged replacement and receipt for inspection.
It refuses occupied destinations and checks target runtime and output
collisions again. File and directory sync checkpoints reduce interruption
risk, but filesystem and power-loss durability are not guaranteed. The GUI
does not detect whether ROVE is actually stopped; the user must confirm.
These operations are not automatically triggered by sandbox testing.

Run deployment regression tests with:

    python3 tools/test_app_maker_deploy.py

This is package replacement, not a binary update. It does not update
runtime code, guarantee runtime compatibility, or verify actual audio
behavior of the replacement.

Import also rejects explicit audio/note output labels already declared
by an installed cartridge, even if app IDs differ. Rename a conflicting
application and its routing labels before importing. This checks declared
manifest labels, not every possible dynamic runtime route.

## Dependencies and target compatibility

APP CATALOG shows required runtime features inferred from the actual
cartridge data, including effect algorithms, serial chain size, layout
style, control bindings, banked navigation and bundled WAV assets.
CHECK TARGET selects a saved revision and a target build, then runs a
read-only new-import preflight. IMPORT SAVED APP performs that same check
before presenting the confirmation dialog.

    python3 tools/app_maker_library.py check --package "/path/to/App Library/made_example/v0001" --build "/path/to/rove"

The target source can declare supported features and limits in
tools/app_maker_capabilities.json (format 1). The library rejects missing
declared features, exceeded limits and unknown contract formats. Imports,
upgrades and interrupted deployment recovery use the same checks.
Builds without a capability file retain conservative source checks and
are explicitly reported as legacy_source_only.

The preflight also rejects existing application IDs, output collisions
and forbidden workspace destinations without creating an apps directory.
A declared_source_compatible result is NOT evidence that a compiled
binary matches the source, that a full patch or layout schema is valid,
or that a WAV decodes correctly. Actual runtime validation remains
mandatory; there is no automatic downloading of runtime dependencies.

    python3 tools/test_app_maker_contract.py

## Visual Reference Studio (first stage)

In the Cartridge Workshop, select a PNG or JPEG with CHOOSE IMAGE on macOS
(or enter an absolute path on other platforms), then APPLY IMAGE PALETTE.
The desktop worker decodes locally, samples a bounded grid and reports up
to six distinct dominant colors. Files are limited to 24 MiB and 4096 pixels
per axis. No image or metadata is sent to Ollama or another service.

The accent is selected from visible colors and lifted toward white if
necessary for at least 4.5:1 contrast against black. Effects, chains,
sequencers and samplers receive that accent in their existing UiDesign;
visualizers receive the corresponding engine color. Existing bindings,
layout geometry and DSP parameters are preserved. Save the resulting
cartridge to the sandbox and App Library as usual. The original photograph
is not bundled or changed.

This is deterministic palette extraction, not multimodal AI style
understanding. Artwork composition, texture, custom control geometry,
artist-inspired layout synthesis, GPU shaders and motion design remain
future work. The UI currently supports one reference image at a time.

## Desktop application icon

The macOS installer generates an original geometric ROVE App Maker icon
(charcoal, ivory and acid green), renders all ten standard iconset files
from 16 to 1024 pixels, converts them using Apple's iconutil, and registers
AppMaker.icns in the application bundle's Info.plist. Re-run the installer
to update an existing App Maker bundle. It does not change the main ROVE icon.

For Linux or artwork inspection, generate standalone SVG and 512px PNG:

    python3 tools/app_maker_icon.py /tmp/rove-maker-artwork

The generator has no third-party dependencies. Linux launcher installation,
individual generated cartridge icons, custom icon editing and graphical
App Library thumbnails remain separate future work.

## Build and verification

The consolidated verification runner executes all package, dependency and
deployment tests against the actual checkout. Run Rust verification in a
dedicated development checkout (build.rs can patch vendor files):

    bash tools/verify_app_maker.sh --python-only
    bash tools/verify_app_maker.sh

Full verification uses a disposable Cargo target and isolated saves/apps/
skills directories. It does not launch a graphical ROVE or deploy apps.
It can require substantial CPU, disk space and time for native dependencies.

The App Maker isolated verification GitHub Actions workflow runs the Python
suite first, then the Linux Rust compile/test job if the package tests pass.
It triggers on relevant App Maker source, package tool, workflow or verification script changes on the development branch. Unrelated commits do not trigger it. Manual dispatch is
available when GitHub permits it (workflow_dispatch normally requires the
workflow on the default branch). The first run's results are at:
https://github.com/Szyk-fi/SZYK/actions/runs/49118574613

The verification script also enables the upstream portable stmlib clipping and
square-root helpers on non-ARM32 hosts in the disposable checkout only.
This preserves Yarns MIDI/SysEx code by not defining TEST globally. The
preflight compiles and executes a small helper test before Cargo runs.
CI uses Clang because the existing vendor build flags target Clang.
The script does modify the checked-out vendor header; do not run it in
an active production worktree. This is not a permanent vendor-submodule fix.

Passing these checks does not certify macOS GUI behavior, connected audio
devices, or performance on the physical RK3588S2 target.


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
