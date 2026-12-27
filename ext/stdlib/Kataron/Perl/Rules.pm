package Kataron::Perl::Rules;
use v5.40;
use Kataron::Rules qw(add_fact);

# Positions start at one. These are literal, compile-time facts. The
# standalone tools read the same terms without executing this module.
BEGIN {
    # Builtin
    add_fact('defined value', [qw(probe_defined defined)]);
    add_fact('present slot', [qw(probe_slot exists)]);
    add_fact('reference kind', [qw(reference_kind ref)]);
    add_fact('stack_frame caller', [qw(stack_frame 3 caller)]);
    add_fact('attach_class bless', [qw(attach_class bless)]);
    add_fact('terminate exit', [qw(terminate exit)]);
    add_fact('propagate_undef length', [qw(propagate_undef length)]);
    add_fact('text_at split', [qw(text_at 2 split)]);
    add_fact('defined_at_zero substr', [qw(defined_at_zero 2 substr)]);
    add_fact('write_at substr', [qw(write_at State 4 1 substr)]);
    add_fact('reverse_list reverse', [qw(reverse_list reverse)]);
    add_fact('edit_text chop', [qw(edit_text chomp chop)]);
    add_fact('decode_layout unpack', [qw(decode_layout unpack)]);
    add_fact('effect_if_empty localtime', [qw(effect_if_empty IO gmtime localtime)]);
    add_fact('current code', [qw(maybe_code __SUB__)]);
    add_fact('fresh object', [qw(local_fresh bless)]);

    # Container
    add_fact('key projection', [qw(project_keys keys)]);
    add_fact('project_values values', [qw(project_values values)]);
    add_fact('next_pair each', [qw(next_pair each)]);
    add_fact('remove_slot delete', [qw(remove_slot delete)]);
    add_fact('insert_back push', [qw(insert_back push)]);
    add_fact('insert_front unshift', [qw(insert_front unshift)]);
    add_fact('remove_back pop', [qw(remove_back pop)]);
    add_fact('remove_front shift', [qw(remove_front shift)]);
    add_fact('replace_range splice', [qw(replace_range splice)]);
    add_fact('private argument list', [qw(local_args shift pop)]);

    # IO
    add_fact('text_list say', [qw(text_list print say)]);
    add_fact('open_handle sysopen', [qw(open_handle 1 IO::Handle open sysopen)]);
    add_fact('open_handle opendir', [qw(open_handle 1 DirHandle opendir)]);
    add_fact('write_buffer sysread', [qw(write_buffer 2 read sysread)]);
    add_fact('stat_fields lstat', [qw(stat_fields 13 stat lstat)]);
    add_fact('file_tests -l', [qw(file_tests IO Bool -r -w -x -o -R -W -X -O -e -z -f -d -p -S -b -c -t -u -g -k -T -B -l)]);
    add_fact('file_tests -s', [qw(file_tests IO Int -s)]);
    add_fact('file_tests -C', [qw(file_tests IO Num -M -A -C)]);
    add_fact('no_cache lstat', [qw(no_cache -t -T -B -l lstat)]);
    add_fact('handle_operand -t', [qw(handle_operand -t)]);

    add_fact('handle pairs', [qw(open_handle 2 IO::Handle pipe socketpair)]);

    # Network and system calls
    add_fact('socket handles', [qw(open_handle 1 IO::Handle socket accept)]);
    add_fact('receive buffers', [qw(write_buffer 2 recv msgrcv shmread)]);
}
1;
