"""Shared typed journey failures; safe to import without Windows dependencies."""
class JourneyFailure(Exception):
    def __init__(self, code, reason, *, transient=False, details=None):
        super().__init__(reason)
        self.code = code
        self.reason = reason
        self.transient = transient
        self.details = details or {}
