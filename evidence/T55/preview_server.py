"""Loopback-only HTTP probe for the T55 preview tests. Prints its port on the first line.

/count  title = number of /count requests so far (shows that a reload reached the server)
/set    stores a persistent cookie `probe=<query>`
/echo   title = the Cookie request header the browser actually sent
"""
import html
import http.server
import itertools
import urllib.parse

counter = itertools.count(1)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        url = urllib.parse.urlsplit(self.path)
        title, cookie = "unknown", None
        if url.path == "/count":
            title = f"count-{next(counter)}"
        elif url.path == "/set":
            title, cookie = "set", f"probe={url.query}; Max-Age=3600; Path=/"
        elif url.path == "/echo":
            title = f"sent[{self.headers.get('Cookie', '')}]"
        body = f"<!doctype html><title>{html.escape(title)}</title>".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "max-age=3600")
        if cookie:
            self.send_header("Set-Cookie", cookie)
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(server.server_address[1], flush=True)
server.serve_forever()
