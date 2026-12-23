#!/usr/bin/env python3
"""Bundles non-core Linux runtime libraries and WebKitGTK/GTK assets into an AppDir.

Usage:
  scripts/bundle-appimage-deps.py <appdir>

Expects `<appdir>/usr/bin/{anclav-desktop,anclav,anclav-vmm,libkrun.so.1}` to be
installed already. Copies all non-excluded shared libraries (following the
AppImage excludelist), WebKitGTK 4.1 helper processes and injected bundle,
AppIndicator tray libraries, GIO modules, GDK-Pixbuf loaders, and compiled
GSettings schemas into `<appdir>/usr/`, patches hardcoded WebKitGTK paths to
AppDir-relative paths, sets `$ORIGIN`-based RUNPATHs, and self-verifies the
resulting AppDir with `ldd`.
"""

import fnmatch
import os
import re
import shutil
import stat
import subprocess
import sys
from collections import deque
from pathlib import Path

# Standard AppImage excludelist: core glibc/POSIX, C/C++ compiler runtimes,
# GPU/OpenGL/EGL/DRM/Vulkan/VA-API drivers, Wayland/core X11/XCB protocol
# libraries, host audio daemons, fontconfig/freetype/zlib/expat, and p11-kit.
EXCLUDED_EXACT = frozenset({
    "libc.so.6", "libm.so.6", "libdl.so.2", "libpthread.so.0", "librt.so.1",
    "libresolv.so.2", "libanl.so.1", "libutil.so.1", "libcrypt.so.1",
    "libmvec.so.1", "libBrokenLocale.so.1", "libthread_db.so.1",
    "libgcc_s.so.1", "libstdc++.so.6",
    "libGL.so.1", "libGLX.so.0", "libGLdispatch.so.0", "libEGL.so.1",
    "libOpenGL.so.0", "libGLESv1_CM.so.1", "libGLESv2.so.2", "libglapi.so.0",
    "libgbm.so.1", "libdrm.so.2", "libvulkan.so.1",
    "libX11.so.6", "libX11-xcb.so.1", "libxcb.so.1", "libXau.so.6",
    "libXdmcp.so.6", "libICE.so.6", "libSM.so.6",
    "libasound.so.2", "libjack.so.0", "libpipewire-0.3.so.0", "libpulse.so.0",
    "libfontconfig.so.1", "libfreetype.so.6", "libexpat.so.1", "libz.so.1",
    "libuuid.so.1", "libp11-kit.so.0", "libgpg-error.so.0", "libcom_err.so.2",
    "libkeyutils.so.1",
    "libkrun.so.1",  # Bundled next to anclav-vmm in usr/bin/
})

EXCLUDED_GLOBS = (
    "ld-linux*.so*", "linux-vdso.so*", "libnsl.so*", "libnss_*.so*",
    "libGL*.so*", "libEGL*.so*", "libGLES*.so*", "libdrm_*.so*",
    "libva.so*", "libva-*.so*", "libvdpau.so*",
    "libwayland-*.so*", "libX11*.so*", "libxcb*.so*",
)

WEBKIT_HELPERS_REQUIRED = ("WebKitWebProcess", "WebKitNetworkProcess")
WEBKIT_HELPERS_OPTIONAL = ("WebKitGPUProcess",)
WEBKIT_INJECTED_BUNDLE = "libwebkit2gtkinjectedbundle.so"
# NUL-delimited lib/libexec WebKitGTK paths only (never /usr/share or URIs).
WEBKIT_PREFIX_RE = r"(?<=\x00)/(?:usr/)?(?:lib|lib64|libexec)(?:/[A-Za-z0-9_.-]+)?/webkit2gtk-4\.1"


def fail(msg: str) -> None:
    sys.exit(f"bundle-appimage-deps: {msg}")


def is_excluded(soname: str) -> bool:
    return soname in EXCLUDED_EXACT or any(fnmatch.fnmatchcase(soname, pat) for pat in EXCLUDED_GLOBS)


def is_elf(path: Path) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    try:
        with open(path, "rb") as fh:
            return fh.read(4) == b"\x7fELF"
    except OSError:
        return False


