# Parcel desk

This example runs directly on Perl 5.36+ with Plack. Its local declarations cover a buffered string response and four request fields. The service keeps one ledger per application instance. Use a single process for the demo. Restarting loses the ledger. There is no authentication or persistent storage.

From the repository root, check the entire service, then start it with Plack 1.0057.

```sh
kataron check --strict --types --no-project-rules example/parcel
plackup -Iexample/parcel/lib -s HTTP::Server::PSGI --host 127.0.0.1 --port 5050 example/parcel/app.psgi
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

IDs accept 1–32 uppercase ASCII letters, digits or hyphens. Duplicate registrations and out-of-order transitions return 409. Unknown routes and missing parcels return 404. Unsupported methods on a known route return 405 and an Allow header.

Run `perl -Iexample/parcel/lib tools/bench/plack/requests.pl` with Plack and its test dependencies installed. The [adoption review](../../docs/reviews/plack.md) covers the paired library checks and the limits of these interfaces. Keep the declarations local to this project. A streaming body, a filehandle or a delayed responder needs a different contract.
