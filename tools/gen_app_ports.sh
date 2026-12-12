#!/bin/sh
# Regenerates docs/APP_PORTS.md: every installed app's inputs and outputs from its manifest, checked
# against the code and (where it can be driven) against behaviour. Statuses are explained at the top of
# the file. Run it after adding or changing a port (after tools/sync_manifests.sh), then commit the doc.
cd "$(dirname "$0")/.." || exit 1
PORTAMAX_WRITE_PORTS=1 cargo test --release --lib registry::port_audit::write_app_ports_doc
# The architecture map (docs/ARCH_MAP.md, docs/arch_map.html) lists every app and its buses: keep it current too.
python3 tools/gen_arch_map.py