def ldd_deps(path: Path, env: dict[str, str] | None = None) -> tuple[dict[str, Path], list[str]]:
    proc = subprocess.run(["ldd", str(path)], capture_output=True, text=True, env=env, check=False)
    if proc.returncode != 0:
        fail(f"ldd failed on {path}: {proc.stderr.strip() or proc.stdout.strip()}")
    resolved: dict[str, Path] = {}
    missing: list[str] = []
    for raw in proc.stdout.splitlines():
        line = raw.strip()
        if "=>" not in line:
            continue
        lhs, rhs = line.split("=>", 1)
        soname, rhs = lhs.strip(), rhs.strip()
        if rhs.startswith("not found"):
            missing.append(soname)
            continue
        target = rhs.split()[0]
        if target.startswith("/"):
            resolved[soname] = Path(target)
    return resolved, missing


def copy_file(src: Path, dst: Path, mode: int) -> None:
    real = src.resolve(strict=True)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists() or dst.is_symlink():
        dst.unlink()
    shutil.copy2(real, dst)
    os.chmod(dst, mode)


def find_webkit_dirs(webkit_lib: Path) -> tuple[Path, Path | None]:
    host_libdir = webkit_lib.parent
    data = webkit_lib.read_bytes()
    embedded = [
        Path(m.group(0).decode("utf-8"))
        for m in re.finditer(rb"%b(?=\x00)" % WEBKIT_PREFIX_RE.encode("ascii"), data)
    ]
    candidates = [
        *embedded,
        host_libdir / "webkit2gtk-4.1",
        Path("/usr/libexec/webkit2gtk-4.1"),
        Path("/usr/lib/webkit2gtk-4.1"),
    ]
    exec_dir = next((c for c in candidates if (c / "WebKitWebProcess").is_file()), None)
    if exec_dir is None:
        fail(f"could not locate WebKitWebProcess (searched {[str(c) for c in candidates]})")
    bundle_candidates = [
        exec_dir / "injected-bundle",
        host_libdir / "webkit2gtk-4.1/injected-bundle",
        Path("/usr/lib64/webkit2gtk-4.1/injected-bundle"),
        Path("/usr/lib/webkit2gtk-4.1/injected-bundle"),
    ]
    bundle_dir = next((c for c in bundle_candidates if (c / WEBKIT_INJECTED_BUNDLE).is_file()), None)
    return exec_dir, bundle_dir


def bundle_webkit_helpers(appdir: Path, webkit_lib: Path) -> list[Path]:
    exec_dir, bundle_dir = find_webkit_dirs(webkit_lib)
    dst_exec = appdir / "usr/lib/webkit2gtk-4.1"
    dst_exec.mkdir(parents=True, exist_ok=True)
    roots: list[Path] = []
    for name in WEBKIT_HELPERS_REQUIRED:
        src = exec_dir / name
        if not src.is_file():
            fail(f"missing required WebKit helper {src}")
        dst = dst_exec / name
        copy_file(src, dst, 0o755)
        roots.append(dst)
    for name in WEBKIT_HELPERS_OPTIONAL:
        src = exec_dir / name
        if src.is_file():
            dst = dst_exec / name
            copy_file(src, dst, 0o755)
            roots.append(dst)
    if bundle_dir is not None:
        dst_bundle = dst_exec / "injected-bundle" / WEBKIT_INJECTED_BUNDLE
        copy_file(bundle_dir / WEBKIT_INJECTED_BUNDLE, dst_bundle, 0o644)
        roots.append(dst_bundle)
    return roots


def bundle_appindicator(appdir: Path, host_libdir: Path) -> list[Path]:
    dst_lib = appdir / "usr/lib"
    search_dirs = [host_libdir, Path("/usr/lib"), Path("/usr/lib64")]
    roots: list[Path] = []
    ayatana = next((d / "libayatana-appindicator3.so.1" for d in search_dirs if (d / "libayatana-appindicator3.so.1").exists()), None)
    legacy = next((d / "libappindicator3.so.1" for d in search_dirs if (d / "libappindicator3.so.1").exists()), None)
    if ayatana is not None:
        dst = dst_lib / "libayatana-appindicator3.so.1"
        copy_file(ayatana, dst, 0o644)
        roots.append(dst)
        if legacy is None or legacy.resolve() == ayatana.resolve():
            link = dst_lib / "libappindicator3.so.1"
            link.unlink(missing_ok=True)
            os.symlink("libayatana-appindicator3.so.1", link)
            legacy = None
    if legacy is not None:
        dst = dst_lib / "libappindicator3.so.1"
        copy_file(legacy, dst, 0o644)
        roots.append(dst)
    return roots


