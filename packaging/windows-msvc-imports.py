#!/usr/bin/env python3
"""Make MSVC import libraries from the exact pinned FFmpeg DLLs.

Read only the PE export table; no DLL is loaded or executed. Windows x64 has
one C calling convention, so native MSVC Rust can import these MinGW-built C
DLLs without using the failing GNU Rust executable startup path.
"""
import argparse
import hashlib
import os
import pathlib
import re
import struct
import subprocess

DLLS = {
    "avcodec": "avcodec-62.dll",
    "avfilter": "avfilter-11.dll",
    "avformat": "avformat-62.dll",
    "avutil": "avutil-60.dll",
    "swresample": "swresample-6.dll",
    "swscale": "swscale-9.dll",
}


def pe_exports(data):
    def u16(offset):
        return struct.unpack_from("<H", data, offset)[0]

    def u32(offset):
        return struct.unpack_from("<I", data, offset)[0]

    if data[:2] != b"MZ":
        raise ValueError("Not a DOS/PE image")
    pe = u32(0x3C)
    opt = pe + 24
    if data[pe:pe + 4] != b"PE\0\0" or u16(pe + 4) != 0x8664 or u16(opt) != 0x20B:
        raise ValueError("Expected a native x64 PE32+ DLL")
    if not u16(pe + 22) & 0x2000 or u16(pe + 20) < 120 or u32(opt + 108) < 1:
        raise ValueError("Expected a DLL with an export directory")
    export_rva, export_size = struct.unpack_from("<II", data, opt + 112)
    if not export_rva or export_size < 40:
        raise ValueError("No PE export directory")
    first = opt + u16(pe + 20)
    sections = []
    for i in range(u16(pe + 6)):
        at = first + i * 40
        virtual_size, rva, raw_size, file_offset = struct.unpack_from("<IIII", data, at + 8)
        sections.append((rva, max(virtual_size, raw_size), file_offset, raw_size, u32(at + 36)))

    def section(rva):
        for begin, size, file_offset, raw_size, flags in sections:
            if begin <= rva < begin + size:
                return begin, file_offset, raw_size, flags
        raise ValueError(f"Export RVA {rva:#x} is not in a PE section")

    def offset(rva, size=1):
        begin, file_offset, raw_size, _ = section(rva)
        relative = rva - begin
        at = file_offset + relative
        if relative + size > raw_size or at + size > len(data):
            raise ValueError("Export table refers outside file-backed section data")
        return at

    def cstring(rva):
        at = offset(rva)
        end = data.find(b"\0", at, at + 1024)
        if end < 0:
            raise ValueError("Unterminated export name")
        return data[at:end].decode("ascii")

    directory = offset(export_rva, 40)
    name_rva, base, n_functions, n_names, fn_rva, names_rva, ordinal_rva = struct.unpack_from(
        "<IIIIIII", data, directory + 12
    )
    if not 0 < n_names <= n_functions <= 100000:
        raise ValueError("Invalid export counts")
    functions = offset(fn_rva, n_functions * 4)
    names = offset(names_rva, n_names * 4)
    ordinals = offset(ordinal_rva, n_names * 2)
    exports = []
    seen = set()
    for i in range(n_names):
        name = cstring(u32(names + i * 4))
        ordinal_index = u16(ordinals + i * 2)
        if ordinal_index >= n_functions or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name) or name in seen:
            raise ValueError(f"Invalid/duplicate C export {name!r}")
        seen.add(name)
        target = u32(functions + ordinal_index * 4)
        if not target:
            raise ValueError(f"Named export {name} has no target")
        # Forwarders are imported by name; the Windows loader follows the
        # existing DLL's forwarder. Data exports need an import DATA symbol.
        forwarded = export_rva <= target < export_rva + export_size
        is_data = not forwarded and not bool(section(target)[3] & 0x20000000)
        exports.append((name, base + ordinal_index, is_data))
    return cstring(name_rva), exports


