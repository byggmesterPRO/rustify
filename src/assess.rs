use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ENDPOINT: &str = "https://mcp.rustanything.ai/mcp";
pub const PRO_PAGE: &str = "https://rustanything.ai/pro";

#[derive(Debug, Clone, Default)]
pub struct Unit {
    pub id: String,
    pub name: String,
    pub file: String,
    pub line: u64,
    pub p: f64,
    pub child_pct: Option<f64>,
    pub ns_per_call: Option<f64>,
    pub loc: Option<u64>,
    pub portable: bool,
    pub ceiling: Option<f64>,
}

impl Unit {
    pub fn label(&self) -> String {
        format!("{} ({}:{})", self.name, self.file, self.line)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Measured {
    pub language: String,
    pub total_ms: f64,
    pub repo_pct: f64,
    pub units: Vec<Unit>,
    pub deps: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub target: String,
    pub key: String,
    pub key_draft: String,
    pub measuring: bool,
    pub scoring: bool,
    pub measured: Option<Measured>,
    pub scored: Option<Value>,
    pub preview: bool,
    pub error: String,
}

impl State {
    pub fn target(&self) -> Option<f64> {
        let t = self.target.trim().trim_end_matches(['x', 'X']);
        let t = if t.is_empty() { "1.3" } else { t };
        t.parse::<f64>().ok().filter(|t| (1.0..=100.0).contains(t))
    }
}

fn language(raw: &str) -> Option<&'static str> {
    Some(match raw.to_ascii_lowercase().as_str() {
        "ts" | "js" | "typescript" | "javascript" => "js",
        "python" => "python",
        "go" => "go",
        "java" => "java",
        "ruby" => "ruby",
        _ => return None,
    })
}

fn loc(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().filter(|l| !l.trim().is_empty()).count() as u64)
}

pub fn from_profile(report: &Value, root: &Path, workload: &[String]) -> Result<Measured, String> {
    let raw = report["language"].as_str().unwrap_or_default();
    let language = language(raw)
        .ok_or_else(|| format!("Rust Anything Pro does not score {raw:?} projects yet."))?;
    let skip: Vec<&str> = workload
        .iter()
        .filter_map(|a| Path::new(a).file_name().and_then(|n| n.to_str()))
        .collect();
    let mut units: Vec<Unit> = Vec::new();
    for h in report["hot"].as_array().into_iter().flatten() {
        let (Some(name), Some(file)) = (h["name"].as_str(), h["file"].as_str()) else {
            continue;
        };
        let file_name = Path::new(file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file);
        if h["unit"].is_null()
            || h["exported"] != true
            || skip.contains(&file_name)
            || units.iter().any(|u| u.name == name && u.file == file)
        {
            continue;
        }
        units.push(Unit {
            id: format!("u{}", units.len() + 1),
            name: name.into(),
            file: file.into(),
            line: h["line"].as_u64().unwrap_or(0),
            p: (h["total_pct"].as_f64().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0),
            child_pct: h["child_pct"].as_f64().filter(|c| *c > 0.0),
            ns_per_call: h["ns_per_call"].as_f64(),
            loc: loc(&root.join(file)),
            portable: h["portable"] == true,
            ceiling: h["ceiling"].as_f64(),
        });
        if units.len() == 200 {
            break;
        }
    }
    Ok(Measured {
        language: language.into(),
        total_ms: report["total_ms"].as_f64().unwrap_or(0.0),
        repo_pct: report["repo_pct"].as_f64().unwrap_or(0.0),
        units,
        deps: public_deps(root),
    })
}

