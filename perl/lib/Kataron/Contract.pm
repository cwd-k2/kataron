# Generated from perl/contract.json by kataron-dev contract. Do not edit.
package Kataron::Contract;
use v5.40;
use constant ABI => '1-0a9cd6f6c3ea129ecf17640d411b33daac28ba787903822cfeada6c4a2474942';
sub assert_abi ($id) { die "Kataron: descriptor ABI mismatch\n" unless $id eq ABI }
sub is_any ($d) { $d->[0] eq 'Any' }
sub is_int ($d) { $d->[0] eq 'Int' }
sub is_num ($d) { $d->[0] eq 'Num' }
sub is_str ($d) { $d->[0] eq 'Str' }
sub is_bool ($d) { $d->[0] eq 'Bool' }
sub is_undef ($d) { $d->[0] eq 'Undef' }
sub is_never ($d) { $d->[0] eq 'Never' }
sub is_void ($d) { $d->[0] eq 'Void' }
sub code_args ($d) { $d->[1] }
sub code_result ($d) { $d->[2] }
sub is_code ($d) { $d->[0] eq 'CODE' }
sub apply_constructor ($d) { $d->[1] }
sub apply_args ($d) { $d->[2] }
sub is_apply ($d) { $d->[0] eq 'apply' }
sub array_item ($d) { $d->[1] }
sub is_array ($d) { $d->[0] eq 'array' }
sub hash_item ($d) { $d->[1] }
sub is_hash ($d) { $d->[0] eq 'hash' }
sub intersection_members ($d) { @$d[1..$#$d] }
sub is_intersection ($d) { $d->[0] eq 'intersection' }
sub named_name ($d) { $d->[1] }
sub is_named ($d) { $d->[0] eq 'named' }
sub record_fields ($d) { $d->[1] }
sub record_row ($d) { $d->[2] }
sub is_record ($d) { $d->[0] eq 'record' }
sub recursive_slot ($d) { $d->[1] }
sub is_recursive ($d) { $d->[0] eq 'recursive' }
sub refined_base ($d) { $d->[1] }
sub refined_predicate ($d) { $d->[2] }
sub refined_label ($d) { $d->[3] }
sub is_refined ($d) { $d->[0] eq 'refined' }
sub scalar_item ($d) { $d->[1] }
sub is_scalar ($d) { $d->[0] eq 'scalar' }
sub tuple_items ($d) { $d->[1] }
sub is_tuple ($d) { $d->[0] eq 'tuple' }
sub tuple_ref_items ($d) { $d->[1] }
sub is_tuple_ref ($d) { $d->[0] eq 'tuple_ref' }
sub union_members ($d) { @$d[1..$#$d] }
sub is_union ($d) { $d->[0] eq 'union' }
sub var_name ($d) { $d->[1] }
sub is_var ($d) { $d->[0] eq 'var' }
sub variant_name ($d) { $d->[1] }
sub variant_cases ($d) { $d->[2] }
sub variant_slot ($d) { $d->[3] }
sub is_variant ($d) { $d->[0] eq 'variant' }
sub field_optional ($f) { $f->[0] }
sub field_value ($f) { $f->[1] }
sub atom ($tag) { $tag =~ /\A(?:Any|Int|Num|Str|Bool|Undef|Never|Void)\z/ }
sub valid ($d) {
    return 0 unless ref($d) eq "ARRAY" && defined $d->[0];
    my $tag = $d->[0];
    return @$d == 1 if $tag eq 'Any';
    return @$d == 1 if $tag eq 'Int';
    return @$d == 1 if $tag eq 'Num';
    return @$d == 1 if $tag eq 'Str';
    return @$d == 1 if $tag eq 'Bool';
    return @$d == 1 if $tag eq 'Undef';
    return @$d == 1 if $tag eq 'Never';
    return @$d == 1 if $tag eq 'Void';
    return @$d == 3 if $tag eq 'CODE';
    return @$d == 3 if $tag eq 'apply';
    return @$d == 2 if $tag eq 'array';
    return @$d == 2 if $tag eq 'hash';
    return @$d >= 2 if $tag eq 'intersection';
    return @$d == 2 if $tag eq 'named';
    return @$d == 3 || @$d == 2 if $tag eq 'record';
    return @$d == 2 if $tag eq 'recursive';
    return @$d == 4 if $tag eq 'refined';
    return @$d == 2 if $tag eq 'scalar';
    return @$d == 2 if $tag eq 'tuple';
    return @$d == 2 if $tag eq 'tuple_ref';
    return @$d >= 2 if $tag eq 'union';
    return @$d == 2 if $tag eq 'var';
    return @$d == 4 if $tag eq 'variant';
    return 0;
}
sub kind ($d) { $d->[0] }
sub native ($source, @payload) { [$source->[0], $source, @payload] }
sub native_array (%fields) { @fields{qw(item)} }
sub native_record (%fields) { @fields{qw(key optional value)} }
sub native_refined (%fields) { @fields{qw(label)} }
sub native_union (%fields) { @fields{qw(member)} }
sub slot_type ($tag) { $tag =~ /\A(?:Int|Num|Str|Bool|Undef)\z/ }
1;
