#!/usr/bin/env python3
"""Discover or collect HTTPS references for App Maker; no third-party packages."""
import argparse
import json
import ipaddress
import pathlib
import socket
import urllib.parse
import urllib.request
from html.parser import HTMLParser

class Text(HTMLParser):
    def __init__(self):
        super().__init__()
        self.skip = 0
        self.parts = []
    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style", "noscript"): self.skip += 1
        if tag in ("p", "div", "li", "h1", "h2", "h3", "br"): self.parts.append("\n")
    def handle_endtag(self, tag):
        if tag in ("script", "style", "noscript"): self.skip = max(0, self.skip - 1)
    def handle_data(self, data):
        if not self.skip: self.parts.append(data)

def validate(url):
    p = urllib.parse.urlsplit(url)
    if p.scheme != "https" or not p.hostname or p.username or p.password or p.port not in (None, 443):
        raise ValueError("Only public HTTPS sources are supported")
    for addr in socket.getaddrinfo(p.hostname, 443, type=socket.SOCK_STREAM):
        if not ipaddress.ip_address(addr[4][0]).is_global:
            raise ValueError("Private or reserved addresses are not allowed")

class Redirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        validate(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)

def collect(url):
    validate(url)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), Redirect())
    with opener.open(urllib.request.Request(url, headers={"User-Agent":"ROVE-App-Maker/1.0"}), timeout=15) as response:
        kind = response.headers.get_content_type()
        if kind not in ("text/html", "text/plain", "text/markdown"):
            raise ValueError("Unsupported source type: " + kind)
        body = response.read(500001)
        if len(body) > 500000: raise ValueError("Source exceeds 500 KB")
        text = body.decode(response.headers.get_content_charset() or "utf-8", errors="replace")
        if kind == "text/html":
            parser = Text()
            parser.feed(text)
            text = "".join(parser.parts)
        return " ".join(text.split())[:3000]

def discover(topic):
    """Use the English Wikipedia search API; no fabricated model-generated URLs."""
    query = urllib.parse.urlencode({"action":"query","list":"search","srsearch":topic,
        "srlimit":4,"format":"json","utf8":1})
    url = "https://en.wikipedia.org/w/api.php?" + query
    request = urllib.request.Request(url, headers={"User-Agent":"ROVE-App-Maker/1.0 (https://szyk.fi)"})
    with urllib.request.urlopen(request, timeout=15) as response:
        payload = json.loads(response.read(250000))
    return ["https://en.wikipedia.org/wiki/" + urllib.parse.quote(item["title"].replace(" ", "_"), safe="")
        for item in payload.get("query", {}).get("search", [])[:4]]

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("topic")
    p.add_argument("urls", nargs="*", help="Explicit references; omit to discover Wikipedia articles")
    p.add_argument("--output", type=pathlib.Path, required=True, help="directory containing App Maker brief.txt")
    args = p.parse_args()
    if not args.topic.strip() or len(args.topic) > 120 or len(args.urls) > 4:
        p.error("Supply a short topic and at most four URLs")
    try:
        urls = args.urls or discover(args.topic)
    except Exception as exc:
        p.error(f"Topic discovery failed: {exc}")
    sections = []
    for url in urls:
        try:
            text = collect(url)
            if text: sections.append("Source: " + url + "\n" + text)
        except Exception as exc:
            print(f"Skipped {url}: {exc}")
    if not sections: p.error("No source could be collected; existing files untouched")
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "research.txt").write_text("\n\n".join(sections), encoding="utf-8")
    (args.output / "topic.txt").write_text(args.topic, encoding="utf-8")
    print("Research collected. Select LEARN SKILL in ROVE App Maker.")

if __name__ == "__main__":
    main()
