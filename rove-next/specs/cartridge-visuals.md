# Bounded cartridge visual tokens (ROVE-UI 2)

The existing ROVE-CARTRIDGE 2 wrapper accepts ROVE-UI 1 or 2. UI 2 adds optional theme and widget declarations at the top level, each unique. Themes: mint, amber, ice, magenta, mono. Widgets: slider or knob, bound to existing control IDs. Unspecified controls use sliders, absent theme uses host default. The native renderer owns sizes, touch targets, accessibility and all graphics execution. Pages still cover every control exactly once. Unknown tokens, duplicate declarations and unknown controls fail installation. Older hosts reject UI 2 rather than partially interpreting it. UI 1 remains unchanged. A UI 2 without any visual declarations canonicalizes to UI 1.

This is an initial graphics contract, not arbitrary bitmap/vector assets or shader execution. No external paths, URLs, embedded code or new dependencies. The Mac lab renderer and authoring tools use the same validated visual tokens. Production Slint must consume the same contract with its own reviewed renderer implementation.

Author inspect SOURCE reads a bounded regular source file, compiles it against the actual registry, and returns validated source text for an editor to reconstruct. It does not audition, install or modify files. Source reopening is transactional and export still runs the independent test gate.
