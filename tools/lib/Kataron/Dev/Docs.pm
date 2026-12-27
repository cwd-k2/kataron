package Kataron::Dev::Docs;
use v5.36;
use Cwd qw(abs_path);
use Encode qw(encode decode FB_CROAK);
use File::Basename qw(dirname);
use File::Find;
use File::Path qw(make_path);
use File::Temp;
use Kataron::Dev::IO qw(read_file write_file);
use Kataron::Dev::LSP;

# Reuse the editor's token legend. Keep offsets in UTF-16 code units until
# slicing, including astral characters in strings and comments.
my %css = (keyword=>'k', type=>'kt', typeParameter=>'kt', namespace=>'nn',
    function=>'nf', method=>'nf', parameter=>'nv', variable=>'nv', property=>'na',
    enumMember=>'no', operator=>'o', number=>'mi', string=>'s', regexp=>'sr', comment=>'c');
sub escape ($bytes) {
    my $s = decode('UTF-16LE', $bytes, FB_CROAK);
    return $s =~ s/&/&amp;/gr =~ s/</&lt;/gr =~ s/>/&gt;/gr;
}
sub highlight ($text, $legend, $data) {
    my $bytes = encode('UTF-16LE', $text);
    my @starts = (0);
    while ($bytes =~ /\x0a\x00/g) { push @starts, pos($bytes) if pos($bytes) % 2 == 0 }
    my ($line, $col, $last, $html) = (0, 0, 0, '');
    die "Malformed semantic tokens\n" if @$data % 5;
    for (my $i=0; $i < @$data; $i+=5) {
        my ($delta, $start, $size, $kind) = @$data[$i..$i+3];
        $line += $delta;
        $col = ($delta ? 0 : $col) + $start;
        my $offset = $starts[$line] + 2*$col;
        die "Invalid semantic range\n" if $offset < $last || $offset + 2*$size > length $bytes;
        my $class = $css{$legend->[$kind]} // die "Unknown token kind\n";
        $html .= escape(substr($bytes, $last, $offset-$last));
        $html .= qq{<span class="$class">}.escape(substr($bytes, $offset, 2*$size)).'</span>';
        $last = $offset + 2*$size;
    }
    $html .= escape(substr($bytes, $last));
    return qq{<div class="highlight"><pre><code class="language-kataron">$html</code></pre></div>};
}
sub run ($args) {
    my $tmp = File::Temp->newdir;
    my $site = abs_path('.').'/target/site';
    mkdir "$tmp/examples" or die $!;
    my $file = "$tmp/examples/example.pl";
    Kataron::Dev::LSP::session($args->{binary}, "$tmp/examples", sub ($server, $caps) {
        my $legend = $caps->{semanticTokensProvider}{legend}{tokenTypes};
        my $version = 0;
        my $render = sub ($source) {
            $server->edit($file, ++$version, $source);
            my $reply = $server->request('textDocument/semanticTokens/full',
                +{textDocument => +{uri => Kataron::Dev::LSP::uri($file)}});
            return highlight($source, $legend, $reply->{data});
        };
        find(+{no_chdir => 1, wanted => sub {
            return unless -f $_;
            make_path(dirname("$tmp/$_"));
            my $content = read_file($_);
            if (/\.md$/) {
                my $md = decode('UTF-8', $content, FB_CROAK);
                $md =~ s{^\x60{3}kataron\r?\n(.*?)^\x60{3}\s*?$}{$render->($1)}gmse;
                $content = encode('UTF-8', $md);
            }
            write_file("$tmp/$_", $content);
        }}, 'docs');
    });
    my $config = read_file('tools/docs/mkdocs.yml');
    $config =~ s{^docs_dir: .*}{docs_dir: docs}m or die "Missing docs_dir\n";
    $config =~ s{^site_dir: .*}{site_dir: $site}m or die "Missing site_dir\n";
    write_file("$tmp/mkdocs.yml", $config);
    system('mkdocs', 'build', '--strict', '-f', "$tmp/mkdocs.yml") == 0 or die "Documentation build failed\n";
}
1;
