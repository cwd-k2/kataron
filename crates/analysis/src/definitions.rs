//! Bundled model data. Consumers own the schemas and validation.
pub(crate) const OBJECTS: &str = include_str!("../../../definitions/objects.json");
pub(crate) const BUILDERS: &str = include_str!("../../../definitions/builders.json");
pub(crate) const PERL: &str = include_str!("../../../definitions/perl.json");
pub(crate) const API: &[&str] = &[
    include_str!("../../../definitions/api/core.json"),
    include_str!("../../../definitions/api/web.json"),
    include_str!("../../../definitions/api/testing.json"),
    include_str!("../../../definitions/api/database.json"),
    include_str!("../../../definitions/api/types.json"),
];
