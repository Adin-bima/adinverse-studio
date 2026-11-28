use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use yaml_rust2::{Yaml, YamlLoader};

use crate::gate::GateName;
use crate::studio::personas::{persona, ASSISTANT_FIELDS};

pub const STUDIO_FILE: &str = "STUDIO.md";
pub const DONE_SECTION: &str = "Definisi selesai";
pub const QA_SECTION: &str = "Alur QA";
pub const RULES_SECTION: &str = "Aturan project";
pub const MAKE_TARGETS: [&str; 8] = [
    "push",
    "open-pr",
    "merge-shared",
    "merge-release",
    "tracker-comment",
    "tracker-transition",
    "tracker-create",
    "upload-evidence",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Own,
    External,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct PoolDef {
    pub accounts: Vec<String>,
    pub env_file: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutoConfig {
    pub makefile: Option<String>,
    pub targets: Vec<String>,
    pub external: Vec<String>,
    pub external_patterns: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Frontmatter {
    pub version: u32,
    pub rules: BTreeMap<String, Vec<String>>,
    pub skills: BTreeMap<String, Vec<String>>,
    pub heavy_commands: Vec<String>,
    pub browser_commands: Vec<String>,
    pub gates: BTreeMap<String, u8>,
    pub account_pools: BTreeMap<String, PoolDef>,
    pub limits: BTreeMap<String, u8>,
    pub backend: Backend,
    pub auto: AutoConfig,
}

#[derive(Debug, Clone)]
pub struct ProjectLayer {
    pub path: PathBuf,
    pub base: PathBuf,
    pub front: Frontmatter,
    pub sections: BTreeMap<String, String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

const TOP_KEYS: [&str; 10] = [
    "version",
    "rules",
    "skills",
    "heavy_commands",
    "browser_commands",
    "gates",
    "account_pools",
    "limits",
    "backend",
    "auto",
];
const AUTO_KEYS: [&str; 4] = ["makefile", "targets", "external", "external_patterns"];

pub fn parse_studio(text: &str, path: &Path) -> ProjectLayer {
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut layer = ProjectLayer {
        path: path.to_path_buf(),
        base,
        front: Frontmatter::default(),
        sections: BTreeMap::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    let lines: Vec<&str> = text.lines().collect();
    let has_open = lines.first().is_some_and(|l| l.trim_end() == "---");
    let mut body_start = 0;
    if !has_open {
        layer.errors.push("frontmatter tidak ada".into());
    } else {
        match lines.iter().skip(1).position(|l| l.trim_end() == "---") {
            None => layer.errors.push("frontmatter tidak ditutup '---'".into()),
            Some(i) => {
                let yaml = lines[1..=i].join("\n");
                body_start = i + 2;
                read_frontmatter(&yaml, &mut layer);
            }
        }
    }
    layer.sections = split_sections(&lines[body_start.min(lines.len())..]);
    if !layer.sections.contains_key(DONE_SECTION) {
        layer.warnings.push(format!(
            "bagian '## {DONE_SECTION}' tidak ada (mode full auto tidak bisa dipakai)"
        ));
    }
    layer
}

fn split_sections(lines: &[&str]) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let mut fenced = false;
    let flush = |cur: Option<(String, Vec<&str>)>, out: &mut BTreeMap<String, String>| {
        if let Some((name, body)) = cur {
            out.insert(name, body.join("\n").trim().to_string());
        }
    };
    for line in lines {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced {
            if let Some(title) = line.strip_prefix("## ") {
                flush(current.take(), &mut out);
                current = Some((title.trim().to_string(), Vec::new()));
                continue;
            }
        }
        if let Some((_, body)) = current.as_mut() {
            body.push(line);
        }
    }
    flush(current, &mut out);
    out
}

fn yaml_to_json(y: &Yaml) -> Result<Value, String> {
    Ok(match y {
        Yaml::Null => Value::Null,
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Integer(i) => {
            if *i >= 0 {
                Value::from(*i as u64)
            } else {
                Value::from(*i)
            }
        }
        Yaml::Real(r) => r
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| format!("angka tidak valid: {r}"))?,
        Yaml::String(s) => Value::String(s.clone()),
        Yaml::Array(items) => {
            Value::Array(items.iter().map(yaml_to_json).collect::<Result<_, _>>()?)
        }
        Yaml::Hash(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let Yaml::String(key) = k else {
                    return Err("kunci map harus berupa teks".into());
                };
                out.insert(key.clone(), yaml_to_json(v)?);
            }
            Value::Object(out)
        }
        _ => return Err("nilai YAML tidak didukung".into()),
    })
}

fn read_frontmatter(yaml: &str, layer: &mut ProjectLayer) {
    let docs = match YamlLoader::load_from_str(yaml) {
        Ok(d) => d,
        Err(e) => {
            let line = e.marker().line() + 1;
            layer.errors.push(format!("frontmatter: {} (baris {line})", e.info()));
            return;
        }
    };
    let value = match docs.first() {
        None | Some(Yaml::Null) => return,
        Some(y) => match yaml_to_json(y) {
            Ok(v) => v,
            Err(e) => {
                layer.errors.push(format!("frontmatter: {e}"));
                return;
            }
        },
    };
    let Value::Object(map) = value else {
        layer.errors.push("frontmatter: harus berupa map".into());
        return;
    };
    let mut v = Validator { errors: Vec::new(), front: Frontmatter::default() };
    v.run(&map);
    layer.errors.extend(v.errors);
    layer.front = v.front;
}

struct Validator {
    errors: Vec<String>,
    front: Frontmatter,
}

pub(crate) fn is_name(s: &str, max: usize, extra: &[char]) -> bool {
    let mut chars = s.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    first_ok
        && s.len() <= max
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || extra.contains(&c))
}

fn escapes_base(p: &str) -> bool {
    let path = Path::new(p);
    if path.is_absolute() || p.starts_with('/') || p.starts_with('\\') {
        return true;
    }
    let mut depth = 0i32;
    for c in path.components() {
        match c {
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            Component::Normal(_) => depth += 1,
            Component::Prefix(_) | Component::RootDir => return true,
            Component::CurDir => {}
        }
    }
    false
}

impl Validator {
    fn err(&mut self, msg: String) {
        self.errors.push(msg);
    }

    fn strings(&mut self, key: &str, v: &Value) -> Vec<String> {
        match v {
            Value::Null => Vec::new(),
            Value::Array(items) => {
                let mut out = Vec::new();
                for it in items {
                    match it {
                        Value::String(s) => out.push(s.clone()),
                        _ => self.err(format!("{key}: item harus berupa teks")),
                    }
                }
                out
            }
            _ => {
                self.err(format!("{key}: harus berupa daftar teks"));
                Vec::new()
            }
        }
    }

    fn object<'a>(&mut self, key: &str, v: &'a Value) -> Option<&'a Map<String, Value>> {
        match v {
            Value::Null => None,
            Value::Object(m) => Some(m),
            _ => {
                self.err(format!("{key}: harus berupa map"));
                None
            }
        }
    }

    fn run(&mut self, map: &Map<String, Value>) {
        for k in map.keys() {
            if !TOP_KEYS.contains(&k.as_str()) {
                self.err(format!("frontmatter: kunci tidak dikenal: {k}"));
            }
        }
        if let Some(v) = map.get("version") {
            match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                Some(n) => self.front.version = n,
                None => self.err("version: harus bilangan bulat".into()),
            }
        }
        if let Some(v) = map.get("rules") {
            self.front.rules = self.persona_paths("rules", v, true);
        }
        if let Some(v) = map.get("skills") {
            self.front.skills = self.persona_paths("skills", v, false);
        }
        for key in ["heavy_commands", "browser_commands"] {
            if let Some(v) = map.get(key) {
                let list = self.strings(key, v);
                if list.iter().any(|p| p.trim().is_empty()) {
                    self.err(format!("{key}: pola kosong"));
                }
                if key == "heavy_commands" {
                    self.front.heavy_commands = list;
                } else {
                    self.front.browser_commands = list;
                }
            }
        }
        if let Some(v) = map.get("gates") {
            self.gates(v);
        }
        if let Some(v) = map.get("account_pools") {
            self.pools(v);
        }
        if let Some(v) = map.get("limits") {
            self.limits(v);
        }
        if let Some(v) = map.get("backend") {
            match v.as_str() {
                Some("own") => self.front.backend = Backend::Own,
                Some("external") => self.front.backend = Backend::External,
                _ => self.err("backend: harus 'own' atau 'external'".into()),
            }
        }
        if let Some(v) = map.get("auto") {
            self.auto(v);
        }
    }

    fn persona_paths(&mut self, key: &str, v: &Value, check_paths: bool) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        let Some(m) = self.object(key, v) else { return out };
        for (k, list) in m {
            if k != "all" && persona(k).is_none() {
                self.err(format!("{key}: persona tidak dikenal: {k}"));
                continue;
            }
            let items = self.strings(key, list);
            if check_paths {
                for p in &items {
                    if escapes_base(p) {
                        self.err(format!("{key}: path di luar folder project: {p}"));
                    }
                }
            }
            out.insert(k.clone(), items);
        }
        out
    }

    fn slot(&mut self, key: &str, name: &str, v: &Value) -> Option<u8> {
        match v.as_u64() {
            Some(n) if n <= 10 => Some(n as u8),
            _ => {
                self.err(format!("{key}: slot {name} harus 0 sampai 10"));
                None
            }
        }
    }

    fn gates(&mut self, v: &Value) {
        let Some(m) = self.object("gates", v) else { return };
        for (k, val) in m {
            let ok = GateName::parse(k)
                .map(|g| g != GateName::heavy() && g != GateName::browser() && !g.is_assistant())
                .unwrap_or(false);
            if !ok {
                self.err(format!("gates: gate tidak valid: {k}"));
                continue;
            }
            if let Some(n) = self.slot("gates", k, val) {
                self.front.gates.insert(k.clone(), n);
            }
        }
    }

    fn limits(&mut self, v: &Value) {
        let Some(m) = self.object("limits", v) else { return };
        for (k, val) in m {
            if !ASSISTANT_FIELDS.contains(&k.as_str()) {
                self.err(format!("limits: bidang tidak valid: {k}"));
                continue;
            }
            if let Some(n) = self.slot("limits", k, val) {
                self.front.limits.insert(k.clone(), n);
            }
        }
    }

    fn pools(&mut self, v: &Value) {
        let Some(m) = self.object("account_pools", v) else { return };
        for (name, def) in m {
            if !is_name(name, 32, &['_', '-']) {
                self.err(format!("account_pools: nama pool tidak valid: {name}"));
                continue;
            }
            let Some(d) = self.object("account_pools", def) else {
                self.err(format!("account_pools: pool {name} kosong"));
                continue;
            };
            let mut pool = PoolDef::default();
            for k in d.keys() {
                if k != "accounts" && k != "env_file" {
                    self.err(format!("account_pools: kunci tidak dikenal di pool {name}: {k}"));
                }
            }
            let accounts = d.get("accounts").map(|a| self.strings("account_pools", a)).unwrap_or_default();
            if accounts.is_empty() {
                self.err(format!("account_pools: pool {name} tanpa akun"));
            }
            for (i, a) in accounts.iter().enumerate() {
                let bad = a.is_empty() || a.chars().count() > 64 || a.chars().any(char::is_control);
                if bad {
                    self.err(format!("account_pools: akun tidak valid di pool {name}"));
                } else if accounts[..i].contains(a) {
                    self.err(format!("account_pools: akun ganda di pool {name}: {a}"));
                }
            }
            pool.accounts = accounts;
            match d.get("env_file") {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) => pool.env_file = Some(s.clone()),
                Some(_) => self.err(format!("account_pools: env_file pool {name} harus teks")),
            }
            self.front.account_pools.insert(name.clone(), pool);
        }
    }

    fn auto(&mut self, v: &Value) {
        let Some(m) = self.object("auto", v) else { return };
        for k in m.keys() {
            if !AUTO_KEYS.contains(&k.as_str()) {
                self.err(format!("frontmatter: kunci tidak dikenal: auto.{k}"));
            }
        }
        let mut auto = AutoConfig::default();
        match m.get("makefile") {
            None | Some(Value::Null) => {}
            Some(Value::String(p)) => {
                if escapes_base(p) {
                    self.err(format!("auto.makefile: path di luar folder project: {p}"));
                }
                auto.makefile = Some(p.clone());
            }
            Some(_) => self.err("auto.makefile: harus teks".into()),
        }
        if let Some(t) = m.get("targets") {
            auto.targets = self.strings("auto.targets", t);
            for t in &auto.targets {
                if !is_name(t, 32, &['-']) || MAKE_TARGETS.contains(&t.as_str()) {
                    self.err(format!("auto.targets: target tidak valid: {t}"));
                }
            }
        }
        if let Some(e) = m.get("external") {
            auto.external = self.strings("auto.external", e);
            for t in &auto.external {
                if !MAKE_TARGETS.contains(&t.as_str()) && !auto.targets.contains(t) {
                    self.err(format!("auto.external: target tidak dikenal: {t}"));
                }
            }
        }
        if let Some(p) = m.get("external_patterns") {
            auto.external_patterns = self.strings("auto.external_patterns", p);
            if auto.external_patterns.iter().any(|p| p.trim().is_empty()) {
                self.err("auto.external_patterns: pola kosong".into());
            }
        }
        self.front.auto = auto;
    }
}

