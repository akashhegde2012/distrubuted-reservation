import argparse
import asyncio
import contextlib
import signal
from typing import Optional

import uvicorn

from .sniffer import UDPSniffer
from .web import PacketHub, create_app, serialize_packet


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Passive UDP sniffer for the distributed reservation system."
    )
    parser.add_argument(
        "--port",
        type=int,
        default=5000,
        help="UDP port to monitor (defaults to the reservation server port).",
    )
    parser.add_argument(
        "--interface",
        type=str,
        default=None,
        help="Network interface name or bind address to listen on.",
    )
    parser.add_argument(
        "--ui-host",
        type=str,
        default="127.0.0.1",
        help="Host interface for serving the web UI (default: 127.0.0.1).",
    )
    parser.add_argument(
        "--ui-port",
        type=int,
        default=8000,
        help="TCP port for the web UI (default: 8000).",
    )
    return parser.parse_args()


async def async_main(port: int, interface: Optional[str], ui_host: str, ui_port: int) -> None:
    sniffer = UDPSniffer(port, interface=interface)
    hub = PacketHub()
    app = create_app(hub)
    await sniffer.start()
    print(
        f"Started UDP capture on port {port} "
        f"(interface={interface or 'any'}, backend=pyshark)."
    )
    print(f"Web dashboard available at http://{ui_host}:{ui_port}")

    async def pump_packets() -> None:
        async for packet in sniffer.packets():
            payload = serialize_packet(packet, port)
            await hub.publish(payload)

    packet_task = asyncio.create_task(pump_packets())

    config = uvicorn.Config(app, host=ui_host, port=ui_port, log_level="info", loop="asyncio")
    server = uvicorn.Server(config)

    def _handle_packet_task_completion(task: asyncio.Task[None]) -> None:
        if task.cancelled():
            return
        exc = task.exception()
        if exc is not None:
            server.should_exit = True

    packet_task.add_done_callback(_handle_packet_task_completion)

    async def shutdown() -> None:
        if not server.should_exit:
            server.should_exit = True

    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            loop.add_signal_handler(sig, lambda: asyncio.create_task(shutdown()))
        except NotImplementedError:
            # Windows event loops do not support signal handlers; rely on KeyboardInterrupt.
            pass

    try:
        await server.serve()
    finally:
        await sniffer.stop()
        await hub.close()
        if not packet_task.done():
            packet_task.cancel()
        with contextlib.suppress(asyncio.CancelledError):
            await packet_task


def main() -> None:
    args = parse_args()
    try:
        asyncio.run(async_main(args.port, args.interface, args.ui_host, args.ui_port))
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
