#!/usr/bin/env python3
"""
NRO RES & Part Studio - Interactive Web Server
Serves local sprite icons (x1..x4), parses/saves binary `data/update_data/part`,
loads costumes from live MongoDB (with offline fallback), and supports PNG upload + JSON project sync.
"""

from __future__ import annotations

import base64
import hashlib
import http.server
import io
import json
import os
import re
import shutil
import socketserver
import struct
import subprocess
import tempfile
import threading
import urllib.parse
from pathlib import Path
from typing import Any

from PIL import Image

HERE = Path(__file__).resolve().parent
NRO_CHILL_ROOT = HERE.parent.parent
WORKSPACE_ROOT = NRO_CHILL_ROOT.parent
DONE_ALL_SERVER_DATA = NRO_CHILL_ROOT / "Done_All" / "data"
CLIENT_ROOTS = (
    WORKSPACE_ROOT / "client" / "Done_All" / "PC",
    WORKSPACE_ROOT / "client",
)
SAVE_LOCK = threading.Lock()

MONGO_URI = os.environ.get("NRO_MONGODB_URI", "mongodb://127.0.0.1:27018/?replicaSet=nro-rs")
MONGO_DB = os.environ.get("NRO_MONGODB_DATABASE", "nrochill")
PORT = int(os.environ.get("NRO_RES_STUDIO_PORT", "8090"))

CHAR_INFO_33: list[list[list[int]]] = [
    [[0, -13, 34], [1, -8, 10], [1, -9, 16], [1, -9, 45]],
    [[0, -13, 35], [1, -8, 10], [1, -9, 17], [1, -9, 46]],
    [[1, -10, 33], [2, -10, 11], [2, -8, 16], [1, -12, 49]],
    [[1, -10, 32], [3, -12, 10], [3, -11, 15], [1, -13, 47]],
    [[1, -10, 34], [4, -8, 11], [4, -7, 17], [1, -12, 47]],
    [[1, -10, 34], [5, -12, 11], [5, -9, 17], [1, -13, 49]],
    [[1, -10, 33], [6, -10, 10], [6, -8, 16], [1, -12, 47]],
    [[0, -9, 36], [7, -5, 17], [7, -11, 25], [1, -8, 49]],
    [[0, -7, 35], [0, -18, 22], [7, -10, 25], [1, -7, 48]],
    [[1, -11, 35], [10, -3, 25], [12, -10, 26], [0, 0, 0]],
    [[1, -11, 37], [11, -3, 25], [12, -11, 27], [0, 0, 0]],
    [[0, -14, 34], [12, -8, 21], [9, -7, 31], [0, 0, 0]],
    [[0, -12, 35], [8, -5, 14], [8, -15, 29], [1, -9, 49]],
    [[1, -9, 34], [9, -12, 9], [10, -7, 19], [0, 0, 0]],
    [[1, -13, 34], [9, -12, 9], [11, -10, 19], [0, 0, 0]],
    [[1, -8, 32], [9, -12, 9], [2, -6, 15], [0, 0, 0]],
    [[1, -8, 32], [9, -12, 9], [13, -12, 16], [0, 0, 0]],
    [[0, -10, 31], [9, -12, 9], [7, -13, 20], [0, 0, 0]],
    [[0, -11, 32], [9, -12, 9], [8, -15, 26], [0, 0, 0]],
    [[0, -9, 33], [9, -12, 9], [14, -8, 18], [0, 0, 0]],
    [[0, -11, 33], [9, -12, 9], [15, -6, 19], [0, 0, 0]],
    [[0, -16, 31], [9, -12, 9], [9, -8, 28], [0, 0, 0]],
    [[0, -14, 34], [1, -8, 10], [8, -16, 28], [0, 0, 0]],
    [[0, -8, 36], [7, -5, 17], [0, -5, 25], [0, 0, 0]],
    [[0, -9, 31], [9, -12, 9], [0, -6, 20], [0, 0, 0]],
    [[2, -9, 36], [13, -5, 17], [16, -11, 25], [0, 0, 0]],
    [[1, -9, 34], [8, -5, 13], [10, -7, 19], [0, 0, 0]],
    [[1, -13, 34], [8, -5, 13], [11, -10, 19], [0, 0, 0]],
    [[1, -8, 32], [8, -5, 13], [2, -6, 15], [0, 0, 0]],
    [[1, -8, 32], [8, -5, 13], [13, -12, 16], [0, 0, 0]],
    [[0, -9, 33], [8, -5, 13], [14, -8, 18], [0, 0, 0]],
    [[0, -11, 33], [8, -5, 13], [15, -6, 19], [0, 0, 0]],
    [[0, -16, 32], [8, -5, 13], [9, -8, 29], [0, 0, 0]],
]

