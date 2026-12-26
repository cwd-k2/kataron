// Generated from perl/contract.json by kataron-dev contract. Do not edit.
pub(crate) const ABI: &str = "1-06e8c57df62ed436eb57dbe3156c05ae832abdd1c7fcdc343d04df23765ebc18";
wire_types! {
    Any => "Any" ()
    Int => "Int" ()
    Num => "Num" ()
    Str => "Str" ()
    Bool => "Bool" ()
    Undef => "Undef" ()
    Never => "Never" ()
    Void => "Void" ()
    Code => "CODE" (args, result)
    Apply => "apply" (constructor, args)
    Array => "array" (item)
    Hash => "hash" (item)
    Intersection => "intersection" (members)
    Named => "named" (name)
    Record => "record" (fields, row)
    Recursive => "recursive" (slot)
    Refined => "refined" (base, predicate, label)
    Scalar => "scalar" (item)
    Tuple => "tuple" (items)
    TupleRef => "tuple_ref" (items)
    Union => "union" (members)
    Var => "var" (name)
    Variant => "variant" (name, cases, slot)
}
record_field!(optional, value);
