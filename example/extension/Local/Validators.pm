package Local::Validators;
use v5.40;
use Exporter 'import';
use NetworkTypes ();
our @EXPORT_OK = qw(moo_isa);

# Both frameworks delegate to the same checked Perl boundary.
sub moo_isa ($name) {
    die "unknown validator $name" unless $name eq 'Port';
    return \&NetworkTypes::check_port;
}

1;
