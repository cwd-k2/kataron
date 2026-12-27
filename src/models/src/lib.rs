//! Bundled Perl API and declaration models. No source, inference or I/O state.
pub mod catalog;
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
    include_str!("../../../ext/stdlib/Kataron/Rules/Types.pt"),
    include_str!("../../../ext/stdlib/Kataron/Rules/For.pt"),
    include_str!("../../../ext/stdlib/Kataron/TypeLibrary.pt"),
    include_str!("../../../ext/stdlib/Time/HiRes.pt"),
    include_str!("../../../ext/stdlib/Getopt/Long.pt"),
];
pub const STANDARD_RULES: &str = include_str!("../../../ext/stdlib/Kataron/Perl/Rules.pm");
pub const STATIC_LIBRARY: &[&str] = &[
    include_str!("../../../ext/stdlib/Kataron/Meta/Type.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Row.pt"),
    include_str!("../../../ext/stdlib/Kataron/Meta/Seq.pt"),
    include_str!("../../../ext/stdlib/Kataron/Operations.pt"),
];
