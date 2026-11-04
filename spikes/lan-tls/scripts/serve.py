#!/usr/bin/env python3
"""HLS file server for APL-135. 8840 plain, 8841 self-signed, 8842 local CA. Logs requests and TLS failures."""
import http.server, os, ssl, sys, threading, time

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build")
LOG = open(sys.argv[1], "a", buffering=1)
T0 = time.time()
def log(s): LOG.write(f"{time.time()-T0:9.3f} {s}\n")

class H(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    extensions_map = {".m3u8": "application/vnd.apple.mpegurl", ".m4s": "video/iso.segment", ".mp4": "video/mp4", "": "application/octet-stream"}
    def __init__(self, *a, **k): super().__init__(*a, directory=ROOT, **k)
    def log_message(self, f, *a):
        log(f"{self.server.server_port} {self.client_address[0]} {f % a} ua={self.headers.get('User-Agent','')[:40]}")

class S(http.server.ThreadingHTTPServer):
    daemon_threads = True
    def __init__(self, port, ctx):
        self.ctx = ctx
        super().__init__(("0.0.0.0", port), H)
    def finish_request(self, request, client_address):
        if self.ctx:
            try:
                request = self.ctx.wrap_socket(request, server_side=True)
                log(f"{self.server_port} tls ok {request.version()} {request.cipher()[0]}")
            except Exception as e:
                log(f"{self.server_port} TLS FAILED {type(e).__name__}: {e}")
                return
        H(request, client_address, self)
    def handle_error(self, request, client_address):
        pass

def ctx(cert, key):
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.load_cert_chain(os.path.join(ROOT, "certs", cert), os.path.join(ROOT, "certs", key))
    return c

for port, c in ((8840, None), (8841, ctx("self.pem", "self.key")), (8842, ctx("leaf-chain.pem", "leaf.key"))):
    threading.Thread(target=S(port, c).serve_forever, daemon=True).start()
print("SERVING", flush=True)
time.sleep(float(sys.argv[2]))
