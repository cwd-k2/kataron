package Depot::Input::Command;
use v5.40;
use Kataron;
use Depot::Input::Field;

sub fields($line: Str): ArrayRef<Str> {
    die "invalid command line\n" unless $line =~ /\A[A-Za-z0-9_-]+(?: [A-Za-z0-9_-]+)+\z/;
    die "command too long\n" if length($line) > 512;
    my @fields = split / /, $line;
    return \@fields;
}

sub id($fields: ArrayRef<Str>): Str {
    return Depot::Input::Field::identifier($fields, 0);
}

sub verb($fields: ArrayRef<Str>): Str {
    return Depot::Input::Field::identifier($fields, 1);
}

1;