pub fn public_deps(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(pkg) = serde_json::from_str::<Value>(&text)
        && let Some(deps) = pkg["dependencies"].as_object()
    {
        names.extend(deps.keys().cloned());
    }
    if let Ok(text) = std::fs::read_to_string(root.join("requirements.txt")) {
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with(['#', '-']) {
                continue;
            }
            let name: String = line
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join("go.mod")) {
        let mut block = false;
        for line in text.lines().map(str::trim) {
            let spec = if block {
                if line == ")" {
                    block = false;
                    continue;
                }
                line
            } else if line == "require (" {
                block = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("require ") {
                rest
            } else {
                continue;
            };
            if let Some(module) = spec.split_whitespace().next()
                && !spec.contains("// indirect")
            {
                names.push(module.into());
            }
        }
    }
    names.sort();
    names.dedup();
    names.truncate(300);
    names
}

pub fn request(m: &Measured, target: f64) -> Value {
    let units: Vec<Value> = m
        .units
        .iter()
        .map(|u| {
            let mut v = json!({ "ref": u.id, "p": (u.p * 10_000.0).round() / 10_000.0, "portable": u.portable });
            if let Some(n) = u.ns_per_call {
                v["ns_per_call"] = json!((n * 10.0).round() / 10.0);
            }
            if let Some(c) = u.child_pct {
                v["child_pct"] = json!((c * 10.0).round() / 10.0);
            }
            if let Some(l) = u.loc {
                v["loc"] = json!(l);
            }
            v
        })
        .collect();
    let deps: Vec<Value> = m
        .deps
        .iter()
        .enumerate()
        .map(|(i, name)| json!({ "ref": format!("d{}", i + 1), "name": name }))
        .collect();
    json!({
        "schema": "rust-anything/worth-it-request@1",
        "goal": "speed",
        "target": target,
        "language": m.language,
        "measurement": {
            "tier": "measured",
            "total_ms": (m.total_ms * 10.0).round() / 10.0,
            "repo_pct": (m.repo_pct * 10.0).round() / 10.0,
        },
        "units": units,
        "deps": deps,
    })
}

pub fn names(m: &Measured) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> =
        m.units.iter().map(|u| (u.id.clone(), u.label())).collect();
    for (i, d) in m.deps.iter().enumerate() {
        map.insert(format!("d{}", i + 1), d.clone());
    }
    map
}

pub fn with_names(text: &str, names: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}").map(|end| (&after[..end], end)) {
            Some((id, end)) if names.contains_key(id) => {
                out.push('`');
                out.push_str(&names[id].replace('`', "'"));
                out.push('`');
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn key_path() -> Option<PathBuf> {
    dirs::config_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("rustify/pro-key"))
}

pub fn load_key() -> String {
    key_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|k| k.trim().to_string())
        .unwrap_or_default()
}

