import asyncio
import json
from collections import deque
from dataclasses import dataclass
from typing import Deque, Dict, List, Optional, Tuple, TypedDict

from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.responses import HTMLResponse, JSONResponse
import importlib.resources as resources
import struct


class PacketPayload(TypedDict, total=False):
    id: int
    timestamp_iso: str
    timestamp_unix: float
    direction: str
    src_ip: Optional[str]
    src_port: Optional[int]
    dst_ip: Optional[str]
    dst_port: Optional[int]
    length: Optional[int]
    summary: str
    detail: str
    raw_hex: str
    payload_hex: str
    decoded: Dict[str, object]


@dataclass
class PacketHub:
    """In-memory fan-out of packet events to websocket subscribers."""

    history_size: int = 250
    queue_size: int = 256

    def __post_init__(self) -> None:
        self._history: Deque[PacketPayload] = deque(maxlen=self.history_size)
        self._queues: List[asyncio.Queue[Optional[PacketPayload]]] = []
        self._lock = asyncio.Lock()
        self._closed = False
        self._next_id = 0

    async def publish(self, packet: PacketPayload) -> None:
        if self._closed:
            return

        packet = dict(packet)  # shallow copy so subscribers cannot mutate shared history
        packet.setdefault("id", self._next_id)
        self._next_id += 1
        self._history.append(packet)

        async with self._lock:
            queues = list(self._queues)

        for queue in queues:
            if queue.full():
                try:
                    queue.get_nowait()
                except asyncio.QueueEmpty:
                    pass
            try:
                queue.put_nowait(packet)
            except asyncio.QueueFull:
                # If the queue is still full after a drop attempt, skip this update.
                continue

    async def subscribe(self) -> asyncio.Queue[Optional[PacketPayload]]:
        queue: asyncio.Queue[Optional[PacketPayload]] = asyncio.Queue(maxsize=self.queue_size)
        async with self._lock:
            self._queues.append(queue)
            history = list(self._history)

        for packet in history:
            await queue.put(packet)

        if self._closed:
            await queue.put(None)
        return queue

    async def unsubscribe(self, queue: asyncio.Queue[Optional[PacketPayload]]) -> None:
        async with self._lock:
            if queue in self._queues:
                self._queues.remove(queue)

    async def close(self) -> None:
        self._closed = True
        async with self._lock:
            queues = list(self._queues)

        for queue in queues:
            await queue.put(None)

    def history(self) -> List[PacketPayload]:
        return list(self._history)


def serialize_packet(packet, listen_port: int) -> PacketPayload:  # type: ignore[no-untyped-def]
    """Best-effort extraction of metadata from a pyshark packet."""

    timestamp_iso = ""
    timestamp_unix = 0.0
    try:
        sniff_time = packet.sniff_time
        timestamp_iso = sniff_time.isoformat()
        timestamp_unix = sniff_time.timestamp()
    except AttributeError:
        pass

    src_ip: Optional[str] = None
    dst_ip: Optional[str] = None
    try:
        ip_layer = packet.ip
        src_ip = getattr(ip_layer, "src", None)
        dst_ip = getattr(ip_layer, "dst", None)
    except AttributeError:
        pass

    src_port: Optional[int] = None
    dst_port: Optional[int] = None
    try:
        udp_layer = packet.udp
        try:
            src_port = int(getattr(udp_layer, "srcport", "") or 0)
        except (TypeError, ValueError):
            src_port = None
        try:
            dst_port = int(getattr(udp_layer, "dstport", "") or 0)
        except (TypeError, ValueError):
            dst_port = None
    except AttributeError:
        pass

    direction = "unknown"
    if dst_port == listen_port:
        direction = "inbound"
    elif src_port == listen_port:
        direction = "outbound"

    length: Optional[int] = None
    try:
        length_value = getattr(packet, "length", None)
        if length_value is not None:
            length = int(length_value)
    except (TypeError, ValueError):
        length = None

    summary = getattr(packet, "highest_layer", "UNKNOWN")

    detail = ""
    try:
        detail = str(packet)
    except Exception:
        detail = summary

    raw_hex = ""
    try:
        raw = packet.get_raw_packet()
        if isinstance(raw, bytes):
            raw_hex = raw.hex()
        elif isinstance(raw, str):
            raw_hex = raw.replace(":", "").lower()
    except Exception:
        raw_hex = ""

    payload_bytes, payload_hex = extract_udp_payload(packet)

    decoded = None
    if payload_bytes:
        summary_override, decoded_payload = decode_application_payload(payload_bytes, direction, listen_port)
        if decoded_payload is not None:
            decoded = decoded_payload
            summary = summary_override or summary

    payload = PacketPayload(
        timestamp_iso=timestamp_iso,
        timestamp_unix=timestamp_unix,
        direction=direction,
        src_ip=src_ip,
        src_port=src_port,
        dst_ip=dst_ip,
        dst_port=dst_port,
        length=length,
        summary=summary,
        detail=detail,
        raw_hex=raw_hex,
        payload_hex=payload_hex,
    )
    if decoded is not None:
        payload["decoded"] = decoded
    return payload


