use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
) -> PersonaDef {
    PersonaDef { id, label, role, field, senior, default_model, description, body: "" }
}

pub static PERSONAS: &[PersonaDef] = &[
    def("orchestrator", "Orchestrator", Role::Orchestrator, None, None, "opus",
        "Memecah tugas, mendelegasikan ke senior, dan menjaga alur kerja tim."),
    def("senior-product", "Senior Product", Role::Senior, Some("product"), None, "opus",
        "Memegang kebutuhan produk, kriteria penerimaan, dan prioritas."),
    def("senior-designer", "Senior Designer", Role::Senior, Some("designer"), None, "opus",
        "Memegang desain antarmuka, pola interaksi, dan konsistensi visual."),
    def("senior-be", "Senior BE", Role::Senior, Some("be"), None, "opus",
        "Memegang desain dan implementasi backend serta kontrak API."),
    def("senior-fe", "Senior FE", Role::Senior, Some("fe"), None, "opus",
        "Memegang implementasi frontend dan kualitas antarmuka."),
    def("senior-qa", "Senior QA", Role::Senior, Some("qa"), None, "opus",
        "Memegang strategi pengujian dan verifikasi hasil kerja."),
    def("product-research", "Asisten Riset", Role::Assistant, Some("product"), Some("senior-product"), "haiku",
        "Mengumpulkan informasi dan merangkum temuan untuk senior product."),
    def("product-writer", "Asisten Penulis", Role::Assistant, Some("product"), Some("senior-product"), "sonnet",
        "Menulis dokumen produk, kriteria penerimaan, dan catatan rilis."),
    def("be-assistant", "Asisten BE", Role::Assistant, Some("be"), Some("senior-be"), "sonnet",
        "Mengerjakan tugas backend yang didelegasikan senior BE."),
    def("fe-assistant", "Asisten FE", Role::Assistant, Some("fe"), Some("senior-fe"), "sonnet",
        "Mengerjakan tugas frontend yang didelegasikan senior FE."),
    def("qa-assistant", "Asisten QA", Role::Assistant, Some("qa"), Some("senior-qa"), "sonnet",
        "Menjalankan pengujian yang didelegasikan senior QA."),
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
}
