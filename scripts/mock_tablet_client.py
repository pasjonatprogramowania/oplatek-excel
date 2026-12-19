#!/usr/bin/env python3
"""Symulator tabletu do testów E2E bez fizycznego urządzenia.

Łączy się z serwerem WebSocket aplikacji desktopowej (domyślnie uruchomionej
przez `cargo run --bin ws_demo -- --auto-request`), autoryzuje się tokenem,
odbiera SIGNATURE_REQUEST i odsyła wygenerowany testowy podpis PNG.

Wymagania: Python 3.8+ (tylko biblioteka standardowa).

Przykład:
    python scripts/mock_tablet_client.py --url ws://192.168.1.20:8765/ws --token <TOKEN>

Kod wyjścia: 0 gdy desktop potwierdził podpis (SIGNATURE_ACK status=ok), 1 w przeciwnym razie.
"""

from __future__ import annotations

import argparse
import base64
import json
import math
import os
import socket
import struct
import sys
import time
import zlib
from datetime import datetime, timezone
from urllib.parse import urlparse

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


# ---------------------------------------------------------------------------
# Minimalny klient WebSocket (RFC 6455), wystarczający do testu.
# ---------------------------------------------------------------------------
class WebSocketClient:
    def __init__(self, url: str, timeout: float = 10.0) -> None:
        parsed = urlparse(url)
        if parsed.scheme != "ws":
            raise ValueError("Obsługiwany jest tylko adres ws:// (bez TLS).")
        self.host = parsed.hostname or "127.0.0.1"
        self.port = parsed.port or 80
        self.path = parsed.path or "/ws"
        if parsed.query:
            self.path += "?" + parsed.query
        self.sock = socket.create_connection((self.host, self.port), timeout=timeout)
        self.sock.settimeout(timeout)
        self._handshake()

    def _handshake(self) -> None:
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        request = (
            f"GET {self.path} HTTP/1.1\r\n"
            f"Host: {self.host}:{self.port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n"
            "\r\n"
        )
        self.sock.sendall(request.encode("ascii"))
        response = b""
        while b"\r\n\r\n" not in response:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise ConnectionError("Serwer zamknął połączenie podczas handshake.")
            response += chunk
        head = response.split(b"\r\n\r\n", 1)[0].decode("latin-1")
        status_line = head.split("\r\n", 1)[0]
        if "101" not in status_line:
            raise ConnectionError(f"Handshake WebSocket odrzucony: {status_line}")
        if "sec-websocket-accept" not in head.lower():
            raise ConnectionError("Brak nagłówka Sec-WebSocket-Accept w odpowiedzi.")

    def _send_frame(self, opcode: int, payload: bytes) -> None:
        header = bytearray([0x80 | opcode])
        length = len(payload)
        if length < 126:
            header.append(0x80 | length)
        elif length < 65536:
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        mask = os.urandom(4)
        header += mask
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(bytes(header) + masked)

    def send_text(self, text: str) -> None:
        self._send_frame(0x1, text.encode("utf-8"))

    def send_json(self, value: dict) -> None:
        self.send_text(json.dumps(value, ensure_ascii=False))

    def _recv_exact(self, count: int) -> bytes:
        data = b""
        while len(data) < count:
            chunk = self.sock.recv(count - len(data))
            if not chunk:
                raise ConnectionError("Połączenie WebSocket zostało zamknięte.")
            data += chunk
        return data

    def recv_frame(self) -> tuple[int, bytes]:
        first, second = self._recv_exact(2)
        opcode = first & 0x0F
        masked = bool(second & 0x80)
        length = second & 0x7F
        if length == 126:
            length = struct.unpack(">H", self._recv_exact(2))[0]
        elif length == 127:
            length = struct.unpack(">Q", self._recv_exact(8))[0]
        mask = self._recv_exact(4) if masked else None
        payload = self._recv_exact(length)
        if mask:
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        return opcode, payload

    def recv_text(self, deadline: float) -> str:
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("Przekroczono czas oczekiwania na wiadomość.")
            self.sock.settimeout(remaining)
            opcode, payload = self.recv_frame()
            if opcode == 0x1:
                return payload.decode("utf-8")
            if opcode == 0x8:
                raise ConnectionError("Serwer zamknął połączenie (CLOSE).")
            if opcode == 0x9:  # ping -> pong
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            raise ConnectionError(f"Nieoczekiwana ramka WebSocket (opcode={opcode}).")

    def close(self) -> None:
        try:
            self._send_frame(0x8, struct.pack(">H", 1000))
        except OSError:
            pass
        try:
            self.sock.close()
        except OSError:
            pass