FRAME_NAMES_VI = [
    "Đứng chờ 1 (Idle 1)",
    "Đứng chờ 2 (Idle 2)",
    "Bay (Fly)",
    "Chạy 1 (Run 1)",
    "Chạy 2 (Run 2)",
    "Chạy 3 (Run 3)",
    "Chạy 4 (Run 4)",
    "Nhảy lên (Jump)",
    "Rơi xuống (Fall)",
    "Đá 1 (Kick 1)",
    "Đá cao 2 (High Kick)",
    "Đá giơ tay (Kick Up)",
    "Tụ Ki / Bay thẳng (Charge)",
    "Đấm thẳng 1 (Punch 1)",
    "Đấm mạnh 2 (Punch 2)",
    "Lướt tới (Dash)",
    "Đấm xoay lưng (Back Attack)",
    "Thủ thế / Gồng nhẹ (Ready)",
    "Giơ 2 tay / Chưởng (Raise)",
    "Tụ Kamehameha (Charge Kame)",
    "Bắn Kamehameha (Fire Kame)",
    "Đấm móc lên (Uppercut)",
    "Gồng Ki (Power Up)",
    "Đỡ đòn (Guard)",
    "Đứng thủ 2 (Guard Stand)",
    "Khung 25 (Hành tinh)",
    "Trên không - Đấm 1",
    "Trên không - Đấm 2",
    "Trên không - Lướt",
    "Trên không - Xoay lưng",
    "Trên không - Tụ Kame",
    "Trên không - Bắn Kame",
    "Trên không - Đấm móc",
]


def data_roots() -> list[Path]:
    roots = []
    primary = NRO_CHILL_ROOT / "data"
    if primary.is_dir():
        roots.append(primary)
    if DONE_ALL_SERVER_DATA.is_dir() and DONE_ALL_SERVER_DATA != primary:
        roots.append(DONE_ALL_SERVER_DATA)
    return roots


