"""JSON-RPC framing shared by batch and interactive LSP probes."""
import io
import json
import subprocess

from .perl_bench import require


def encode(message):
    payload = json.dumps(dict(jsonrpc="2.0", **message)).encode()
    return f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload


def read_message(stream):
    length = None
    while (line := stream.readline()) != b"\r\n":
        name, sep, value = line.partition(b":")
        require(sep and line.endswith(b"\r\n"), f"invalid LSP header: {line!r}")
        if name.lower() == b"content-length":
            require(length is None, "duplicate LSP content length")
            length = int(value)
    require(length is not None and length > 0, "invalid LSP content length")
    body = stream.read(length)
    require(len(body) == length, "truncated LSP response")
    return json.loads(body)


def send(proc, method, params=None, **extra):
    proc.stdin.write(encode(dict(method=method, params=params, **extra)))
    proc.stdin.flush()


def receive(proc):
    return read_message(proc.stdout)


def batch(binary, messages):
    request = b"".join(map(encode, messages))
    reply = subprocess.run([binary, "lsp"], input=request, stdout=subprocess.PIPE, check=True, timeout=60)
    stream = io.BytesIO(reply.stdout)
    while stream.tell() < len(reply.stdout):
        yield read_message(stream)
