# FM Six cartridge, revision 1

ROVE FM Six exposes the scalar six-operator MSFA engine through the trusted
registry, standard cartridge UI, persistent host, MIDI note bus, mixer and
gain CV modulation. The engine is compiled into the runtime once; authored
packages are immutable data, not dynamically loaded executable code.

## Parameters and behavior

- 147 controls: gain, factory selection, 126 operator parameters, 19 global
  parameters. Operator pages are labelled 6 through 1 (packed DX7 order).
- Factory indices 0 through 7 select Glass Keys, Deep Core, Velvet Pad,
  Alloy Bell, Sine Stack, Ion Lead, Pluck Wire and Orbital.
- Every patch field uses -1 to inherit the current factory value. Other
  finite values round to the nearest original integer. Algorithm is raw
  0 through 31 and transpose is raw 0 through 48 (24 = no transpose).
- Overrides remain when the factory changes. Individual control updates
  affect future notes only, preserving existing voices and release tails.
  Factory-only FM actions now use the same live selector, preserving held
  voices and performance subscriptions. Actions changing other controls
  still use the generic transactional rebuild path. Gain is smoothed and
  accepts normalized CV.
- The scalar pool supports 16 voices per instance, not 16 per MIDI channel.
  Its 64-frame cache gives note events up to 63 samples of control latency.
- Sessions and presets preserve selected factory and all overrides, not
  active notes, oscillators or envelope tails.

## Import and deployment

From the workspace:

```sh
cargo run --locked -p rove-runtime -- fm cartridge INPUT.syx 0 my_fm OUTPUT.roveapp
cargo run --locked -p rove-runtime -- author test OUTPUT.roveapp
```

Import reads a validated single voice or bulk bank index, carries all 145
numeric parameters as normalized author defaults, and publishes only after
the existing isolated audition checks succeed. The imported printable patch
name becomes the cartridge title; raw name bytes are not retained in the
runtime state. Existing SysEx inspection/extract/edit tools still preserve
the original format. No external files or native code are required at
cartridge launch. The output is create-only.

The bundled `cartridges/fm_six.roveapp` is discovered by the existing simulator
launcher and `app-maker/examples/fm_six.rovesrc` is its editable source.
Both use the standard bottom-page UI, not a bespoke algorithm diagram.
The contract tests cover import, state isolation, round-trip, host audio,
recovery and allocation-free patch updates; hardware timing, listening,
native graphical interaction, per-voice continuous editing, MIDI pitch
bend host routing and exact original DX7 calibration remain unverified.

## Factory-button continuity regression

The new host regression compares two independent instances through the same
performance-bus note sequence, checks that a factory action leaves the held
voice and bus subscription intact, and verifies that subsequent notes use
the newly selected factory patch. The static package audit confirmed that
all 147 controls occur exactly once across ten pages, and the bundled UI
matches the author source. These source-level checks are not a substitute
for the Rust harness. The previous revision's two CI jobs failed and log
retrieval returned HTTP 404; this change still needs the full local gate.

## Precise integer editing

The optional trusted operator command `view-detail` preserves the old
`view` command unchanged. It adds `:min:max` to normalized FM index
controls, sourced directly from the registry descriptor; other controls
keep their existing normalized form. The native session uses these bounds
for exact single-value encoder increments and an explicit INHERIT reset.
The standalone preview uses its existing descriptor metadata for stepped
sliders and raw values. Values remain normalized on the wire and the DSP
retains its existing rounding and future-note-only semantics. Imported
cartridges using the same engine receive the same editing behavior.

The transport regression checks both wire formats and a one-step change.
Native macOS compilation and interaction still require device verification.

## Routing matrix

The focused live-session detailed view now includes optional `@fm` metadata:
resolved zero-based algorithm, feedback level, inheritance flag, six-bit
carrier and scalar self-feedback masks, and six input masks in packed DX7
order (bit 0 = operator 6). These are computed from the actual scalar
routing table, including bus overwrite and additive paths, with all operators
assumed active. They describe the next note's potential topology, not
instantaneous modulation or the patch of a held note.

The native session displays the matrix, carrier outputs, self-feedback,
algorithm +/- and inherit controls, and direct operator-page navigation.
Algorithm edits are generation-scoped, bounded to -1..31 and use the existing
live parameter path. No DSP or package schema changes. The original `view`
response is unchanged. Split feedback in original algorithms 4 and 6 remains
unsupported. Standalone preview routing visualization is not part of this
batch. Tests exercise all 32 topologies, additive and overwritten buses,
stale generations, invalid indices and factory inheritance. Native rendering
and hardware verification remain required.

