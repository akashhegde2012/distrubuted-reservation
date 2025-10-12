import asyncio
from typing import AsyncIterator, Optional

import pyshark  # type: ignore


class UDPSniffer:
    """
    Minimal asynchronous wrapper around ``pyshark.LiveCapture``.

    The sniffer mirrors the behaviour of the simple reference script:

    ```python
    capture = pyshark.LiveCapture(interface='lo0', bpf_filter='udp port 5000')
    for packet in capture.sniff_continuously():
        print(packet)
    ```

    We run ``sniff_continuously`` in a thread so callers can consume packets
    through an async iterator without blocking the event loop.
    """

    def __init__(self, port: int, *, interface: Optional[str] = None) -> None:
        self.port = port
        self.interface = interface
        self.queue: asyncio.Queue[object] = asyncio.Queue()
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._stop = asyncio.Event()
        self._task: Optional[asyncio.Task[None]] = None
        self._sentinel = object()

    async def start(self) -> None:
        if self._task is not None:
            raise RuntimeError("sniffer already running")

        self._loop = asyncio.get_running_loop()
        self._stop.clear()
        self._task = asyncio.create_task(self._run_capture())

    async def stop(self) -> None:
        if self._task is None:
            return

        self._stop.set()
        await self._task
        self._task = None

    async def packets(self) -> AsyncIterator[object]:
        while True:
            packet = await self.queue.get()
            if packet is self._sentinel:
                break
            yield packet

    async def _run_capture(self) -> None:
        await asyncio.to_thread(self._consume_packets)

    def _consume_packets(self) -> None:
        capture_kwargs = {"bpf_filter": f"udp port {self.port}"}
        if self.interface:
            capture_kwargs["interface"] = self.interface

        try:
            capture = pyshark.LiveCapture(**capture_kwargs)  # type: ignore[arg-type]
        except Exception:
            self._push(self._sentinel)
            return

        try:
            for packet in capture.sniff_continuously():
                if self._stop.is_set():
                    break
                self._push(packet)
        finally:
            try:
                capture.close()  # type: ignore[call-arg]
            except Exception:
                pass
            self._push(self._sentinel)

    def _push(self, packet: object) -> None:
        if not self._loop:
            return
        self._loop.call_soon_threadsafe(self.queue.put_nowait, packet)
