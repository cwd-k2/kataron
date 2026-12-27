package Kataron::Perl::Rules;
use v5.40;
use Kataron::Rules qw(add_fact add_rule);

# A builtin head names one or more declarations. Its premises run in order.
# Positions are one-based. The declaration supplies the initial result.
BEGIN {
    add_fact('public names', [qw(nominal IO::Handle DirHandle ValidationError)]);
    # Literal specification / scalar reference pairs. The first type
    # applies without a suffix. Following pairs override it by suffix.
    add_rule('option destinations', [qw(library Getopt::Long::GetOptions)],
        [qw(write_pairs =: _-|!?+ Int i Int o Int s Str f Num)]);
    add_rule('defined value', [qw(builtin defined)], [qw(probe defined)]);
    add_rule('present slot', [qw(builtin exists)], [qw(probe present)]);
    add_rule('reference kind', [qw(builtin ref)], [qw(reference_kind)]);
    add_rule('caller frame', [qw(builtin caller)], [qw(take_if_empty 3)], [qw(nullable_fields unless_local_frame)]);
    add_rule('object creation', [qw(builtin bless)], [qw(attach_class)], [qw(local_fresh)]);
    add_rule('process exit', [qw(builtin exit)], [qw(terminate)]);
    add_rule('core dump', [qw(builtin dump)], [qw(label)], [qw(core_only)], [qw(terminate)]);
    add_rule('shared value', [qw(builtin lock)], [qw(location)], [qw(weak)]);
    add_rule('text length', [qw(builtin length)], [qw(measure_text)], [qw(propagate_undef)]);
    add_rule('force scalar context', [qw(builtin scalar)], [qw(single_value)]);
    add_rule('context test', [qw(builtin wantarray)], [qw(test_context)]);
    add_rule('decimal format', [qw(builtin sprintf)], [qw(numeric_literal 1 %d %u %f %i)]);
    add_rule('separator', [qw(builtin split)], [qw(text_at 2)], [qw(partition 1 2)],
        [qw(decimal_separator .)], [qw(exponent_separator e E [eE] [Ee])]);
    add_rule('substring', [qw(builtin substr)],
        [qw(slice_bound 1 2 3)], [qw(defined_at_zero 2)], [qw(write_at State 4 1)]);
    add_rule('reverse sequence', [qw(builtin reverse)], [qw(list)], [qw(reverse)], [qw(context declared)]);
    add_rule('edit strings', [qw(builtin chomp chop)], [qw(edit_text)]);
    add_rule('clock', [qw(builtin gmtime localtime)], [qw(effect_if_empty IO)]);
    add_rule('current code', [qw(builtin __SUB__)], [qw(maybe_code)]);

    # Each fixed field consumes the given number of bytes per emitted item.
    # A counted string emits once, even on short input. H/h count half bytes.
    add_fact('octets', [qw(field binary cC Int repeat 1)]);
    add_fact('shorts', [qw(field binary sS Int repeat 2 endian)]);
    add_fact('shorts ordered', [qw(field binary nv Int repeat 2)]);
    add_fact('longs', [qw(field binary lL Int repeat 4 endian)]);
    add_fact('longs ordered', [qw(field binary NV Int repeat 4)]);
    add_fact('quads', [qw(field binary qQ Int repeat 8 endian)]);
    add_fact('strings', [qw(field binary aAZ Str take 1)]);
    add_fact('nibbles', [qw(field binary hH Str take 2)]);
    add_fact('bits', [qw(field binary bB Str take 8)]);
    add_rule('binary fields', [qw(builtin unpack)],
        [qw(bytes 2)], [qw(scan binary 1)], [qw(context first)], [qw(singleton)]);

    add_rule('keys', [qw(builtin keys)], [qw(container)], [qw(bind K key)], [qw(key_sequence)]);
    add_rule('values', [qw(builtin values)], [qw(container)], [qw(bind V value)], [qw(preserve_records)]);
    add_rule('iterator', [qw(builtin each)], [qw(container)],
        [qw(bind K key)], [qw(bind V value)], [qw(on_pair)]);
    add_rule('remove slot', [qw(builtin delete)], [qw(delete_slot)]);
    add_rule('append', [qw(builtin push)], [qw(insert back)]);
    add_rule('prepend', [qw(builtin unshift)], [qw(insert front)]);
    add_rule('pop', [qw(builtin pop)], [qw(remove back)], [qw(local_args)]);
    add_rule('shift', [qw(builtin shift)], [qw(remove front)], [qw(local_args)]);

    # Cut produces a result sequence and a gap in the original storage.
    # Fill and store affect only the storage. Scalar context selects the tail.
    add_rule('replace array range', [qw(builtin splice)],
        [qw(array 1)], [qw(number 2)], [qw(number 3)], [qw(rest 4)],
        [qw(cut 2 3)], [qw(fill)], [qw(store)], [qw(context last)]);

    add_rule('output', [qw(builtin print say)], [qw(text_list)]);
    add_rule('stream handles', [qw(builtin open sysopen socket accept)], [qw(open_handle 1 IO::Handle)]);
    add_rule('directory handles', [qw(builtin opendir)], [qw(open_handle 1 DirHandle)]);
    add_rule('handle pairs', [qw(builtin pipe socketpair)], [qw(open_handle 2 IO::Handle)]);
    add_rule('receive buffers', [qw(builtin read sysread recv msgrcv shmread)], [qw(write_buffer 2)]);

    # The bare _ refers to the most recent successful test on this path.
    # A fresh lookup is fallible even when its path is unchanged.
    add_rule('file metadata', [qw(builtin stat)], [qw(sentinel _)],
        [qw(cache file Str)], [qw(on_success defined_fields)], [qw(on_hit success)]);
    add_rule('link metadata', [qw(builtin lstat)], [qw(sentinel _)], [qw(on_success defined_fields)]);
    add_fact('boolean tests', [qw(declare IO Bool -r -w -x -o -R -W -X -O -e -z -f -d -p -S -b -c -t -u -g -k -T -B -l)]);
    add_fact('size test', [qw(declare IO Int -s)]);
    add_fact('age tests', [qw(declare IO Num -M -A -C)]);
    add_rule('cached tests', [qw(builtin -r -w -x -o -R -W -X -O -e -z -f -d -p -S -b -c -u -g -k -s -M -A -C)],
        [qw(sentinel _)], [qw(text_path)], [qw(cache file Str)], [qw(on_hit defined)]);
    add_rule('uncached tests', [qw(builtin -T -B -l)], [qw(sentinel _)], [qw(text_path)]);
    add_rule('terminal', [qw(builtin -t)], [qw(sentinel _)]);
}
1;
