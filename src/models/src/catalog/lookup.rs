//! Read-only queries. All package tables and manifest keys are private to
//! the catalog, including fallback roles and the choice of call namespace.
use super::*;
impl Catalog {
    pub fn bundled() -> &'static Self {
        &API
    }
    pub fn defaults(&self, module: &str) -> Vec<&str> {
        self.defaults
            .get(module)
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
    pub fn imports<'a>(&'a self, module: &str, name: &'a str) -> Vec<&'a str> {
        self.tags.get(module).and_then(|d| d.get(name)).map_or_else(
            || vec![name],
            |group| group.iter().map(String::as_str).collect(),
        )
    }
    pub fn topic_block(&self, key: &str) -> Option<TopicBlock> {
        self.topic_blocks.get(key).copied()
    }
    pub fn scalar_input(&self, key: &str) -> Option<ScalarInput> {
        self.scalar_inputs.get(key).copied()
    }
    pub fn model(&self, key: &str, method: bool) -> Option<Model> {
        let entries = if method {
            &self.method_models
        } else {
            &self.function_models
        };
        entries.get(key).copied()
    }
    pub fn behavior(&self, key: &str) -> Option<Behavior> {
        self.behaviors.get(key).copied()
    }
    pub fn role(&self, class: &str) -> Option<&str> {
        let (group, path) = class.split_once("::")?;
        let (_, leaf) = path.rsplit_once("::")?;
        self.roles
            .get(&format!("{group}::*::{leaf}"))
            .map(String::as_str)
    }
    pub fn function(&self, key: &str) -> Option<&Contract> {
        let (package, name) = key.rsplit_once("::")?;
        self.functions.get(package)?.get(name)
    }
    pub fn method(&self, owner: &str, key: &str) -> Option<&Contract> {
        self.methods.get(owner)?.get(key)
    }
    pub fn callback_table(&self, owner: &str, key: &str) -> Option<&Callback> {
        self.callback_tables.get(owner)?.get(key)
    }
    pub fn listener(&self, owner: &str, key: &str) -> Option<&Callback> {
        self.listeners.get(owner)?.get(key)
    }
    pub fn parameters(&self, owner: &str, key: &str) -> Option<&Vec<String>> {
        self.parameters.get(owner)?.get(key)
    }
    pub fn field(&self, owner: &str, key: &str) -> Option<&String> {
        self.fields.get(owner)?.get(key)
    }
    pub fn predicate(&self, owner: &str, key: &str) -> Option<&String> {
        self.predicates.get(owner)?.get(key)
    }
    pub fn guarded_field(&self, owner: &str, key: &str) -> Option<&Contract> {
        self.guarded_fields.get(owner)?.get(key)
    }
    pub fn named(&self, owner: &str, key: &str) -> Option<&String> {
        self.named.get(owner)?.get(key)
    }
    pub fn builtin(&self, key: &str) -> Option<&Contract> {
        self.builtins.get(key)
    }
    pub fn injection(&self, key: &str) -> Option<&String> {
        self.injects.get(key)
    }
    pub fn refinement(&self, key: &str) -> Option<&String> {
        self.refines.get(key)
    }
    pub fn postcondition(&self, key: &str) -> Option<&Postcondition> {
        self.non_null.get(key)
    }
    pub fn required(&self, key: &str) -> Option<&Vec<usize>> {
        self.required.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_queries_keep_functions_and_methods_separate() {
        let custom: Catalog = serde_json::from_str(
            r#"{
            "function_models":{"Local::read":"decode_json"},
            "method_models":{"Local::read":"position"},
            "topic_blocks":{"Search::find":"selected"}
        }"#,
        )
        .unwrap();
        assert!(matches!(
            custom.model("Local::read", false),
            Some(Model::DecodeJson)
        ));
        assert!(matches!(
            custom.model("Local::read", true),
            Some(Model::Position)
        ));
        assert!(matches!(
            custom.topic_block("Search::find"),
            Some(TopicBlock::Selected)
        ));
        assert!(Catalog::bundled().model("Local::read", true).is_none());
        assert!(
            serde_json::from_str::<Catalog>(r#"{"function_models":{"f":"unknown_model"}}"#)
                .is_err()
        );
    }
}