def bundle_gio_modules(appdir: Path, host_libdir: Path) -> list[Path]:
    src_dir = next((d for d in (host_libdir / "gio/modules", Path("/usr/lib64/gio/modules"), Path("/usr/lib/gio/modules")) if d.is_dir()), None)
    if src_dir is None:
        return []
    dst_dir = appdir / "usr/lib/gio/modules"
    dst_dir.mkdir(parents=True, exist_ok=True)
    roots = [dst_dir / e.name for e in sorted(src_dir.glob("*.so")) if e.is_file()]
    for dst in roots:
        copy_file(src_dir / dst.name, dst, 0o644)
    query = shutil.which("gio-querymodules") or shutil.which("gio-querymodules-64") or str(host_libdir / "glib-2.0/gio-querymodules")
    if Path(query).is_file():
        subprocess.run([query, str(dst_dir)], check=True)
    elif (src_dir / "giomodule.cache").is_file():
        copy_file(src_dir / "giomodule.cache", dst_dir / "giomodule.cache", 0o644)
    return roots


def bundle_gdk_pixbuf(appdir: Path, host_libdir: Path) -> list[Path]:
    base = next((d for d in (host_libdir / "gdk-pixbuf-2.0/2.10.0", Path("/usr/lib64/gdk-pixbuf-2.0/2.10.0"), Path("/usr/lib/gdk-pixbuf-2.0/2.10.0")) if (d / "loaders").is_dir()), None)
    if base is None:
        return []
    dst_base = appdir / "usr/lib/gdk-pixbuf-2.0/2.10.0"
    dst_loaders = dst_base / "loaders"
    dst_loaders.mkdir(parents=True, exist_ok=True)
    roots = [dst_loaders / e.name for e in sorted((base / "loaders").glob("*.so")) if e.is_file()]
    for dst in roots:
        copy_file(base / "loaders" / dst.name, dst, 0o644)
    cache_src = base / "loaders.cache"
    if cache_src.is_file():
        rewritten = re.sub(r'"/[^"\n]+/loaders/([^"/\n]+\.so)"', r'"\1"', cache_src.read_text(encoding="utf-8"))
        (dst_base / "loaders.cache").write_text(rewritten, encoding="utf-8")
        os.chmod(dst_base / "loaders.cache", 0o644)
    return roots


def bundle_gsettings_schemas(appdir: Path) -> None:
    src_dir = Path("/usr/share/glib-2.0/schemas")
    if not src_dir.is_dir():
        return
    dst_dir = appdir / "usr/share/glib-2.0/schemas"
    dst_dir.mkdir(parents=True, exist_ok=True)
    compiler = shutil.which("glib-compile-schemas")
    if compiler:
        tmp_schemas = dst_dir / ".src"
        tmp_schemas.mkdir(parents=True, exist_ok=True)
        sources = [e for pat in ("*.gschema.xml", "*.enums.xml", "*.gschema.override") for e in sorted(src_dir.glob(pat)) if e.is_file()]
        for entry in sources:
            shutil.copy2(entry.resolve(), tmp_schemas / entry.name)
        if sources:
            subprocess.run([compiler, "--targetdir", str(dst_dir), str(tmp_schemas)], check=True)
        shutil.rmtree(tmp_schemas)
    elif (src_dir / "gschemas.compiled").is_file():
        copy_file(src_dir / "gschemas.compiled", dst_dir / "gschemas.compiled", 0o644)


