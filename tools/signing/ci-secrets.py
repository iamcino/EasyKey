#!/usr/bin/env python3
# Copies the GitHub Actions signing secrets to the clipboard, one at a time, without printing them.
#
# 1. EASYKEY_SIGN_PFX_BASE64   (the PFX, base64)
# 2. EASYKEY_SIGN_PFX_PASSWORD (the PFX password)
# Paste each into Settings > Secrets and variables > Actions. The clipboard is cleared at the end.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

import base64
import ctypes
from ctypes import wintypes
import sys

from common import LOCAL_PFX_PATH, PASSWORD_PATH, get_pinned_thumbprint, read_password


def set_clipboard_text(text):
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    user32.OpenClipboard.argtypes = [wintypes.HWND]
    user32.OpenClipboard.restype = wintypes.BOOL
    user32.EmptyClipboard.restype = wintypes.BOOL
    user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
    user32.SetClipboardData.restype = wintypes.HANDLE
    user32.CloseClipboard.restype = wintypes.BOOL
    kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
    kernel32.GlobalAlloc.restype = wintypes.HANDLE
    kernel32.GlobalLock.argtypes = [wintypes.HANDLE]
    kernel32.GlobalLock.restype = ctypes.c_void_p
    kernel32.GlobalUnlock.argtypes = [wintypes.HANDLE]
    kernel32.GlobalUnlock.restype = wintypes.BOOL
    kernel32.GlobalFree.argtypes = [wintypes.HANDLE]
    kernel32.GlobalFree.restype = wintypes.HANDLE

    data = (text + "\0").encode("utf-16-le")
    if not user32.OpenClipboard(None):
        raise ctypes.WinError(ctypes.get_last_error())
    handle = None
    try:
        if not user32.EmptyClipboard():
            raise ctypes.WinError(ctypes.get_last_error())
        handle = kernel32.GlobalAlloc(0x0042, len(data))
        if not handle:
            raise ctypes.WinError(ctypes.get_last_error())
        locked = kernel32.GlobalLock(handle)
        if not locked:
            raise ctypes.WinError(ctypes.get_last_error())
        ctypes.memmove(locked, data, len(data))
        kernel32.GlobalUnlock(handle)
        if not user32.SetClipboardData(13, handle):
            raise ctypes.WinError(ctypes.get_last_error())
        handle = None
    finally:
        if handle:
            kernel32.GlobalFree(handle)
        user32.CloseClipboard()


def main():
    try:
        if not LOCAL_PFX_PATH.is_file():
            raise RuntimeError(f"PFX not found: {LOCAL_PFX_PATH}")
        if not PASSWORD_PATH.is_file():
            raise RuntimeError(f"Password file not found: {PASSWORD_PATH}")

        try:
            set_clipboard_text(base64.b64encode(LOCAL_PFX_PATH.read_bytes()).decode("ascii"))
            input("EASYKEY_SIGN_PFX_BASE64 is on the clipboard. Paste it into GitHub, then press Enter: ")

            password = read_password(PASSWORD_PATH)
            set_clipboard_text(password)
            input("EASYKEY_SIGN_PFX_PASSWORD is on the clipboard. Paste it into GitHub, then press Enter: ")
        finally:
            set_clipboard_text(" ")
            print("Clipboard cleared.")
        print(f"Also set the variable EASYKEY_EXPECTED_THUMBPRINT to {get_pinned_thumbprint()}")
        return 0
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