def client_cache_dirs() -> list[Path]:
    cache_keys = set()
    for root in data_roots():
        properties = root.parent / "server.properties"
        config = {}
        if properties.is_file():
            for line in properties.read_text(encoding="utf-8-sig").splitlines():
                key, _, value = line.partition("=")
                config[key.strip()] = value.strip()
        port = config.get("server.port", "14445")
        host = config.get("server.advertised_host", "127.0.0.1")
        for address in {"127.0.0.1", "localhost", host}:
            # Same FNV-1a endpoint key as the Rust client's server_cache_directory.
            digest = 0xCBF29CE484222325
            for byte in f"{address.lower()}:{port}".encode("utf-8"):
                digest = ((digest ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
            cache_keys.add(f"{digest:016x}")
    return [
        folder
        for client in CLIENT_ROOTS
        for key in sorted(cache_keys)
        if (folder := client / "rms_cache" / "servers" / key).is_dir()
    ]


def write_atomically(path: Path, content: bytes) -> None:
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".{path.name}.", delete=False) as staged:
        staged_path = Path(staged.name)
    try:
        staged_path.write_bytes(content)
        staged_path.replace(path)
    finally:
        staged_path.unlink(missing_ok=True)


def sync_client_part_caches(part_bytes: bytes) -> list[str]:
    written = []
    for cache_dir in client_cache_dirs():
        target = cache_dir / "NR_part"
        if target.is_file() and target.read_bytes() != part_bytes:
            write_atomically(target, part_bytes)
            written.append(str(target))
    return written


def parse_part_binary(part_path: Path) -> list[dict[str, Any]]:
    raw = part_path.read_bytes()
    count = struct.unpack(">H", raw[:2])[0]
    pos = 2
    parts = []
    for pid in range(count):
        kind = raw[pos]
        pos += 1
        frame_count = {0: 3, 1: 17, 2: 14}.get(kind)
        if frame_count is None:
            raise ValueError(f"Invalid part kind {kind} at id={pid}")
        frames = []
        for _ in range(frame_count):
            iid, dx, dy = struct.unpack(">hbb", raw[pos : pos + 4])
            pos += 4
            frames.append([iid, dx, dy])
        parts.append({"_id": pid, "type": kind, "data": frames})
    if pos != len(raw):
        raise ValueError(f"Part binary trailing bytes: pos={pos}, len={len(raw)}")
    return parts


def encode_part_binary(parts: list[dict[str, Any]]) -> bytes:
    buf = bytearray(struct.pack(">H", len(parts)))
    for pid, part in enumerate(parts):
        kind = int(part["type"])
        expected_fc = {0: 3, 1: 17, 2: 14}[kind]
        frames = part["data"]
        if len(frames) != expected_fc:
            raise ValueError(f"Part {pid} kind={kind} expects {expected_fc} frames, got {len(frames)}")
        buf.append(kind)
        for iid, dx, dy in frames:
            if not (-128 <= int(dx) <= 127 and -128 <= int(dy) <= 127):
                raise ValueError(f"Offset out of i8 range [-128..127] at part {pid}: ({dx}, {dy})")
            buf.extend(struct.pack(">hbb", int(iid), int(dx), int(dy)))
    return bytes(buf)


def run_mongosh_js(script: str) -> str:
    with tempfile.NamedTemporaryFile("w", suffix=".js", encoding="utf-8", delete=False) as tf:
        tf.write(script)
        tmp_path = tf.name
    try:
        proc = subprocess.run(
            ["mongosh", "--quiet", "--norc", MONGO_URI, "--file", tmp_path],
            capture_output=True,
            text=True,
            encoding="utf-8",
            timeout=12,
            check=False,
        )
        if proc.returncode != 0:
            raise RuntimeError(proc.stderr.strip() or proc.stdout.strip() or f"mongosh exited {proc.returncode}")
        return proc.stdout
    finally:
        try:
            os.unlink(tmp_path)
        except OSError:
            pass


def fetch_costumes_from_mongo_or_fallback() -> tuple[list[dict[str, Any]], str]:
    js = f"""
const db2 = db.getSiblingDB({json.dumps(MONGO_DB)});
const items = db2.item_template.find(
  {{ head: {{ $gte: 0 }}, body: {{ $gte: 0 }}, leg: {{ $gte: 0 }} }},
  {{ _id: 1, name: 1, description: 1, icon_id: 1, head: 1, body: 1, leg: 1, type: 1, gender: 1 }}
).sort({{ _id: -1 }}).toArray();
const avatars = {{}};
db2.head_avatar.find({{}}, {{ _id: 1, head_id: 1, avatar_id: 1 }}).forEach(a => {{
  const hid = a.head_id !== undefined ? a.head_id : a._id;
  avatars[hid] = a.avatar_id;
}});
const out = items.map(it => ({{
  item_id: it._id,
  name: it.name || ("Item #" + it._id),
  description: it.description || "",
  icon_id: it.icon_id,
  avatar_id: avatars[it.head] ?? null,
  head: it.head,
  body: it.body,
  leg: it.leg,
  type: it.type,
  gender: it.gender
}}));
print("JSON_START:" + JSON.stringify(out));
"""
    try:
        stdout = run_mongosh_js(js)
        for line in stdout.splitlines():
            if line.startswith("JSON_START:"):
                return json.loads(line[len("JSON_START:") :]), "mongodb"
    except Exception:
        pass

    # Fallback built-in presets if MongoDB is stopped
    fallback = [
        {
            "item_id": 1806,
            "name": "Cải trang Goku SSJ5",
            "description": "Siêu Saiyan 5 huyền thoại",
            "icon_id": 17664,
            "avatar_id": 17665,
            "head": 2317,
            "body": 2318,
            "leg": 2319,
            "type": 5,
            "gender": 3,
        },
        {
            "item_id": 1788,
            "name": "Cải trang Goku Blue",
            "description": "Chuẩn khung Goku Blue",
            "icon_id": 17529,
            "avatar_id": 17391,
            "head": 2287,
            "body": 2276,
            "leg": 2277,
            "type": 5,
            "gender": 3,
        },
    ]
    custom_manifest = NRO_CHILL_ROOT / "tools" / "custom_x4_costumes.json"
    if custom_manifest.is_file():
        reg = json.loads(custom_manifest.read_text(encoding="utf-8"))
        for c in reg.get("costumes", []):
            fallback.append(
                {
                    "item_id": c["item_id"],
                    "name": c["name"],
                    "description": "Custom x4",
                    "icon_id": c["icon_id"],
                    "avatar_id": c.get("avatar_id"),
                    "head": c["head"],
                    "body": c["body_part"],
                    "leg": c["leg_part"],
                    "type": 5,
                    "gender": 3,
                }
            )
    return fallback, "offline_fallback"


def resolve_icon_path(icon_id: int, zoom: int = 4) -> Path | None:
    zoom = max(1, min(4, int(zoom)))
    # Prefer the source data tree, trying the requested zoom before its fallbacks.
    zoom_order = [zoom] + [z for z in (4, 3, 2, 1) if z != zoom]
    for root in data_roots():
        for z in zoom_order:
            p = root / "icon" / f"x{z}" / f"{icon_id}.png"
            if p.is_file():
                return p
    return None


def save_parts_to_disk_and_db(updated_parts: dict[int, dict[str, Any]]) -> dict[str, Any]:
    roots = data_roots()
    if not roots:
        raise RuntimeError("Không tìm thấy thư mục data/")

    base_parts = parse_part_binary(roots[0] / "update_data" / "part")
    saved_ids: list[int] = []
    for pid, part_obj in updated_parts.items():
        pid_int = int(pid)
        if not (0 <= pid_int < len(base_parts)):
            raise ValueError(f"Part ID {pid_int} nằm ngoài phạm vi [0..{len(base_parts)-1}]")
        if int(part_obj["type"]) != int(base_parts[pid_int]["type"]):
            raise ValueError(f"Part {pid_int} không khớp type ({part_obj['type']} vs {base_parts[pid_int]['type']})")
        base_parts[pid_int] = {
            "_id": pid_int,
            "type": int(part_obj["type"]),
            "data": [[int(f[0]), int(f[1]), int(f[2])] for f in part_obj["data"]],
        }
        saved_ids.append(pid_int)

    new_binary = encode_part_binary(base_parts)
    written_files = []
    for root in roots:
        target = root / "update_data" / "part"
        bak = root / "update_data" / "part.bak"
        if target.is_file() and not bak.exists():
            shutil.copy2(target, bak)
        write_atomically(target, new_binary)
        written_files.append(str(target))

    written_files.extend(sync_client_part_caches(new_binary))

    mongo_synced = False
    mongo_error = None
    try:
        docs = [base_parts[pid] for pid in saved_ids]
        js = f"""
const db2 = db.getSiblingDB({json.dumps(MONGO_DB)});
const docs = {json.dumps(docs)};
for (const p of docs) {{
  db2.part.replaceOne(
    {{ _id: p._id }},
    {{
      _id: p._id,
      type: p.type,
      data: p.data,
      _nro_import: {{ order: NumberLong(String(p._id)), had_id: true, original_id: p._id }}
    }},
    {{ upsert: true }}
  );
}}
print("MONGO_SYNCED_OK:" + docs.length);
"""
        out = run_mongosh_js(js)
        mongo_synced = "MONGO_SYNCED_OK:" in out
    except Exception as exc:
        mongo_error = str(exc)

    return {
        "saved_part_ids": sorted(saved_ids),
        "part_binary_bytes": len(new_binary),
        "part_sha256": hashlib.sha256(new_binary).hexdigest()[:16],
        "written_files": written_files,
        "mongo_synced": mongo_synced,
        "mongo_error": mongo_error,
    }


def save_uploaded_icon_png(icon_id: int, data_url_or_b64: str) -> dict[str, Any]:
    if icon_id <= 0 or icon_id == 2955:
        raise ValueError("Không được ghi đè icon sentinel 2955 hoặc <= 0")
    b64_part = data_url_or_b64.split(",", 1)[1] if "," in data_url_or_b64 else data_url_or_b64
    raw = base64.b64decode(b64_part)
    im4 = Image.open(io.BytesIO(raw)).convert("RGBA")
    w4, h4 = im4.size
    # Ensure exact multiple of 4 at x4 (pad symmetrically if needed)
    nw = max(4, ((w4 + 3) // 4) * 4)
    nh = max(4, ((h4 + 3) // 4) * 4)
    if (nw, nh) != (w4, h4):
        padded = Image.new("RGBA", (nw, nh), (0, 0, 0, 0))
        padded.alpha_composite(im4, ((nw - w4) // 2, nh - h4))
        im4 = padded

    written = []
    client_caches = client_cache_dirs()
    roots = data_roots()
    refreshed_caches = 0
    for z in (1, 2, 3, 4):
        imz = im4 if z == 4 else im4.resize((nw * z // 4, nh * z // 4), Image.Resampling.LANCZOS)
        png = io.BytesIO()
        imz.save(png, format="PNG", optimize=True)
        content = png.getvalue()
        for root in roots:
            out_dir = root / "icon" / f"x{z}"
            out_dir.mkdir(parents=True, exist_ok=True)
            out_path = out_dir / f"{icon_id}.png"
            write_atomically(out_path, content)
            written.append(str(out_path))
        for cache_dir in client_caches:
            cache_icon = cache_dir / f"x{z}_icon_{icon_id}.png"
            if cache_icon.is_file() and cache_icon.read_bytes() != content:
                write_atomically(cache_icon, content)
                refreshed_caches += 1
    return {
        "icon_id": icon_id,
        "x4_size": [nw, nh],
        "written": len(written),
        "refreshed_client_icons": refreshed_caches,
    }


class ResStudioHandler(http.server.BaseHTTPRequestHandler):
    server_version = "NroResStudio/1.0"

    def log_message(self, fmt: str, *args: Any) -> None:
        pass

    def _send_bytes(self, status: int, content_type: str, data: bytes, extra_headers: dict[str, str] | None = None) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        if extra_headers:
            for k, v in extra_headers.items():
                self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def _send_json(self, status: int, obj: Any) -> None:
        payload = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self._send_bytes(status, "application/json; charset=utf-8", payload)

    def _read_json_body(self) -> Any:
        length = int(self.headers.get("Content-Length", "0"))
        if length <= 0 or length > 16 * 1024 * 1024:
            raise ValueError("Invalid Content-Length")
        raw = self.rfile.read(length)
        return json.loads(raw.decode("utf-8"))

    def do_GET(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)

        if path in ("/", "/index.html"):
            html_bytes = (HERE / "index.html").read_bytes()
            self._send_bytes(200, "text/html; charset=utf-8", html_bytes, {"Cache-Control": "no-store"})
            return

        if path == "/healthz":
            self._send_json(200, {"ok": True, "service": "NroResStudio"})
            return

        m_icon = re.fullmatch(r"/api/icon/(\d+)\.png", path)
        if m_icon:
            icon_id = int(m_icon.group(1))
            zoom = int(qs.get("zoom", ["4"])[0])
            icon_path = resolve_icon_path(icon_id, zoom=zoom)
            if icon_path is None:
                # 1x1 transparent fallback PNG
                buf = io.BytesIO()
                Image.new("RGBA", (4, 4), (0, 0, 0, 0)).save(buf, format="PNG")
                self._send_bytes(404, "image/png", buf.getvalue())
                return
            self._send_bytes(200, "image/png", icon_path.read_bytes(), {"Cache-Control": "no-store"})
            return

        if path == "/api/bootstrap":
            roots = data_roots()
            parts = parse_part_binary(roots[0] / "update_data" / "part")
            costumes, source = fetch_costumes_from_mongo_or_fallback()
            # Keep parts compactly keyed by id for instant frontend lookup
            parts_by_id = {str(p["_id"]): p for p in parts}
            self._send_json(
                200,
                {
                    "ok": True,
                    "catalog_source": source,
                    "data_roots": [str(r) for r in roots],
                    "part_count": len(parts),
                    "costumes": costumes,
                    "parts": parts_by_id,
                    "char_info": CHAR_INFO_33,
                    "frame_names": FRAME_NAMES_VI,
                },
            )
            return

        if path == "/api/parts":
            parts = parse_part_binary(data_roots()[0] / "update_data" / "part")
            self._send_json(200, {"ok": True, "parts": {str(p["_id"]): p for p in parts}})
            return

        self._send_json(404, {"ok": False, "error": "Not found"})

    def do_POST(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        try:
            body = self._read_json_body()
            if path == "/api/save-parts":
                raw_parts = body.get("parts", {})
                if not isinstance(raw_parts, dict) or not raw_parts:
                    raise ValueError("Thiếu dữ liệu parts để lưu")
                typed = {int(k): v for k, v in raw_parts.items()}
                with SAVE_LOCK:
                    result = save_parts_to_disk_and_db(typed)
                self._send_json(200, {"ok": True, **result})
                return

            if path == "/api/upload-icon":
                icon_id = int(body["icon_id"])
                png_b64 = str(body["png_data_url"])
                with SAVE_LOCK:
                    result = save_uploaded_icon_png(icon_id, png_b64)
                self._send_json(200, {"ok": True, **result})
                return

            self._send_json(404, {"ok": False, "error": "Unknown POST route"})
        except Exception as exc:
            self._send_json(400, {"ok": False, "error": str(exc)})


class ReusableThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    allow_reuse_address = True
    daemon_threads = True


def main() -> None:
    srv = ReusableThreadingHTTPServer(("127.0.0.1", PORT), ResStudioHandler)
    print(f"NRO_RES_STUDIO_READY http://127.0.0.1:{PORT}", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