def create_app(hub: PacketHub) -> FastAPI:
    app = FastAPI(title="Distributed Reservation Visual Listener")

    @app.get("/", response_class=HTMLResponse)
    async def index() -> HTMLResponse:
        with resources.files("visual_listener").joinpath("static/index.html").open("r", encoding="utf-8") as fp:
            return HTMLResponse(fp.read())

    @app.get("/api/packets")
    async def get_packets() -> JSONResponse:
        return JSONResponse({"packets": hub.history()})

    @app.websocket("/ws")
    async def websocket_endpoint(websocket: WebSocket) -> None:
        await websocket.accept()
        queue = await hub.subscribe()
        try:
            while True:
                packet = await queue.get()
                if packet is None:
                    break
                await websocket.send_text(json.dumps(packet))
        except WebSocketDisconnect:
            pass
        finally:
            await hub.unsubscribe(queue)

    return app


DAY_NAMES = {
    0: "Monday",
    1: "Tuesday",
    2: "Wednesday",
    3: "Thursday",
    4: "Friday",
}

REQUEST_TYPES = {
    0: "QUERY",
    1: "BOOK",
    2: "UPDATE",
    3: "MONITOR",
}


def extract_udp_payload(packet) -> Tuple[bytes, str]:  # type: ignore[no-untyped-def]
    payload_bytes = b""
    try:
        udp_layer = packet.udp
    except AttributeError:
        udp_layer = None

    if udp_layer:
        payload_field = getattr(udp_layer, "payload", None)
        if payload_field:
            hex_str = str(payload_field).replace(":", "").strip()
            if hex_str:
                try:
                    payload_bytes = bytes.fromhex(hex_str)
                except ValueError:
                    payload_bytes = b""

    if not payload_bytes:
        try:
            data_layer = packet.data
            data_field = getattr(data_layer, "data", None)
            if data_field:
                hex_str = str(data_field).replace(":", "").strip()
                if hex_str:
                    payload_bytes = bytes.fromhex(hex_str)
        except AttributeError:
            pass

    payload_hex = payload_bytes.hex()
    return payload_bytes, payload_hex


def decode_application_payload(
    payload: bytes, direction: str, _listen_port: int
) -> Tuple[Optional[str], Optional[Dict[str, object]]]:
    if not payload:
        return None, None

    try:
        if direction == "inbound":
            summary, decoded = decode_request(payload)
        elif direction == "outbound":
            summary, decoded = decode_response(payload)
        else:
            summary, decoded = None, None
    except Exception:
        summary, decoded = None, None
    return summary, decoded