## Envelope target editor

The detailed view includes an optional `@eg` token for operator and pitch
envelope pages: operator number (0 for pitch), eight-bit inheritance mask,
four resolved rates and four resolved levels. Factory values are resolved
by the same patch builder as the audio engine. The native session draws
the four stage targets and allows dragging a level handle, stepping rates
and levels by one, and restoring individual inherited values. Only the
currently visible encoder keys can be edited; on the standard cartridge
this is bank one of each operator page, or the pitch envelope page.
Drags publish one existing generation-scoped encoder command on release.
The drawing is a raw target sketch, not an elapsed-time, amplitude or
pitch-calibrated simulation. Existing voices are not modified.

The Rust tests cover all seven envelopes, inheritance and overrides,
unrelated engines, and the detailed host transport. Native interaction
and exact hardware timing still require verification.

## Native FM patch library

The live session Home and focused FM editor expose a native FM Library
sheet, alongside Sampler Studio. It uses a sibling `fm-library` store
under the selected preview root, so isolated labs keep their own banks.
Factory and imported voices are fetched from the existing runtime CLI
in a separate utility task. Search matches names and bank IDs; source
filters distinguish factory and imported patches; display is limited to
256 matches at once. Each imported selection retains bank ID, checksum
and zero-based index. Imports use create-only validated SysEx storage.
Audition renders a three-second WAV in a private temporary directory and
plays it locally, then removes the directory. Export and Test & Install
reuse existing cartridge audition and deployment gates. Installation is
explicit, uses the current session's cartridge store, and never replaces
a running voice or existing release. The editor does not yet load an
imported patch into an existing FM instance: launch the exported or
installed cartridge instead. No Rust, dependency or harness changes.
Native compilation and listening tests are still required.

## Capture edited voices

The trusted host command `fm-capture GENERATION ID` saves the focused FM
instance's resolved next-note patch as a single-voice SysEx bank in
`fm-library`, next to the operator-selected host checkpoint directory.
The native session's SAVE VOICE action uses this command. ID must be a valid
lowercase cartridge-style identifier of 1–10 ASCII characters and is also
the SysEx voice name. Existing banks are never overwritten. Stale navigation
generations, non-FM instances, invalid names and duplicate IDs are rejected.
The command neither changes live state nor touches installed cartridges.
The result is visible in the existing FM library on refresh, where it may
be auditioned or exported as an independent tested cartridge.

DX7 interchange carries the 145 resolved patch parameters; ROVE gain,
routing, performance state and sounding notes are deliberately not included.
The session also marks successful fm-algorithm edits dirty for automatic
recovery. Capture performs small control-plane file I/O, not DSP callback
work; live audio continuity on the target still requires measurement.

## Load a voice into a suspended instance

The trusted host accepts `fm-load GENERATION factory INDEX` and
`fm-load GENERATION library BANK CHECKSUM INDEX`. The focused instance must
be FM Six and suspended; no command interrupts a running voice. The library
root is derived from the trusted checkpoint location. The host validates
identity and all numeric parameters in a cloned state before committing.
Imported voices replace all 145 numeric patch fields with explicit overrides.
Factory loading clears every override and selects the requested factory.
Gain, cartridge identity, mixer routing and installed files remain unchanged.
The source bank is immutable. Resume is a separate operator action, with the
existing performance-subscription behavior of suspend/resume. Loading does
not restore the original SysEx name in runtime state.

The native library shows LOAD INTO SUSPENDED only when opened from a focused
suspended FM editor. It sends a generation-scoped command and closes only
after the refreshed host view is validated and the exact target instance
acknowledges the load. A rejected request leaves the sheet open with its
error. A stopped pipe or malformed/mismatched acknowledgement leaves the
outcome unconfirmed, with instructions to inspect the target before retrying.
The command participates in automatic recovery. Tests exercise stale focus,
running and unrelated instances, invalid checksum/index, exact patch capture,
factory override removal, retained gain and explicit resume. No new
dependencies or policy changes. Live replacement preserving held notes
remains a separate feature.

## Native load acknowledgement regression

The library now tracks one in-flight load through the existing session
command pump. The acknowledgement parser requires exactly `ok fm-loaded ID`
for the intended instance, distinguishes explicit host rejection from an
unknown outcome, and clears the pending callback on success or stop. No
change to Rust state, patch loading semantics, or audio processing. Seven
acknowledgement cases and the callback signature compiled and passed in a
standalone Swift check on Linux; the updated native protocol regression is
included in the existing test script. Full AppKit/SwiftUI compilation and
the Rust harness are still required; prior CI logs were inaccessible.
