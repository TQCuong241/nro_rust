import struct
import sys
import re
from io import BytesIO
from pathlib import Path
from PIL import Image


workspace = Path(__file__).resolve().parents[2]
resources = Path(sys.argv[1]) if len(sys.argv) > 1 else workspace / "client/legacy/CuongBro_Client/Assets/Resources"
server_resources = Path(sys.argv[2]) if len(sys.argv) > 2 else workspace / "server/data/res"
output = Path(__file__).resolve().parents[1] / "bootstrap/client-shell.bin"
names = [
    "mainimage/btn0left", "mainimage/btn0mid", "mainimage/btn0right",
    "mainimage/btn1left", "mainimage/btn1mid", "mainimage/btn1right",
    "mainimage/logo1", "mainimage/myTexture2dimgPopup", "mainimage/myTexture2dtf",
    "mainimage/myTexture2dbtnl", "mainimage/myTexture2dbtnlf", "mainimage/myTexture2dbong",
    "mainimage/myTexture2dpanel", "mainimage/myTexture2dHP", "mainimage/myTexture2dMP",
    "mainimage/modmenu", "mainimage/myTexture2dchat", "mainimage/baycapsule",
    "mainimage/khuvuc", "mainimage/myTexture2dPea0", "mainimage/myTexture2dfocus",
    "mainimage/myTexture2dfirebtn0", "mainimage/myTexture2dskill", "mainimage/myTexture2dskill2",
    "IconChucNang/tuido", "mainimage/shadowBig",
    "mainimage/myTexture2dbtMenu1", "mainimage/myTexture2dbtMenu2",
    "mainimage/myTexture2dbtX", "mainimage/myTexture2dimgMoney",
    "mainimage/myTexture2dimgDiamond", "mainimage/luongkhoa",
    "mainimage/myTexture2dup", "mainimage/myTexture2ddown",
    "mainimage/myTexture2dimgPopup2", "mainimage/myTexture2dbd3",
    "mainimage/star", "mainimage/starE", "mainimage/star8", "mainimage/o_0", "mainimage/o_1",
    "mainimage/o_2", "mainimage/o_3",
    "mainimage/myTexture2dmobHP",
    "mainimage/myTexture2dstat", "mainimage/myTexture2df",
    "mainimage/myTexture2dbd2", "mainimage/myTexture2darrow3",
]
names.extend(f"mainimage/myTexture2dgoc{number}" for number in range(1, 7))
names.extend(f"mainimage/myTexture2dlineColor{number}" for number in ["00", "01", "02", "20", "21", "22"])
names.extend(f"e/e_{effect}" for effect in range(9, 29))
names.extend(f"mainimage/myTexture2dthucuoi{number}" for number in [10, 11, 20, 21, 22, 23, 30, 31])
names.extend(["mainimage/myTexture2drong", "mainimage/myTexture2dcanhrong"])
names.extend(f"mainimage/myTexture2dmaybay{number}" for number in ["1", "2", "3", "4a", "4b"])
names.extend(f"img/map{planet}" for planet in range(3))
names.append("mainimage/hole")
high_res_ui_names = [
    "mainimage/12+", "mainimage/myTexture2dchat2", "mainimage/myTexture2dfirebtn1",
    "mainimage/myTexture2dfocus2", "mainimage/myTexture2dgocnhon", "mainimage/myTexture2dmenu",
    "mainimage/myTexture2dmpLost", "mainimage/myTexture2dPea1", "mainimage/new",
    "mainimage/tm-do", "mainimage/tm-vang", "mainimage/tm-xam", "mainimage/tm-xanh",
    "pc/chat", "pc/chat2",
]
high_res_ui_names.extend(f"radar/{number}" for number in range(24))
entries = {}
for s_id in range(39):
    source = resources / f"res/sound/{s_id}.wav"
    if source.is_file():
        entries[f"sound/{s_id}.wav"] = source.read_bytes()
for m_id in range(3):
    source = resources / f"res/music/{m_id}.wav"
    if source.is_file():
        entries[f"music/{m_id}.wav"] = source.read_bytes()
for zoom in range(1, 5):
    for number in [1, 2]:
        with Image.open(resources / f"btn{number}.png") as source:
            resized = source.convert("RGBA").resize((96 * zoom, 24 * zoom), Image.Resampling.BILINEAR)
            encoded = BytesIO()
            resized.save(encoded, format="PNG")
            entries[f"res/x{zoom}/mainimage/accountbtn{number}.png"] = encoded.getvalue()
    for name in names:
        source = resources / f"res/x{zoom}/{name}.png"
        if source.is_file():
            entries[f"res/x{zoom}/{name}.png".lower()] = source.read_bytes()
    for background in [0, 1, 2, 3, 4, 7, 8]:
        layers = 5 if background == 2 else 3 if background == 3 else 4
        for layer in range(layers):
            name = f"b{background}{layer}"
            source = server_resources / f"x{zoom}/{name}"
            if source.is_file():
                entries[f"res/x{zoom}/bg/{name}.png"] = source.read_bytes()
            elif zoom > 1:
                raise FileNotFoundError(f"Missing original login background: {source}")
    source = server_resources / f"x{zoom}/b63"
    if source.is_file():
        entries[f"res/x{zoom}/bg/b63.png"] = source.read_bytes()
    for effect in [100, 101, 108, 109]:
        for filename in ["data.bytes", "img.png"]:
            name = f"res/x{zoom}/effectdata/{effect}/{filename}"
            entries[name.lower()] = (resources / name).read_bytes()
for name in high_res_ui_names:
    path = f"res/x4/{name}.png"
    entries[path.lower()] = (resources / path).read_bytes()
for atlas in range(5):
    entries[f"res/x4/img/big{atlas}.png"] = (server_resources / f"x4/Big{atlas}").read_bytes()
for name in ["chelthm", "barmeneb"]:
    entries[f"font/{name}.ttf"] = (resources / f"fontsys/x2/{name}.ttf").read_bytes()
    for zoom in range(2, 5):
        metadata = (resources / f"fontsys/x{zoom}/{name}.ttf.meta").read_text()
        size = re.search(r"fontSize:\s*(\d+)", metadata).group(1)
        entries[f"font/x{zoom}/{name}.size"] = size.encode("ascii")
for map_id in [39, 40, 41]:
    for name in [str(map_id), f"mapTable{map_id}"]:
        entries[f"mymap/{name}.bytes".lower()] = (resources / f"res/mymap/{name}.bytes").read_bytes()
output.parent.mkdir(parents=True, exist_ok=True)
with output.open("wb") as archive:
    archive.write(b"CBRS1")
    archive.write(struct.pack(">H", len(entries)))
    for name, data in sorted(entries.items()):
        encoded = name.encode("ascii")
        archive.write(struct.pack(">H", len(encoded)))
        archive.write(encoded)
        archive.write(struct.pack(">I", len(data)))
        archive.write(data)
print(f"Packed {len(entries)} bootstrap assets, {output.stat().st_size:,} bytes")
