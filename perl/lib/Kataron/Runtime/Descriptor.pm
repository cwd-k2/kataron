package Kataron::Runtime::Descriptor;
use v5.40;
use Exporter 'import';
use Kataron::Contract ();
our @EXPORT_OK = qw(native_type);

# Lower only the fixed portion of a validated descriptor. All composite
# nodes retain their source for magical containers and user predicates.
sub native_type ($t, $generic, $registry) {
    die "Kataron: invalid contract descriptor\n" unless Kataron::Contract::valid($t);
    my $tag = Kataron::Contract::kind($t);
    if (Kataron::Contract::is_named($t)) {
        my $name = Kataron::Contract::named_name($t);
        $name = "main::$name" if $name !~ /::/ && $registry->constructor("main::$name");
        return "#$name" if $registry->constructor($name);
    }
    return '$' . Kataron::Contract::var_name($t) if Kataron::Contract::is_var($t);
    return $tag if Kataron::Contract::atom($tag);
    my @payload;
    if (Kataron::Contract::is_array($t)) {
        @payload = Kataron::Contract::native_array(
            item => native_type(Kataron::Contract::array_item($t), $generic, $registry));
    } elsif (Kataron::Contract::is_record($t) && !defined Kataron::Contract::record_row($t)) {
        my $fields = Kataron::Contract::record_fields($t);
        for my $key (sort keys %$fields) {
            my $field = $fields->{$key};
            my $type = Kataron::Contract::field_value($field);
            push @payload, Kataron::Contract::native_record(
                key => $key, optional => Kataron::Contract::field_optional($field),
                value => native_type($type, $generic, $registry));
        }
    } elsif (Kataron::Contract::is_union($t) && !$generic) {
        @payload = map { Kataron::Contract::native_union(member => native_type($_, 0, $registry)) }
            Kataron::Contract::union_members($t);
    } elsif (Kataron::Contract::is_refined($t)) {
        @payload = Kataron::Contract::native_refined(label => Kataron::Contract::refined_label($t));
    }
    return Kataron::Contract::native($t, @payload);
}
1;
