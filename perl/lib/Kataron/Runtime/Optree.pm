package Kataron::Runtime::Optree;
use v5.40;
use B ();
use Cwd ();
use JSON::PP ();

use Kataron::Runtime::Registry ();

# The registry drops names when their CV dies. Resolve the final package
# binding again at CHECK, after attributes and optimization.
sub register ($ref) {
    my $cv = B::svref_2object($ref);
    my $gv = $cv->GV;
    return unless $gv->isa('B::GV') && $gv->NAME ne '__ANON__';
    Kataron::Runtime::Registry::instance()->register_name($ref, $gv->STASH->NAME . '::' . $gv->NAME);
}

sub export_json ($files) {
    my (@functions, %paths);
    for my $name (Kataron::Runtime::Registry::instance()->names) {
        no strict 'refs';
        my $cv = *{$name}{CODE} // next;
        my $file = B::svref_2object($cv)->FILE;
        next unless $files->{$file};
        my $path = $paths{$file} //= Cwd::abs_path($file);
        next unless defined $path;
        my $ops = Kataron::Magic::_optree($cv) // next;
        push @functions, +{ file => $path, function => $name, ops => $ops };
    }
    return @functions ? JSON::PP::encode_json(+{version => 1, functions => \@functions}) : undef;
}
1;