# ---------------------------------------------------------------------------
# Testowy podpis PNG (przezroczysty, rysowany sinusoidalną kreską).
# ---------------------------------------------------------------------------
def _png_chunk(tag: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


def make_signature_png(width: int = 320, height: int = 120) -> bytes:
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # filtr None
        for x in range(width):
            t = x / max(width - 1, 1)
            wave = height / 2 + math.sin(t * math.pi * 4) * height * 0.18
            ink = abs(y - wave) < 1.6 and 8 < x < width - 8
            if ink:
                raw += bytes((17, 24, 39, 255))
            else:
                raw += bytes((0, 0, 0, 0))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        PNG_SIGNATURE
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + _png_chunk(b"IEND", b"")
    )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Symulator tabletu do testów E2E aplikacji desktopowej."
    )
    parser.add_argument("--url", help="Adres WebSocket, np. ws://192.168.1.10:8765/ws")
    parser.add_argument("--token", help="Token parowania z aplikacji desktopowej")
    parser.add_argument(
        "--pairing",
        help='Zamiast --url/--token: JSON z kodu QR {"ws_url","token","host_name"}',
    )
    parser.add_argument(
        "--timeout", type=float, default=30.0, help="Maksymalny czas testu w sekundach"
    )
    parser.add_argument(
        "--device-name",
        default="Mock Tablet E2E",
        help="Nazwa urządzenia zgłaszana desktopowi",
    )
    parser.add_argument(
        "--auth-only",
        action="store_true",
        help="Zakończ po udanej autoryzacji (test serwera WebSocket bez podpisu)",
    )
    args = parser.parse_args()

    url, token = args.url, args.token
    if args.pairing:
        pairing = json.loads(args.pairing)
        url, token = pairing["ws_url"], pairing["token"]
    if not url or not token:
        parser.error("Podaj --url i --token albo --pairing (JSON).")

    deadline = time.monotonic() + args.timeout
    client = WebSocketClient(url)
    request_id = None
    try:
        client.send_json(
            {
                "type": "AUTH",
                "token": token,
                "device_name": args.device_name,
                "platform": "other",
            }
        )
        while True:
            message = json.loads(client.recv_text(deadline))
            kind = message.get("type")
            print(f"[mock] <- {json.dumps(message, ensure_ascii=False)[:300]}")
            if kind == "AUTH_OK":
                print(
                    f"[mock] autoryzacja OK (host: {message.get('host_name')}, protocol_version: {message.get('protocol_version')})"
                )
                if args.auth_only:
                    return 0
            elif kind == "AUTH_ERROR":
                print(
                    f"[mock] BŁĄD autoryzacji: {message.get('code')} {message.get('message')}",
                    file=sys.stderr,
                )
                return 1
            elif kind == "PING":
                client.send_json({"type": "PONG"})
            elif kind == "PONG":
                pass
            elif kind == "SIGNATURE_CANCEL_BY_HOST":
                print("[mock] desktop anulował żądanie", file=sys.stderr)
                return 1
            elif kind == "SIGNATURE_REQUEST":
                request_id = message["request_id"]
                png = make_signature_png()
                width, height = struct.unpack(">II", png[16:24])
                signed_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
                print(
                    f"[mock] żądanie {request_id}: „{message.get('title')}” / „{message.get('subtitle')}” -> wysyłam podpis {width}x{height}"
                )
                client.send_json(
                    {
                        "type": "SIGNATURE_SUBMITTED",
                        "request_id": request_id,
                        "image_png_base64": base64.b64encode(png).decode("ascii"),
                        "width": width,
                        "height": height,
                        "signed_at": signed_at,
                    }
                )
            elif kind == "SIGNATURE_ACK":
                if message.get("status") == "ok":
                    print(
                        f"[mock] SUKCES: desktop zapisał podpis (request_id={message.get('request_id')})"
                    )
                    return 0
                print(
                    f"[mock] desktop odrzucił podpis: {message.get('message')}",
                    file=sys.stderr,
                )
                return 1
            else:
                print(f"[mock] nieznana wiadomość: {kind}", file=sys.stderr)
    except (TimeoutError, ConnectionError, OSError, ValueError) as error:
        print(f"[mock] błąd: {error}", file=sys.stderr)
        return 1
    finally:
        client.close()


if __name__ == "__main__":
    sys.exit(main())
