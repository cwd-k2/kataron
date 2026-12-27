# Partition a test manifest with App::Prove

Install Kataron's Perl extension and add this example's lib directory to the
Perl search path. The host and the selected tests remain ordinary Perl.

```sh
kataron check --no-project-rules --strict --types example/prove
PERL5LIB=example/prove/lib prove -Itools/lib -PKataronShard=1,2 tools/t/*.t
PERL5LIB=example/prove/lib prove -Itools/lib -PKataronShard=2,2 tools/t/*.t
```

The plugin validates a one-based part number and the number of workers,
then distributes an ordered list of existing test files round-robin.
Use the same expanded list on each worker. Empty partitions are rejected
because an empty argument list could trigger discovery of all tests.
Directories, saved-state selection and stdin manifests are outside this example.

The project supplies only the argv contract it consumes. The callback validates
both numbers and the entire list before updating the host. The integration
test exercises the real App::Prove object. The static test in tests/clients/gradual.rs
breaks a typed API and checks an unchanged caller.
