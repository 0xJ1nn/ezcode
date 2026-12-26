import time


class Cache:
    """Keeps values for `seconds`, and at most `size` of them. The one used longest ago goes first."""

    def __init__(self, seconds, size, clock=time.monotonic):
        self.seconds = seconds
        self.size = size
        self.clock = clock
        self.entries = {}

    def get(self, key):
        entry = self.entries.pop(key, None)
        if entry is None:
            return None
        value, written = entry
        now = self.clock()
        if now - written >= self.seconds:
            return None
        self.entries[key] = (value, written)
        return value

    def put(self, key, value):
        self.entries.pop(key, None)
        while len(self.entries) >= self.size:
            del self.entries[next(iter(self.entries))]
        self.entries[key] = (value, self.clock())

    def drop(self, key):
        self.entries.pop(key, None)
