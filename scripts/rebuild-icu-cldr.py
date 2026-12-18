#!/usr/bin/env python3
"""Rebuild XDZip's ICU 73.2 data from a verified CLDR source delivery."""

import argparse
import csv
from datetime import datetime, timezone
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from threading import Event, Thread
import time
from uuid import uuid4


ROOT = Path(__file__).resolve().parents[1]
TOOLS = Path(__file__).resolve().with_name("icu-cldr-rebuild")
MAVEN_CACHE = "xdzip-icu-cldr-maven-downloads"
ARTIFACTS = {"cldr-production.tar.gz", "icu-resources.tar.gz", "icudt73l.dat", "icuinfo.txt"}


def docker_output(*arguments):
    return subprocess.check_output(["docker", *arguments], encoding="utf-8").strip()


def bind(source, target, *, readonly=False):
    fields = ["type=bind", f"source={source}", f"target={target}"]
    if readonly:
        fields.append("readonly")
    buffer = io.StringIO()
    csv.writer(buffer, lineterminator="\n").writerow(fields)
    return buffer.getvalue().rstrip("\n")


def run_logged(arguments, log, stdin=None):
    with subprocess.Popen(
        ["docker", *arguments], stdin=stdin, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    ) as process:
        try:
            for line in process.stdout:
                log.write(line)
                log.flush()
                sys.stdout.buffer.write(line)
                sys.stdout.buffer.flush()
        except BaseException:
            process.terminate()
            raise
        return process.wait()


def workspace_removed(volume):
    for attempt in range(11):
        names = docker_output("volume", "ls", "--quiet", "--filter", f"name={volume}")
        if volume not in names.splitlines():
            return True
        if attempt < 10:
            time.sleep(0.5)
    return False


