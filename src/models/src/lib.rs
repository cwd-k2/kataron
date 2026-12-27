//! Bundled Perl API and declaration models. No source, inference or I/O state.

pub mod providers;

/// Source only. The analysis crate owns the ordinary Kataron frontend.
pub const STANDARD_LIBRARY: &[&str] = &[
    include_str!("../../../ext/stdlib/Kataron/Perl/Builtin.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Container.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/IO.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Lookup.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Network.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Process.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/System.pt"),
];
pub const MODULE_INTERFACES: &[&str] = &[
    include_str!("../../../ext/stdlib/Time/HiRes.pt"),
    include_str!("../../../ext/stdlib/Getopt/Long.pt"),
];
pub const OPS: &str = include_str!("../../../ext/stdlib/Kataron/Adapter/Ops.pt");
pub const DISPATCH: &str = include_str!("../../../ext/stdlib/Kataron/Perl/Dispatch.pt");
pub const ENVIRONMENT: &str = include_str!("../../../ext/stdlib/Kataron/Perl/Environment.pt");
pub const STANDARD_RULES: &str = include_str!("../../../ext/stdlib/Kataron/Perl/Rules.pt");
pub const API_SIGNATURES: &str = include_str!("../../../ext/stdlib/Kataron/Provider/Signatures.pt");
pub const API_BINDINGS: &str = include_str!("../../../ext/stdlib/Kataron/Provider/Bindings.pt");
pub const DECLARATIONS: &str = include_str!("../../../ext/stdlib/Kataron/Provider/Declarations.pt");
pub const CATALOG: &[&str] = &[
    include_str!("../../../ext/stdlib/Kataron/Provider/Core.pt"),
    include_str!("../../../ext/stdlib/Kataron/Provider/Database.pt"),
    include_str!("../../../ext/stdlib/Kataron/Provider/Testing.pt"),
    include_str!("../../../ext/stdlib/Kataron/Provider/Types.pt"),
    include_str!("../../../ext/stdlib/Kataron/Provider/Web.pt"),
];
pub const STATIC_LIBRARY: &[&str] = &[
    include_str!("../../../ext/stdlib/Kataron/Provider/Projection.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Scalar.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Sequence.pt"),
    include_str!("../../../ext/stdlib/Kataron/Perl/Layout.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Type.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Row.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Seq.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Theory.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Rule.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Effect.pt"),
    include_str!("../../../ext/stdlib/Kataron/Operations.pt"),
];

/// Selected only by an explicit import in a static rule module.
pub const RULE_PROVIDERS: &[(&str, &str)] = &[
    (
        "Kataron::Provider::Attributes",
        include_str!("../../../ext/stdlib/Kataron/Provider/Attributes.pt"),
    ),
    (
        "Kataron::Provider::Moo",
        include_str!("../../../ext/stdlib/Kataron/Provider/Moo.pt"),
    ),
    (
        "Kataron::Provider::Mouse",
        include_str!("../../../ext/stdlib/Kataron/Provider/Mouse.pt"),
    ),
    (
        "Kataron::Provider::TypeTiny",
        include_str!("../../../ext/stdlib/Kataron/Provider/TypeTiny.pt"),
    ),
];