def decode_request(payload: bytes) -> Tuple[str, Optional[Dict[str, object]]]:
    if not payload:
        return "REQUEST", None

    msg_type = payload[0]
    request_name = REQUEST_TYPES.get(msg_type, f"UNKNOWN({msg_type})")
    pos = 1

    if msg_type == 0:  # QUERY
        name, pos = read_c_string(payload, pos)
        days = [_day_name(b) for b in payload[pos:]]
        decoded = {
            "role": "request",
            "type": "QueryRequest",
            "fields": {
                "facility_name": name,
                "days": days,
            },
        }
        return "QUERY REQUEST", decoded

    if msg_type == 1:  # BOOK
        facility, pos = read_c_string(payload, pos)
        if pos + 3 > len(payload):
            return "BOOK REQUEST", None
        day = _day_name(payload[pos])
        start_slot = payload[pos + 1]
        num_slots = payload[pos + 2]
        user_id = payload[pos + 3]
        decoded = {
            "role": "request",
            "type": "BookingRequest",
            "fields": {
                "facility_name": facility,
                "day": day,
                "start_slot": start_slot,
                "num_slots": num_slots,
                "user_id": user_id,
            },
        }
        return "BOOK REQUEST", decoded

    if msg_type == 2:  # UPDATE
        if pos + 2 > len(payload):
            return "UPDATE REQUEST", None
        confirmation_id = payload[pos]
        offset = struct.unpack("b", payload[pos + 1 : pos + 2])[0]
        decoded = {
            "role": "request",
            "type": "UpdateRequest",
            "fields": {
                "confirmation_id": confirmation_id,
                "offset": offset,
            },
        }
        return "UPDATE REQUEST", decoded

    if msg_type == 3:  # MONITOR
        if pos + 4 > len(payload):
            return "MONITOR REQUEST", None
        duration = int.from_bytes(payload[pos : pos + 4], "little", signed=False)
        decoded = {
            "role": "request",
            "type": "MonitorRequest",
            "fields": {
                "duration_seconds": duration,
            },
        }
        return "MONITOR REQUEST", decoded

    decoded = {
        "role": "request",
        "type": "UnknownRequest",
        "fields": {"raw_type": msg_type, "payload_hex": payload.hex()},
    }
    return f"{request_name} REQUEST", decoded


def decode_response(payload: bytes) -> Tuple[str, Optional[Dict[str, object]]]:
    length = len(payload)

    if length == 80:
        schedule = {}
        for idx, day in DAY_NAMES.items():
            start = idx * 16
            schedule[day] = list(payload[start : start + 16])
        decoded = {
            "role": "broadcast",
            "type": "FacilityRecord",
            "fields": {"schedule": schedule},
        }
        return "FACILITY RECORD", decoded

    if length >= 1 and payload[0] in (0, 1):
        success = bool(payload[0])
        pos = 1
        message, pos = read_c_string(payload, pos)
        remaining = payload[pos:]
        fields: Dict[str, object] = {"success": success, "message": message}
        if remaining:
            fields["confirmation_id"] = remaining[0]
            decoded = {
                "role": "response",
                "type": "BookingResponse",
                "fields": fields,
            }
            return "BOOK RESPONSE", decoded
        decoded = {
            "role": "response",
            "type": "UpdateResponse",
            "fields": fields,
        }
        return "UPDATE RESPONSE", decoded

    name, pos = read_c_string(payload, 0)
    availability = payload[pos:]
    blocks = [list(availability[i : i + 16]) for i in range(0, len(availability), 16)]
    decoded = {
        "role": "response",
        "type": "QueryResponse",
        "fields": {
            "facility_name": name,
            "availability_blocks": blocks,
        },
    }
    return "QUERY RESPONSE", decoded


def read_c_string(payload: bytes, pos: int) -> Tuple[str, int]:
    if pos >= len(payload):
        return "", pos
    try:
        end = payload.index(0, pos)
    except ValueError:
        end = len(payload)
    text = payload[pos:end].decode("utf-8", errors="replace")
    return text, min(end + 1, len(payload))


def _day_name(value: int) -> str:
    return DAY_NAMES.get(value, f"UNKNOWN({value})")
