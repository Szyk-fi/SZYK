"""Local-only QA runner; writes the browser's report and screen proof to a fixed output folder."""
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import base64, json, re
ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT.parent / 'website-app-qa'
class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(ROOT), **kwargs)
    def do_POST(self):
        if self.path != '/__qa_artifact' or self.headers.get('Origin') != 'http://127.0.0.1:8771':
            self.send_error(403); return
        n = int(self.headers.get('Content-Length', '0'))
        if not 0 < n < 8_000_000:
            self.send_error(413); return
        try:
            data = json.loads(self.rfile.read(n))
            prefix = 'data:image/png;base64,'
            if not data['image'].startswith(prefix): raise ValueError('Expected PNG')
            image = base64.b64decode(data['image'][len(prefix):], validate=True)
            if not image.startswith(b'\x89PNG\r\n\x1a\n'): raise ValueError('Invalid PNG')
            OUT.mkdir(exist_ok=True)
            (OUT / 'chop-browser.png').write_bytes(image)
            (OUT / 'browser-checks.txt').write_text(data['report'])
            for name, value in data.get('screens', {}).items():
                if re.fullmatch(r'[a-z0-9-]{1,40}', name) and value.startswith(prefix):
                    (OUT / (name + '.png')).write_bytes(base64.b64decode(value[len(prefix):], validate=True))
        except (KeyError, ValueError, TypeError):
            self.send_error(400); return
        self.send_response(204); self.end_headers()
ThreadingHTTPServer(('127.0.0.1', 8771), Handler).serve_forever()