pub fn save_key(key: &str) -> Result<(), String> {
    let path = key_path().ok_or("No settings folder is available.")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if key.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    std::fs::write(&path, key).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn score(key: &str, request: &Value) -> Result<Value, String> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "worth_it_score", "arguments": { "request": request } },
    });
    let mut response = ureq::post(ENDPOINT)
        .header("Authorization", &format!("Bearer {key}"))
        .header("Accept", "application/json, text/event-stream")
        .config()
        .http_status_as_error(false)
        .build()
        .send_json(&body)
        .map_err(|e| format!("Could not reach Rust Anything Pro: {e}"))?;
    let status = response.status().as_u16();
    let reply: Value = response
        .body_mut()
        .read_json()
        .map_err(|e| format!("Rust Anything Pro sent an unreadable reply ({status}): {e}"))?;
    if status == 401 || status == 403 {
        return Err(
            "Rust Anything Pro did not accept this key. Check it on rustanything.ai/pro.".into(),
        );
    }
    if let Some(e) = reply["error"]
        .as_str()
        .or(reply["error"]["message"].as_str())
    {
        return Err(e.to_string());
    }
    let result = &reply["result"];
    if result["isError"] == true {
        return Err(result["content"][0]["text"]
            .as_str()
            .unwrap_or("Scoring failed.")
            .to_string());
    }
    let scored = result["structuredContent"].clone();
    if scored["verdict"]["value"].is_string() {
        Ok(scored)
    } else {
        Err(format!(
            "Rust Anything Pro answered {status} without a verdict."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Value {
        json!({
            "language": "python",
            "total_ms": 953.4,
            "repo_pct": 75.0,
            "command": ["python3", "bench.py"],
            "hot": [
                { "name": "<module>", "file": "bench.py", "line": 1, "unit": "bench.py", "exported": true, "total_pct": 97.0 },
                { "name": "title_case", "file": "textkit.py", "line": 4, "unit": "textkit.py", "exported": true,
                  "total_pct": 22.0, "ns_per_call": 2756.8, "portable": true, "ceiling": 1.29 },
                { "name": "helper", "file": "textkit.py", "line": 40, "unit": null, "exported": false, "total_pct": 9.0 },
                { "name": "parse_kv", "file": "textkit.py", "line": 30, "unit": "textkit.py", "exported": true,
                  "total_pct": 12.0, "portable": false, "ceiling": 1.14 }
            ]
        })
    }

    #[test]
    fn the_request_carries_refs_and_numbers_but_never_names() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("textkit.py"),
            "def title_case(s):\n\n    return s\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("requirements.txt"),
            "# pinned\nrequests==2.32\n-e ./local\n",
        )
        .unwrap();
        let m = from_profile(
            &profile(),
            root.path(),
            &["python3".into(), "bench.py".into()],
        )
        .unwrap();
        assert_eq!(
            m.units.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(),
            ["title_case", "parse_kv"]
        );
        assert_eq!(m.units[0].loc, Some(2));
        let req = request(&m, 1.5).to_string();
        for secret in ["title_case", "parse_kv", "textkit", "bench.py"] {
            assert!(!req.contains(secret), "{secret} leaked into {req}");
        }
        assert!(
            req.contains("\"requests\"")
                && req.contains("\"u2\"")
                && req.contains("\"portable\":false")
        );
    }

    #[test]
    fn names_come_back_only_for_known_refs() {
        let m = Measured {
            units: vec![Unit {
                id: "u1".into(),
                name: "f".into(),
                file: "a.py".into(),
                line: 3,
                ..Default::default()
            }],
            deps: vec!["requests".into()],
            ..Default::default()
        };
        let text = with_names("port {{u1}} then {{d1}}, not {{u9}} or {{", &names(&m));
        assert_eq!(text, "port `f (a.py:3)` then `requests`, not {{u9}} or {{");
    }

    #[test]
    fn targets_default_to_1_3_and_reject_nonsense() {
        let at = |t: &str| {
            State {
                target: t.into(),
                ..Default::default()
            }
            .target()
        };
        assert_eq!(at(""), Some(1.3));
        assert_eq!(at("2x"), Some(2.0));
        assert_eq!(at("0.5"), None);
        assert_eq!(at("fast"), None);
    }

    #[test]
    fn go_modules_list_direct_requirements_only() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("go.mod"),
            "module x\n\nrequire github.com/a/b v1.0.0\nrequire (\n\tgithub.com/c/d v0.1.0\n\tgithub.com/e/f v1.2.0 // indirect\n)\n",
        )
        .unwrap();
        assert_eq!(
            public_deps(root.path()),
            ["github.com/a/b", "github.com/c/d"]
        );
    }
}

#[cfg(test)]
mod live {
    #[test]
    #[ignore = "needs RUSTIFY_PRO_KEY and the network"]
    fn scores_against_rust_anything_pro() {
        let key = std::env::var("RUSTIFY_PRO_KEY").unwrap();
        let m = super::Measured {
            language: "python".into(),
            total_ms: 950.0,
            repo_pct: 75.0,
            units: vec![super::Unit {
                id: "u1".into(),
                p: 0.22,
                portable: true,
                loc: Some(80),
                ..Default::default()
            }],
            deps: vec!["requests".into()],
        };
        let v = super::score(&key, &super::request(&m, 1.15)).unwrap();
        assert!(v["verdict"]["value"].is_string(), "{v}");
        assert!(super::score("rak_wrong", &super::request(&m, 1.15)).is_err());
    }
}
