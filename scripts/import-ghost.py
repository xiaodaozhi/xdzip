"""Authenticated, optional Ghost DOS import for Linux and WSL2.

Use your own trusted Ghost and FreeDOS media. No disk device is attached.
The password goes to the vendor restore command inside a private guest only.
"""
import argparse
import json
import signal
import sys
import threading
import getpass
import os
from pathlib import Path
import re
import secrets
import shutil
import struct
import subprocess
import tempfile
import time
import warnings

MIB = 1 << 20


def footer(size):
    # Fixed VHD footer, including the legacy CHS fallback from the VHD spec.
    sectors = min(size // 512, 65535 * 16 * 255)
    if sectors >= 65535 * 16 * 63:
        heads, track = 16, 255
    else:
        track = 17
        heads = max(4, (sectors // track + 1023) // 1024)
        if heads > 16 or sectors // track >= heads * 1024:
            heads, track = 16, 31
        if sectors // track >= heads * 1024:
            track = 63
    result = bytearray(512)
    struct.pack_into(">8sIIQI4sI4sQQHBBI", result, 0, b"conectix", 2, 65536,
                     2**64 - 1, max(0, int(time.time()) - 946684800), b"XDZP",
                     65536, b"Wi2k", size, size, sectors // (heads * track),
                     heads, track, 2)
    result[68:84] = secrets.token_bytes(16)
    struct.pack_into(">I", result, 64, 0xffffffff ^ sum(result))
    return result


def tool(*args, data=b""):
    subprocess.run(args, input=data, check=True, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL, timeout=1800)


def boot_disk(fd, boot, partition, password, large=False):
    with boot.open("rb") as src, os.fdopen(os.dup(fd), "wb") as dst:
        shutil.copyfileobj(src, dst)
    floppy = f"/proc/{os.getpid()}/fd/{fd}"

    def put(name, data):
        tool("mcopy", "-o", "-i", floppy, "-", "::" + name, data=data)

    put("FDCONFIG.SYS", b"LASTDRIVE=Z\r\nFILES=40\r\n"
        b"SHELL=\\FREEDOS\\BIN\\COMMAND.COM \\FREEDOS\\BIN /E:2048 /P=\\FDAUTO.BAT\r\n")
    # A tiny DOS guest exit stub writes the DOS status to QEMU's isa-debug-exit
    # port. MOV DX,501h / MOV AL,status / OUT DX,AL / INT 20h. Never host code.
    for name, status in (("DONE.COM", 16), ("FAIL.COM", 17)):
        put(name, b"\xba\x01\x05\xb0" + bytes([status]) + b"\xee\xcd\x20")
    source = r"3:1\IMAGE.GHO" if large else r"C:\IMAGE.GHO"
    clone = (f"prestore,src={source}:{partition},dst=2:1" if partition
             else f"restore,src={source},dst=2")
    pwd = f" -pwd={password}" if password else ""
    flags = "-ntexact" if partition else "-ntexact -fdsp"
    lines = ["@echo off", "C:", f"ghost.exe -clone,mode={clone} -sure -batch -fx {flags}{pwd}",
             "if errorlevel 1 goto fail", r"A:\DONE.COM", ":fail", r"A:\FAIL.COM"]
    put("FDAUTO.BAT", ("\r\n".join(lines) + "\r\n").encode("ascii"))


def ntfs_input(scratch, sources, length):
    """DOS FAT cannot hold a 4 GiB file. Ghost can read its own NTFS source."""
    volume = scratch / "volume.raw"
    capacity = ((length + MIB - 1) // MIB * 105 // 100 + 128) * MIB
    if capacity + MIB >= 1 << 41:
        raise ValueError("Input media exceed the DOS MBR limit")
    with volume.open("xb") as f:
        f.truncate(capacity)
    tool("mkntfs", "-F", "-Q", "-p", "2048", "-H", "16", "-S", "63", volume)
    for src, name in sources:
        tool("ntfscp", "-f", volume, src.resolve(), "/" + name)
    # Insert a private MBR before the filesystem. On filesystems lacking
    # INSERT_RANGE, copy backwards so source and destination never overlap.
    try:
        tool("fallocate", "--insert-range", "-o", "0", "-l", str(MIB), volume)
    except (FileNotFoundError, subprocess.CalledProcessError):
        with volume.open("r+b") as f:
            for offset in range(capacity - MIB, -1, -MIB):
                f.seek(offset)
                chunk = f.read(MIB)
                if len(chunk) != MIB:
                    raise ValueError("Incomplete temporary media")
                f.seek(offset + MIB)
                f.write(chunk)
            f.seek(0)
            f.write(bytes(MIB))
    with volume.open("r+b") as f:
        if f.seek(0, 2) != capacity + MIB:
            raise ValueError("Wrong temporary media size")
        f.seek(446)
        f.write(struct.pack("<8BII", 0, 32, 33, 0, 7, 254, 255, 255,
                            2048, capacity // 512))
        f.seek(510)
        f.write(b"\x55\xaa")


def stage_update(args, stage):
    if args.desktop:
        print(stage, flush=True)


def restore(args, scratch, target, password):
    stage_update(args, "copy")
    media = scratch / "input.raw"
    sources = [args.image, *args.span]
    length = sum(p.stat().st_size for p in sources)
    large = length >= 2**32
    files = [(args.image, "IMAGE.GHO"), *((p, f"IMAGE{i:03}.GHS")
                                         for i, p in enumerate(args.span, 1))]
    if large:
        ntfs_input(scratch, files, length)
        files = []
        length = 0
    length += args.ghost.stat().st_size
    # Restore media may receive a DOS error log. It stays in the private
    # guest workspace and is never copied out or included in diagnostics.
    with media.open("xb") as f:
        f.truncate(max(80, (length + MIB - 1) // MIB * 102 // 100 + 16) * MIB)
    tool("mkfs.fat", "--mbr=y", "-F32", media)
    for src, name in [(args.ghost, "GHOST.EXE"), *files]:
        tool("mcopy", "-i", media, src.resolve(), "::" + name)
    size = (args.size_mib + (2 if args.partition else 0)) * MIB
    with target.open("xb") as f:
        os.chmod(target, 0o600)
        f.truncate(size)
        if args.partition:
            # This MBR belongs only to the new private destination file.
            f.seek(446)
            f.write(struct.pack("<8BII", 128, 32, 33, 0,
                                {"fat16": 6, "ntfs": 7, "fat32": 12}[args.partition_type],
                                254, 255, 255, 2048, args.size_mib * 2048))
            f.seek(510)
            f.write(b"\x55\xaa")
    if args.partition and args.partition_type.startswith("fat"):
        tool("mkfs.fat", "-F", args.partition_type[3:], "--offset", "2048",
             target, str(args.size_mib * 1024))
    with os.fdopen(os.memfd_create("ghost-boot"), "r+b") as boot, target.open("r+b") as disk:
        fd = boot.fileno()
        boot_disk(fd, args.boot, args.partition, password, large)
        # All filenames visible to QEMU are fixed. No host paths, image
        # locators, network, mounted folders or device handles enter the guest.
        cmd = ["qemu-system-i386", "-sandbox",
               "on,obsolete=deny,elevateprivileges=deny,spawn=deny,resourcecontrol=deny",
               "-accel", "tcg", "-m", "512", "-nic", "none", "-display", "none",
               "-vga", "std", "-monitor", "none", "-serial", "none", "-parallel", "none",
               "-device", "isa-debug-exit,iobase=0x501,iosize=0x01", "-boot", "a",
               "-drive", f"file=/proc/self/fd/{fd},format=raw,if=floppy,snapshot=on",
               "-drive", "file=input.raw,format=raw,if=ide,index=0",
               "-drive", f"file=/proc/self/fd/{disk.fileno()},format=raw,if=ide,index=1"]
        if large:
            cmd.extend(["-drive", "file=volume.raw,format=raw,if=ide,index=2,snapshot=on"])
        stage_update(args, "restore")
        result = subprocess.run(cmd, cwd=scratch, pass_fds=(fd, disk.fileno()), timeout=args.timeout,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        if result.returncode != 33:
            raise ValueError("Ghost restore failed. Check password, image, volumes and capacity.")
    with target.open("r+b") as f:
        f.seek(446)
        mbr = f.read(66)
        if mbr[64:] != b"\x55\xaa" or not any(mbr[4:64:16]):
            raise ValueError("No restored partition table")
        for i in range(0, 64, 16):
            if mbr[i + 4]:
                start, count = struct.unpack_from("<II", mbr, i + 8)
                if not start or not count or (start + count) * 512 > size:
                    raise ValueError("Invalid restored partition bounds")
                if args.partition:
                    f.seek(start * 512 + 510)
                    if f.read(2) != b"\x55\xaa":
                        raise ValueError("Missing restored boot sector")
        if f.seek(0, 2) != size:
            raise ValueError("Wrong restored size")
        f.write(footer(size))
        f.flush()
        os.fsync(f.fileno())


def desktop_request():
    # Read a single private request. Neither the password nor host filenames
    # are command arguments. The process dies with its UI pipe on cancellation.
    line = sys.stdin.buffer.readline(65537)
    if len(line) > 65536 or not line.endswith(b"\n"):
        raise ValueError("Invalid desktop request")
    request = json.loads(line)

    def path(key):
        value = request[key]
        if re.match(r"^[a-zA-Z]:[\\/]", value):
            value = subprocess.run(["wslpath", "-u", value], capture_output=True,
                                   timeout=10, check=True, text=True).stdout.rstrip("\n")
        if not Path(value).is_absolute():
            raise ValueError("An absolute path is required")
        return Path(value)

    image = path("image")
    params = [str(image), str(path("output")), "--ghost", str(path("ghost")),
              "--boot", str(path("boot")), "--size-mib", str(request["capacity"])]
    if request.get("partition"):
        params += ["--partition", str(request["partition"]), "--partition-type",
                   request["type"]]
    # Resolve only adjacent regular numbered spans, never stored locators.
    numbered = {}
    for i, entry in enumerate(image.parent.iterdir()):
        if i >= 100000:
            raise ValueError("Too many siblings")
        match = re.fullmatch(re.escape(image.stem) + r"(\d{3,4})\.ghs", entry.name, re.I)
        if match:
            index = int(match[1])
            if index in numbered or entry.is_symlink() or not 1 <= index <= 999:
                raise ValueError("Invalid split set")
            numbered[index] = entry
    for i in range(1, len(numbered) + 1):
        if i not in numbered:
            raise ValueError("Missing span")
        params += ["--span", str(numbered[i])]
    return params, request["password"]


def cancel_on_close():
    # The host never sends a second request. subprocess.run() terminates
    # and waits for the guest when interrupted, before staging is discarded.
    os.read(0, 1)
    os.kill(os.getpid(), signal.SIGINT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("output", type=Path, help="New, unencrypted .vhd file")
    parser.add_argument("--boot", required=True, type=Path, help="FreeDOS 1.3 boot floppy image")
    parser.add_argument("--ghost", required=True, type=Path, help="Your licensed DOS Ghost.exe")
    parser.add_argument("--span", type=Path, action="append", default=[], help="Next GHS in order")
    parser.add_argument("--partition", type=int, help="One-based partition for a partition dump")
    parser.add_argument("--partition-type", choices=["fat16", "ntfs", "fat32"], default="fat16")
    parser.add_argument("--size-mib", type=int, required=True,
                        help="Disk or selected partition capacity in MiB")
    parser.add_argument("--timeout", type=int, default=3600)
    parser.add_argument("--protected", action="store_true", help="Ask privately for the Ghost password")
    desktop = sys.argv[1:] == ["--desktop"]
    password = ""
    if desktop:
        params, password = desktop_request()
        args = parser.parse_args(params)
        threading.Thread(target=cancel_on_close, daemon=True).start()
    else:
        args = parser.parse_args()
    args.desktop = desktop
    if not hasattr(os, "memfd_create"):
        parser.error("Requires Linux or WSL2")
    if (args.output.suffix.lower() != ".vhd" or os.path.lexists(args.output)
            or not 8 <= args.size_mib < 2**21 - 2 or args.timeout < 1
            or args.partition is not None and not 1 <= args.partition <= 128
            or len(args.span) > 999):
        parser.error("Invalid output, disk size, timeout, partition or volume count")
    for path in (args.boot, args.ghost, args.image, *args.span):
        if not path.is_file() or not 0 < path.stat().st_size < 2**41:
            parser.error("Only nonempty regular files below 2 TiB are supported")
    if args.desktop:
        commands = ["qemu-system-i386", "mcopy", "mkfs.fat"]
        if sum(p.stat().st_size for p in [args.image, *args.span]) >= 2**32:
            commands += ["mkntfs", "ntfscp"]
        if not all(shutil.which(name) for name in commands):
            print("missing", flush=True)
            raise ValueError("Missing dependencies")
    if args.protected:
        with warnings.catch_warnings():
            warnings.simplefilter("error", getpass.GetPassWarning)
            password = getpass.getpass("Ghost password: ")
    if (args.protected or password) and not re.fullmatch("[a-zA-Z0-9]{1,10}", password):
        parser.error("Ghost DOS expects 1 to 10 alphanumeric characters")
    # Never overwrite an existing file. Publish the closed VHD by linking on
    # the same filesystem. Any earlier failure removes only private staging.
    with tempfile.TemporaryDirectory(dir=args.output.parent.resolve(), prefix=".xdzip-") as out:
        target = Path(out) / "destination.raw"
        with tempfile.TemporaryDirectory(prefix="xdzip-ghost-") as stage:
            # A private descriptor keeps the sparse disk on the destination
            # filesystem. No second full-size copy or host path in QEMU.
            restore(args, Path(stage), target, password)
        stage_update(args, "publish")
        os.link(target, args.output)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        raise SystemExit(130) from None
    except (OSError, subprocess.SubprocessError, ValueError, getpass.GetPassWarning) as error:
        raise SystemExit(f"Import failed. {error}") from None
