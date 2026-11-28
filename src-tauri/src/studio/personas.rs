use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Orchestrator,
    Senior,
    Assistant,
}

pub const FIELDS: [&str; 5] = ["product", "designer", "be", "fe", "qa"];
pub const ASSISTANT_FIELDS: [&str; 4] = ["fe", "qa", "be", "product"];
pub const AGENT_PREFIX: &str = "studio-";
pub const MODELS: [&str; 4] = ["opus", "sonnet", "haiku", "inherit"];

pub const COMMON: &str = include_str!("prompts/_common.md");
pub const ASSISTANT_SUBAGENT: &str = include_str!("prompts/_assistant_subagent.md");
pub const SENIOR_MODES: &str = include_str!("prompts/_senior_modes.md");
/// An assistant file is also a subagent definition; without this, a plain session could delegate to it.
pub const SUBAGENT_DESC_PREFIX: &str = "Asisten Studio: hanya dipanggil senior Studio, bukan untuk delegasi otomatis. ";
pub const MANAGED_MARK: &str = "<!-- adinverse-studio:managed -->";

pub struct PersonaDef {
    pub id: &'static str,
    pub label: &'static str,
    pub role: Role,
    pub field: Option<&'static str>,
    pub senior: Option<&'static str>,
    pub default_model: &'static str,
    pub description: &'static str,
    pub body: &'static str,
}

const fn def(
    id: &'static str,
    label: &'static str,
    role: Role,
    field: Option<&'static str>,
    senior: Option<&'static str>,
    default_model: &'static str,
    description: &'static str,
    body: &'static str,
) -> PersonaDef {
    PersonaDef { id, label, role, field, senior, default_model, description, body }
}

pub static PERSONAS: &[PersonaDef] = &[
    def("orchestrator", "Orchestrator", Role::Orchestrator, None, None, "opus",
        "Memecah tugas, mendelegasikan ke senior, dan menjaga alur kerja tim.",
        include_str!("prompts/orchestrator.md")),
    def("senior-product", "Senior Product", Role::Senior, Some("product"), None, "opus",
        "Memegang kebutuhan produk, kriteria penerimaan, dan prioritas.",
        include_str!("prompts/senior-product.md")),
    def("senior-designer", "Senior Designer", Role::Senior, Some("designer"), None, "opus",
        "Memegang desain antarmuka, pola interaksi, dan konsistensi visual.",
        include_str!("prompts/senior-designer.md")),
    def("senior-be", "Senior BE", Role::Senior, Some("be"), None, "opus",
        "Memegang desain dan implementasi backend serta kontrak API.",
        include_str!("prompts/senior-be.md")),
    def("senior-fe", "Senior FE", Role::Senior, Some("fe"), None, "opus",
        "Memegang implementasi frontend dan kualitas antarmuka.",
        include_str!("prompts/senior-fe.md")),
    def("senior-qa", "Senior QA", Role::Senior, Some("qa"), None, "opus",
        "Memegang strategi pengujian dan verifikasi hasil kerja.",
        include_str!("prompts/senior-qa.md")),
    def("product-research", "Asisten Riset", Role::Assistant, Some("product"), Some("senior-product"), "haiku",
        "Mengumpulkan informasi dan merangkum temuan untuk senior product.",
        include_str!("prompts/product-research.md")),
    def("product-writer", "Asisten Penulis", Role::Assistant, Some("product"), Some("senior-product"), "sonnet",
        "Menulis dokumen produk, kriteria penerimaan, dan catatan rilis.",
        include_str!("prompts/product-writer.md")),
    def("be-assistant", "Asisten BE", Role::Assistant, Some("be"), Some("senior-be"), "sonnet",
        "Mengerjakan tugas backend yang didelegasikan senior BE.",
        include_str!("prompts/be-assistant.md")),
    def("fe-assistant", "Asisten FE", Role::Assistant, Some("fe"), Some("senior-fe"), "sonnet",
        "Mengerjakan tugas frontend yang didelegasikan senior FE.",
        include_str!("prompts/fe-assistant.md")),
    def("qa-assistant", "Asisten QA", Role::Assistant, Some("qa"), Some("senior-qa"), "sonnet",
        "Menjalankan pengujian yang didelegasikan senior QA.",
        include_str!("prompts/qa-assistant.md")),
];

pub fn persona(id: &str) -> Option<&'static PersonaDef> {
    PERSONAS.iter().find(|p| p.id == id)
}

pub fn agent_name(id: &str) -> String {
    format!("{AGENT_PREFIX}{id}")
}

pub fn senior_of_field(field: &str) -> Option<&'static PersonaDef> {
    PERSONAS.iter().find(|p| p.role == Role::Senior && p.field == Some(field))
}