def collect_shared_libs(appdir: Path, seed_elfs: list[Path]) -> int:
    dst_lib = appdir / "usr/lib"
    dst_lib.mkdir(parents=True, exist_ok=True)
    queue: deque[Path] = deque(seed_elfs)
    visited: set[Path] = set()
    bundled: set[str] = {p.name for p in dst_lib.iterdir() if p.is_file() or p.is_symlink()}
    env = os.environ.copy()
    env["LD_LIBRARY_PATH"] = f"{appdir / 'usr/bin'}:{dst_lib}" + (f":{env['LD_LIBRARY_PATH']}" if env.get("LD_LIBRARY_PATH") else "")
    copied = 0
    while queue:
        cur = queue.popleft()
        if cur in visited or not is_elf(cur):
            continue
        visited.add(cur)
        deps, missing = ldd_deps(cur, env=env)
        if missing:
            fail(f"unresolved shared libraries in {cur}: {', '.join(missing)}")
        for soname, host_path in deps.items():
            if is_excluded(soname) or soname in bundled:
                continue
            dst = dst_lib / soname
            copy_file(host_path, dst, 0o644)
            bundled.add(soname)
            copied += 1
            queue.append(dst)
    return copied


def patch_webkit_paths(webkit_dst: Path) -> int:
    """Rewrites NUL-delimited WebKitGTK lib/libexec helper paths to AppDir-relative ones."""
    data = bytearray(webkit_dst.read_bytes())
    prefix = WEBKIT_PREFIX_RE.encode("ascii")
    replacements = [
        (re.compile(prefix + rb"/injected-bundle/(?=\x00)"), b"usr/lib/webkit2gtk-4.1/injected-bundle/"),
        (re.compile(prefix + rb"/injected-bundle(?=\x00)"), b"usr/lib/webkit2gtk-4.1/injected-bundle"),
        (re.compile(prefix + rb"(?=\x00)"), b"usr/lib/webkit2gtk-4.1"),
    ]
    total = 0
    for pattern, new_bytes in replacements:
        for match in pattern.finditer(data):
            old_len = match.end() - match.start()
            if len(new_bytes) > old_len:
                fail(f"replacement {new_bytes!r} is longer than {bytes(data[match.start():match.end()])!r}")
            data[match.start():match.end()] = new_bytes + b"\x00" * (old_len - len(new_bytes))
            total += 1
    if total == 0:
        fail(f"did not find hardcoded webkit2gtk-4.1 lib/libexec path to patch in {webkit_dst}")
    webkit_dst.write_bytes(bytes(data))
    return total


def set_origin_rpaths(appdir: Path) -> None:
    patchelf = shutil.which("patchelf")
    if not patchelf:
        fail("patchelf is required to set $ORIGIN RUNPATH inside AppDir")

    def apply_rpath(path: Path, rpath: str) -> None:
        if not is_elf(path):
            return
        mode = path.stat().st_mode
        if not (mode & stat.S_IWUSR):
            os.chmod(path, mode | stat.S_IWUSR)
        subprocess.run([patchelf, "--set-rpath", rpath, str(path)], check=True)
        os.chmod(path, mode)

    apply_rpath(appdir / "usr/bin/anclav-desktop", "$ORIGIN/../lib")
    apply_rpath(appdir / "usr/bin/anclav", "$ORIGIN/../lib")
    apply_rpath(appdir / "usr/bin/anclav-vmm", "$ORIGIN:$ORIGIN/../lib")
    apply_rpath(appdir / "usr/bin/libkrun.so.1", "$ORIGIN:$ORIGIN/../lib")
    for p in sorted((appdir / "usr/lib").glob("*.so*")):
        apply_rpath(p, "$ORIGIN")
    for p in sorted((appdir / "usr/lib/webkit2gtk-4.1").glob("*")):
        apply_rpath(p, "$ORIGIN/..")
    for p in sorted((appdir / "usr/lib/webkit2gtk-4.1/injected-bundle").glob("*.so*")):
        apply_rpath(p, "$ORIGIN/../..")
    for p in sorted((appdir / "usr/lib/gio/modules").glob("*.so")):
        apply_rpath(p, "$ORIGIN/../..")
    for p in sorted((appdir / "usr/lib/gdk-pixbuf-2.0/2.10.0/loaders").glob("*.so")):
        apply_rpath(p, "$ORIGIN/../../..")


