"""Guest-free regression tests. No vendor tools, image samples or disks required."""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest import mock


spec = importlib.util.spec_from_file_location("ghost", Path(__file__).with_name("import-ghost.py"))
ghost = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ghost)


class ImportTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        self.image = self.directory / "test.gho"
        self.image.write_bytes(b"fixture")
        self.output = self.directory / "result.vhd"
        self.argv = ["import-ghost.py", str(self.image), str(self.output),
                     "--boot", str(self.image), "--ghost", str(self.image),
                     "--protected", "--size-mib", "16"]
        self.enter_context(mock.patch.object(sys, "argv", self.argv))
        self.enter_context(mock.patch.object(os, "memfd_create", create=True))
        self.enter_context(mock.patch.object(ghost.getpass, "getpass", return_value="Example"))

    def enter_context(self, patch):
        patch.start()
        self.addCleanup(patch.stop)

    def test_fixed_disk_footer(self):
        for size in (16 << 20, 4096 << 20, 1 << 40):
            b = ghost.footer(size)
            self.assertEqual(len(b), 512)
            self.assertEqual(b[:8], b"conectix")
            self.assertEqual(struct.unpack_from(">QQ", b, 40), (size, size))
            self.assertEqual(struct.unpack_from(">I", b, 60)[0], 2)
            checksum = struct.unpack_from(">I", b, 64)[0]
            b[64:68] = bytes(4)
            self.assertEqual(checksum, 0xffffffff ^ sum(b))

    def test_password_stays_in_guest_input(self):
        with tempfile.TemporaryFile() as floppy, mock.patch.object(ghost, "tool") as put:
            ghost.boot_disk(floppy.fileno(), self.image, 1, "Example")
            for call in put.call_args_list:
                self.assertNotIn("Example", str(call.args))
            command = put.call_args.kwargs["data"]
            self.assertIn(b" -pwd=Example", command)
            self.assertIn(b"dst=2:1", command)

    def test_large_input_is_read_by_vendor_from_separate_ntfs_drive(self):
        with tempfile.TemporaryFile() as floppy, mock.patch.object(ghost, "tool") as put:
            ghost.boot_disk(floppy.fileno(), self.image, None, "Example", large=True)
            command = put.call_args.kwargs["data"]
            self.assertIn(br"src=3:1\IMAGE.GHO,dst=2", command)
            self.assertTrue(all(len(line) <= 126 for line in command.splitlines()))

    def test_partition_bounds_are_checked_before_guest_start(self):
        self.argv.extend(["--partition", "129"])
        with mock.patch.object(ghost, "restore") as restore, contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                ghost.main()
            restore.assert_not_called()

    def test_failure_discards_partial_output(self):
        def fail(args, stage, disk, password):
            disk.write_bytes(b"partial")
            raise ValueError("failure")

        with mock.patch.object(ghost, "restore", fail), self.assertRaises(ValueError):
            ghost.main()
        self.assertEqual(list(self.directory.iterdir()), [self.image])

    def test_never_replaces_concurrent_output(self):
        def race(args, stage, disk, password):
            disk.write_bytes(b"new")
            self.output.write_bytes(b"old")

        with mock.patch.object(ghost, "restore", race), self.assertRaises(FileExistsError):
            ghost.main()
        self.assertEqual(self.output.read_bytes(), b"old")

    def test_rejects_guest_command_characters_before_launch(self):
        ghost.getpass.getpass.return_value = "bad&dir"
        with mock.patch.object(ghost, "restore") as restore, contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                ghost.main()
            restore.assert_not_called()


if __name__ == "__main__":
    unittest.main()
