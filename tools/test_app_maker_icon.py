import struct
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest.mock import patch
import app_maker_icon as icon

class IconTests(unittest.TestCase):
    def test_geometry(self):
        self.assertEqual(icon.pixel(0,0),(0,0,0,0))
        self.assertEqual(icon.pixel(512,200),icon.BG)
        self.assertEqual(icon.pixel(320,350),icon.FG)
        self.assertEqual(icon.pixel(430,465),icon.BG)
        self.assertEqual(icon.pixel(720,372),icon.ACCENT)
        self.assertEqual(icon.pixel(668,700),icon.FG)

    def test_png(self):
        data = icon.png(32)
        self.assertEqual(data,icon.png(32))
        self.assertEqual(data[:8],b"\x89PNG\r\n\x1a\n")
        offset=8
        chunks={}
        while offset<len(data):
            n,tag=struct.unpack_from(">I4s",data,offset)
            value=data[offset+8:offset+8+n]
            crc,=struct.unpack_from(">I",data,offset+8+n)
            self.assertEqual(crc,zlib.crc32(tag+value)&0xffffffff)
            chunks[tag]=value
            offset+=12+n
        self.assertEqual(struct.unpack(">IIBBBBB",chunks[b"IHDR"]),(32,32,8,6,0,0,0))
        raw=zlib.decompress(chunks[b"IDAT"])
        self.assertEqual(len(raw),32*(1+32*4))
        self.assertEqual(raw[:5],b"\0"*5)
        self.assertIn(b"IEND",chunks)

    def test_iconset_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            out=Path(tmp)/"AppMaker.iconset"
            with patch("sys.argv",["icon",str(out),"--iconset"]), patch.object(icon,"png",return_value=b"test") as render:
                icon.main()
            self.assertEqual({p.name for p in out.iterdir()},
                {f"icon_{n}x{n}{suffix}.png" for n in (16,32,128,256,512) for suffix in ("","@2x")})
            self.assertEqual(render.call_count,7)

    def test_installer_bundle_contract(self):
        script=(Path(__file__).parent/"install_app_maker_mac.sh").read_text()
        self.assertIn("CFBundleIconFile</key><string>AppMaker.icns",script)
        self.assertIn("/usr/bin/iconutil -c icns",script)
        self.assertIn('Resources/AppMaker.icns"',script)

if __name__=="__main__":
    unittest.main()