def verify_appdir(appdir: Path) -> None:
    usr_bin = (appdir / "usr/bin").resolve()
    usr_lib = (appdir / "usr/lib").resolve()
    for entry in sorted(usr_lib.iterdir()):
        if is_excluded(entry.name):
            fail(f"excluded core library leaked into AppDir usr/lib: {entry.name}")

    # Verify CLI & VMM strictly via $ORIGIN RUNPATH (no LD_LIBRARY_PATH, matching `--cli` mode).
    clean_env = {k: v for k, v in os.environ.items() if k != "LD_LIBRARY_PATH"}
    for cli_target in (usr_bin / "anclav", usr_bin / "anclav-vmm", usr_bin / "libkrun.so.1"):
        deps, missing = ldd_deps(cli_target, env=clean_env)
        if missing:
            fail(f"{cli_target.name} has missing libraries without LD_LIBRARY_PATH: {', '.join(missing)}")
        for soname, resolved in deps.items():
            if soname == "libkrun.so.1":
                if not resolved.resolve().is_relative_to(usr_bin):
                    fail(f"{cli_target.name} resolved libkrun.so.1 outside AppDir usr/bin ({resolved})")
            elif not is_excluded(soname) and not resolved.resolve().is_relative_to(usr_lib):
                fail(f"{cli_target.name} resolved non-core {soname} outside AppDir ({resolved})")

    gui_env = os.environ.copy()
    gui_env["LD_LIBRARY_PATH"] = f"{usr_lib}:{usr_lib / 'gdk-pixbuf-2.0/2.10.0/loaders'}"
    gui_targets = [
        usr_bin / "anclav-desktop",
        usr_lib / "webkit2gtk-4.1/WebKitWebProcess",
        usr_lib / "webkit2gtk-4.1/WebKitNetworkProcess",
        *[p for p in (usr_lib / "webkit2gtk-4.1/WebKitGPUProcess", usr_lib / "webkit2gtk-4.1/injected-bundle" / WEBKIT_INJECTED_BUNDLE, usr_lib / "libayatana-appindicator3.so.1") if p.is_file()],
        *sorted((usr_lib / "gio/modules").glob("*.so")),
        *sorted((usr_lib / "gdk-pixbuf-2.0/2.10.0/loaders").glob("*.so")),
    ]
    for target in gui_targets:
        if not target.is_file():
            fail(f"missing expected AppDir binary: {target}")
        deps, missing = ldd_deps(target, env=gui_env)
        if missing:
            fail(f"{target.name} has missing shared libraries: {', '.join(missing)}")
        for soname, resolved in deps.items():
            if not is_excluded(soname) and not resolved.resolve().is_relative_to(usr_lib):
                fail(f"{target.name} resolved non-core {soname} outside AppDir ({resolved})")


def main(argv: list[str]) -> None:
    if len(argv) != 2:
        fail("usage: bundle-appimage-deps.py <appdir>")
    appdir = Path(argv[1]).resolve()
    desktop = appdir / "usr/bin/anclav-desktop"
    if not desktop.is_file():
        fail(f"missing {desktop}")
    top_deps, missing = ldd_deps(desktop)
    if missing:
        fail(f"anclav-desktop has unresolved libraries on build host: {', '.join(missing)}")
    webkit_lib = top_deps.get("libwebkit2gtk-4.1.so.0")
    if webkit_lib is None:
        fail("anclav-desktop does not link libwebkit2gtk-4.1.so.0")

    seeds: list[Path] = [desktop, appdir / "usr/bin/anclav", appdir / "usr/bin/anclav-vmm", appdir / "usr/bin/libkrun.so.1"]
    seeds += bundle_webkit_helpers(appdir, webkit_lib)
    seeds += bundle_appindicator(appdir, webkit_lib.parent)
    seeds += bundle_gio_modules(appdir, webkit_lib.parent)
    seeds += bundle_gdk_pixbuf(appdir, webkit_lib.parent)
    bundle_gsettings_schemas(appdir)

    copied = collect_shared_libs(appdir, seeds)
    patched = patch_webkit_paths(appdir / "usr/lib/libwebkit2gtk-4.1.so.0")
    set_origin_rpaths(appdir)
    verify_appdir(appdir)
    print(f"bundle-appimage-deps: bundled {copied} libraries, patched {patched} WebKit path(s), verified clean")


if __name__ == "__main__":
    main(sys.argv)
