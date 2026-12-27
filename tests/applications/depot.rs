#[path = "../common/application.rs"]
mod application;

#[test]
fn check_all_sources_without_overrides() {
    application::strict("example/depot", 58, 830);
}

#[test]
fn shared_contract_and_body_edits_agree_with_a_fresh_solve() {
    application::edits(
        "example/depot",
        &[
            (
                "lib/Depot/Input/Payment.pm",
                "@fields == 3",
                "@fields == 2",
                "TypeMismatch",
            ),
            (
                "lib/Depot/Journal.pm",
                "expected: Int | Undef",
                "expected: Str | Undef",
                "TypeMismatch",
            ),
            (
                "lib/Depot/Stock/Allocation.pm",
                "'Depot::Stock::Deferred' => sub",
                "'Depot::Stock::Missing' => sub",
                "NonExhaustive",
            ),
            (
                "lib/Depot/Model.pm",
                "units: Int",
                "units: Str",
                "TypeMismatch",
            ),
            (
                "lib/Depot/Report/Invoice.pm",
                "->{returned}",
                "->{retruned}",
                "UnknownField",
            ),
            (
                "lib/Depot/Stock/Reservation.pm",
                " = $next;",
                " = 1.25;",
                "TypeMismatch",
            ),
            (
                "lib/Depot/Sales/Pricing.pm",
                "return $price -",
                "say $price; return $price -",
                "EffectMismatch",
            ),
            (
                "lib/Depot/Sales/Account.pm",
                "blocked => 0",
                "missing => 0",
                "MissingField",
            ),
        ],
    );
}