def rebuild(args, output, report, log):
    dockerfile = TOOLS / "Dockerfile"
    image = "xdzip-icu-cldr-tools:" + hashlib.sha256(dockerfile.read_bytes()).hexdigest()[:16]
    if not docker_output("image", "ls", "--quiet", "--filter", f"reference={image}"):
        if args.offline:
            raise RuntimeError("Build the tools image and populate the Maven cache before using --offline.")
        with dockerfile.open("rb") as recipe:
            if run_logged(["build", "--platform", "linux/amd64", "--tag", image, "-"], log, recipe):
                raise RuntimeError("The ICU/CLDR tools image build failed.")
    report["image_id"] = docker_output("image", "inspect", "--format", "{{.Id}}", image)
    name = "xdzip-icu-cldr-" + uuid4().hex
    report["container"] = name
    command = [
        "container", "create", "--name", name, "--rm", "--init", "--pull", "never",
        "--platform", "linux/amd64",
        "--mount", bind(args.delivery, "/delivery", readonly=True),
        "--mount", bind(TOOLS / "build-data.sh", "/rebuild.sh", readonly=True),
        "--mount", bind(output, "/output"),
        "--mount", "type=volume,target=/work,volume-nocopy",
        "--mount", f"type=volume,source={MAVEN_CACHE},target=/downloads,volume-nocopy",
        "--env", f"BUILD_JOBS={args.jobs}",
    ]
    if hasattr(os, "getuid"):
        command.extend(("--env", f"OUTPUT_OWNER={os.getuid()}:{os.getgid()}"))
    if args.cldr_patch:
        command.extend(("--mount", bind(args.cldr_patch, "/cldr.patch", readonly=True)))
    if args.offline:
        command.extend(("--network", "none", "--env", "MAVEN_OFFLINE=1"))
    command.extend((image, "bash", "/rebuild.sh"))
    try:
        container = docker_output(*command)
        mounts = json.loads(docker_output("container", "inspect", "--format", "{{json .Mounts}}", container))
        workspaces = [mount["Name"] for mount in mounts
                      if mount["Type"] == "volume" and mount["Destination"] == "/work"]
        if len(workspaces) != 1 or workspaces[0] == MAVEN_CACHE:
            raise RuntimeError("Docker did not allocate a separate workspace volume.")
        report["workspace_volume"] = workspaces[0]
        print(f"Temporary workspace volume {workspaces[0]}", flush=True)
        report["exit_code"] = run_logged(["container", "start", "--attach", container], log)
        report["workspace_auto_removed"] = workspace_removed(workspaces[0])
        report["workspace_removed"] = report["workspace_auto_removed"]
    finally:
        if not report["workspace_removed"]:
            subprocess.run(
                ["docker", "container", "rm", "--force", "--volumes", name],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            if report["workspace_volume"]:
                report["workspace_removed"] = workspace_removed(report["workspace_volume"])
    if not report["workspace_removed"]:
        raise RuntimeError("Docker did not remove the temporary workspace volume.")
    if report["exit_code"]:
        raise RuntimeError(f'ICU/CLDR rebuild failed with exit code {report["exit_code"]}.')


def verify_artifacts(output):
    artifacts = output / "artifacts"
    checksums = {}
    for line in (artifacts / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        expected, name = line.split("  ", 1)
        if name not in ARTIFACTS or name in checksums:
            raise RuntimeError(f"Unexpected artifact checksum entry {name!r}.")
        path = artifacts / name
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        size = path.stat().st_size
        if not size or actual != expected:
            raise RuntimeError(f"Artifact verification failed for {name}.")
        checksums[name] = {"sha256": actual, "bytes": size}
    if checksums.keys() != ARTIFACTS:
        raise RuntimeError("The rebuild did not produce every required artifact.")
    return checksums


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--delivery", type=Path, required=True, help="Trusted source delivery directory")
    parser.add_argument("--cldr-patch", type=Path, help="Optional unified diff with a/ and b/ paths")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "build" / "icu-cldr-rebuild",
                        help="Parent directory for per-run logs and artifacts")
    parser.add_argument("--jobs", type=int, default=min(4, os.cpu_count() or 1),
                        help="Maximum parallel jobs for the native ICU build")
    parser.add_argument("--offline", action="store_true", help="Use the existing tools image and Maven cache")
    args = parser.parse_args()
    args.delivery = args.delivery.resolve()
    if not (args.delivery / "source-delivery.json").is_file():
        parser.error("--delivery must contain source-delivery.json")
    if args.cldr_patch:
        args.cldr_patch = args.cldr_patch.resolve()
        if not args.cldr_patch.is_file():
            parser.error("--cldr-patch must name an existing file")
    if args.jobs < 1:
        parser.error("--jobs must be positive")

    drive = "C:\\" if os.name == "nt" and Path("C:\\").is_dir() else None
    disk = {"drive": drive, "samples": 0} if drive else None
    if disk is not None:
        usage = shutil.disk_usage(drive)
        disk.update(total_bytes=usage.total, start_free_bytes=usage.free,
                    peak_used_bytes=usage.used, samples=1)

    stop = Event()

    def sample_disk():
        while True:
            usage = shutil.disk_usage(drive)
            disk["peak_used_bytes"] = max(disk["peak_used_bytes"], usage.used)
            disk["end_free_bytes"] = usage.free
            disk["samples"] += 1
            if stop.wait(1):
                break

    sampler = Thread(target=sample_disk) if disk is not None else None
    args.output_dir.mkdir(parents=True, exist_ok=True)
    timestamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    output = Path(tempfile.mkdtemp(prefix=f"run-{timestamp}-", dir=args.output_dir.resolve()))
    print(f"Rebuild logs and artifacts: {output}", flush=True)
    started = time.monotonic()
    report = {"passed": False, "offline": args.offline, "maven_cache": MAVEN_CACHE,
              "workspace_volume": None, "workspace_auto_removed": False,
              "workspace_removed": False, "exit_code": None, "drive_usage": disk}
    if sampler:
        sampler.start()
    try:
        with (output / "rebuild.log").open("wb") as log:
            rebuild(args, output, report, log)
        report["artifacts"] = verify_artifacts(output)
        report["passed"] = True
    finally:
        if sampler:
            stop.set()
            sampler.join()
            usage = shutil.disk_usage(drive)
            disk["end_free_bytes"] = usage.free
            disk["peak_used_bytes"] = max(disk["peak_used_bytes"], usage.used)
            disk["samples"] += 1
        report["elapsed_seconds"] = round(time.monotonic() - started, 1)
        (output / "run.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("ICU/CLDR artifacts verified and temporary workspace removed.")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
