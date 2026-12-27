use strict;
use warnings;
use results;
use Path::Class;
use Locale::TextDomain 'Shop';

my $item = file('reports', 'daily.txt');
my $folder = dir('reports');
my $leaf = $item->basename;
my $nested = $folder->subdir('archive')->file('log.txt');
my $label = __x('File: {name}', name => $leaf);
my $success = ok(42);
my $value = $success->unwrap;
my $failure = err('missing');
my $failed = $failure->is_err;
