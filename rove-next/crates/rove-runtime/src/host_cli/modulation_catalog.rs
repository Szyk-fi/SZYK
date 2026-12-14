use rove_runtime::app_host::Host;

pub(super) fn modulation_catalog(host: &Host) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut result = String::from("mod-patches");
    for (id, port) in host.modulation_sources() {
        let _ = write!(result, " {id}:{port}");
    }
    result.push_str(" |");
    for (id, control) in host.modulation_targets() {
        let _ = write!(result, " {id}:{control}");
    }
    result.push_str(" |");
    for route in host.modulations() {
        let _ = write!(
            result,
            " {}:{}:{}:{}:{}",
            route.from, route.output, route.to, route.control, route.depth
        );
    }
    result.push_str(" |");
    for (id, gate) in host.gate_inputs() {
        let _ = write!(result, " {id}:{gate}");
    }
    if result.len() >= 65532 {
        return Err("modulation catalog exceeds preview response limit".into());
    }
    Ok(result)
}
