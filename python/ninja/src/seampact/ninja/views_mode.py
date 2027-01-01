"""The target option `views` the runtime runs; kept apart from `seampact.ninja.runtime` so reading it imports
neither Django settings nor Ninja."""

from enum import StrEnum


class ViewsMode(StrEnum):
    """The target option `views`: plain views, or `async def` views Django runs natively under ASGI."""

    SYNC = "sync"
    ASYNC = "async"