impl ProjectLayer {
    pub fn rules_for(&self, persona: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for key in ["all", persona] {
            if key == persona && persona == "all" && !out.is_empty() {
                break;
            }
            for p in self.front.rules.get(key).into_iter().flatten() {
                out.push(self.base.join(p));
            }
        }
        out
    }

    pub fn skills_for(&self, persona: &str) -> Vec<String> {
        let mut out = Vec::new();
        for key in ["all", persona] {
            if key == persona && persona == "all" && !out.is_empty() {
                break;
            }
            out.extend(self.front.skills.get(key).cloned().unwrap_or_default());
        }
        out
    }

    pub fn has_done_definition(&self) -> bool {
        self.sections.get(DONE_SECTION).is_some_and(|s| !s.is_empty())
    }

    pub fn heavy_patterns(&self) -> &[String] {
        &self.front.heavy_commands
    }

    pub fn browser_patterns(&self) -> &[String] {
        &self.front.browser_commands
    }

    pub fn external_targets(&self) -> Vec<String> {
        let mut out: Vec<String> = MAKE_TARGETS.iter().map(|s| s.to_string()).collect();
        for t in &self.front.auto.targets {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        out
    }

    pub fn makefile_path(&self) -> Option<PathBuf> {
        self.front.auto.makefile.as_ref().map(|p| self.base.join(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> ProjectLayer {
        parse_studio(text, Path::new("/proj/STUDIO.md"))
    }

    fn with_front(front: &str) -> ProjectLayer {
        parse(&format!("---\n{front}\n---\n## Definisi selesai\nOk.\n"))
    }

    fn one_error(front: &str, expect: &str) {
        let l = with_front(front);
        assert_eq!(l.errors.len(), 1, "{front}: {:?}", l.errors);
        assert!(l.errors[0].starts_with(expect), "{front}: {:?}", l.errors);
    }

    const FULL: &str = "---
version: 1
rules:
  all: [docs/agent/umum.md]
  senior-fe: [docs/agent/fe.md]
skills:
  senior-qa: [qa-test]
heavy_commands: [\"pnpm exec vitest\", \"cargo test\"]
gates: { docker: 1 }
account_pools:
  admin: { accounts: [ADMIN1, ADMIN2], env_file: .env.qa }
limits: { fe: 4 }
backend: external
auto: { makefile: ops/studio.mk, external: [push], external_patterns: [\"git push\"] }
---
# Project contoh
## Definisi selesai
Lolos review dan QA internal.
## Alur QA
Env lokal.
";

    #[test]
    fn parses_full_example() {
        let l = parse(FULL);
        assert!(l.errors.is_empty(), "{:?}", l.errors);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(
            l.rules_for("senior-fe"),
            vec![PathBuf::from("/proj/docs/agent/umum.md"), PathBuf::from("/proj/docs/agent/fe.md")]
        );
        assert_eq!(l.skills_for("senior-qa"), vec!["qa-test".to_string()]);
        assert_eq!(l.front.backend, Backend::External);
        assert_eq!(l.sections["Definisi selesai"], "Lolos review dan QA internal.");
        assert_eq!(l.sections["Alur QA"], "Env lokal.");
        assert!(l.has_done_definition());
        assert_eq!(l.front.gates["docker"], 1);
        assert_eq!(l.front.limits["fe"], 4);
        assert_eq!(l.front.account_pools["admin"].accounts, ["ADMIN1", "ADMIN2"]);
        assert_eq!(l.front.account_pools["admin"].env_file.as_deref(), Some(".env.qa"));
        assert_eq!(l.heavy_patterns(), ["pnpm exec vitest", "cargo test"]);
        assert_eq!(l.front.auto.external_patterns, ["git push"]);
    }

    #[test]
    fn broken_frontmatter_is_reported() {
        let l = parse("---\nversion: 1\n## Definisi selesai\nOk.\n");
        assert!(l.errors.contains(&"frontmatter tidak ditutup '---'".to_string()), "{:?}", l.errors);
        let l = with_front("rules: [");
        assert_eq!(l.errors.len(), 1);
        assert!(l.errors[0].starts_with("frontmatter:"), "{:?}", l.errors);
        let l = parse("# Judul\n## Definisi selesai\nOk.\n");
        assert_eq!(l.errors, vec!["frontmatter tidak ada".to_string()]);
        assert_eq!(l.sections["Definisi selesai"], "Ok.");
    }

    #[test]
    fn unknown_and_invalid_keys() {
        one_error("rule: x", "frontmatter: kunci tidak dikenal: rule");
        one_error("rules: {senior-xx: [a]}", "rules: persona tidak dikenal: senior-xx");
        one_error("rules: {all: [../luar.md]}", "rules: path di luar folder project: ../luar.md");
        one_error("rules: {all: [/etc/x.md]}", "rules: path di luar folder project: /etc/x.md");
        one_error("gates: {heavy: 1}", "gates: gate tidak valid: heavy");
        one_error("gates: {\"assistant:fe\": 1}", "gates: gate tidak valid: assistant:fe");
        one_error("gates: {docker: 11}", "gates: slot docker harus 0 sampai 10");
        one_error("limits: {designer: 1}", "limits:");
        one_error("limits: {fe: 11}", "limits: slot fe harus 0 sampai 10");
        one_error("account_pools: {Admin: {accounts: [A]}}", "account_pools:");
        one_error("account_pools: {admin: {accounts: [A, A]}}", "account_pools:");
        one_error("heavy_commands: [\"\"]", "heavy_commands: pola kosong");
        one_error("browser_commands: [\" \"]", "browser_commands: pola kosong");
        one_error("auto: {external_patterns: [\"\"]}", "auto.external_patterns: pola kosong");
        one_error("auto: {external: [\"Push!\"]}", "auto.external: target tidak dikenal: Push!");
        one_error("auto: {target: [x]}", "frontmatter: kunci tidak dikenal: auto.target");
    }

    #[test]
    fn auto_targets_and_external() {
        let l = with_front(
            "auto: {makefile: ops/studio.mk, targets: [deploy-preview], external: [push, deploy-preview]}",
        );
        assert!(l.errors.is_empty(), "{:?}", l.errors);
        let t = l.external_targets();
        assert_eq!(t.len(), 9);
        assert_eq!(&t[..8], &MAKE_TARGETS);
        assert_eq!(t.last().unwrap(), "deploy-preview");
        assert_eq!(l.makefile_path(), Some(PathBuf::from("/proj/ops/studio.mk")));
        one_error("auto: {external: [deploy]}", "auto.external: target tidak dikenal: deploy");
        one_error("auto: {targets: [push]}", "auto.targets: target tidak valid: push");
        one_error("auto: {makefile: ../x.mk}", "auto.makefile: path di luar folder project: ../x.mk");
    }

    #[test]
    fn missing_done_section_is_warning() {
        let l = parse("---\nversion: 1\n---\n## Alur QA\nx\n");
        assert!(l.errors.is_empty());
        assert_eq!(l.warnings.len(), 1);
        assert!(!l.has_done_definition());
    }
}
