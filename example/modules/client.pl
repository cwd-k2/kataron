package Example::Client;
use v5.40;
use Kataron;
use Demo::Schema qw(WorkItem ticket_id);

# The interface supplies static definitions only. There is no Schema.pm.
def Task = WorkItem<Int>;
my $task: Task = +{ id => 42, title => 'ship' };
my $id: ticket_id(Task) = $task->{id};
say "$id $task->{title}";
