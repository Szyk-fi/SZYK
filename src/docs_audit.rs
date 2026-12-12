//! Documentation audit: every relative link in the Markdown files points at something that exists, and every app's
//! launcher text is a real sentence (a stale or half-written description shows on the launcher card).
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    fn markdown_files() -> Vec<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut v = vec![root.join("README.md"), root.join("CLAUDE.md"), root.join("AGENTS.md")];
        if let Ok(rd) = std::fs::read_dir(root.join("docs")) {
            v.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")));
        }
        v.retain(|p| p.is_file());
        v.sort();
        v
    }

    /// The targets of `[text](target)` links in `text`, outside code spans and fences.
    fn links(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut fenced = false;
        for line in text.lines() {
            if line.trim_start().starts_with("```") { fenced = !fenced; continue; }
            if fenced { continue; }
            // Drop `inline code` before looking for links.
            let mut plain = String::new();
            let mut code = false;
            for c in line.chars() { if c == '`' { code = !code; } else if !code { plain.push(c); } }
            let b = plain.as_bytes();
            let mut i = 0;
            while i + 1 < b.len() {
                if b[i] == b']' && b[i + 1] == b'(' {
                    if let Some(end) = plain[i + 2..].find(')') { out.push(plain[i + 2..i + 2 + end].trim().to_string()); i += 2 + end; continue; }
                }
                i += 1;
            }
        }
        out
    }

    #[test]
    fn every_relative_link_in_the_docs_points_at_something_that_exists() {
        let mut bad = Vec::new();
        for file in markdown_files() {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            for l in links(&text) {
                let target = l.split_whitespace().next().unwrap_or("");
                if target.is_empty() || target.starts_with('#') || target.contains("://") || target.starts_with("mailto:") { continue; }
                let path = target.split('#').next().unwrap_or("");
                if path.is_empty() { continue; }
                let resolved = file.parent().unwrap().join(path);
                if !resolved.exists() { bad.push(format!("{}: [{}] -> {} does not exist", file.file_name().unwrap().to_string_lossy(), l, path)); }
            }
        }
        assert!(bad.is_empty(), "broken links in the docs:\n{}", bad.join("\n"));
    }

    #[test]
    fn every_app_has_a_proper_launcher_description_and_a_picture_that_exists() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifests = crate::manifest::discover(&root.join("apps"));
        assert!(manifests.len() > 60);
        let mut bad = Vec::new();
        for m in &manifests {
            // The card may carry extra lines (a FIRMWARE choice line); the sentence is the first paragraph.
            let full = m.launcher_description();
            let d = full.split("\n\n").next().unwrap_or("").trim();
            // The whole card (the "after" line, the sentence and the firmware line) must fit the launcher's detail pane at the smaller type.
            if full.chars().count() > 320 { bad.push(format!("{}: the card text is {} characters, the detail pane takes about 320", m.id, full.chars().count())); }
            if d.chars().count() < 24 { bad.push(format!("{}: description too short ({d:?})", m.id)); }
            if d.chars().count() > 260 { bad.push(format!("{}: description of {} characters does not fit the launcher card", m.id, d.chars().count())); }
            if !(d.ends_with('.') || d.ends_with(')') || d.ends_with('!') || d.ends_with('?')) { bad.push(format!("{}: description does not end like a sentence ({d:?})", m.id)); }
            if d.to_ascii_lowercase().contains("todo") || d.contains("  ") { bad.push(format!("{}: unfinished or double-spaced description ({d:?})", m.id)); }
            if m.name.trim() != m.name || m.name.is_empty() || m.name.chars().count() > 22 { bad.push(format!("{}: name {:?} does not fit a launcher row", m.id, m.name)); }
            if let Some(f) = m.icon_file() { if !f.is_file() { bad.push(format!("{}: icon {} is missing", m.id, f.display())); } }
        }
        assert!(bad.is_empty(), "launcher text problems:\n{}", bad.join("\n"));
    }

    // ---- Generated counts -------------------------------------------------------------------------------
    // A number that depends on what is installed is written as `<!--n:KEY-->94<!--/n-->` in the docs. This test
    // recomputes every key from the manifests and fails on a stale one; `tools/gen_counts.sh` (the same test with
    // PORTAMAX_WRITE_COUNTS=1) rewrites them. Keys: total, shelved, collection, firmware, and one per category
    // (cat_instrument, cat_effect, ...).

    fn counts() -> std::collections::BTreeMap<String, usize> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifests = crate::manifest::discover(&root.join("apps"));
        let mut c = std::collections::BTreeMap::new();
        c.insert("total".to_string(), manifests.len());
        c.insert("collection".to_string(), manifests.iter().filter(|m| m.module.as_deref() == Some("collection")).count());
        c.insert("firmware".to_string(), manifests.iter().filter(|m| m.firmware.len() > 1).count());
        for m in &manifests { *c.entry(format!("cat_{}", m.category)).or_insert(0) += 1; }
        let shelved = std::fs::read_dir(root.join("attic/apps")).map(|rd| rd.flatten().filter(|e| e.path().is_dir()).count()).unwrap_or(0);
        c.insert("shelved".to_string(), shelved);
        c
    }

    /// `text` with every `<!--n:KEY-->..<!--/n-->` set to the current count; the keys it could not know are returned.
    fn with_counts(text: &str, c: &std::collections::BTreeMap<String, usize>) -> (String, Vec<String>) {
        let (open, close) = ("<!--n:", "<!--/n-->");
        let mut out = String::new();
        let mut unknown = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find(open) {
            out.push_str(&rest[..i]);
            let after = &rest[i + open.len()..];
            let (Some(k_end), Some(close_at)) = (after.find("-->"), after.find(close)) else { out.push_str(&rest[i..]); rest = ""; break };
            let key = &after[..k_end];
            match c.get(key) {
                Some(n) => out.push_str(&format!("{open}{key}-->{n}{close}")),
                None => { unknown.push(key.to_string()); out.push_str(&rest[i..i + open.len() + close_at + close.len()]); }
            }
            rest = &after[close_at + close.len()..];
        }
        out.push_str(rest);
        (out, unknown)
    }

    #[test]
    fn the_app_counts_in_the_docs_are_generated_and_current() {
        let c = counts();
        let write = std::env::var("PORTAMAX_WRITE_COUNTS").is_ok();
        let mut stale = Vec::new();
        let mut seen = 0;
        for file in markdown_files() {
            if file.file_name().is_some_and(|n| n == "AGENTS.md") { continue; }
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            seen += text.matches("<!--n:").count();
            let (new, unknown) = with_counts(&text, &c);
            let name = file.file_name().unwrap().to_string_lossy().to_string();
            for u in unknown { stale.push(format!("{name}: unknown count key {u:?} (known: {:?})", c.keys().collect::<Vec<_>>())); }
            if new != text {
                if write { std::fs::write(&file, new).unwrap(); } else { stale.push(format!("{name}: a generated app count is stale (run tools/gen_counts.sh)")); }
            }
        }
        assert!(seen >= 3, "the docs should carry generated counts (found {seen})");
        assert!(stale.is_empty(), "{}", stale.join("\n"));
    }

    // ---- Generated architecture map ---------------------------------------------------------------------
    // docs/ARCH_MAP.md and docs/arch_map.html are written by tools/gen_arch_map.py from the manifests and the
    // apps' code. This fails when an app was added or changed and the map was not regenerated; with
    // PORTAMAX_WRITE_ARCH=1 it regenerates instead. Skipped (with a note) where python3 is not installed.
    #[test]
    fn the_architecture_map_is_generated_and_current() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut cmd = std::process::Command::new("python3");
        cmd.arg(root.join("tools/gen_arch_map.py"));
        if std::env::var("PORTAMAX_WRITE_ARCH").is_err() { cmd.arg("--check"); }
        let out = match cmd.output() {
            Ok(o) => o,
            Err(e) => { eprintln!("python3 not available ({e}): architecture map not checked"); return; }
        };
        assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
}
