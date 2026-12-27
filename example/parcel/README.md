# Parcel desk

Ordinary Perl 5.36+ runs both applications directly. Kataron reads the adjacent declarations. The profiles target Plack 1.0057, HTTP::Tiny and a narrow DBI client using SQLite. The SQL queries select non-null text and the connection raises on error. These assumptions do not hold for arbitrary DBI clients. Keep them local to this application.

## Run locally

From the repository root, check both applications and the delivery worker, then choose one server command.

```sh
kataron check --strict --types --no-project-rules example/parcel
```

For an in-memory ledger per application instance, use a single process. Restarting loses its data.

```sh
plackup -Iexample/parcel/lib -s HTTP::Server::PSGI --host 127.0.0.1 --port 5050 example/parcel/app.psgi
```

For persistence install DBI and DBD::SQLite. Use a private writable directory without semicolons on a local filesystem supporting SQLite locking, flock and atomic rename. Reuse that directory across restarts. The example has no authentication.

```sh
export PARCEL_DIR="$PWD/.parcel-demo"
mkdir -m 700 -p "$PARCEL_DIR"
plackup -Iexample/parcel/lib -s HTTP::Server::PSGI --host 127.0.0.1 --port 5050 example/parcel/service.psgi
```

In another shell, register a parcel, dispatch it, record delivery and check the final status.

```sh
url=http://127.0.0.1:5050/parcels/K42
curl -i -X POST "$url"
curl -i -X POST "$url/dispatch"
curl -i -X POST "$url/deliver"
curl -i "$url"
curl -I "$url"
```

IDs accept 1–32 uppercase ASCII letters, digits or hyphens. Duplicate registrations and out-of-order transitions return 409. Unknown routes and missing parcels return 404. Unsupported methods on known routes return 405 and an Allow header.

## Read and deliver events

The persistent service publishes one accepted POST path per line. GET /events sends one chunk per line when the server offers streaming and buffers the history otherwise. GET /archive returns a filehandle for an existing snapshot. HEAD requests omit the body.

```sh
curl -i http://127.0.0.1:5050/events
curl -i http://127.0.0.1:5050/archive
```

To deliver events, run the following in a shell with the same PARCEL_DIR and set PARCEL_WEBHOOK to a trusted receiver you control. The receiver should accept a text/plain POST and deduplicate Idempotency-Key within that ledger. Each ledger has one delivery cursor for one destination.

```sh
perl -Iexample/parcel/lib example/parcel/bin/relay.pl
```

The worker stops at a failed response. Run it again to resume. A crash after acceptance but before cursor publication can resend the same key. Never change the destination or truncate the journal while reusing its cursor. The worker reads only the unacknowledged prefix up to the last committed sequence observed when it starts.

## Storage and upgrades

Stop all older servers and workers first. Back up the entire directory, including the cursor. On first database access, the service imports any existing newline-delimited `events` journal into `parcel.sqlite` in one transaction. Invalid routes, missing newlines or impossible transitions abort the import. Repair the original journal and retry. After success the service leaves that file untouched and reads only SQLite. Never mix old and new writers. The old file cannot restore later commits.

The event sequence is append-only. The latest event for an ID carries its state. Registration and state changes run inside a transaction, with a single writer. Streaming reads a fixed prefix. Downloading an archive materializes that prefix in a temporary file, so budget disk space for each concurrent download. The non-streaming fallback buffers in memory.

## Check behavior

With Plack, DBI, DBD::SQLite, HTTP::Request::Common and Test::TCP available, run both suites. The second starts its own loopback HTTP receiver and uses a temporary directory.

```sh
perl -Iexample/parcel/lib tools/bench/plack/requests.pl
perl -Iexample/parcel/lib tools/bench/plack/service.pl
```

See the [paired adoption trial](../../docs/reviews/plack.md) and [storage review](../../docs/reviews/ownership.md) for scope and measurements.
