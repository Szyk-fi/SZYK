# Legacy application migration inventory

The inventory is generated from the tracked root application manifests in the source Git tree at d0447f82cbbedb534c9c98b39a74ec57af035695. There are 152 entries, each pinned by manifest blob SHA. This counts tracked manifests, not successfully running or feature-complete apps.

No legacy application is marked migrated. Reference Poly, Stereo Delay and Stereo Reverb are new native SDK examples.

Before marking a migration complete:
1. Read the original manifest, implementation, UI, assets, presets, tests and dependency/licence requirements.
2. Record every existing control, port, state field, gesture, audio behavior and supported orientation in an app-specific parity specification.
3. Render independent legacy fixtures and capture original UI behavior where feasible.
4. Implement the native SDK app and register stable IDs; retain saved-state compatibility or provide explicit migration.
5. Compare fixtures within declared tolerances, verify controls and state round trips, allocation safety, timing and visual/input parity.
6. Obtain review of unresolved differences. Do not equate a matching name, new placeholder, or successful compilation with migration.

Suggested first pilots: ADSR (simple control signal), a basic effect, then Plaits (external DSP integration), DJ and Liquid Light (complex real-time UI and analysis). This ordering is provisional; assess implementation complexity and licences first.

The original root apps tree remains untouched. Reconcile inventory changes when the legacy baseline changes, rather than silently deleting entries.
