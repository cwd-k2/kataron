use v5.40;
use Test::More;
use lib 't/lib';
use KataronTest::Script;

{
    open my $pm, '>', "$dir/External.pm" or die $!;
    print {$pm} "package External; sub price { 73 } 1;\n";
    close $pm;
    mkdir "$dir/stubs" or die $!;
    open my $pt, '>', "$dir/stubs/External.pt" or die $!;
    print {$pt} 'package External; sub price($sku: Int): Int;';
    close $pt;

    my $script = "use Kataron;\nuse External ();\nsay External::price('tea');\n";
    runs($script, "73\n", 'plain Perl never loads a .pt or runs its checks');
    SKIP: {
        skip 'requires checker', 2 unless -x $checker;
        $script =~ s/use Kataron;/use Kataron ':check';/;
        like run($script, "-I$dir/stubs", '-c')->[2], qr/TypeMismatch/, 'opt-in checking reads a .pt from the include path';
        is_deeply run($script =~ s/'tea'/12/r, "-I$dir/stubs"), [0,"73\n",''], 'only the .pm supplies executable code';
    }
}
SKIP: {
    skip 'requires checker', 4 unless -x $checker;
    open my $pt, '>', "$dir/script.pt" or die $!;
    print {$pt} 'package main; sub ident($n: Int): Int;';
    close $pt;
    my $body = "sub ident { my (\$n) = \@_; return \$n }\nsay ident('tea');\n";
    runs("use Kataron;\n$body", "tea\n", 'ordinary execution ignores a sibling interface');
    runs("use Kataron ':runtime';\n$body", "tea\n", 'runtime alone does not install static sibling contracts');
    like run("use Kataron ':check';\n$body", '-c')->[2], qr/TypeMismatch/, 'check reads a sibling even without a use statement';
    $body =~ s/'tea'/12/;
    runs("use Kataron ':check';\n$body", "12\n", 'matching input satisfies sibling declaration');
}
done_testing;