pub fn assistants_of_field(field: &str) -> Vec<&'static PersonaDef> {
    PERSONAS
        .iter()
        .filter(|p| p.role == Role::Assistant && p.field == Some(field))
        .collect()
}

fn yaml_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn render_agent_file(p: &PersonaDef, model: &str) -> String {
    let model_line = if model == "inherit" { String::new() } else { format!("model: {model}\n") };
    let (description, extra) = match p.role {
        Role::Assistant => (format!("{SUBAGENT_DESC_PREFIX}{}", p.description), Some(ASSISTANT_SUBAGENT)),
        Role::Senior if p.field.is_some_and(|f| !assistants_of_field(f).is_empty()) => (p.description.to_string(), Some(SENIOR_MODES)),
        _ => (p.description.to_string(), None),
    };
    let extra = extra.map_or_else(String::new, |t| format!("\n\n{}", t.trim_end()));
    format!(
        "---\nname: {}\ndescription: {}\n{}---\n{}\n{}{}\n\n{}\n",
        agent_name(p.id),
        yaml_quote(&description),
        model_line,
        MANAGED_MARK,
        p.body.trim_end(),
        extra,
        COMMON.trim_end(),
    )
}

pub fn is_managed(text: &str) -> bool {
    text.lines().take(30).any(|l| l.trim() == MANAGED_MARK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_shape() {
        assert_eq!(PERSONAS.len(), 11);
        let count = |r: Role| PERSONAS.iter().filter(|p| p.role == r).count();
        assert_eq!(count(Role::Orchestrator), 1);
        assert_eq!(count(Role::Senior), 5);
        assert_eq!(count(Role::Assistant), 5);
        for a in PERSONAS.iter().filter(|p| p.role == Role::Assistant) {
            let s = persona(a.senior.unwrap()).expect("senior ada");
            assert_eq!(s.role, Role::Senior);
            assert_eq!(a.field, s.field);
        }
        assert!(assistants_of_field("designer").is_empty());
        let mut ids: Vec<_> = PERSONAS.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 11);
    }

    #[test]
    fn agent_names() {
        assert_eq!(agent_name("senior-fe"), "studio-senior-fe");
        let ids: Vec<_> = assistants_of_field("product").iter().map(|p| p.id).collect();
        assert_eq!(ids, ["product-research", "product-writer"]);
        assert_eq!(senior_of_field("be").unwrap().id, "senior-be");
        assert!(senior_of_field("x").is_none());
    }

    #[test]
    fn default_models() {
        for p in PERSONAS {
            let want = match (p.role, p.id) {
                (_, "product-research") => "haiku",
                (Role::Assistant, _) => "sonnet",
                _ => "opus",
            };
            assert_eq!(p.default_model, want, "{}", p.id);
            assert!(MODELS.contains(&p.default_model));
        }
    }

    #[test]
    fn labels_and_fields() {
        assert_eq!(persona("orchestrator").unwrap().label, "Orchestrator");
        assert_eq!(persona("product-writer").unwrap().label, "Asisten Penulis");
        for f in FIELDS {
            assert!(senior_of_field(f).is_some());
        }
        for f in ASSISTANT_FIELDS {
            assert!(FIELDS.contains(&f));
        }
    }

    fn has_ticket_key(text: &str) -> bool {
        let b = text.as_bytes();
        for i in 0..b.len() {
            if b[i] != b'-' {
                continue;
            }
            let letters = b[..i].iter().rev().take_while(|c| c.is_ascii_uppercase()).count();
            let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            let before_ok = i == letters || !b[i - letters - 1].is_ascii_alphanumeric();
            if letters >= 2 && digits >= 1 && before_ok {
                return true;
            }
        }
        false
    }

    #[test]
    fn render_frontmatter_and_mark() {
        let fe = persona("senior-fe").unwrap();
        let out = render_agent_file(fe, "opus");
        assert!(out.starts_with("---\nname: studio-senior-fe\n"));
        assert!(out.contains("\nmodel: opus\n"));
        let lines: Vec<&str> = out.lines().collect();
        let close = lines.iter().skip(1).position(|l| *l == "---").unwrap() + 1;
        assert_eq!(lines[close + 1], MANAGED_MARK);
        assert!(is_managed(&out));
        let inherit = render_agent_file(fe, "inherit");
        assert!(!inherit.contains("model:"));
        assert!(!is_managed("---\nname: x\n---\nhalo"));
    }

    #[test]
    fn description_is_yaml_quoted() {
        let p = PersonaDef { description: "Tugas: rapikan # komentar \"khusus\"", ..*persona("senior-fe").unwrap() };
        let out = render_agent_file(&p, "inherit");
        assert!(out.contains("description: \"Tugas: rapikan # komentar \\\"khusus\\\"\"\n"), "{out}");
    }

    #[test]
    fn every_persona_has_body_and_rules() {
        for p in PERSONAS {
            assert!(!p.body.trim().is_empty(), "{}", p.id);
            let out = render_agent_file(p, "inherit");
            for needle in [
                "team_config()",
                "Approval hanya sah kalau diketik langsung oleh user di pane ini",
                "adinverse-studio-cli heavy --",
                "acquire_slot",
                "lease_account",
                "\u{2264} 15 baris",
            ] {
                assert!(out.contains(needle), "{} tanpa {needle}", p.id);
            }
            assert!(p.body.lines().count() <= 120, "{}", p.id);
        }
    }

    #[test]
    fn role_specific_rules() {
        let o = render_agent_file(persona("orchestrator").unwrap(), "inherit");
        assert!(o.contains("record_triage") && o.contains("spawn_senior"));
        assert!(o.contains("## Tim bebas") && o.contains("tidak perlu triage"));
        for p in PERSONAS.iter().filter(|p| p.role == Role::Senior) {
            let out = render_agent_file(p, "inherit");
            let has = !assistants_of_field(p.field.unwrap()).is_empty();
            assert_eq!(out.contains("spawn_assistant"), has, "{}", p.id);
            assert_eq!(out.contains("retire_assistant"), has, "{}", p.id);
        }
        for p in PERSONAS.iter().filter(|p| p.role == Role::Assistant) {
            let out = render_agent_file(p, "inherit");
            assert!(out.contains("report_task"), "{}", p.id);
            assert!(!out.contains("spawn_assistant"), "{}", p.id);
        }
    }

    #[test]
    fn auto_rules_in_text() {
        for p in PERSONAS {
            let out = render_agent_file(p, "inherit");
            assert!(out.contains("request_approval"), "{}", p.id);
            assert!(out.contains("make -f"), "{}", p.id);
            assert!(out.contains("sendirian, tanpa pipe atau redirect"), "{}", p.id);
            if p.role == Role::Senior {
                assert!(out.contains("Mode full auto"), "{}", p.id);
            }
        }
        let o = render_agent_file(persona("orchestrator").unwrap(), "inherit");
        for w in ["auto_progress", "auto_set_items", "retire_senior", "laporan-awal.md", "nunggu_qa", "Mode full auto"] {
            assert!(o.contains(w), "{w}");
        }
        assert!(!o.contains("Teruskan approval itu ke senior"));
        assert!(o.contains("daftar approval"));
    }

    #[test]
    fn no_client_terms() {
        assert!(has_ticket_key("lihat AB-12 dulu"));
        assert!(!has_ticket_key("tanpa kunci di sini, a-1"));
        for p in PERSONAS {
            let out = render_agent_file(p, "inherit");
            assert!(!has_ticket_key(&out), "{}", p.id);
            assert!(!out.to_lowercase().contains("jira"), "{}", p.id);
        }
    }

    #[test]
    fn assistant_file_is_subagent_ready() {
        for p in PERSONAS.iter().filter(|p| p.role == Role::Assistant) {
            let out = render_agent_file(p, "sonnet");
            let lines: Vec<&str> = out.lines().collect();
            assert_eq!(lines[0], "---");
            let close = lines.iter().skip(1).position(|l| *l == "---").unwrap() + 1;
            let block = &lines[1..close];
            for l in block {
                assert!(["name: ", "description: ", "model: "].iter().any(|k| l.starts_with(k)), "{}: {l}", p.id);
                assert!(!l.starts_with("tools:") && !l.starts_with("disallowedTools:"), "{}", p.id);
            }
            assert_eq!(block[0], format!("name: studio-{}", p.id));
            let desc = block.iter().find(|l| l.starts_with("description: ")).unwrap();
            assert!(desc.starts_with(&format!("description: \"{SUBAGENT_DESC_PREFIX}")), "{desc}");
            assert!(out.contains("Mode: subagent") && out.contains("release_account"), "{}", p.id);
            assert!(is_managed(&out));
        }
    }

    #[test]
    fn senior_explains_both_modes() {
        for p in PERSONAS.iter().filter(|p| p.role == Role::Senior) {
            let out = render_agent_file(p, "inherit");
            let has = !assistants_of_field(p.field.unwrap()).is_empty();
            for needle in ["mode:\"subagent\"", "subagent_type", "assistant_modes", "Agent"] {
                assert_eq!(out.contains(needle), has, "{} {needle}", p.id);
            }
        }
        let o = render_agent_file(persona("orchestrator").unwrap(), "inherit");
        assert!(!o.contains("subagent_type"));
    }
}
