#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Every library the packaged Windows files need is part of Windows or in the package.

usage: check-dlls.py <package dir>

A build machine has the Visual C++ runtime and a Vulkan loader; a user's PC may have neither, and
then Nyra does not start, or plays nothing (both found on a clean Windows 10, 2026-12-24)."""
import pathlib
import struct
import sys

# In every Windows 10 (1809+) and 11, 64-bit. Add a name only after finding it on a clean install.
WINDOWS = set(
    """advapi32 avicap32 avrt bcrypt bcryptprimitives cfgmgr32 combase comctl32 comdlg32 crypt32 d2d1
    d3d11 d3d12 d3dcompiler_47 dbghelp dcomp dwmapi dwrite dxgi gdi32 imm32 iphlpapi kernel32 mf
    mfplat mfreadwrite ncrypt normaliz ntdll ole32 oleacc oleaut32 opengl32 powrprof propsys rpcrt4
    secur32 setupapi shcore shell32 shlwapi user32 userenv uxtheme version winmm winspool.drv wldap32
    ws2_32""".split()
)
# (`compat/vulkan-1.dll` stands in where the driver brings none; what libmpv may ask of it)
VULKAN = "vulkan-1"


class Pe:
    def __init__(self, path):
        self.b = pathlib.Path(path).read_bytes()
        pe = self.u32(0x3C)
        self.opt = pe + 24
        at = self.opt + self.u16(pe + 20)
        self.sections = [
            (self.u32(at + 40 * i + 12), max(self.u32(at + 40 * i + 8), self.u32(at + 40 * i + 16)), self.u32(at + 40 * i + 20))
            for i in range(self.u16(pe + 6))
        ]

    def u16(self, o):
        return struct.unpack_from("<H", self.b, o)[0]

    def u32(self, o):
        return struct.unpack_from("<I", self.b, o)[0]

    def off(self, rva):
        return next(rva - v + p for v, size, p in self.sections if v <= rva < v + size)

    def text(self, rva):
        o = self.off(rva)
        return self.b[o : self.b.index(b"\0", o)].decode()

    def directory(self, n):
        rva = self.u32(self.opt + 112 + 8 * n)
        return self.off(rva) if rva else None

    def imports(self):
        """{library: [function names]}"""
        out, o = {}, self.directory(1)
        while o and self.u32(o + 12):
            names, t = [], self.off(self.u32(o) or self.u32(o + 16))
            while entry := struct.unpack_from("<Q", self.b, t)[0]:
                names.append(f"#{entry & 0xFFFF}" if entry >> 63 else self.text(entry + 2))
                t += 8
            out.setdefault(self.text(self.u32(o + 12)).lower().removesuffix(".dll"), []).extend(names)
            o += 20
        return out

    def exports(self):
        o = self.directory(0)
        names = self.off(self.u32(o + 32))
        return {self.text(self.u32(names + 4 * i)) for i in range(self.u32(o + 24))}


def main(folder):
    folder, bad = pathlib.Path(folder), []
    here = {p.stem.lower() for p in folder.glob("*.dll")}
    files = [p for p in folder.rglob("*") if p.suffix.lower() in (".exe", ".dll")]
    stub = folder / "compat" / "vulkan-1.dll"
    for f in files:
        for lib, names in Pe(f).imports().items():
            if lib == VULKAN and stub.exists():
                missing = set(names) - Pe(stub).exports()
                bad += [f"{f.name}: {n} is not in compat/vulkan-1.dll" for n in sorted(missing)]
            elif not (lib.startswith("api-ms-win-") or lib in WINDOWS or lib in here):
                bad.append(f"{f.name} needs {lib}.dll: not part of Windows, not in the package")
    if not any(f.suffix.lower() == ".exe" for f in files):
        bad.append(f"no program in {folder}")
    print("\n".join(bad) or f"{len(files)} files need only Windows and each other")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
