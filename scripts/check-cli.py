#!/usr/bin/env python3
"""Exercise real headless CLI commands against owned archive inputs."""
from __future__ import annotations
import argparse
import bz2
import hashlib
import gzip
import io
import json
import lzma
import os
from pathlib import Path
import signal
import shutil
import struct
import subprocess
import tarfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def check_reports(work, invoke, command, binary, env):
    root = work / 'reports'
    root.mkdir()
    archive = root / 'data.zip'
    nested = io.BytesIO()
    with zipfile.ZipFile(nested, 'w') as z:
        z.writestr('inner.txt', b'second')
    with zipfile.ZipFile(archive, 'x') as z:
        z.writestr('docs/a.txt', b'first\n  second')
        z.writestr('copy.txt', b'first\n  second')
        z.writestr('other.txt', b'first\n  random')
        z.writestr('inner.zip', nested.getvalue())
        z.writestr('binary.bin', b'a\0b')
    original = archive.read_bytes()
    hit = invoke('search', archive, 'second', '--in', 'docs')['data']
    assert hit['count'] == 1 and hit['rows'][0]['path'] == 'docs/a.txt'
    assert (hit['rows'][0]['hit']['line'], hit['rows'][0]['hit']['column']) == (2, 2)
    rows = invoke('search', '-', 'second', '--depth', 1, '--filter', 'ext:txt', stdin=original)['data']['rows']
    assert len(rows) == 3
    assert next(r for r in rows if r['path'] == 'inner.txt')['place']['layers'][0]['name'] == 'inner.zip'
    assert invoke('search', archive, 'SECOND')['data']['count'] == 0
    assert invoke('duplicates', '-', stdin=original)['summary'] == dict(files=2, groups=1, skipped=0)
    assert archive.read_bytes() == original
    readonly = root / 'single.txt.gz'
    readonly.write_bytes(gzip.compress(b'single'))
    assert invoke('duplicates', readonly)['summary'] == dict(files=0, groups=0, skipped=0)
    assert invoke('sync', readonly, root, code=1)['error_code'] == 'unsupported_feature'
    same = root / 'same.zip'
    with zipfile.ZipFile(same, 'x') as z:
        z.writestr('one', b'same')
        z.writestr('two', b'same')
    same.write_bytes(same.read_bytes().replace(b'two', b'one'))
    group = invoke('duplicates', same)['data']['groups'][0]
    assert [(r['name'], r['id']) for r in group] == [('one', '1'), ('one', '2')]

    def lines(*args, code=0):
        result = command(*args, '--jsonl', code=code)
        assert not result.stderr
        return [json.loads(line) for line in result.stdout.splitlines()]

    folder = root / 'local'
    folder.mkdir()
    (folder / 'empty').mkdir()
    (folder / 'copy.txt').write_bytes(b'replacement')
    (folder / 'added.txt').write_bytes(b'added')
    sync = ['sync', archive, folder]
    for args in (['find', archive, 'txt'], ['search', archive, 'second'], ['duplicates', archive],
                 ['analyze', archive], ['diff', archive, archive, '--exact'], sync):
        expected = invoke(*args)
        *records, end = lines(*args)
        assert end.pop('type') == 'summary' and end.pop('exit_code') == 0
        for record in records:
            assert record['command'] == args[0]
            end['data'][record['type']].append(record['data'])
        assert end == expected, args[0]
    assert len(lines('search', archive, 'absent', '--filter', 'ext:txt')) == 1
    unsafe = ROOT / 'tests/fixtures/zip/unsafe-names.zip'
    skipped = lines('duplicates', unsafe, code=1)[-1]
    assert skipped['summary']['skipped'] > 0 and skipped['status'] == 'partial'
    error = command('search', root / 'missing.zip', 'test', '--jsonl', code=1)
    assert not error.stdout and error.stderr
    assert b'copy.txt' in command('search', archive, 'second').stdout
    command('sync', archive, folder, '--apply', '--dry-run', code=2)
    command('sync', archive, folder, '--apply', '--delete', code=2)
    invoke('sync', archive, root, code=1)
    preview = invoke(*sync, '--dry-run')
    assert preview['summary']['actions'] == dict(add=2, overwrite=1, keep=4, delete=0, equal=0)
    assert invoke(*sync, '--apply', code=3)['error_code'] == 'overwrite_required'
    assert invoke(*sync, '--apply', '--overwrite', '--mirror', code=3)['error_code'] == 'delete_required'
    (folder / 'added.txt').write_bytes(b'other')
    stale = invoke(*sync, '--apply', '--overwrite', '--proof', preview['data']['proof'], code=1)
    assert stale['error_code'] == 'source_changed' and archive.read_bytes() == original
    jobs = [['search', archive, 'second'], [*sync, '--apply'], ['duplicates', archive],
            ['search', archive, 'second', '--password-stdin'], sync]
    batch = b''.join(json.dumps(list(map(str, job))).encode() + b'\n' for job in jobs)
    records = [json.loads(line) for line in command('batch', stdin=batch, code=1).stdout.splitlines()]
    assert [(r['line'], r['exit_code']) for r in records] == [(1, 0), (2, 3), (3, 0), (4, 2), (5, 0)]
    assert len(command('batch', '--fail-fast', stdin=batch, code=3).stdout.splitlines()) == 2
    assert archive.read_bytes() == original
    proof = records[-1]['data']['proof']
    assert invoke(*sync, '--apply', '--proof', proof, '--overwrite')['summary']['applied']
    assert invoke(*sync, '--apply')['data']['changes'] == 0
    with zipfile.ZipFile(archive) as z:
        assert z.read('copy.txt') == b'replacement' and z.read('added.txt') == b'other'
        assert z.read('other.txt') == b'first\n  random' and 'empty/' in z.namelist()
    mirror = invoke(*sync, '--mirror')['data']
    assert sum(r['action'] == 'delete' for r in mirror['rows']) == 4
    invoke(*sync, '--mirror', '--apply', '--delete', '--proof', mirror['proof'])
    assert invoke(*sync, '--mirror')['data']['changes'] == 0
    with zipfile.ZipFile(archive) as z:
        assert 'other.txt' not in z.namelist()
    (folder / 'new.txt').write_bytes(b'new')
    assert invoke(*sync, '--apply')['summary']['actions']['add'] == 1

    protected = root / 'protected.zip'
    secret = b'fixture-password\n'
    invoke('create', protected, folder / 'new.txt', '--encrypt', '--password-stdin', stdin=secret)
    partial = lines('search', protected, 'new', code=1)
    assert partial[-1]['status'] == 'partial' and partial[0]['data']['kind'] == 'password'
    # Leave stdin open. Receiving EOF must never be required to finish a noninteractive report.
    for options, expected in (([], 1), (['--password-stdin'], 0)):
        with subprocess.Popen([binary, 'search', protected, 'new',
                               '--json', '--non-interactive', *options], cwd=work, env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            try:
                if options:
                    proc.stdin.write(secret)
                    proc.stdin.flush()
                assert proc.wait(timeout=30) == expected
                assert secret.strip() not in proc.stdout.read() + proc.stderr.read()
            finally:
                if proc.poll() is None:
                    proc.kill()
    for password, code in ((secret, 0), (b'invalid-password\n', 1)):
        result = command('search', protected, 'new', '--json', '--password-stdin', stdin=password, code=code)
        assert password.strip() not in result.stdout + result.stderr
        assert json.loads(result.stdout)['data']['count'] == (1 if not code else 0)


def check_pipelines(work, invoke, command):
    root = work / "pipelines"
    root.mkdir()
    source = root / "sample.zip"
    payload = bytes(range(256)) * 8 + b"\0\r\n"
    with zipfile.ZipFile(source, "w") as archive:
        archive.writestr("docs/data.bin", payload)
        archive.writestr("docs/中文.txt", b"hello")
        archive.writestr("docs/sub/note.txt", b"note")
        archive.writestr("ignore/other.txt", b"other")
    before = source.read_bytes()
    for args in [
        ("rename", source, "docs/data.bin", "中文.txt"),
        ("delete", source, "docs/data.bin", "ignore/other.txt"),
        ("delete", source, "missing", "docs/data.bin"),
        ("delete", source, "docs/data.bin/"),
        ("delete", source, "--entry-id", "99999"),
    ]:
        invoke(*args, code=1)
        assert source.read_bytes() == before
    invoke("rename", source, "docs/data.bin", "../bad", code=2)
    invoke("delete", source, code=2)
    assert source.read_bytes() == before

    rules = ["--include", "**/*.txt", "--exclude", "ignore/", "--exclude", "docs/sub/**"]
    lines = command("list", "-", "--jsonl", *rules, stdin=before).stdout.splitlines()
    assert [json.loads(line)["path"] for line in lines] == ["docs/中文.txt"]
    page = invoke("list", source, "--include", "*.txt", "--limit", "1")
    assert page["data"]["next_offset"] == 2 and page["summary"]["entries"] == 1
    out = root / "out"
    invoke("extract", source, "--include", "none", "-C", out, code=1)
    invoke("extract", source, "--exclude", "../*", "-C", out, code=2)
    invoke("extract", source, "docs/", *rules, "-C", out, code=2)
    assert not out.exists()
    invoke("extract", source, "-C", out, *rules)
    assert [p.relative_to(out).as_posix() for p in out.rglob("*") if p.is_file()] == ["docs/中文.txt"]
    subset = root / "subset.tar"
    invoke("convert", source, subset, *rules)
    with tarfile.open(subset) as archive:
        assert [item.name for item in archive if item.isfile()] == ["docs/中文.txt"]

    assert command("extract", "-", "docs/data.bin", "--stdout", stdin=before).stdout == payload
    assert command("extract", source, "--entry-id", 1, "--stdout").stdout == payload
    corrupt = before.replace(payload, b"X" * len(payload), 1)
    assert corrupt != before
    failed = command("extract", "-", "docs/data.bin", "--stdout", code=1, stdin=corrupt)
    assert not failed.stdout and failed.stderr
    for args in [
        ("extract", source, "--stdout"),
        ("extract", source, "docs/", "--stdout"),
        ("extract", source, "docs/data.bin", "docs/中文.txt", "--stdout"),
        ("--json", "extract", source, "docs/data.bin", "--stdout"),
        ("extract", source, "docs/data.bin", "--stdout", "--json"),
        ("list", "-", "--password-stdin"),
        ("create", "-", "--format", "zip", "--stdin-name", "../bad"),
    ]:
        failed = command(*args, code=2, stdin=b"")
        assert not failed.stdout and failed.stderr
    binary = command("create", "-", "--format", "zip", "--stdin-name", "数据.bin", stdin=payload)
    with zipfile.ZipFile(io.BytesIO(binary.stdout)) as archive:
        assert archive.read("数据.bin") == payload
    invoke("test", "-", stdin=binary.stdout)
    named = command("create", "-", "--format", "zip", "--stdin-name", "lease", stdin=payload)
    assert command("extract", "-", "lease", "--stdout", stdin=named.stdout).stdout == payload
    invoke("add", source, "--stdin-name", "added.bin", stdin=payload)
    invoke("rename", source, "docs/", "files")
    invoke("rename", source, "--entry-id", 1, "renamed.bin")
    invoke("delete", source, "files/中文.txt", "files/sub/")
    with zipfile.ZipFile(source) as archive:
        assert archive.read("files/renamed.bin") == archive.read("added.bin") == payload
        assert "files/中文.txt" not in archive.namelist() and "files/sub/note.txt" not in archive.namelist()
    invoke("delete", source, "--entry-id", 1)
    with zipfile.ZipFile(source) as archive:
        assert "files/renamed.bin" not in archive.namelist() and archive.read("added.bin") == payload

    duplicate = root / "duplicate.zip"
    with zipfile.ZipFile(duplicate, "w") as archive:
        archive.writestr("one", b"first")
        archive.writestr("two", b"second")
    original = duplicate.read_bytes().replace(b"two", b"one")
    duplicate.write_bytes(original)
    assert invoke("delete", duplicate, "one", code=1)["error_code"] == "ambiguous_member"
    invoke("delete", duplicate, "--entry-id", 1, code=1)
    assert duplicate.read_bytes() == original
    assert command("extract", duplicate, "--entry-id", 2, "--stdout").stdout == b"second"

    protected = root / "protected.zip"
    password = b"fixture-password\n"
    invoke("create", protected, source, "--encrypt", "--password-stdin", stdin=password)
    original = protected.read_bytes()
    invoke("rename", protected, source.name, "changed.zip", "--password-stdin", stdin=b"wrong\n", code=1)
    assert protected.read_bytes() == original
    invoke("rename", protected, source.name, "changed.zip", "--password-stdin", stdin=password)
    assert command("extract", protected, "changed.zip", "--password-stdin", "--stdout",
                   stdin=password).stdout == source.read_bytes()

    jobs = [
        ["test", str(source)], ["list", str(root / "missing.zip")],
        ["batch"], ["extract", str(source), "--stdout", "added.bin"],
        ["list", "-"], ["list", str(source), "--password-stdin"],
        ["rename", str(source), "added.bin", "from-batch.bin"],
        ["list", str(source), "--include", "from-batch.bin"],
    ]
    batch = b"bad json\n" + b"".join(json.dumps(job).encode() + b"\n" for job in jobs)
    records = [json.loads(row) for row in command("batch", stdin=batch, code=1).stdout.splitlines()]
    assert [r["line"] for r in records] == list(range(1, 10))
    assert [r["exit_code"] for r in records] == [2, 0, 1, 2, 2, 2, 2, 0, 0]
    assert records[-1]["data"]["entries"][0]["path"] == "from-batch.bin"
    manifest = root / "jobs.jsonl"
    manifest.write_bytes(batch)
    assert len(command("batch", manifest, "--fail-fast", code=2).stdout.splitlines()) == 1
    assert json.loads(command("batch", "--jsonl", stdin=json.dumps(jobs[0]).encode()).stdout)["exit_code"] == 0


def check_volume_edits(work, invoke):
    root = work / "volume-edits"
    root.mkdir()
    # Independent bytes keep the encoded output larger than a single part.
    first = root / "first.bin"
    second = root / "second.bin"
    first.write_bytes(os.urandom(4600))
    second.write_bytes(os.urandom(9300))
    secret = b"volume-fixture-pass\n"
    for suffix in ("zip", "7z"):
        for encrypted in (False, True):
            folder = root / (suffix + ("-protected" if encrypted else "-plain"))
            folder.mkdir()
            password = ["--password-stdin"] if encrypted else []
            protection = ["--encrypt", *password] if encrypted else []
            if encrypted and suffix == "7z":
                protection.append("--encrypt-names")
            base = folder / ("original." + suffix)
            old = first.read_bytes()
            invoke("create", base, first, "--volume-size", "2048", *protection, stdin=secret)
            originals = {f: f.read_bytes() for f in folder.iterdir()}
            assert len(originals) >= 3
            src = folder / (base.name + ".002")

            def edit(operation, source, member, name, *args, code=0, key=secret):
                dest = folder / (name + "." + suffix)
                result = invoke(operation, source, member, *args, "--save-as", dest, *password,
                                stdin=key, code=code)
                if code:
                    return result
                files = sorted(folder.glob(dest.name + ".*"))
                assert len(files) == result["summary"]["output_parts"] > 0
                assert Path(result["data"]["output"]) == files[0]
                assert all(f.stat().st_size == 2048 for f in files[:-1])
                assert 0 < files[-1].stat().st_size <= 2048
                invoke("test", files[-1], *password, stdin=secret)
                output = folder / (name + "-readback")
                invoke("extract", files[0], "-C", output, *password, stdin=secret)
                if encrypted:
                    invoke("test", files[0], "--password-stdin", stdin=b"incorrect\n", code=1)
                return files, {f.name: f.read_bytes() for f in output.iterdir()}

            more, contents = edit("add", src, second, "added")
            assert len(more) > len(originals) and contents == {first.name: old, second.name: second.read_bytes()}
            fewer, contents = edit("delete", more[-1], second.name, "less")
            assert len(fewer) < len(more) and contents == {first.name: old}
            first.write_bytes(b"new")
            edit("add", src, first, "collision", code=1)
            small, contents = edit("add", src, first, "changed", "--conflict", "overwrite")
            assert len(small) == 1 and contents == {first.name: b"new"}
            first.write_bytes(old)
            edit("add", src, second, "original", code=1)
            if encrypted:
                edit("add", src, second, "denied", key=b"incorrect\n", code=1)
                assert not list(folder.glob("denied.*"))
            assert all(f.read_bytes() == data for f, data in originals.items())
            assert not list(folder.glob("collision.*"))
            tail = folder / ("blocked." + suffix + ".999")
            tail.write_bytes(b"foreign")
            edit("add", src, second, "blocked", code=1)
            assert list(folder.glob("blocked.*")) == [tail] and tail.read_bytes() == b"foreign"
            src.unlink()
            edit("add", folder / (base.name + ".001"), second, "gap", code=1)
            assert not list(folder.glob("gap.*"))


def check_volumes(work, invoke):
    root = work / "volumes"
    out = root / "output"
    out.mkdir(parents=True)
    data = bytes(range(256)) * 40
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w") as archive:
        archive.writestr("images/图片.bin", data)
        archive.writestr("empty/", b"")
    raw = stream.getvalue()
    parts = [root / f"set.zip.{i:03}" for i in range(1, 4)]
    for i, part in enumerate(parts):
        part.write_bytes(raw[i * 4096:(i + 1) * 4096])
    result = invoke("volumes", parts[1], parts[2], parts[0], "-C", out)
    assert result["summary"] == {"succeeded": 1, "failed": 0, "duplicates": 2}
    assert (out / "set.zip").read_bytes() == raw
    result = invoke("convert", *parts, "--to", "tar", "-C", out)
    assert result["summary"]["duplicates"] == 2 and (out / "set.tar").is_file()
    result = invoke("volumes", parts[0], "--volume-size", "2KiB")
    assert result["summary"]["output_parts"] == 6
    split = sorted(root.glob("set (2).zip.*"))
    assert all(part.stat().st_size == 2048 for part in split[:-1])
    assert b"".join(part.read_bytes() for part in split) == raw
    assert b"".join(part.read_bytes() for part in parts) == raw

    # PKZIP disk numbers and offsets are relative to the owning disk.
    pk = bytearray(raw)
    struct.pack_into("<HH", pk, len(pk) - 18, 1, 1)
    struct.pack_into("<I", pk, len(pk) - 6, archive.start_dir - 4096)
    second = archive.start_dir + 46 + len("images/图片.bin".encode())
    struct.pack_into("<H", pk, second + 34, 1)
    struct.pack_into("<I", pk, second + 42, archive.getinfo("empty/").header_offset - 4096)
    first, last = root / "disk.z01", root / "disk.zip"
    first.write_bytes(pk[:4096])
    last.write_bytes(pk[4096:])
    # PKZIP disk offsets can be normalized for joining but are not a plain byte split.
    invoke("delete", first, "empty/", "--save-as", root / "edited.zip", code=1)
    assert not list(root.glob("edited.zip.*"))
    joined = invoke("volumes", first, last)
    assert joined["summary"]["duplicates"] == 1
    with zipfile.ZipFile(root / "disk (2).zip") as check:
        assert check.read("images/图片.bin") == data and check.read("empty/") == b""
    assert first.read_bytes() + last.read_bytes() == pk

    item = root / "item.bin"
    item.write_bytes(data)
    invoke("create", root / "data.7z", item, "--level", "store", "--volume-size", "4096")
    invoke("volumes", root / "data.7z.002", "-C", out)
    assert (out / "data.7z").read_bytes() == b"".join(
        p.read_bytes() for p in sorted(root.glob("data.7z.*")))

    # The deleted entry must also pass its content check.
    damaged = bytearray(parts[1].read_bytes())
    damaged[100] ^= 1
    parts[1].write_bytes(damaged)
    invoke("delete", parts[0], "images/图片.bin", "--save-as", out / "damaged.zip", code=1)
    assert not list(out.glob("damaged.zip.*"))
    parts[1].write_bytes(raw[4096:8192])
    before = {p.name: p.read_bytes() for p in out.iterdir()}
    invoke("volumes", out / "set.zip", "-C", out, code=1)
    invoke("volumes", parts[0], "--volume-size", "1", "-C", out, code=1)
    parts[1].unlink()
    invoke("volumes", parts[0], "-C", out, code=1)
    parts[1].write_bytes(bytes(4096))
    invoke("volumes", parts[2], "-C", out, code=1)
    assert {p.name: p.read_bytes() for p in out.iterdir()} == before


def check_recovery(work, invoke):
    import warnings

    class StreamingZip(io.BytesIO):
        def seek(self, *args):
            raise io.UnsupportedOperation()

    parent = work / 'recover'
    parent.mkdir()
    previous = parent / 'Recovered'
    previous.mkdir()
    (previous / 'keep').write_bytes(b'keep')
    source = parent / 'damaged.zip'
    for signed in (False, True):
        buffer = StreamingZip() if signed else io.BytesIO()
        with warnings.catch_warnings(), zipfile.ZipFile(buffer, 'w') as archive:
            warnings.simplefilter('ignore', UserWarning)
            archive.writestr('资料/report.txt', b'first', zipfile.ZIP_DEFLATED)
            archive.writestr('资料/report.txt', b'second')
            archive.writestr('bad.bin', b'broken')
            archive.writestr('../escape', b'no')
            archive.writestr('empty', b'')
            archive.writestr('tail', b'after corruption', zipfile.ZIP_DEFLATED)
            archive.writestr('cut', b'truncated')
        damaged = buffer.getvalue()[:archive.start_dir - 2].replace(b'broken', b'BROKEN')
        source.write_bytes(damaged)
        before = set(parent.iterdir())
        scan = invoke('recover', source)['data']
        assert scan['exported'] == 0 and scan['directory'] == '' and set(parent.iterdir()) == before
        assert [r['offset'] for r in scan['entries']] == [r.header_offset for r in archive.infolist()]
        assert [r['status'] for r in scan['entries']] == [
            'verified', 'verified', 'failed', 'unverified', 'verified', 'verified',
            'unverified' if signed else 'failed']
        result = invoke('recover', source, '-C', parent)['data']
        assert result['fingerprint'] == scan['fingerprint']
        assert result['verified'] == result['exported'] == 4 and not result['write_failed']
        output = Path(result['directory'])
        assert output.parent == parent and output != previous
        assert [r['output'] for r in result['entries']] == [
            '资料/report.txt', '资料/report (1).txt', '', '', 'empty', 'tail', '']
        assert {p.relative_to(output).as_posix(): p.read_bytes() for p in output.rglob('*') if p.is_file()} == {
            '资料/report.txt': b'first', '资料/report (1).txt': b'second',
            'empty': b'', 'tail': b'after corruption'}
        assert source.read_bytes() == damaged and (previous / 'keep').read_bytes() == b'keep'
        assert not (parent / 'escape').exists()
    source.write_bytes(b'PK\x03\x04short')
    before = set(parent.iterdir())
    assert invoke('recover', source, '-C', parent, code=1)['data']['entries'][0]['reason'] == 'truncated'
    assert set(parent.iterdir()) == before


def check_recovery_formats(work, invoke):
    root = work / 'recovery-formats'
    root.mkdir()
    first, second = root / 'one', root / 'two'
    for item in (first, second):
        item.write_bytes(item.name.encode() * 2000)
    tar = root / 'data.tar'
    with tarfile.open(tar, 'w', format=tarfile.USTAR_FORMAT) as stream:
        for item in (first, second):
            stream.add(item, arcname=item.name)
    raw = tar.read_bytes()
    for data, reasons in [
        (raw, ['structure_only', 'structure_only']),
        (raw[:8000], ['structure_only', 'truncated']),
        (raw[:6656] + b'?' + raw[6657:], ['structure_only', 'integrity_error']),
    ]:
        tar.write_bytes(data)
        result = invoke('recover', tar, '-C', root, code=1)['data']
        assert [r['reason'] for r in result['entries']] == reasons
        assert not result['directory'] and result['verified'] == 0 and tar.read_bytes() == data
    for solid in (False, True):
        source = root / ('solid.7z' if solid else 'plain.7z')
        invoke('create', source, first, second, *(['--solid'] if solid else []))
        assert invoke('recover', source)['summary']['verified'] == 2
        raw = bytearray(source.read_bytes())
        source.write_bytes(raw[:-10])
        assert invoke('recover', source, '-C', root, code=1)['error_code'] == 'invalid_archive'
        raw[34] ^= 1
        source.write_bytes(raw)
        result = invoke('recover', source, '-C', root)['data']
        assert result['failed'] and result['exported'] == result['verified'] < 2
        if not solid:
            assert result['exported'] == 1
        for entry in result['entries']:
            if entry['output']:
                assert (Path(result['directory']) / entry['output']).read_bytes() == (root / entry['name']).read_bytes()
        assert source.read_bytes() == raw
    for solid in (False, True):
        source = root / ('solid.rar' if solid else 'plain.rar')
        fixture = 'test_read_format_rar5_multiple_files_solid.rar' if solid else 'test_read_format_rar.rar'
        raw = bytearray((ROOT / 'tests/fixtures/native-archives' / fixture).read_bytes())
        source.write_bytes(raw)
        assert invoke('recover', source)['summary']['verified'] == (4 if solid else 2)
        source.write_bytes(raw[:len(raw) // 2])
        assert invoke('recover', source, code=1)['error_code'] == 'invalid_archive'
        raw[100 if solid else raw.index(b'test text document')] ^= 1
        source.write_bytes(raw)
        result = invoke('recover', source, '-C', root, code=1 if solid else 0)['data']
        assert result['failed'] and result['verified'] == result['exported'] == (0 if solid else 1)
        if not solid:
            assert (Path(result['directory']) / 'testdir/test.txt').read_bytes() == b'test text document\r\n'
        assert source.read_bytes() == raw


def check_hash(work, invoke):
    import zlib
    base = work/'checksum inputs'
    base.mkdir()
    ordinary = base/'sample 1.txt'
    ordinary.write_bytes(b'abc')
    vectors = {name: hashlib.new(name, b'abc').hexdigest() for name in ('md5','sha1','sha256','sha512')}
    vectors['crc32'] = f'{zlib.crc32(b"abc"):08x}'
    vectors['blake3'] = '6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85'
    for algorithm, expected in vectors.items():
        report = invoke('hash', '-a', algorithm, ordinary)['data']
        assert report['algorithm'] == algorithm and report['entries'][0]['digest'] == expected
    assert invoke('hash','-a','SHA-256',ordinary)['data']['algorithm']=='sha256'
    alternate=work/'binary.sha256'
    alternate.write_bytes(('\ufeff'+vectors['sha256'].upper()+' *sample 1.txt\r\n').encode())
    assert invoke('hash','-c',alternate,base)['summary']=={'files':1,'failed':0}
    nested = base/'子目录'
    nested.mkdir()
    empty = nested/'empty.bin'
    empty.write_bytes(b'')
    current = work/'checksums.zip'
    with zipfile.ZipFile(current, 'x') as z:
        z.write(ordinary, ordinary.name)
        z.write(empty, '子目录/empty.bin')
    for alg, ext in [('crc32','sfv'),('sha256','sha256')]:
        target = work/('batch.' + ext)
        report = invoke('hash', base, '-o', target)['data']
        source = invoke('hash', '--archive', current, '-a', alg)['data']
        assert report == source and len(report['entries']) == 2
        expected = ''.join((row['path'] + ' ' + row['digest'].upper() if alg == 'crc32'
                           else row['digest'] + '  ' + row['path']) + '\n' for row in report['entries'])
        assert target.read_bytes() == expected.encode()
        assert invoke('hash', '--check', target, base)['summary'] == {'files':2,'failed':0}
        assert invoke('hash', '--check', target, '--archive', current)['summary']['failed'] == 0
        invoke('hash', ordinary, '-o', target, code=1)
        assert target.read_bytes() == expected.encode()
    assert invoke('hash','--archive',current,'--member','子目录/')['summary']['files']==1
    assert invoke('hash','--archive',current,'--entry-id','1')['data']['entries'][0]['digest']==vectors['sha256']
    empty.unlink()
    ordinary.write_bytes(b'bad')
    failed = invoke('hash','-c',target,base,code=1)
    assert failed['summary']['failed']==2 and [r['status'] for r in failed['data']['entries']]==['mismatch','missing']
    unsafe = work/'unsafe.sha256'
    for path in ('../outside','/absolute','C:/drive','folder\\leaf','./dot','a/../b','name:stream','CON','foo//bar'):
        unsafe.write_text(vectors['sha256']+'  '+path+'\n', encoding='utf-8')
        assert invoke('hash','-c',unsafe,base,code=1)['error_code']=='unsafe_name'
    for text in ('','not a manifest\n', (vectors['sha256']+'  dup\n')*2):
        unsafe.write_text(text, encoding='utf-8')
        invoke('hash','-c',unsafe,base,code=1)
    outside = work/'checksum sibling'
    outside.mkdir()
    (outside/'sample').write_bytes(b'abc')
    link = base/'link'
    if os.name == 'nt':
        import _winapi
        _winapi.CreateJunction(str(outside), str(link))
    else:
        link.symlink_to(outside, target_is_directory=True)
    try:
        unsafe.write_text(vectors['sha256']+'  link/sample\n', encoding='utf-8')
        assert invoke('hash','-c',unsafe,base,code=1)['error_code']=='unsafe_input'
    finally:
        if os.name == 'nt':
            link.rmdir()
        else:
            link.unlink()
    unsafe.write_bytes(b'0' * ((8 << 20) + 1))
    assert invoke('hash','-c',unsafe,base,code=1)['error_code']=='resource_limit'
    broken = work/'broken-checksum.zip'
    broken.write_bytes(current.read_bytes().replace(b'abc',b'xyz',1))
    rejected = work/'bad.sha256'
    invoke('hash','--archive',broken,'-o',rejected,code=1)
    assert not rejected.exists()
    for name, options in [('sidecar.zip',[]), ('volumes.zip',['--volume-size','64'])]:
        archive = work/name
        invoke('create',archive,ordinary,'--sha256',*options)
        sidecar = work/(name+'.sha256')
        assert invoke('hash','-c',sidecar)['summary']['failed']==0
        for line in sidecar.read_text(encoding='utf-8').splitlines():
            digest, leaf = line.split('  ',1)
            assert digest==hashlib.sha256((work/leaf).read_bytes()).hexdigest()
    reserved = work/'reserved.zip.sha256'
    reserved.write_text('keep',encoding='utf-8')
    invoke('create',work/'reserved.zip',ordinary,'--sha256',code=1)
    assert reserved.read_bytes()==b'keep' and not (work/'reserved.zip').exists()


def check_diff(work, invoke):
    import warnings
    before, current = work/'before.zip', work/'current.zip'
    with warnings.catch_warnings():
        warnings.simplefilter('ignore', UserWarning)
        for archive, old in [(before, True), (current, False)]:
            with zipfile.ZipFile(archive, 'x') as z:
                z.writestr('docs/readme.txt', b'line\nbefore\n' if old else b'line\nafter\n')
                z.writestr('same.txt', b'A')
                z.writestr('same.txt', b'B' if old else b'C')
                z.writestr('zero.bin', b'')
                z.writestr('gone' if old else 'new', b'hello')
                info = zipfile.ZipInfo('timestamp.txt', (2020 if old else 2024, 1, 1, 1, 1, 0))
                z.writestr(info, b'equal')
    quick = invoke('diff', before, current)['data']
    assert quick['summary'] == dict(added=1, removed=1, changed=2, equal=0, failed=0, unverified=3)
    assert next(row for row in quick['entries'] if row['path'] == 'timestamp.txt')['reason'] == 'time'
    duplicates = [row for row in quick['entries'] if row['path'] == 'same.txt']
    assert [(row['new']['id'],row['status']) for row in duplicates] == [(2, 'unverified'),(3, 'changed')]
    assert duplicates[1]['reason'] == 'crc'
    target = work/'differences'
    result = invoke('diff', before, current, '--text', '--extract-to', target)
    assert result['summary']['equal'] == 3 and result['summary']['unverified'] == 0
    assert result['summary']['extraction']['committed_files'] == 3
    assert sorted(f.relative_to(target).as_posix() for f in target.rglob('*') if f.is_file()) == ['docs/readme.txt','new','same.txt']
    assert (target/'same.txt').read_bytes() == b'C'
    assert (target/'docs/readme.txt').read_bytes() == b'line\nafter\n'
    assert result['data']['entries'][0]['lines'] == [
        dict(sign='-',line=2,text='before'),dict(sign='+',line=2,text='after')]
    unchanged = work/'nothing-to-copy'
    invoke('diff', before, before, '--extract-to', unchanged)
    assert not unchanged.exists()

    folder = work/'baseline'
    (folder/'docs').mkdir(parents=True)
    (folder/'docs/readme.txt').write_bytes(b'line\nother\n')
    (folder/'local-only').write_bytes(b'local')
    local = invoke('diff', folder, current)['data']['entries'][0]
    assert local['status'] == 'unverified'
    local = invoke('diff', folder, current, '--exact')['data']
    assert local['entries'][0]['status'] == 'changed'
    assert local['summary']['removed'] == 1 and local['summary']['added'] == 5
    reverse = invoke('diff', current, folder, '--exact')['data']
    assert reverse['summary']['removed'] == 5 and reverse['summary']['added'] == 1
    assert not reverse['extract_ids']

    damaged = work/'damaged-diff.zip'
    shutil.copyfile(current, damaged)
    with damaged.open('r+b') as out:
        out.seek(30 + len('docs/readme.txt'))
        out.write(b'X')
    assert invoke('diff', current, damaged)['summary']['unverified'] == 6
    blocked = work/'failed-diff'
    failure = invoke('diff', before, damaged, '--extract-to', blocked, code=1)
    assert failure['error_code'] == 'comparison_incomplete'
    assert failure['summary']['failed'] == 1 and failure['data']['entries'][0]['status'] == 'failed'
    assert not failure['data']['extract_ids'] and not blocked.exists()


def check_analysis(work, invoke, duplicate):
    report = invoke('analyze', duplicate)['data']
    assert report['metadata_only'] and report['total']['files'] == 4
    assert [entry['id'] for entry in report['largest']] == [2, 4, 3, 5]
    assert report['largest'][-1]['ratio_percent'] is None
    assert not report['duplicate_candidates']

    damaged = work / 'analysis.zip'
    with zipfile.ZipFile(damaged, 'x') as archive:
        archive.writestr('a/source.Txt', b'candidate')
        archive.writestr('b/copy.txt', b'candidate')
    with damaged.open('r+b') as stream:
        stream.seek(30 + len('a/source.Txt'))
        stream.write(b'X')
    data = invoke('analyze', damaged)['data']
    assert data['types'][0]['name'] == 'txt' and data['types'][0]['files'] == 2
    assert data['total']['ratio_percent'] == 100 and len(data['low_savings']) == 2
    assert data['duplicate_groups'] == 1
    assert [e['id'] for e in data['duplicate_candidates'][0]['examples']] == [1, 2]
    assert invoke('test', damaged, code=1)['error_code'] == 'integrity_error'

    filtered = work / 'analysis.tar.gz'
    with tarfile.open(filtered, 'x:gz') as archive:
        archive.add(damaged, arcname='sample.zip')
    shared = invoke('analyze', filtered)['data']
    assert shared['total']['packed_size'] is None and not shared['low_savings']


def check_zip_test_scope(work, invoke, duplicate):
    counts = invoke('test', duplicate)['summary']
    assert counts['physical_records'] == counts['verified_records'] == 5
    assert counts['files'] == counts['verified_files'] == 4
    assert counts['committed_files'] == counts['committed_bytes'] == 0

    damaged = work / 'test-tail.zip'
    with zipfile.ZipFile(damaged, 'x') as archive:
        archive.writestr('empty/', b'')
        archive.writestr('zero', b'')
        archive.writestr('last', b'content')
        offset = archive.getinfo('last').header_offset
    with damaged.open('r+b') as stream:
        stream.seek(offset + 30 + len('last'))
        stream.write(b'X')
    result = invoke('test', damaged, code=1)
    assert result['status'] == 'failed' and result['error_code'] == 'integrity_error'
    counts = result['summary']
    assert counts['physical_records'] == 3 and counts['verified_records'] == 2
    assert counts['files'] == 2 and counts['verified_files'] == 1
    assert counts['verified_bytes'] == counts['committed_bytes'] == 0


def check_extraction_plan(work, invoke):
    source = work / 'output-plan.zip'
    with zipfile.ZipFile(source, 'w', zipfile.ZIP_DEFLATED) as archive:
        archive.writestr('left/a.txt', b'first')
        archive.writestr('right/a.txt', b'second')
        archive.writestr('left/scratch.LOG', b'excluded')
        archive.writestr('empty/', b'')
    target = work / 'planned-output'
    initial = invoke('extract', source, '-C', target, '--dry-run')
    assert not target.exists()
    assert initial['data']['dry_run'] and initial['summary']['required_bytes'] == 19
    assert any(e['path'] == 'right' and e['directory'] for e in initial['data']['entries'])
    target.mkdir()
    old = target / 'a.txt'
    old.write_bytes(b'old')
    args = ('extract', source, '-C', target, '--flat', '--exclude-type', 'log')
    plan = invoke(*args, '--dry-run')
    assert plan['summary']['conflicts'] == 2 and plan['summary']['required_bytes'] == 11
    names = [item['path'] for item in plan['data']['entries'] if item['action'] == 'rename']
    assert len(set(names)) == 2 and list(target.iterdir()) == [old]
    invoke(*args)
    assert sorted(path.name for path in target.iterdir()) == sorted(['a.txt', *names])
    assert old.read_bytes() == b'old'
    invoke(*args, '--new-only')
    assert old.read_bytes() == b'old'
    invoke(*args, '--update-only')
    assert old.read_bytes() == b'second'
    stripped = invoke('extract', source, '-C', target, '--strip-components', '1', '--dry-run')
    assert any(entry['path'] == 'scratch.LOG' for entry in stripped['data']['entries'])
    invoke(*args, '--strip-components', '1', code=2)
    invoke(*args, '--new-only', '--update-only', code=2)


def check_creation_exclusions(work, invoke):
    source = work / "project"
    nested = source / "src" / "deep"
    cache = nested / "cache"
    cache.mkdir(parents=True)
    (cache / "copy.txt").write_bytes(b"excluded directory")
    (nested / "debug.tmp").write_bytes(b"temporary")
    (nested / "local.o").write_bytes(b"object")
    (nested / "keep.txt").write_bytes(b"keep")
    archive = work / "filtered.zip"
    invoke("create", archive, source, cache / "copy.txt", "--exclude", "*.tmp",
           "--exclude", "cache/", "--exclude", "project/**/*.o")
    with zipfile.ZipFile(archive) as reader:
        assert set(reader.namelist()) == {"project/", "project/src/", "project/src/deep/",
                                           "project/src/deep/keep.txt"}
        assert reader.read("project/src/deep/keep.txt") == b"keep"
    old = archive.read_bytes()
    result = invoke("create", archive, source, "--exclude", "*", "--conflict", "overwrite", code=1)
    assert result["error_code"] == "empty_input" and archive.read_bytes() == old
    result = invoke("create", archive, source, "--exclude", "../bad", code=2)
    assert result["error_code"] == "invalid_exclusion" and archive.read_bytes() == old


def check_conversion(work, invoke):
    root = work / "conversion"
    root.mkdir()
    source = root / "documents.zip"
    with zipfile.ZipFile(source, "w") as archive:
        archive.writestr("docs/empty/", b"")
        archive.writestr("docs/文件.txt", b"selected\n")
        archive.writestr("notes.txt", b"not selected")
        archive.comment = b"original metadata"
    original = source.read_bytes()
    selected = root / "selected.7z"
    response = invoke("convert", source, selected, "--member", "docs/", "--solid")
    assert "metadata_may_change" in response["warnings"]
    assert response["summary"]["verified_files"] == 1
    restored = root / "restored.zip"
    invoke("convert", selected, restored, "--level", "store")
    with zipfile.ZipFile(restored) as archive:
        assert set(archive.namelist()) == {"docs/", "docs/empty/", "docs/文件.txt"}
        assert archive.read("docs/文件.txt") == b"selected\n"
    prior = restored.read_bytes()
    assert invoke("convert", source, restored, "--conflict", "skip")["summary"]["skipped_files"] == 1
    assert restored.read_bytes() == prior
    renamed = invoke("convert", source, restored, "--conflict", "rename")
    assert Path(renamed["data"]["output"]) != restored and restored.read_bytes() == prior
    blocked = invoke("convert", source, source, "--conflict", "overwrite", code=1)
    assert blocked["error_code"] == "protected_source"
    assert source.read_bytes() == original
    response = invoke("convert", source, selected, "--to", "tar", "-C", root)
    assert len(response["data"]["results"]) == 2
    for stem in ("documents", "selected"):
        with tarfile.open(root / (stem + ".tar")) as archive:
            assert archive.getmember("docs/empty").isdir()
            assert archive.extractfile("docs/文件.txt").read() == b"selected\n"
            assert ("notes.txt" in archive.getnames()) == (stem == "documents")
    missing = root / "absent.zip"
    failed = invoke("convert", missing, root / "absent.7z", "--to", "tar", code=1)
    assert failed["status"] == "failed" and failed["summary"]["failed"] == 2
    mixed = invoke("convert", source, root / "documents.tar.gz", "--to", "tar.gz", code=1)
    assert mixed["status"] == "partial" and mixed["summary"] == {"succeeded": 1, "failed": 1}
    assert mixed["data"]["results"][1]["result"]["error_code"] == "source_io"
    assert not (root / "documents.tar.tar.gz").exists()
    secret = b"test-only-pass\n"
    parts = invoke("convert", source, root / "secure.zip", "--encrypt", "--password-stdin",
                   "--volume-size", "128", stdin=secret)
    assert parts["summary"]["output_parts"] > 1
    invoke("convert", root / "secure.zip.001", root / "roundtrip.zip",
           "--source-password-stdin", stdin=secret)
    with zipfile.ZipFile(root / "roundtrip.zip") as archive:
        assert archive.read("notes.txt") == b"not selected"
        assert archive.read("docs/文件.txt") == b"selected\n"
    assert source.read_bytes() == original


def check_desktop_worker(binary, worker, work, environment, source):
    """Exercise fixed deployment lookup without the ordinary worker overrides."""
    root=work/'desktop-worker-layout';root.mkdir()
    mac=platform_name()=='macos'
    cli=root/('Owned.app/Contents/Helpers/cli' if mac else 'cli');cli.mkdir(parents=True)
    gui=root/'Owned.app/Contents/MacOS/xdzip' if mac else root/binary.name
    gui.parent.mkdir(parents=True,exist_ok=True);gui.write_bytes(b'owned desktop identity fixture')
    executable=cli/binary.name;shutil.copy2(binary,executable)
    shared=gui.with_name(worker.name) if mac or os.name=='nt' else root/'bin'/worker.name
    shared.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(worker,shared)
    marker=root/'Owned.app/Contents/Resources/xdzip-cli-context.json' if mac else cli/'xdzip-cli-context.json'
    marker.parent.mkdir(parents=True,exist_ok=True)
    record=dict(schema_version=1,kind='desktop',desktop_relative=(
        '../../MacOS/xdzip' if mac else '../'+binary.name),worker_relative=(
        '../../MacOS/'+worker.name if mac else '../'+worker.name if os.name=='nt' else '../bin/'+worker.name))
    marker.write_text(json.dumps(record))
    home=root/'home';home.mkdir(mode=0o700)
    env=dict(environment,HOME=str(home),LOCALAPPDATA=str(home),XDG_DATA_HOME=str(home))
    for key in ('XDZIP_NATIVE_CODEC','XDZIP_NATIVE_CODEC_WORKER'):env.pop(key,None)
    def command(*args,code=0):
        p=subprocess.run([str(executable),'--json',*map(str,args)],env=env,capture_output=True,timeout=30)
        assert p.returncode==code,(p.returncode,p.stdout[:1500],p.stderr[:1500])
        return json.loads(p.stdout)
    archive=root/'shared.7z'
    command('create',archive,source);command('test',archive)
    command('extract',archive,'-C',root/'extracted')
    assert (root/'extracted'/source.name).read_bytes()==source.read_bytes()
    original=record['worker_relative'];record['worker_relative']='../../foreign-worker'
    marker.write_text(json.dumps(record))
    assert command('list',archive,code=3)['error_code']=='invalid_installation'
    record['worker_relative']=original;marker.write_text(json.dumps(record))
    held=shared.with_name('held-worker');shared.rename(held)
    assert command('list',archive,code=3)['error_code']=='invalid_installation'
    held.rename(shared)
    marker.unlink()
    command('create',root/'missing-local.7z',source,code=1)
    assert not (root/'missing-local.7z').exists()
    shutil.copy2(shared,cli/worker.name)
    command('create',root/'standalone.7z',source);command('test',root/'standalone.7z')


def check_search(invoke, duplicate):
    search = 'ext:txt,jpg size:5..6 date:2026-01-01 encrypted:no warning:no method:store'
    found = invoke('find', duplicate, search)
    assert found['command'] == 'find' and found['data']['total'] == 2
    assert [row['id'] for row in found['data']['entries']] == [3, 4]
    page = invoke('find', duplicate, search, '--offset', '1', '--limit', '1')['data']
    assert page['entries'] == found['data']['entries'][1:] and page['next_offset'] is None
    scoped = invoke('find', duplicate, '*.txt', '--in', '旅行')['data']
    assert [row['id'] for row in scoped['entries']] == [2]
    assert invoke('find', duplicate, '*.txt -notes* -empty*')['data']['entries'] == scoped['entries']
    assert invoke('find', duplicate, 'size:bad', code=2)['error_code'] == 'invalid_search'


def check(binary, worker, output, payload=None, install_fixture=False, default_worker=False):
    binary, worker, output = binary.resolve(), worker.resolve(), output.resolve()
    if not output.is_relative_to(ROOT/'build') or output == ROOT/'build':
        raise ValueError('CLI evidence must be under build/')
    output.mkdir(parents=True, exist_ok=True)
    work = output/('cases-'+str(os.getpid())+'-'+str(time.time_ns()))
    work.mkdir(mode=0o700)
    if os.name == 'nt':
        import csv
        sid = next(csv.reader([subprocess.check_output(['whoami','/user','/fo','csv','/nh'],text=True).strip()]))[1]
        subprocess.run(['icacls',str(work),'/inheritance:r','/grant:r','*'+sid+':(OI)(CI)F'],stdout=subprocess.DEVNULL,check=True)
    env = os.environ.copy()
    for key in ['DISPLAY','WAYLAND_DISPLAY','QT_PLUGIN_PATH','QT_QPA_PLATFORM_PLUGIN_PATH',
                'QML_IMPORT_PATH','QML2_IMPORT_PATH','LD_LIBRARY_PATH','DYLD_LIBRARY_PATH']:
        env.pop(key, None)
    for key in ('XDZIP_NATIVE_CODEC','XDZIP_NATIVE_CODEC_WORKER'):
        if default_worker:env.pop(key,None)
        else:env[key]=str(worker)
    results = []

    def command(*arguments, code=0, stdin=None, cwd=work):
        process = subprocess.run([str(binary), *map(str,arguments)], input=stdin,
                                 capture_output=True, cwd=cwd, env=env, timeout=60)
        if process.returncode != code:
            raise AssertionError(f'CLI {arguments[0]}: expected exit {code}, actual {process.returncode}, result '+process.stdout.decode('utf-8', errors='replace')[:1500])
        return process

    def invoke(*arguments, code=0, stdin=None):
        process = command('--json', *arguments, code=code, stdin=stdin)
        value = json.loads(process.stdout)
        assert set(value) == {'schema_version','command','status','error_code','data','summary','warnings'}
        assert value['schema_version'] == 1
        return value

    def record(name):
        results.append(dict(case=name,status='passed'))

    try:
        imports = {}
        for name, path in [('cli',binary),('worker',worker)]:
            if platform_name() == 'macos':
                data = subprocess.check_output(['otool','-L',str(path)],text=True)
            elif os.name == 'nt':
                data = subprocess.check_output(['dumpbin','/dependents',str(path)],text=True,errors='replace')
            else:
                data = subprocess.check_output(['readelf','-d',str(path)],text=True)
            assert 'Qt6' not in data and 'QtCore' not in data and 'Sparkle' not in data
            imports[name] = 'no-qt-or-sparkle-imports'
        identity = json.loads(command('--version-json').stdout)
        if install_fixture:
            payload = work/'installation-fixture'
            fixture_bin = payload/'bin';fixture_bin.mkdir(parents=True)
            fixture_files = [(binary,binary.name),(worker,worker.name),(binary.parent/('xdzip-launcher.exe' if os.name=='nt' else 'xdzip-launcher'),'xdzip-launcher.exe' if os.name=='nt' else 'xdzip-launcher')]
            files = []
            for source, name in fixture_files:
                shutil.copy2(source,fixture_bin/name)
                files.append(dict(path='bin/'+name,sha256=hashlib.sha256((fixture_bin/name).read_bytes()).hexdigest(),executable=True))
            (payload/'cli-payload.json').write_text(json.dumps(dict(schema_version=1,product='xdzip',identity=identity,files=files))+'\n')
        assert command('--version').stdout.startswith(('xdzip '+identity['version']).encode())
        assert b'Examples' in command('--help','--language','en-US').stdout
        assert '示例'.encode() in command('--language','zh-CN','--help').stdout
        command()
        assert invoke('missing-command',code=2)['error_code'] == 'invalid_arguments'
        for language in ['en-US','zh-CN']:
            help_text = command('--language',language,'add','--help').stdout
            assert all(word in help_text for word in [b'--conflict',b'ask',b'skip',b'rename',b'overwrite'])
        record('version_help_bilingual_and_parse_exit')
        if os.name == 'nt':
            archive = work / 'shared-fixture.zip'
            with zipfile.ZipFile(archive, 'w') as package:
                package.writestr('one.txt', b'owned data')
                package.writestr('two.txt', b'other data')
            parent = work / 'shared-parent'
            parent.mkdir()
            subprocess.run(['icacls', str(parent), '/grant:r', '*S-1-1-0:(OI)(CI)(M)'],
                           capture_output=True, check=True)
            shared = parent / 'first-use'
            shared.mkdir()
            (shared / 'shared-fixture').write_bytes(b'occupied')
            extracted = invoke('extract', archive, 'one.txt', '-C', shared)
            assert Path(extracted['data']['output']) == shared, extracted
            assert Path(extracted['summary']['target']) == shared, extracted
            assert (shared / 'one.txt').read_bytes() == b'owned data'
            assert {item.name for item in shared.iterdir()} == {'shared-fixture', 'one.txt'}
            assert (shared / 'shared-fixture').read_bytes() == b'occupied'
            requested = shared / 'requested' / 'child'
            extracted = invoke('extract', archive, '-C', requested)
            assert Path(extracted['data']['output']) == requested, extracted
            assert (requested / 'two.txt').read_bytes() == b'other data'
            record('windows_shared_target_reports_actual_output_and_creates_requested_folders')
        source = work/'输入 files';source.mkdir()
        check_extraction_plan(work, invoke)
        check_creation_exclusions(work, invoke)
        record("creation_globs_nested_members_and_empty_input")
        check_conversion(work, invoke)
        record("conversion_selection_batch_conflicts_and_encrypted_volumes")
        (source/'你好.txt').write_bytes('归档内容\n'.encode())
        (source/'empty').mkdir()
        (source/'.DS_Store').write_bytes(b'ignored metadata')
        (source/'__MACOSX').mkdir();(source/'__MACOSX'/'ignored').write_bytes(b'ignored')
        (work/'--input.txt').write_bytes(b'literal file')
        for suffix in ['zip','tar','tar.gz','tgz','7z']:
            archive = work/('roundtrip.'+suffix)
            created = invoke('create',archive,source)
            assert Path(created['data']['output']) == archive
            listed = invoke('list',archive)
            names = [entry['path'] for entry in listed['data']['entries']]
            assert '输入 files/你好.txt' in names
            assert not any('.DS_Store' in (name or '') or '__MACOSX' in (name or '') for name in names)
            tested = invoke('test',archive)
            if suffix == 'zip':
                assert tested['data']['check_kind'] == 'supported_content'
                assert b'files verified' in command('--language','en-US','test',archive).stdout
            if suffix == 'tar':
                assert tested['data']['check_kind'] == 'structure_and_readability'
            target = work/('extracted-'+suffix)
            invoke('extract',archive,'输入 files/你好.txt','-C',target)
            assert (target/'输入 files/你好.txt').read_bytes() == (source/'你好.txt').read_bytes()
            added = work/('added-'+suffix+'.txt');added.write_bytes(b'new contents')
            updated = invoke('add',archive,added,'--into','输入 files')
            assert Path(updated['data']['output']) == archive
            if suffix == 'zip':
                error = command('--non-interactive','add',archive,added,'--into','输入 files',code=1)
                assert b'name_collision' in error.stderr and b'--into other-folder' in error.stderr
            target2 = work/('added-output-'+suffix)
            invoke('extract',archive,'-C',target2)
            assert (target2/'输入 files'/added.name).read_bytes() == b'new contents'
            if suffix == 'zip':
                with zipfile.ZipFile(archive) as reader:
                    assert reader.read('输入 files/你好.txt') == (source/'你好.txt').read_bytes()
            if suffix in ['tar','tar.gz','tgz']:
                with tarfile.open(archive) as reader:
                    assert reader.extractfile('输入 files/你好.txt').read() == (source/'你好.txt').read_bytes()
        record('zip_tar_targz_7z_roundtrip_add_and_independent_readers')
        for suffix in ['iso', 'udf'] + (['sfx.exe'] if os.name == 'nt' else []):
            archive = work/('new-profile.'+suffix)
            created = invoke('create', archive, source)
            assert created['data']['format'] == (suffix.upper() if suffix in ('iso','udf') else 'ZIP')
            assert '输入 files/你好.txt' in [entry['path'] for entry in invoke('list', archive)['data']['entries']]
            invoke('test', archive)
            target = work/('new-profile-output-'+suffix)
            invoke('extract', archive, '-C', target)
            assert (target/'输入 files/你好.txt').read_bytes() == (source/'你好.txt').read_bytes()
        image = work/'new-profile.iso'
        extra = work/'added.txt'
        extra.write_bytes(b'new content')
        invoke('add',image,extra,'--into','输入 files')
        target = work/'iso-updated'
        invoke('extract',image,'-C',target)
        assert (target/'输入 files/added.txt').read_bytes() == extra.read_bytes()
        assert (target/'输入 files/你好.txt').read_bytes() == (source/'你好.txt').read_bytes()
        for suffix in ['iso','udf']:
            restricted = work/('restricted.'+suffix)
            data = bytearray((work/('new-profile.'+suffix)).read_bytes())
            # Preserve otherwise invisible bytes in the system area.
            data[:4] = b'keep'
            restricted.write_bytes(data)
            invoke('list',restricted)
            invoke('add',restricted,extra,code=1)
            assert restricted.read_bytes() == data
        record('iso_joliet_update_udf_and_owned_windows_sfx_creation_roundtrip')
        single = source/'你好.txt'
        for level in ['store','fast','normal','best']:
            archive = work/('single-'+level+'.gz')
            invoke('create',archive,single,'--level',level)
            assert gzip.decompress(archive.read_bytes()) == single.read_bytes()
            listed = invoke('list',archive)['data']['entries']
            assert len(listed) == 1 and listed[0]['path'] == 'single-'+level
            invoke('test',archive)
            target = work/('gzip-output-'+level)
            invoke('extract',archive,'-C',target)
            assert (target/('single-'+level)).read_bytes() == single.read_bytes()
        invoke('create',work/'refused.gz',source,code=1)
        assert not (work/'refused.gz').exists()
        for suffix in ['xpi','apk','ipa','cbz']:
            alias = work/('package.'+suffix)
            shutil.copyfile(ROOT/'tests/fixtures/zip/normal.zip',alias)
            invoke('list',alias)
            invoke('test',alias)
        record('gzip_single_file_levels_and_zip_aliases')
        phrase = b'abracadabra abracadabra\n' * 6
        for name, kind, output_name in [
            ('phrase.bz2','supported_content','phrase'), ('phrase.lzma','structure_and_readability','phrase'),
            ('phrase.lz','supported_content','phrase'), ('files.tbz2','supported_content','hello.txt'),
            ('files.tar.lzma','structure_and_readability','hello.txt'), ('files.tlz','supported_content','hello.txt'),
            ('phrase.zst','format_declared_checks','phrase'), ('files.tar.zst','format_declared_checks','hello.txt'),
            ('phrase.lz4','format_declared_checks','phrase'), ('files.tar.lz4','format_declared_checks','hello.txt'),
            ('phrase-crc64.xz','format_declared_checks','phrase-crc64'), ('files.txz','format_declared_checks','hello.txt'),
            ('zipx-deflate64.zipx','supported_content','hello.txt'), ('zipx-bzip2.zipx','supported_content','hello.txt'),
            ('zipx-lzma.zipx','supported_content','hello.txt'), ('zipx-xz.zipx','supported_content','hello.txt'),
        ]:
            archive = ROOT/'tests/fixtures/streams'/name
            listed = invoke('list',archive)['data']['entries']
            assert len(listed) == 1 and listed[0]['path'] == output_name
            tested = invoke('test',archive)
            assert tested['data']['check_kind'] == kind
            target = work/('filtered-output-'+name)
            invoke('extract',archive,'-C',target)
            assert (target/output_name).read_bytes() == phrase
        for suffix in ['lzma','lz']:
            refused = work/('read-only.'+suffix)
            assert invoke('create',refused,single,code=2)['error_code'] == 'unsupported_format'
            assert not refused.exists()
        record('bzip2_lzma_lzip_and_tar_filter_reading')
        for suffix in ['xz','tar.xz','txz']:
            for level in ['fast','normal','best']:
                archive=work/('created-'+level+'.'+suffix)
                invoke('create',archive,single if suffix=='xz' else source,'--level',level)
                invoke('test',archive)
                if suffix=='xz':
                    assert lzma.decompress(archive.read_bytes())==single.read_bytes()
                else:
                    with tarfile.open(archive,'r:xz') as independent:
                        assert independent.extractfile(source.name+'/'+single.name).read()==single.read_bytes()
                target=work/('created-output-'+suffix+'-'+level)
                invoke('extract',archive,'-C',target)
                assert (target/('created-'+level if suffix=='xz' else source.name+'/'+single.name)).read_bytes()==single.read_bytes()
            refused=work/('store-refused.'+suffix)
            assert invoke('create',refused,single,'--level','store',code=2)['error_code']=='unsupported_options'
            assert not refused.exists()
        record('xz_txz_lzma2_levels_and_independent_readers')
        for suffix in ['lz4','tar.lz4']:
            for level in ['fast','normal','best']:
                archive=work/('created-'+level+'.'+suffix)
                invoke('create',archive,single if suffix=='lz4' else source,'--level',level)
                invoke('test',archive)
                reference=os.environ.get('XDZIP_LZ4_REFERENCE')
                if reference:
                    decoded=subprocess.run([reference,'-d','-c',str(archive)],capture_output=True,check=True).stdout
                    if suffix=='lz4':
                        assert decoded==single.read_bytes()
                    else:
                        with tarfile.open(fileobj=io.BytesIO(decoded),mode='r:') as independent:
                            assert independent.extractfile(source.name+'/'+single.name).read()==single.read_bytes()
                target=work/('created-output-'+suffix+'-'+level)
                invoke('extract',archive,'-C',target)
                assert (target/('created-'+level if suffix=='lz4' else source.name+'/'+single.name)).read_bytes()==single.read_bytes()
            refused=work/('store-refused.'+suffix)
            assert invoke('create',refused,single,'--level','store',code=2)['error_code']=='unsupported_options'
            assert not refused.exists()
        record('lz4_standard_frame_levels_and_tar_composition')
        zstd_source=work/'zstd-source'
        zstd_source.mkdir()
        zstd_single=zstd_source/'data.bin'
        zstd_single.write_bytes(b'CLI real Zstandard payload for independent decoding\n'*12000)
        for suffix in ['zst','tar.zst','tzst']:
            for level in ['fast','normal','best']:
                archive=work/('created-'+level+'.'+suffix)
                invoke('create',archive,zstd_single if suffix=='zst' else zstd_source,'--level',level)
                invoke('test',archive)
                reference=os.environ.get('XDZIP_ZSTD_REFERENCE_PYTHON')
                if reference:
                    decoded=subprocess.run([reference,'-c',"import compression.zstd as z,sys; assert z.zstd_version_info==(1,5,7); sys.stdout.buffer.write(z.decompress(open(sys.argv[1],'rb').read()))",str(archive)],capture_output=True,check=True).stdout
                    if suffix=='zst':
                        assert decoded==zstd_single.read_bytes()
                    else:
                        with tarfile.open(fileobj=io.BytesIO(decoded),mode='r:') as independent:
                            assert independent.extractfile(zstd_source.name+'/'+zstd_single.name).read()==zstd_single.read_bytes()
                target=work/('created-output-'+suffix+'-'+level)
                invoke('extract',archive,'-C',target)
                assert (target/('created-'+level if suffix=='zst' else zstd_source.name+'/'+zstd_single.name)).read_bytes()==zstd_single.read_bytes()
            refused=work/('store-refused.'+suffix)
            assert invoke('create',refused,zstd_single,'--level','store',code=2)['error_code']=='unsupported_options'
            assert not refused.exists()
        record('zstandard_real_multiblock_levels_and_tar_compositions')
        for suffix in ['lzh','lha']:
            for level in ['fast','normal','best']:
                archive=work/f'created-{level}.{suffix}'
                invoke('create',archive,source,'--level',level)
                listed=invoke('list',archive)['data']
                assert listed['format']=='LZH'
                assert all(row['directory'] or row['method']==5 for row in listed['entries'])
                assert invoke('test',archive)['data']['check_kind']=='format_declared_checks'
                target=work/f'lzh-created-output-{level}-{suffix}'
                invoke('extract',archive,'-C',target)
                assert (target/source.name/'你好.txt').read_bytes()==(source/'你好.txt').read_bytes()
                invoke('add',archive,single)
                assert invoke('test',archive)['data']['check_kind']=='format_declared_checks'
                edited=work/f'lzh-edited-output-{level}-{suffix}'
                invoke('extract',archive,'-C',edited)
                assert (edited/source.name/'你好.txt').read_bytes()==single.read_bytes()
                assert (edited/single.name).read_bytes()==single.read_bytes()
            refused=work/f'lzh-store-refused.{suffix}'
            assert invoke('create',refused,single,'--level','store',code=2)['error_code']=='unsupported_options'
            assert not refused.exists()
        record('lzh_real_lh5_levels_unicode_directories_full_check_and_atomic_creation')
        zero=work/'zero-source.bin'
        zero.write_bytes(bytes(4096))
        for suffix in ['gz','xz','lz4','zst']:
            archive=work/('zeros.'+suffix)
            invoke('create',archive,zero)
            listed=invoke('list',archive)['data']['entries']
            assert len(listed)==1 and listed[0]['path']=='zeros' and listed[0]['size']==4096
            invoke('test',archive)
            target=work/('zeros-output-'+suffix)
            invoke('extract',archive,'-C',target)
            assert (target/'zeros').read_bytes()==bytes(4096)
            empty=work/('empty.tar.'+suffix)
            shutil.copyfile(archive,empty)
            assert invoke('list',empty)['data']['entries']==[]
        unknown=work/'empty.unknown'
        shutil.copyfile(work/'zeros.gz',unknown)
        assert invoke('list',unknown)['data']['entries']==[]
        record('zero_filled_ordinary_streams_keep_named_files')
        deb=ROOT/'tests/fixtures/deb/control-gz-data-zst.deb'
        entries=invoke('list',deb)['data']['entries']
        assert len(entries)==9 and [entry['id'] for entry in entries]==list(range(1,10))
        assert all(entry['packed_size'] is not None if entry['method']==0 else entry['packed_size'] is None for entry in entries)
        assert invoke('test',deb)['data']['check_kind']=='format_declared_checks'
        deb_target=work/'deb-all'
        invoke('extract',deb,'-C',deb_target)
        assert (deb_target/'members/debian-binary').read_bytes()==b'2.0\n'
        assert (deb_target/'control/control').read_bytes().startswith(b'Package: xdzip-owned-fixture\n')
        assert (deb_target/'control/postinst').read_bytes()==b'#!/bin/sh\necho owned-test-only\n'
        assert (deb_target/'data/usr/share/xdzip/hello.txt').read_bytes()==phrase
        assert (deb_target/'data/usr/share/xdzip/资料.txt').read_bytes()==b'owned UTF-8 content\n'
        assert (deb_target/'data/usr/share/xdzip/empty.bin').read_bytes()==b''
        deb_selected=work/'deb-selected'
        invoke('extract',deb,'data/','-C',deb_selected)
        assert (deb_selected/'data/usr/share/xdzip/hello.txt').read_bytes()==phrase
        assert not (deb_selected/'members').exists() and not (deb_selected/'control').exists()
        duplicate_deb=ROOT/'tests/fixtures/deb/duplicates.deb'
        matching=[entry for entry in invoke('list',duplicate_deb)['data']['entries'] if entry['path']=='data/usr/share/xdzip/hello.txt']
        assert len(matching)==2 and matching[0]['id']!=matching[1]['id']
        invoke('extract',duplicate_deb,'--entry-id',matching[1]['id'],'-C',work/'deb-physical')
        assert (work/'deb-physical/data/usr/share/xdzip/hello.txt').read_bytes()==b'second physical record\n'
        before=hashlib.sha256(deb.read_bytes()).hexdigest()
        invoke('add',deb,source,code=1)
        assert hashlib.sha256(deb.read_bytes()).hexdigest()==before
        record('deb_raw_and_nested_views_physical_selection_and_readonly_boundary')
        for name in ['lh0-h0.lzh','lh1-h1.lzh','lh2-h2.lzh','lh3-h3.lzh',
                     'lh4-h0.lzh','lh5-h2.lzh','lh6-h1.lzh','lh7-h3.lzh',
                     'lzs-h2.lzh','lz4-h0.lzh','lz5-h2.lzh','named-utf8.lzh','named-shiftjis.lzh']:
            archive=ROOT/'tests/fixtures/lha'/name
            listed=invoke('list',archive)['data']
            assert listed['format']=='LZH'
            assert invoke('test',archive)['data']['check_kind']=='format_declared_checks'
            entry=listed['entries'][0]
            target=work/('lha-'+name)
            invoke('extract',archive,'--entry-id',entry['id'],'-C',target)
            assert (target/entry['path']).read_bytes()==phrase
        archive=work/'lha-level-zero-readonly.lzh'
        shutil.copyfile(ROOT/'tests/fixtures/lha/lh0-h0.lzh',archive)
        before=hashlib.sha256(archive.read_bytes()).hexdigest()
        invoke('add',archive,source,code=1)
        assert hashlib.sha256(archive.read_bytes()).hexdigest()==before
        record('lha_all_admitted_methods_header_levels_decoded_names_and_legacy_edit_rejection')
        for name,expected in [
            ('pm0-allbytes.pma', bytes(range(256))),
            ('pm2-boundary-1024.pma', (bytes(range(256)) + b'abracadabra abracadabra\n'*128)[:1024]),
            ('pm2-deep28.pma', bytes(range(39,31,-1))*16),
        ]:
            archive=ROOT/'tests/fixtures/pma'/name
            listed=invoke('list',archive)['data']
            assert listed['format']=='PMA' and len(listed['entries'])==1
            assert invoke('test',archive)['data']['check_kind']=='format_declared_checks'
            entry=listed['entries'][0]
            assert entry['path']=='HELLO.BIN' and entry['size']==len(expected)
            target=work/('pma-'+name)
            invoke('extract',archive,'--entry-id',entry['id'],'-C',target)
            assert (target/'HELLO.BIN').read_bytes()==expected
        assert b'format-declared' in command('--language','en-US','test',archive).stdout
        assert '格式声明'.encode() in command('--language','zh-CN','test',archive).stdout
        empty=invoke('list',ROOT/'tests/fixtures/pma/empty.pma')['data']
        assert empty['format']=='PMA' and empty['entries']==[]
        before=hashlib.sha256(archive.read_bytes()).hexdigest()
        invoke('add',archive,source,code=1)
        assert hashlib.sha256(archive.read_bytes()).hexdigest()==before
        record('pma_pm0_pm2_final_controls_deep_codes_empty_and_readonly_boundary')
        known=(ROOT/'tests/fixtures/pma/pm1-known.bin').read_bytes()
        for name,expected in [('pm1-selector-17.pma',known[17*256:18*256]),('pm1-long-overlap.pma',b' '*24704)]:
            archive=ROOT/'tests/fixtures/pma'/name
            listed=invoke('list',archive)['data']
            assert listed['format']=='PMA' and len(listed['entries'])==1
            assert invoke('test',archive)['data']['check_kind']=='format_declared_checks'
            target=work/('pma-'+name)
            invoke('extract',archive,'--entry-id',listed['entries'][0]['id'],'-C',target)
            assert (target/'HELLO.BIN').read_bytes()==expected
        record('pma_pm1_repeated_literal_branches_overlap_full_check_and_selected_extraction')
        for method in range(5):
            archive=ROOT/'tests/fixtures/arj'/f'm{method}-phrase.arj'
            before=hashlib.sha256(archive.read_bytes()).hexdigest()
            listed=invoke('list',archive)['data']
            assert listed['format']=='ARJ' and len(listed['entries'])==1
            entry=listed['entries'][0]
            assert entry['path']=='HELLO.BIN' and entry['size']==3072
            assert invoke('test',archive)['data']['check_kind']=='supported_content'
            target=work/f'arj-method-{method}'
            invoke('extract',archive,'--entry-id',entry['id'],'-C',target)
            assert (target/'HELLO.BIN').read_bytes()==b'abracadabra abracadabra\n'*128
            invoke('add',archive,source,code=1)
            assert hashlib.sha256(archive.read_bytes()).hexdigest()==before
        record('arj_store_methods_one_to_four_full_crc_selected_extraction_and_readonly_boundary')
        for method in range(1,10):
            archive=ROOT/'tests/fixtures/arc'/f'm{method}-phrase.arc'
            before=hashlib.sha256(archive.read_bytes()).hexdigest()
            listed=invoke('list',archive)['data']
            assert listed['format']=='ARC' and len(listed['entries'])==1
            entry=listed['entries'][0]
            assert entry['path']=='HELLO.BIN' and entry['size']==3072
            assert invoke('test',archive)['data']['check_kind']=='supported_content'
            target=work/f'arc-method-{method}'
            invoke('extract',archive,'--entry-id',entry['id'],'-C',target)
            assert (target/'HELLO.BIN').read_bytes()==b'abracadabra abracadabra\n'*128
            invoke('add',archive,source,code=1)
            assert hashlib.sha256(archive.read_bytes()).hexdigest()==before
        record('arc_methods_one_to_nine_full_crc_selected_extraction_and_readonly_boundary')
        for asar_name in ['ordinary.asar','without-integrity.asar','shared.asar','executable.asar','empty.asar']:
            asar=ROOT/'tests/fixtures/asar'/asar_name
            listed=invoke('list',asar)['data']
            assert listed['format']=='ASAR'
            assert invoke('test',asar)['data']['check_kind']=='format_declared_checks'
            if asar_name=='empty.asar':
                assert listed['entries']==[]
                continue
            asar_target=work/('asar-'+asar_name)
            invoke('extract',asar,'-C',asar_target)
            if asar_name=='executable.asar':
                assert (asar_target/'run.txt').read_bytes()==phrase
            else:
                assert (asar_target/'hello.txt').read_bytes()==phrase
                assert (asar_target/'copy.txt').read_bytes()==phrase
                assert (asar_target/'empty-dir').is_dir()
            if asar_name in ['ordinary.asar','without-integrity.asar']:
                assert (asar_target/'assets/资料.txt').read_bytes()=='owned UTF-8 ASAR content\n资料\n'.encode()
                assert (asar_target/'empty.bin').read_bytes()==b''
        asar=ROOT/'tests/fixtures/asar/shared.asar'
        entries=invoke('list',asar)['data']['entries']
        invoke('extract',asar,'--entry-id',entries[1]['id'],'-C',work/'asar-selected')
        assert (work/'asar-selected/copy.txt').read_bytes()==phrase
        assert not (work/'asar-selected/hello.txt').exists()
        before=hashlib.sha256(asar.read_bytes()).hexdigest()
        invoke('add',asar,source,code=1)
        assert hashlib.sha256(asar.read_bytes()).hexdigest()==before
        for name in ['external.asar','link.asar']:
            refused=ROOT/'tests/fixtures/asar'/name
            assert invoke('list',refused)['data']['entries'][0]['warning']
            failed=invoke('extract',refused,'-C',work/('refused-'+name),code=1)
            assert failed['summary'].get('committed_files',0)==0
            target=work/('refused-'+name)
            assert not target.exists() or (target.is_dir() and not list(target.iterdir()))
        record('asar_shared_ranges_declared_hashes_selection_and_readonly_boundary')

        uu_payload=b'Owned UU/XXE payload.\n'*17+bytes(range(256))
        for name in ['ordinary.uue','ordinary.xxe','spaces.uu','tails.uue','tails.xxe','empty.uue','empty.xxe','base64.uue']:
            envelope=ROOT/'tests/fixtures/uu'/name
            listed=invoke('list',envelope)['data']
            assert listed['format']==('XXE' if name.endswith('xxe') else 'UU')
            assert invoke('test',envelope)['data']['check_kind']=='structure_and_readability'
            if name == 'ordinary.uue':
                assert b'Structure/readability' in command('--language','en-US','test',envelope).stdout
                assert '可读性'.encode() in command('--language','zh-CN','test',envelope).stdout
            target=work/('uu-'+name)
            invoke('extract',envelope,'-C',target)
            expected=b'' if name.startswith('empty') else bytes(range(46)) if name.startswith('tails') else uu_payload
            assert (target/('data.bin' if name=='base64.uue' else 'hello.bin')).read_bytes()==expected
            before=hashlib.sha256(envelope.read_bytes()).hexdigest()
            invoke('add',envelope,source,code=1)
            assert hashlib.sha256(envelope.read_bytes()).hexdigest()==before
        multi=ROOT/'tests/fixtures/uu/multi.uue'
        entries=invoke('list',multi)['data']['entries']
        assert len(entries)==3 and entries[0]['path']==entries[1]['path'] and entries[0]['id']!=entries[1]['id']
        invoke('extract',multi,'--entry-id',entries[1]['id'],'-C',work/'uu-selected')
        assert (work/'uu-selected/hello.bin').read_bytes()==bytes(range(46))
        assert len(list((work/'uu-selected').iterdir()))==1
        record('uu_xxe_base64_profiles_physical_selection_and_readonly_boundary')

        for name,expected in [('phrase.Z',phrase),('empty.Z',b''),('nonblock.Z',b'ABABABA'),('clear.Z',b'ABABCDCD'),('zeros.Z',bytes(4096)),('empty-tar.Z',bytes(1024)),('files.taz',phrase),('empty.taz',None)]:
            compressed=work/name
            shutil.copyfile(ROOT/'tests/fixtures/compress'/name,compressed)
            listed=invoke('list',compressed)['data']
            tar=name.endswith('taz')
            assert listed['format']==('TAR.Z' if tar else 'Z')
            assert invoke('test',compressed)['data']['check_kind']=='structure_and_readability'
            if expected is None:
                assert not listed['entries']
                continue
            assert len(listed['entries'])==1 and (listed['entries'][0]['packed_size'] is None)==tar
            target=work/('compress-'+name)
            invoke('extract',compressed,'-C',target)
            assert (target/listed['entries'][0]['path']).read_bytes()==expected
            if tar:
                invoke('add',compressed,source)
                assert invoke('test',compressed)['data']['check_kind']=='structure_and_readability'
                edited=work/('compress-edited-'+name)
                invoke('extract',compressed,'-C',edited)
                assert (edited/listed['entries'][0]['path']).read_bytes()==expected
                assert (edited/source.name/'你好.txt').read_bytes()==single.read_bytes()
            else:
                before=hashlib.sha256(compressed.read_bytes()).hexdigest()
                invoke('add',compressed,source,code=1)
                assert hashlib.sha256(compressed.read_bytes()).hexdigest()==before
        invoke('list',ROOT/'tests/fixtures/compress/bad-header.Z',code=1)
        record('unix_compress_real_lzw_empty_streams_tar_edit_and_single_stream_readonly')

        marker=bytearray(512);marker[254:259]=b'ustar'
        for name,expected in [('q11-text.br',phrase),('files.tar.br',phrase),('metadata.br',phrase),('empty.br',b''),('raw.br',b'Z'),('raw-tar-marker.br',bytes(marker)),('zeros.br',bytes(4096)),('empty.tar.br',None)]:
            compressed=work/name
            shutil.copyfile(ROOT/'tests/fixtures/brotli'/name,compressed)
            listed=invoke('list',compressed)['data'];tar=name.endswith('.tar.br')
            assert listed['format']==('TAR.BR' if tar else 'Brotli')
            assert invoke('test',compressed)['data']['check_kind']=='structure_and_readability'
            if expected is None:
                assert not listed['entries'];continue
            row=listed['entries'][0];assert (row['packed_size'] is None)==tar
            target=work/('brotli-'+name)
            invoke('extract',compressed,'--entry-id',row['id'],'-C',target)
            assert (target/row['path']).read_bytes()==expected
            if tar:
                invoke('add',compressed,source)
                assert invoke('test',compressed)['data']['check_kind']=='structure_and_readability'
                edited=work/('brotli-edited-'+name)
                invoke('extract',compressed,'-C',edited)
                assert (edited/row['path']).read_bytes()==expected
                assert (edited/source.name/'你好.txt').read_bytes()==single.read_bytes()
            else:
                before=hashlib.sha256(compressed.read_bytes()).hexdigest()
                invoke('add',compressed,source,code=1)
                assert hashlib.sha256(compressed.read_bytes()).hexdigest()==before
        invoke('list',ROOT/'tests/fixtures/brotli/bad-header.br',code=1)
        empty_source = work/'empty-stream.bin'
        empty_source.write_bytes(b'')
        boundary_source = work/'boundary.bin'
        boundary_source.write_bytes(bytes(range(256))*256+b'!')
        for suffix in ['br','tar.br','bz2','tar.bz2','zip']:
            options = ['--method','zstd'] if suffix == 'zip' else []
            for sample in (empty_source, boundary_source):
                archive = work/(sample.stem+'-roundtrip.'+suffix)
                invoke('create',archive,sample,*options)
                destination = work/('extract-'+archive.name)
                invoke('extract',archive,'-C',destination)
                filename = archive.stem if suffix in ('br','bz2') else sample.name
                assert (destination/filename).read_bytes() == sample.read_bytes()
            for level, digit in [('fast',1),('normal',6),('best',9)]:
                archive = work/('interop-'+level+'.'+suffix)
                invoke('create',archive,zstd_single,'--level',level,*options)
                invoke('test',archive)
                target = work/('interop-output-'+level+'-'+suffix)
                invoke('extract',archive,'-C',target)
                expected = zstd_single.read_bytes()
                filename = archive.stem if suffix in ('br','bz2') else zstd_single.name
                assert (target/filename).read_bytes() == expected
                if suffix == 'zip':
                    with zipfile.ZipFile(archive) as independent:
                        assert independent.getinfo(filename).compress_type == 93
                        if hasattr(zipfile,'ZIP_ZSTANDARD'):
                            assert independent.read(filename) == expected
                    continue
                if suffix.endswith('bz2'):
                    assert archive.read_bytes()[:4] == b'BZh'+str(digit).encode()
                    decoded = bz2.decompress(archive.read_bytes())
                else:
                    node = os.environ.get('XDZIP_BROTLI_REFERENCE_NODE')
                    if not node:
                        continue
                    decoder = "process.stdout.write(require('node:zlib').brotliDecompressSync(require('node:fs').readFileSync(process.argv[1])))"
                    decoded = subprocess.run([node,'-e',decoder,str(archive)],capture_output=True,check=True).stdout
                if suffix.startswith('tar.'):
                    with tarfile.open(fileobj=io.BytesIO(decoded),mode='r:') as independent:
                        assert independent.extractfile(filename).read() == expected
                else:
                    assert decoded == expected
        for suffix,method in [('zip','bzip2'),('br','zstd'),('tar.bz2','brotli')]:
            refused = work/('invalid-method.'+suffix)
            assert invoke('create',refused,single,'--method',method,code=2)['error_code'] == 'unsupported_options'
            assert not refused.exists()
        record('zip_zstd_bzip2_brotli_and_tar_creation_levels')

        for version in range(4):
            for profile in ['phrase','empty','tail17','unicode']:
                encrypted=ROOT/'tests/fixtures/aescrypt'/f'v{version}-{profile}.aes'
                secret=('owned-資料-🔑' if profile=='unicode' else 'owned-aes-fixture').encode()+b'\n'
                assert invoke('list',encrypted,code=3)['error_code']=='interaction_required'
                wrong=invoke('list',encrypted,'--password-stdin',stdin=b'incorrect\n',code=1)
                assert wrong['error_code'] in ['wrong_password','password_or_integrity']
                listed=invoke('list',encrypted,'--password-stdin',stdin=secret)['data']
                assert listed['format']=='AES Crypt' and len(listed['entries'])==1
                row=listed['entries'][0]
                expected=b'' if profile=='empty' else bytes(range(17)) if profile=='tail17' else phrase
                assert row['size']==len(expected) and row['packed_size']==encrypted.stat().st_size
                assert invoke('test',encrypted,'--password-stdin',stdin=secret)['data']['check_kind']=='format_declared_checks'
                target=work/f'aes-{version}-{profile}'
                result=command('extract',encrypted,'--entry-id',row['id'],'-C',target,'--password-stdin','--json',stdin=secret)
                assert secret.strip() not in result.stdout+result.stderr
                assert (target/encrypted.stem).read_bytes()==expected
                before=hashlib.sha256(encrypted.read_bytes()).hexdigest()
                invoke('add',encrypted,source,code=3)
                assert hashlib.sha256(encrypted.read_bytes()).hexdigest()==before
        damaged=work/'damaged.aes';data=bytearray((ROOT/'tests/fixtures/aescrypt/v3-phrase.aes').read_bytes());data[-1]^=1;damaged.write_bytes(data)
        assert invoke('extract',damaged,'-C',work/'aes-unpublished','--password-stdin',stdin=b'owned-aes-fixture\n',code=1)['status']=='failed'
        assert not (work/'aes-unpublished').exists()
        record('aescrypt_all_versions_opening_credentials_authenticated_selection_and_readonly_boundary')



        check_desktop_worker(binary,worker,work,env,source/'你好.txt')
        record('desktop_shared_and_standalone_default_worker_lookup')
        invoke('create',work/'literal.zip','--','--input.txt')
        assert invoke('list',work/'literal.zip')['data']['entries'][0]['path'] == '--input.txt'
        duplicate = ROOT/'tests/fixtures/zip/normal.zip'
        check_reports(work, invoke, command, binary, env)
        record('desktop-reports-sync-authorization-jsonl')
        check_pipelines(work, invoke, command)
        record("cli_entry_edits_filtered_selection_binary_pipes_and_json_lines")
        check_volume_edits(work, invoke)
        record('numbered-volume-edit-preserve-source-and-protection')
        check_volumes(work, invoke)
        record("verified_zip_and_7z_volume_groups")
        check_recovery(work, invoke)
        check_recovery_formats(work, invoke)
        record("zip_recovery_local_headers_and_isolated_verified_export")
        check_hash(work, invoke)
        record('checksums-and-manifests')
        check_diff(work, invoke)
        record('comparison_metadata_exact_duplicate_identifiers_text_and_selected_output')
        check_analysis(work, invoke, duplicate)
        record('metadata_analysis_physical_ids_shared_streams_and_candidates')
        check_zip_test_scope(work, invoke, duplicate)
        record('whole_zip_physical_scope_and_partial_check_counts')
        complete = invoke('list', duplicate)['data']['entries']
        page = invoke('list', duplicate, '--offset', '1', '--limit', '1')['data']
        assert page['entries'] == complete[1:2] and page['offset'] == 1
        assert page['total'] == len(complete) and page['next_offset'] == 2
        assert invoke('list', duplicate, '--offset', str(len(complete)))['data']['entries'] == []
        assert invoke('list', duplicate, '--limit', '0', code=2)['error_code'] == 'invalid_arguments'
        record('bounded_physical_listing_pages_and_argument_limits')
        check_search(invoke, duplicate)
        record('metadata_search_identity_scope_and_paging')
        assert invoke('extract',duplicate,'notes.txt','-C',work/'ambiguous',code=1)['error_code'] == 'ambiguous_member'
        assert not (work/'ambiguous').exists()
        invoke('extract',duplicate,'--entry-id','3','-C',work/'physical')
        assert (work/'physical'/'notes.txt').read_bytes() == b'first'
        assert invoke('extract',duplicate,'missing','-C',work/'missing',code=1)['error_code'] == 'member_not_found'
        assert not (work/'missing').exists()
        record('literal_paths_physical_ids_and_zero_write_selection_failure')
        archive = work/'literal.zip';target = work/'conflict';target.mkdir()
        (target/'--input.txt').write_bytes(b'keep')
        conflict = invoke('extract',archive,'-C',target,'--conflict','ask',code=3)
        assert conflict['error_code'] == 'interaction_required'
        assert (target/'--input.txt').read_bytes() == b'keep'
        skipped = invoke('extract',archive,'-C',target,'--conflict','skip')
        assert skipped['summary']['skipped_files'] == 1
        renamed = invoke('extract',archive,'-C',target)
        assert renamed['summary']['renamed'] == [{'original':'--input.txt','output':'--input (1).txt'}]
        assert (target/'--input (1).txt').read_bytes() == b'literal file'
        invoke('extract',archive,'-C',target,'--conflict','rename')
        assert (target/'--input.txt').read_bytes() == b'keep'
        invoke('extract',archive,'-C',target,'--conflict','overwrite')
        assert (target/'--input.txt').read_bytes() == b'literal file'
        before = hashlib.sha256(archive.read_bytes()).hexdigest()
        invoke('add',archive,source,'--into','missing-directory',code=1)
        assert hashlib.sha256(archive.read_bytes()).hexdigest() == before
        invoke('create',archive,archive,'--conflict','overwrite',code=1)
        assert hashlib.sha256(archive.read_bytes()).hexdigest() == before
        record('conflict_prompts_skip_rename_overwrite_and_source_protection')
        secret = b'owned-cli-fixture-password\n'
        for suffix, extra in [('zip',[]),('7z',['--encrypt-names','--solid'])]:
            archive = work/('encrypted.'+suffix)
            created = command('create',archive,source,'--encrypt','--password-stdin',*extra,'--json',stdin=secret)
            assert secret.strip() not in created.stdout+created.stderr
            invoke('test',archive,'--password-stdin',stdin=secret)
            invoke('extract',archive,'-C',work/('secret-output-'+suffix),'--password-stdin',stdin=secret)
            before = hashlib.sha256(archive.read_bytes()).hexdigest()
            addition = work/'protected-addition.txt'
            addition.write_bytes(b'added with original protection')
            invoke('add',archive,addition,code=3)
            invoke('add',archive,addition,'--password-stdin',stdin=b'wrong\n',code=1)
            assert hashlib.sha256(archive.read_bytes()).hexdigest() == before
            edited = command('add',archive,addition,'--password-stdin','--json',stdin=secret)
            assert secret.strip() not in edited.stdout+edited.stderr
            if suffix == '7z':
                invoke('list',archive,code=3)
            target = work/('secret-edited-'+suffix)
            invoke('extract',archive,'-C',target,'--password-stdin',stdin=secret)
            assert (target/addition.name).read_bytes() == addition.read_bytes()
            assert (target/source.name/'你好.txt').read_bytes() == (source/'你好.txt').read_bytes()
        wrong = invoke('test',work/'encrypted.zip','--password-stdin',stdin=b'wrong\n',code=1)
        assert wrong['status'] == 'failed'
        with (work/'unreadable-stdin').open('wb') as unreadable:
            refused = subprocess.run([str(binary),'test',str(work/'encrypted.zip'),'--password-stdin','--json'],stdin=unreadable,capture_output=True,env=env,timeout=10)
            assert refused.returncode == 3 and json.loads(refused.stdout)['error_code'] == 'interaction_required'
        record('password_stdin_aes_header_encryption_and_protected_edits')
        if os.name != 'nt':
            import errno
            import pty
            import select
            master, slave = pty.openpty()
            transcript = bytearray()
            child = subprocess.Popen([str(binary),'--language','en-US','create',str(work/'terminal.zip'),str(source),'--encrypt'],stdin=slave,stdout=slave,stderr=slave,env=env,cwd=work)
            os.close(slave)
            try:
                deadline = time.monotonic()+30
                sent = 0
                while time.monotonic() < deadline:
                    if select.select([master],[],[],0.1)[0]:
                        try:
                            block = os.read(master,4096)
                        except OSError as error:
                            if error.errno == errno.EIO:
                                break
                            raise
                        if not block:
                            break
                        transcript.extend(block)
                    prompt = b'Password: ' if sent == 0 else b'Confirm password: '
                    if sent < 2 and prompt in transcript:
                        os.write(master,secret)
                        sent += 1
                    if child.poll() is not None:
                        break
                assert child.wait(timeout=5) == 0 and sent == 2
                assert secret.strip() not in transcript
            finally:
                if child.poll() is None:
                    child.kill();child.wait()
                os.close(master)
            invoke('test',work/'terminal.zip','--password-stdin',stdin=secret)
            record('native_terminal_hidden_password_and_confirmation')
        else:
            shell_env = dict(env,XDZIP_CLI_TEST_BIN=str(binary))
            for shell in [['cmd','/d','/c',subprocess.list2cmdline([str(binary),'--json','missing-command'])],['powershell','-NoProfile','-NonInteractive','-Command','& $env:XDZIP_CLI_TEST_BIN --json missing-command; exit $LASTEXITCODE']]:
                called = subprocess.run(shell,capture_output=True,env=shell_env,timeout=30)
                assert called.returncode == 2, called.stderr.decode(errors='replace')
                assert json.loads(called.stdout)['error_code'] == 'invalid_arguments'
            record('cmd_and_powershell_wait_and_propagate_exit')
        invoke('create',work/'split.zip',source,'--volume-size','128')
        assert (work/'split.zip.001').is_file()
        for ext in ['ZIP','7z']:
            group = work / ('分卷.'+ext)
            tails = [work / ('分卷.'+ext+'.003'), work / ('分卷 (2).'+ext+'.004')]
            for tail in tails:
                tail.write_bytes(b'original tail')
            skipped = invoke('create',group,source,'--volume-size','128','--conflict','skip')
            assert skipped['status'] == 'succeeded' and skipped['summary']['skipped_files'] == 1
            assert skipped['data']['output'] == '' and skipped['summary']['output_parts'] == 0
            renamed = invoke('create',group,source,'--volume-size','128','--conflict','rename')
            first = work / ('分卷 (3).'+ext+'.001')
            assert Path(renamed['data']['output']) == first
            parts = sorted(work.glob('分卷 (3).'+ext+'.*'))
            assert len(parts) == renamed['summary']['output_parts'] > 1
            for part in parts:
                invoke('test',part)
            assert all(tail.read_bytes() == b'original tail' for tail in tails)
        existing = work/'roundtrip.zip'
        original = existing.read_bytes()
        skipped = invoke('create',existing,source,'--conflict','skip')
        assert skipped['summary']['skipped_files'] == 1 and skipped['data']['output'] == ''
        renamed = invoke('create',existing,source,'--conflict','rename')
        assert Path(renamed['data']['output']) == work/'roundtrip (2).zip'
        invoke('test',renamed['data']['output'])
        assert existing.read_bytes() == original
        invoke('test',work/'split.zip.001')
        invoke('extract',work/'split.zip.001','-C',work/'split-output')
        corrupt = work/'unsafe.zip'
        with zipfile.ZipFile(corrupt,'w') as writer:
            writer.writestr('../escape',b'never publish')
        assert b'[warning]' in command('list',corrupt).stdout
        invoke('extract',corrupt,'-C',work/'unsafe-output',code=1)
        assert not (work/'escape').exists()
        for suffix in ['rar','cab']:
            invoke('create',work/('unsupported.'+suffix),source,code=2)
        record('split_archive_and_unsafe_or_unsupported_inputs')
        readonly = [('CAB',ROOT/'tests/fixtures/cab-iso/named.cab'),('RAR',ROOT/'tests/fixtures/native-archives/rar7-store-small.rar')]
        for kind,name in [('ISO','iso9660.iso.gz'),('UDF','udf.iso.gz')]:
            image = work/(kind.lower()+'.iso')
            with gzip.open(ROOT/'tests/fixtures/cab-iso'/name,'rb') as stream:
                image.write_bytes(stream.read())
            readonly.append((kind,image))
        for kind,archive in readonly:
            copied = work/('readonly-'+archive.name)
            copied.write_bytes(archive.read_bytes())
            before = hashlib.sha256(copied.read_bytes()).hexdigest()
            listing = invoke('list',copied)
            assert listing['data']['format'] == kind
            safe_ids = [str(entry['id']) for entry in listing['data']['entries'] if entry['path'] is not None and not entry['warning'] and not entry['directory'] and not entry['link'] and entry['payload_supported']]
            assert safe_ids
            selected = [part for entry_id in safe_ids for part in ['--entry-id',entry_id]]
            invoke('extract',copied,*selected,'-C',work/('readonly-output-'+kind))
            verified = invoke('test',copied,code=1 if kind == 'UDF' else 0)
            if kind == 'UDF':
                assert verified['error_code'] == 'unsupported_feature'
                summary = verified['summary']
                assert 0 < summary['verified_records'] < summary['physical_records']
                progress = f"Verified {summary['verified_records']} / {summary['physical_records']} records"
                diagnostic = command('--language','en-US','test',copied,code=1).stderr
                assert progress.encode() in diagnostic and b'files committed' not in diagnostic
            if kind == 'RAR':
                assert (work/('readonly-output-'+kind)/'sample.txt').read_bytes() == b'RAR newest algorithm verification sample'
            else:
                expected_name = 'HELLO.TXT' if kind == 'ISO' else 'hello.txt'
                assert (work/('readonly-output-'+kind)/expected_name).read_bytes() == b'xdzip read-only archive fixture\n'
            invoke('add',copied,source,code=1)
            assert hashlib.sha256(copied.read_bytes()).hexdigest() == before
        record('cab_rar_iso_udf_readonly_commands_and_unchanged_rejection')

        assert invoke('update','--status',code=3)['error_code'] == 'manual_install'
        portable_bin = work/'versions/portable/bin';portable_bin.mkdir(parents=True)
        portable = portable_bin/binary.name;shutil.copy2(binary,portable)
        portable_status = subprocess.run([str(portable),'update','--status','--json'],capture_output=True,env=env,timeout=10)
        assert portable_status.returncode == 3 and json.loads(portable_status.stdout)['error_code'] == 'manual_install'
        assert invoke('update','--check','--proxy','http://user:secret@localhost',code=2)['error_code'] == 'invalid_proxy'
        record('portable_update_and_proxy_credential_rejection')
        if os.name != 'nt':
            slow = work/'cancellation.bin';slow.write_bytes(os.urandom(8*1024*1024))
            child = subprocess.Popen([str(binary),'create',str(work/'cancel.7z'),str(slow),'--json'],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            time.sleep(0.1)
            child.send_signal(signal.SIGINT)
            stdout,stderr = child.communicate(timeout=30)
            assert child.returncode == 130, (child.returncode,stdout[:1000])
            assert json.loads(stdout)['status'] == 'cancelled'
            assert not (work/'cancel.7z').exists()
            slow.unlink()
            record('native_sigint_waits_for_cleanup')
        if payload is not None:
            payload = payload.resolve()
            if os.name == 'nt':
                system = Path(os.environ['SystemRoot'])
                env['PATH'] = os.pathsep.join(map(str,[payload/'bin',system/'System32',system]))
            entry_binary = payload/'bin'/binary.name
            bin_dir, install_dir = work/'commands', work/'managed'
            result = subprocess.run([str(entry_binary),'setup','--bin-dir',str(bin_dir),'--install-dir',str(install_dir),'--json'],capture_output=True,env=env,timeout=60)
            assert result.returncode == 0, result.stdout[:1000]
            launcher = bin_dir/binary.name
            actual = json.loads(subprocess.check_output([str(launcher),'--version-json'],env=env))
            assert actual['version'] == identity['version']
            collision = subprocess.run([str(entry_binary),'setup','--bin-dir',str(bin_dir),'--install-dir',str(install_dir),'--json'],capture_output=True,env=env,timeout=30)
            assert collision.returncode == 3
            original = launcher.read_bytes()
            launcher.write_bytes(original+b'changed-registration-fixture')
            protected = subprocess.run([str(entry_binary),'setup','--remove','--bin-dir',str(bin_dir),'--json'],capture_output=True,env=env,timeout=30)
            assert protected.returncode == 3 and launcher.exists()
            launcher.write_bytes(original)
            registration = bin_dir/'xdzip-command.json'
            pending_record = registration.read_bytes()
            launcher.unlink()
            restored = subprocess.run([str(entry_binary),'setup','--bin-dir',str(bin_dir),'--install-dir',str(install_dir),'--json'],capture_output=True,env=env,timeout=60)
            assert restored.returncode == 0, restored.stdout[:1500]
            assert launcher.read_bytes() == original and registration.read_bytes() == pending_record
            orphan_dir = work/'orphan-registration'
            orphan_dir.mkdir()
            orphan = orphan_dir/registration.name
            orphan.write_bytes(pending_record)
            removed_orphan = subprocess.run([str(entry_binary),'setup','--remove','--bin-dir',str(orphan_dir),'--json'],capture_output=True,env=env,timeout=30)
            assert removed_orphan.returncode == 0 and not orphan.exists(), removed_orphan.stdout[:1500]
            record('managed_setup_resumes_and_removes_partial_registration')
            remove = subprocess.run([str(launcher),'setup','--remove','--bin-dir',str(bin_dir),'--json'],capture_output=True,env=env,timeout=30)
            assert remove.returncode == 0 and not launcher.exists(), remove.stdout[:1500]
            assert (install_dir/'current.json').is_file()
            if os.name == 'nt':
                pointer = json.loads((install_dir/'current.json').read_text())
                installed = install_dir/'versions'/pointer['runtime']/'bin'/binary.name
                restored = subprocess.run([str(installed),'setup','--bin-dir',str(bin_dir),'--json'],capture_output=True,env=env,timeout=30)
                assert restored.returncode == 0, restored.stdout[:1500]
                assert not list((bin_dir/'.xdzip-retired').glob('*.exe'))
                removed = subprocess.run([str(installed),'setup','--remove','--bin-dir',str(bin_dir),'--json'],capture_output=True,env=env,timeout=30)
                assert removed.returncode == 0 and not launcher.exists(), removed.stdout[:1500]
            record('managed_install_launcher_collision_and_owned_removal')
        report = dict(schema_version=1,status='passed',identity=identity,platform=platform_name(),headless=True,imports=imports,executable_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),worker_sha256=hashlib.sha256(worker.read_bytes()).hexdigest(),results=results)
    except Exception as error:
        report = dict(schema_version=1,status='failed',platform=platform_name(),results=results,error=type(error).__name__)
        (output/'report.json').write_text(json.dumps(report,indent=2)+'\n')
        raise
    (output/'report.json').write_text(json.dumps(report,indent=2)+'\n')
    print('CLI verification passed: '+str(len(results))+' scenarios')


def platform_name():
    import sys
    return {'darwin':'macos','win32':'windows'}.get(sys.platform,'linux')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--worker',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--payload',type=Path)
    parser.add_argument('--default-worker',action='store_true',help='Clear worker overrides and exercise the deployed lookup')
    parser.add_argument('--install-fixture',action='store_true',help='Test setup using owned copies of these native binaries, without creating a release archive')
    args = parser.parse_args()
    check(args.binary,args.worker,args.output,args.payload,args.install_fixture,args.default_worker)


if __name__ == '__main__':
    main()
