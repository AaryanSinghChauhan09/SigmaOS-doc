#![forbid(unsafe_code)]
//! SigmaOS-doc — manual page index & lookup.
//!
//! Scans man page dirs (/usr/share/man/manN), parses NAME sections
//! for one-line descriptions, builds a whatis index, and answers
//! lookups by command name or keyword.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ManPage {
    pub name: String,    // command name (foo.1 → foo)
    pub section: String, // "1".."8"
    pub path: PathBuf,
    pub description: String, // from NAME section
    pub compressed: bool,
}

/// Man dir layout: /usr/share/man/man1/foo.1.gz
pub fn man_dirs() -> Vec<PathBuf> {
    [
        "/usr/share/man",
        "/usr/local/share/man",
        "/usr/share/man/local",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

/// Parse a man page (possibly gzipped) — extract NAME description.
pub fn parse_manpage(path: &Path) -> Option<ManPage> {
    let fname = path.file_name()?.to_string_lossy().into_owned();
    // name.section[.gz]
    let stem = fname.trim_end_matches(".gz");
    let (name, section) = stem.rsplit_once('.')?;
    if section.len() != 1 || !section.chars().next()?.is_ascii_digit() {
        return None;
    }
    let text = if fname.ends_with(".gz") {
        // use gzip -dc via Command
        let out = std::process::Command::new("gzip")
            .args(["-dc", &path.to_string_lossy()])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout).into_owned()
    } else {
        std::fs::read_to_string(path).ok()?
    };
    let description = extract_name(&text);
    Some(ManPage {
        name: name.to_string(),
        section: section.to_string(),
        path: path.to_path_buf(),
        description,
        compressed: fname.ends_with(".gz"),
    })
}

/// Extract "NAME" section description.
/// groff format: .SH NAME then text lines; often "foo \\- do something"
fn extract_name(text: &str) -> String {
    let mut in_name = false;
    let mut collected = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line == ".SH NAME" || line == ".SH\"NAME\"" {
            in_name = true;
            continue;
        }
        if in_name {
            if line.starts_with(".SH") || line.starts_with(".SS") {
                break;
            }
            // strip groff escapes: \-, \(em, \fB etc.
            let clean = line
                .replace("\\-", "-")
                .replace("\\(em", "—")
                .replace("\\fB", "")
                .replace("\\fI", "")
                .replace("\\fR", "")
                .replace("\\\\", "\\");
            collected.push_str(clean.trim());
            collected.push(' ');
        }
    }
    // typical: "foo \\- description" → "foo - description"
    let collapsed = collected.split_whitespace().collect::<Vec<_>>().join(" ");
    // Remove leading command name if followed by -
    if let Some(rest) = collapsed.strip_prefix(|_| true) {
        let _ = rest;
    }
    // normalize "cmd - desc" → keep whole thing but trim
    collapsed.trim().to_string()
}

/// Build index: name → pages (multiple sections possible).
pub fn build_index(dirs: &[PathBuf]) -> BTreeMap<String, Vec<ManPage>> {
    let mut idx: BTreeMap<String, Vec<ManPage>> = BTreeMap::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for sect in rd.flatten() {
            let sp = sect.path();
            let sname = sect.file_name().to_string_lossy().into_owned();
            if !sname.starts_with("man") || sname.len() != 4 {
                continue;
            }
            let Ok(mrd) = std::fs::read_dir(&sp) else {
                continue;
            };
            for f in mrd.flatten() {
                let p = f.path();
                let n = p
                    .file_name()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !(n.contains('.') && (n.ends_with(".gz") || !n.contains('.'))) {
                    continue;
                }
                if let Some(mp) = parse_manpage(&p) {
                    idx.entry(mp.name.clone()).or_default().push(mp);
                }
            }
        }
    }
    // sort each name's pages by section
    for v in idx.values_mut() {
        v.sort_by(|a, b| a.section.cmp(&b.section));
    }
    idx
}

/// Lookup command name.
pub fn lookup<'a>(idx: &'a BTreeMap<String, Vec<ManPage>>, name: &str) -> Option<&'a [ManPage]> {
    idx.get(name).map(|v| v.as_slice())
}

/// Search descriptions for keyword.
pub fn search<'a>(idx: &'a BTreeMap<String, Vec<ManPage>>, kw: &str) -> Vec<&'a ManPage> {
    let kw = kw.to_lowercase();
    idx.values()
        .flatten()
        .filter(|p| {
            p.description.to_lowercase().contains(&kw) || p.name.to_lowercase().contains(&kw)
        })
        .collect()
}

/// whatis-style line: "name(section) - description"
pub fn whatis_line(p: &ManPage) -> String {
    format!("{}({}) - {}", p.name, p.section, p.description)
}

/// Count indexed pages.
pub fn count(idx: &BTreeMap<String, Vec<ManPage>>) -> usize {
    idx.values().map(|v| v.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_groff_name() {
        let t = ".TH FOO 1\n.SH NAME\nfoo \\- do foo things\n.br\n.SH SYNOPSIS\nfoo [opts]\n";
        let d = extract_name(t);
        assert!(d.contains("foo"));
        assert!(d.contains("do foo things"));
    }

    #[test]
    fn parse_uncompressed_name() {
        let d = std::env::temp_dir().join(format!("sigmaos-doc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("testcmd.1");
        std::fs::write(&p, ".TH TESTCMD 1\n.SH NAME\ntestcmd \\- a test command\n").unwrap();
        let mp = parse_manpage(&p).unwrap();
        assert_eq!(mp.name, "testcmd");
        assert_eq!(mp.section, "1");
        assert!(mp.description.contains("test command"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn index_build_live() {
        let idx = build_index(&man_dirs());
        // real systems have hundreds of pages; don't assert count
        let _ = count(&idx);
    }
}
