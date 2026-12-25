"""Exercise the built checkout CGI over loopback. This is a test server only."""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading


class Orders(BaseHTTPRequestHandler):
    def handle_order(self):
        path, _, query = self.path.partition("?")
        size = int(self.headers.get("Content-Length", "0"))
        if path != "/orders" or not 0 <= size <= 512:
            self.send_error(400)
            return
        env = dict(os.environ, REQUEST_METHOD=self.command, QUERY_STRING=query,
                   CONTENT_TYPE=self.headers.get("Content-Type", ""),
                   CONTENT_LENGTH=str(size), CHECKOUT_DIR=self.server.directory)
        proc = subprocess.run(["perl", "-Mblib=perl", "-Iexample/checkout/lib",
                               "example/checkout/orders.pl"], env=env,
                              input=self.rfile.read(size), capture_output=True,
                              timeout=10, check=True)
        if proc.stderr:
            raise RuntimeError(proc.stderr)
        headers, body = proc.stdout.split(b"\r\n\r\n", 1)
        status, *headers = headers.decode("ascii").split("\r\n")
        self.send_response(int(status.split()[1]))
        for line in headers:
            self.send_header(*line.split(": ", 1))
        self.end_headers()
        self.wfile.write(body)

    do_GET = do_POST = handle_order

    def log_message(self, *_):
        pass


def exercise(address, ledger):
    def request(data):
        client = HTTPConnection(*address, timeout=15)
        try:
            if "&" in data:
                client.request("POST", "/orders", data,
                               {"Content-Type": "application/x-www-form-urlencoded"})
            else:
                client.request("GET", "/orders?" + data)
            response = client.getresponse()
            if response.getheader("Content-Type") != "application/json":
                raise ValueError("unexpected response")
            return response.status, json.load(response)
        finally:
            client.close()

    def check(actual, expected):
        if actual != expected:
            raise AssertionError((actual, expected))

    body = "id=order001&sku=MUG&qty=2"
    check(request(body + "&price=1")[0], 400)
    check(request("id=order001")[0], 404)
    with ThreadPoolExecutor(4) as workers:
        retries = list(workers.map(request, [body] * 4))
        check(sorted(s for s, _ in retries), [200, 200, 200, 201])
        check([r["total"] for _, r in retries], [4200] * 4)
        check(request("id=order001")[1]["total"], 4200)
        check(request(body[:-1] + "3")[0], 409)
        sales = list(workers.map(request, [f"id=order00{i}&sku=MUG&qty=6" for i in range(2, 6)]))
        check(sorted(s for s, _ in sales), [201, 409, 409, 409])
        winner = next(r for s, r in sales if s == 201)
        check(request("id=" + winner["id"])[1]["total"], 10800)
        check(len(ledger.read_text().splitlines()), 2)
        check(request("id=order009&sku=MUG&qty=1")[0], 409)
    print("HTTP checkout passed. Two orders, eight units, 15000 JPY including shipping.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, ThreadingHTTPServer(("127.0.0.1", 0), Orders) as server:
        ledger = Path(directory, "orders.tsv")
        ledger.touch()
        server.directory = directory
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            exercise(server.server_address, ledger)
        finally:
            server.shutdown()
            thread.join()
