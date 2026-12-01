"""Loads or compiles the native WinRT bridge DLL via csc.exe + pythonnet."""

from __future__ import annotations

import subprocess
import sys
import threading
from pathlib import Path
from typing import Any

from win_island.config import get_config_dir

_LOCK = threading.Lock()
_BRIDGE_CLS: Any = None


def _compile_bridge(cs_path: Path, dll_path: Path) -> bool:
    fx = Path(r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319")
    csc = fx / "csc.exe"
    winmd_dir = Path(r"C:\Windows\System32\WinMetadata")
    if not csc.exists() or not winmd_dir.exists():
        return False

    args = [
        str(csc),
        "/nologo",
        "/optimize+",
        "/target:library",
        f"/out:{dll_path}",
        f"/r:{fx / 'System.Runtime.dll'}",
        f"/r:{winmd_dir / 'Windows.Foundation.winmd'}",
        f"/r:{winmd_dir / 'Windows.Media.winmd'}",
        f"/r:{winmd_dir / 'Windows.Storage.winmd'}",
        f"/r:{winmd_dir / 'Windows.UI.winmd'}",
        f"/r:{winmd_dir / 'Windows.ApplicationModel.winmd'}",
        str(cs_path),
    ]
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0x08000000)
    res = subprocess.run(args, capture_output=True, text=True, creationflags=flags)
    return res.returncode == 0 and dll_path.exists()


def get_native_bridge() -> Any:
    global _BRIDGE_CLS
    if _BRIDGE_CLS is not None:
        return _BRIDGE_CLS

    with _LOCK:
        if _BRIDGE_CLS is not None:
            return _BRIDGE_CLS

        here = Path(__file__).resolve().parent
        cs_path = here / "WinRTBridge.cs"
        bundled_dll = here / "WinRTBridge.dll"

        if getattr(sys, "frozen", False):
            if bundled_dll.exists():
                dll_path = bundled_dll
                needs_build = False
            else:
                dll_path = get_config_dir() / "WinRTBridge.dll"
                needs_build = not dll_path.exists()
        else:
            dll_path = bundled_dll
            needs_build = (not dll_path.exists()) or (
                cs_path.exists() and cs_path.stat().st_mtime > dll_path.stat().st_mtime
            )

        if needs_build:
            ok = _compile_bridge(cs_path, dll_path)
            if not ok and not dll_path.exists():
                return None

        try:
            import clr  # type: ignore

            clr.AddReference(str(dll_path))
            from WinIslandBridge import NativeBridge  # type: ignore

            _BRIDGE_CLS = NativeBridge
            return _BRIDGE_CLS
        except Exception:
            return None
