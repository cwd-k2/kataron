use Kataron;
use File::Spec;

sub log_path($directory: Str): Str {
    return File::Spec->catfile($directory, 'log.txt');
}

my $file: Str = log_path('data');
say $file;
