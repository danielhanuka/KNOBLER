# Two fake STUN responders on loopback; the second can be told to report another port.
import socket, struct, subprocess, sys, threading
def fake(ip, delta):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind((ip, 0))
    def run():
        data, src = s.recvfrom(100)
        attr = struct.pack("!HHBBH4s", 0x20, 8, 0, 1, (40000 + delta) ^ 0x2112,
                           bytes(a ^ b for a, b in zip(socket.inet_aton("203.0.113.5"), bytes.fromhex("2112a442"))))
        s.sendto(struct.pack("!HH", 0x101, len(attr)) + data[4:20] + attr, src)
    threading.Thread(target=run, daemon=True).start()
    return "%s:%d" % (ip, s.getsockname()[1])
script, second = sys.argv[1], sys.argv[2]
for delta in (0, 1):
    a, b = fake("127.0.0.1", 0), fake(second, delta)
    out = subprocess.run([sys.executable, "-I", script, a, b], capture_output=True, text=True)
    print(f"delta={delta} exit={out.returncode}\n{out.stdout}{out.stderr}", end="")