def def_file(dll):
    data = dll.read_bytes()
    name, exports = pe_exports(data)
    if name.lower() != dll.name.lower():
        raise ValueError(f"DLL name mismatch: {dll.name} / {name}")
    lines = [f'LIBRARY "{dll.name}"', "EXPORTS"]
    for name, ordinal, is_data in sorted(exports):
        lines.append(f"    {name} @{ordinal}" + (" DATA" if is_data else ""))
    print(f"{dll.name}: {len(exports)} C exports, {sum(row[2] for row in exports)} data, SHA256 {hashlib.sha256(data).hexdigest()}")
    return "\n".join(lines) + "\n"



def validate_import_library(lib, dll):
    """Inspect the MSVC short import objects in a COFF archive before linking."""
    data = lib.read_bytes()
    if data[:8] != b"!<arch>\n":
        raise ValueError(f"Not a COFF library archive: {lib}")
    _, exports = pe_exports(dll.read_bytes())
    expected = {name: is_data for name, _, is_data in exports}
    actual = {}
    at = 8
    while at < len(data):
        if at + 60 > len(data) or data[at + 58:at + 60] != b"`\n":
            raise ValueError(f"Malformed archive member in {lib}")
        size = int(data[at + 48:at + 58].strip())
        member = data[at + 60:at + 60 + size]
        if len(member) != size:
            raise ValueError(f"Truncated archive member in {lib}")
        at += 60 + size + (size & 1)
        if len(member) < 20 or member[:4] != b"\0\0\xff\xff":
            continue  # Archive symbol tables and ordinary COFF descriptor objects.
        _, _, version, machine, _, data_size, _, flags = struct.unpack_from("<HHHHIIHH", member)
        if version != 0 or machine != 0x8664 or data_size > len(member) - 20:
            raise ValueError(f"Invalid x64 short import object in {lib}")
        strings = member[20:20 + data_size].split(b"\0")
        if len(strings) < 3:
            raise ValueError(f"Malformed short import names in {lib}")
        symbol = strings[0].decode("ascii")
        imported_dll = strings[1].decode("ascii")
        if imported_dll.lower() != dll.name.lower() or symbol in actual:
            raise ValueError(f"Wrong DLL or duplicate import: {symbol} from {imported_dll}")
        kind = flags & 3
        if kind not in (0, 1, 2):
            raise ValueError(f"Invalid import symbol type: {symbol}")
        actual[symbol] = kind != 0
    if at != len(data) or actual != expected:
        missing, extra = expected.keys() - actual.keys(), actual.keys() - expected.keys()
        wrong_type = [name for name in expected.keys() & actual.keys() if expected[name] != actual[name]]
        raise ValueError(f"Import library/export mismatch: {lib}, missing={sorted(missing)}, extra={sorted(extra)}, wrong_type={wrong_type}")
    print(f"Verified x64 COFF import library {lib.name}: {len(actual)} exact imports of {dll.name}")

def find_lib():
    vswhere = pathlib.Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    installation = subprocess.check_output(
        [str(vswhere), "-latest", "-prerelease", "-products", "*", "-requires",
         "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-utf8", "-property", "installationPath"],
        text=True, encoding="utf-8"
    ).strip()
    if not installation:
        raise RuntimeError("MSVC C++ build tools not installed")
    candidates = list((pathlib.Path(installation) / "VC/Tools/MSVC").glob("*/bin/Hostx64/x64/lib.exe"))
    if not candidates:
        raise RuntimeError("Cannot find native MSVC x64 lib.exe")
    return max(candidates, key=lambda p: tuple(map(int, p.parents[3].name.split("."))))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("dll_directory", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--defs-only", action="store_true", help="inspect exact PE exports without invoking MSVC")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    lib = None if args.defs_only else find_lib()
    for name, dll in DLLS.items():
        path = args.dll_directory / dll
        definition = (args.output / f"{name}.def").resolve()
        definition.write_text(def_file(path), encoding="ascii")
        if lib is not None:
            output = (args.output / f"{name}.lib").resolve()
            subprocess.run([str(lib), "/NOLOGO", "/MACHINE:X64", f"/DEF:{definition}", f"/OUT:{output}"], check=True)
            if not output.is_file() or output.stat().st_size == 0:
                raise RuntimeError(f"Missing MSVC import library {output}")
            validate_import_library(output, path)


if __name__ == "__main__":
    main()
