#!/usr/bin/env python3
"""Run a KCP fixture on a private Unix socket and authenticated loopback WS."""

import argparse
import asyncio
import base64
import hashlib
import hmac
import json
import os
import secrets
import signal
import stat
import struct
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from scenario import Scenario

LIMIT = 1024 * 1024
GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def frame(payload, opcode=1):
    size = len(payload)
    if size < 126:
        length = bytes([size])
    elif size <= 65535:
        length = bytes([126]) + struct.pack("!H", size)
    else:
        length = bytes([127]) + struct.pack("!Q", size)
    return bytes([0x80 | opcode]) + length + payload


async def upgrade(reader, writer, token):
    request = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), 5)
    line, *headers = request.decode("ascii").split("\r\n")
    method, target, version = line.split()
    fields = dict((name.lower(), value.strip()) for name, value in
                  (header.split(":", 1) for header in headers if header))
    url = urlsplit(target)
    supplied = parse_qs(url.query).get("token", [""])[0]
    if url.path != "/kcp" or not hmac.compare_digest(supplied.encode(), token.encode()):
        writer.write(b"HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
        await writer.drain()
        return False
    key = fields.get("sec-websocket-key", "")
    if (method != "GET" or version != "HTTP/1.1" or
        fields.get("upgrade", "").lower() != "websocket" or
        "upgrade" not in [part.strip() for part in fields.get("connection", "").lower().split(",")] or
        fields.get("sec-websocket-version") != "13" or
        len(base64.b64decode(key, validate=True)) != 16):
        return False
    accept = base64.b64encode(hashlib.sha1((key + GUID).encode()).digest())
    writer.write(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n"
                 b"Connection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
    await writer.drain()
    return True


async def ws_messages(reader, writer):
    fragments = None
    while True:
        first, second = await reader.readexactly(2)
        final = bool(first & 0x80)
        opcode = first & 0x0f
        size = second & 0x7f
        if (first & 0x70 or not second & 0x80 or opcode not in (0, 1, 8, 9, 10)
                or (opcode >= 8 and (not final or size > 125))):
            writer.write(frame(struct.pack("!H", 1002), 8))
            return
        if size == 126:
            size, = struct.unpack("!H", await reader.readexactly(2))
        elif size == 127:
            size, = struct.unpack("!Q", await reader.readexactly(8))
        if size + (len(fragments) if fragments is not None and opcode < 8 else 0) > LIMIT:
            writer.write(frame(struct.pack("!H", 1009), 8))
            return
        mask = await reader.readexactly(4)
        payload = bytes(byte ^ mask[index % 4]
                        for index, byte in enumerate(await reader.readexactly(size)))
        if opcode == 8:
            writer.write(frame(payload, 8))
            return
        if opcode == 9:
            writer.write(frame(payload, 10))
            await writer.drain()
        if opcode >= 8:
            continue
        if (opcode == 0) != (fragments is not None):
            writer.write(frame(struct.pack("!H", 1002), 8))
            return
        if opcode == 1:
            fragments = bytearray()
        fragments.extend(payload)
        if final:
            try:
                fragments.decode("utf-8")
            except UnicodeDecodeError:
                writer.write(frame(struct.pack("!H", 1007), 8))
                return
            yield fragments
            fragments = None


async def unix_messages(reader):
    while line := await reader.readline():
        if not line.endswith(b"\n"):
            return
        yield line


async def run(args):
    scenario = Scenario(args.scenario)
    directory = args.directory.resolve()
    directory.mkdir(mode=0o700, exist_ok=True)
    metadata = directory.stat()
    if metadata.st_uid != os.getuid() or stat.S_IMODE(metadata.st_mode) & 0o077:
        raise ValueError("Use a runtime directory owned by you with mode 0700.")
    socket_path = directory / "kcp.sock"
    token_path = directory / "ws-token"
    token = secrets.token_urlsafe(32)

    async def client(reader, writer, websocket=False):
        def send(message):
            if writer.is_closing():
                return
            if writer.transport.get_write_buffer_size() > LIMIT:
                writer.close()
                return
            encoded = json.dumps(message).encode("utf-8")
            writer.write(frame(encoded) if websocket else encoded + b"\n")

        try:
            if websocket and not await upgrade(reader, writer, token):
                return
            messages = ws_messages(reader, writer) if websocket else unix_messages(reader)
            async for raw in messages:
                scenario.receive(raw, send)
                await writer.drain()
            await writer.drain()
        except (OSError, EOFError, ValueError, asyncio.LimitOverrunError):
            pass
        finally:
            scenario.subscribers.pop(send, None)
            writer.close()

    # Exclusive creation prevents a second instance from replacing live endpoints.
    with token_path.open("x") as token_file:
        token_file.write(token + "\n")
    try:
        if os.path.lexists(socket_path):
            raise FileExistsError(socket_path)
        unix = await asyncio.start_unix_server(client, path=socket_path, limit=LIMIT)
        try:
            ws = await asyncio.start_server(lambda r, w: client(r, w, True),
                                            "127.0.0.1", args.port, limit=LIMIT)
            async with unix, ws:
                stop = asyncio.Event()
                for sig in (signal.SIGINT, signal.SIGTERM):
                    asyncio.get_running_loop().add_signal_handler(sig, stop.set)
                print(json.dumps({"unix": str(socket_path),
                                  "websocket": f"ws://127.0.0.1:{ws.sockets[0].getsockname()[1]}/kcp",
                                  "token_file": str(token_path)}), flush=True)
                await stop.wait()
        finally:
            unix.close()
            await unix.wait_closed()
            socket_path.unlink(missing_ok=True)
    finally:
        token_path.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True, help="Private runtime directory")
    parser.add_argument("--port", type=int, default=0, help="Loopback WS port, 0 selects a free port")
    parser.add_argument("--scenario", type=Path,
                        default=Path(__file__).with_name("owner.json"))
    args = parser.parse_args()
    os.umask(0o077)
    try:
        asyncio.run(run(args))
    except (OSError, ValueError) as exc:
        parser.exit(1, f"kcp-mock: {exc}\n")


if __name__ == "__main__":
    main()
