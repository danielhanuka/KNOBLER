#!/usr/bin/env python3
"""NAT mapping check (RFC 5780 idea, RFC 8489 binding request). Standard library only.

Usage: python3 -I nat_check.py HOST:PORT HOST:PORT
Sends one STUN binding request from the SAME UDP socket to two servers on two
different public addresses, chosen by the owner. Contacts nothing else.
Prints no address unless --show is given, so the output is safe for evidence.
"""
import ipaddress
import os
import socket
import struct
import sys

COOKIE = 0x2112A442


def mapped_address(sock, server):
    txid = os.urandom(12)
    sock.sendto(struct.pack("!HHI", 1, 0, COOKIE) + txid, server)
    while True:
        data, source = sock.recvfrom(2048)
        if source == server and len(data) >= 20 and data[8:20] == txid:
            break
    offset = 20
    while offset + 4 <= len(data):
        kind, length = struct.unpack_from("!HH", data, offset)
        value = data[offset + 4:offset + 4 + length]
        if kind == 0x0020 and length == 8 and value[1] == 1:  # XOR-MAPPED-ADDRESS, IPv4
            port = struct.unpack_from("!H", value, 2)[0] ^ (COOKIE >> 16)
            ip = struct.unpack_from("!I", value, 4)[0] ^ COOKIE
            return str(ipaddress.IPv4Address(ip)), port
        offset += 4 + (length + 3) // 4 * 4
    raise SystemExit("no IPv4 XOR-MAPPED-ADDRESS in the reply")


def main(argv):
    show = "--show" in argv
    targets = [a for a in argv if a != "--show"]
    if len(targets) != 2:
        raise SystemExit(__doc__)
    servers = []
    for target in targets:
        host, port = target.rsplit(":", 1)
        servers.append((socket.gethostbyname(host), int(port)))
    if servers[0][0] == servers[1][0]:
        raise SystemExit("the two servers must have different IP addresses")
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("0.0.0.0", 0))
    sock.settimeout(3)
    try:
        first, second = (mapped_address(sock, s) for s in servers)
    except socket.timeout:
        raise SystemExit("result: no reply within 3 s (UDP blocked or server down)")
    same = first == second
    print("result: " + ("endpoint-independent mapping (hole punching is plausible)" if same
                        else "destination-dependent mapping (expect relay)"))
    print(f"external port equals local port: {first[1] == sock.getsockname()[1]}")
    print(f"mapped address is in 100.64.0.0/10: "
          f"{ipaddress.ip_address(first[0]) in ipaddress.ip_network('100.64.0.0/10')}")
    if show:
        print(f"mapped (private, do not paste into evidence): {first} {second}")


if __name__ == "__main__":
    main(sys.argv[1:])
