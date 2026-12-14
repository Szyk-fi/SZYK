# Registered control applications and project format 2

ADSR has one registered descriptor and independent normalized dial state, typed signal ports and a native factory. Its full original UI is still outstanding. Runtime compilation validates the actual factory port schema against its registered schema.

Format 1 remains unchanged for audio-only projects. Format 2 extends instance records with named typed CV patches and signed modulation routes. Unknown ports, type mismatches, driven inputs, instantaneous cycles, invalid depths, duplicate routes and signal/audio endpoint confusion are rejected. Modulation destinations must be live controls; actual DSP modulation support is additionally checked during compilation. Removal clears incident connections. Control events resolve persistent instance IDs and port/control names outside callback. Combined session preparation compiles separate audio and signal graphs and joins them using the verified one-way modulation executor. This is not yet a live device host or visual sandbox.

Tests compare saved/restored audio, named CV wiring, schema validation and cleanup. No dependencies added.
