#!/usr/bin/env python3
"""Resolve Windows GNU runtime DLLs only from the installed cross toolchain.

Emit the native runner's import audit and the exact NSIS payload removal list.
No DLLs are downloaded or taken from the build host's system folders.
"""
import pathlib
import re
import shutil
import subprocess
import sys

stage = pathlib.Path(sys.argv[1]).resolve()
include = pathlib.Path(sys.argv[2]).resolve()
prefix = "x86_64-w64-mingw32-"
runtime = re.compile(r"(?:libgcc_s_seh-1|libstdc\+\+-6|libwinpthread-1|libatomic-1|libssp-0|libgomp-1|libquadmath-0|zlib1)\.dll", re.I)
safe_name = re.compile(r"[A-Za-z0-9+_.-]+")
licenses = {}
imports = []


def run(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8", errors="strict").strip()


def compiler_dll(name):
    for cc in ("gcc", "g++", "gcc-posix", "gcc-win32", "g++-posix", "g++-win32"):
        tool = shutil.which(prefix + cc)
        if not tool:
            continue
        path = pathlib.Path(run(tool, "-print-file-name=" + name))
        if path.is_absolute() and path.is_file():
            return path.resolve()
    if name.lower() == "zlib1.dll":
        for item in run("dpkg-query", "-L", "libz-mingw-w64").splitlines():
            path = pathlib.Path(item)
            if "x86_64-w64-mingw32" in path.parts and path.name.lower() == name.lower() and path.is_file():
                return path.resolve()
    raise RuntimeError(f"Missing compiler/runtime DLL: {name}")


def notice(path):
    owner = run("dpkg-query", "-S", str(path)).splitlines()[0].rsplit(": ", 1)[0]
    doc = pathlib.Path("/usr/share/doc") / owner.split(":")[0] / "copyright"
    if not doc.is_file():
        raise RuntimeError(f"Missing license notice for {path}: {owner}")
    licenses[owner] = doc.read_text(encoding="utf-8")


# FFmpeg uses the Ubuntu MinGW zlib package even if zlib is linked statically.
zlib_notice = pathlib.Path("/usr/share/doc/libz-mingw-w64-dev/copyright")
if zlib_notice.is_file():
    licenses["libz-mingw-w64-dev"] = zlib_notice.read_text(encoding="utf-8")


for directory in (stage, stage / "hear"):
    seen = set()
    while True:
        files = [p for p in directory.iterdir() if p.suffix.lower() in (".exe", ".dll") and p.name.lower() not in seen]
        if not files:
            break
        for path in files:
            dump = run(prefix + "objdump", "-p", str(path))
            if "file format pei-x86-64" not in dump:
                raise RuntimeError(f"Expected a 64-bit Windows PE file: {path}")
            seen.add(path.name.lower())
            for dll in re.findall(r"^\s*DLL Name:\s*(\S+)\s*$", dump, re.M):
                if not safe_name.fullmatch(dll):
                    raise RuntimeError(f"Invalid DLL import: {dll}")
                imports.append((path.relative_to(stage).as_posix(), dll))
                existing = {p.name.lower() for p in directory.iterdir()}
                if runtime.fullmatch(dll) and dll.lower() not in existing:
                    src = compiler_dll(dll)
                    notice(src)
                    shutil.copy2(src, directory / dll)

(stage / "runtime-imports.tsv").write_text("".join(f"{exe}\t{dll}\n" for exe, dll in sorted(set(imports))), encoding="utf-8")
(stage / "runtime-licenses.txt").write_text(
    "Additional MinGW compiler runtime license notices (if bundled).\n"
    + "\n".join(f"\n----- {pkg} -----\n{copy}" for pkg, copy in sorted(licenses.items())),
    encoding="utf-8",
)
# Every installed file and only that file is removed on uninstall. Other user
# files and the separate APPDATA preference/project directories are untouched.
paths = sorted(p.relative_to(stage) for p in stage.rglob("*") if p.is_file())
if any(not all(safe_name.fullmatch(part) for part in p.parts) for p in paths):
    raise RuntimeError("Unexpected payload filename; refusing to generate installer commands")
winpaths = [str(p).replace("/", "\\") for p in paths]
include.write_text(
    "!macro OuttakeCheckPayload\n"
    + "".join(f'  !insertmacro CheckWritable "{p}"\n' for p in winpaths)
    + "!macroend\n!macro OuttakeRemovePayload\n"
    + "".join(f'  Delete "$INSTDIR\\{p}"\n' for p in winpaths)
    + '  RMDir "$INSTDIR\\hear"\n!macroend\n',
    encoding="utf-8",
)
print(f"Audited {len(imports)} PE imports; {len(paths)} payload files; bundled {len(licenses)} compiler-runtime package notices")
