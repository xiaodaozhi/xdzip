# Runtime tests through the real worker

English | [简体中文](../zh-CN/qa/runtime-worker-tests.md)

The [runtime integration inventory](../../specs/engineering/runtime-worker-tests.json) declares every environment-dependent runtime library test and its prerequisites. Ordinary `cargo test` leaves these tests opt-in because they need a separately built isolated worker, fixed external data or substantial temporary storage. An ignore marker is not verification evidence.

Use an existing project-built `xdzip-native-codec` worker. The following entry point prepares authorized inputs, builds only the runtime test binary and executes the inventory serially. It does not build Qt, invoke author tools, install the product or grant release permission.

```powershell
python scripts/check-runtime-worker-tests.py --worker build/desktop/tools/native-codec/xdzip-native-codec.exe --output build/runtime-worker-tests
```

Omit `.exe` for Linux/macOS. The default selects the complete inventory. `--profile worker` selects 32 worker cases, including stable disk partition and directory IDs, independent extraction from a WIM with a damaged sibling image, copying files and folders into 7z and LZH archives and replacing text in those formats. `--profile large` selects eight full-size cases covering switching between two 125,000-file WIM images, version-26 RAR above 2 GiB, 7z creation and streaming rebuild with both a retained and a new 513 MiB file, including cancellation during processing, a genuine 4.25 GiB RAR7 stream, the million-record index, paging a 100,001-entry TAR, cancelling and retrying a 100,003-entry ZIP across batches and ZIP64 extraction at 8 GiB plus one byte. Reserve temporary space for the 7z output, the index and the ZIP64 output. The large RAR checks do not write their decoded multi-GiB plaintext to disk.

For the optional protected two-partition Ghost check, set `XDZIP_TEST_GHO` to the primary FAT/NTFS image and `XDZIP_TEST_GHO_PASSWORD_FILE` to a private file containing its authorized test password. Run the `native_backend_tests::disk_interactive_preserves_partition_and_directory_ids` case. Keep credentials and fixture files out of the repository.

For the optional single-volume check, set `XDZIP_TEST_LARGE_GHO` to a standalone Ghost image and run `native_backend_tests::disk_interactive_preserves_partition_and_directory_ids`. The check counts verified file bytes, excluding container metadata and padding. It requires more than 4 GiB and no skipped files. For a protected image, set `XDZIP_TEST_LARGE_GHO_PASSWORD_FILE` to a private file containing the authorized test password.

To run only the ZIP64 case, append `--offline --case extraction::tests::large_zip_actual_bytes_cancel_disk_failure_and_verified_publication` to the command above. The runner generates the archive locally. The test checks refusal under the default limit, cancellation and a simulated full disk, then writes and verifies all 8,589,934,593 bytes in the private temporary directory. Ensure the output volume has room for the full file and the generated archive before running the test.

On macOS Actions runners the desktop test entry passes `--parallel-rar` to run the two read-only RAR checks concurrently. Each uses its own process group, private temporary directory, deadline and log. Other cases and the default local command remain serial. This option cannot be combined with `--include-regular`.

`--include-regular` runs the entire runtime library with the integration tests enabled. The compiled test inventory and every actual outcome must agree, with zero ignored results. A successful process running zero tests, an incomplete selection or an ignored result fails verification. `--case <full-test-name>` can be repeated to retry specific cases without rerunning successful unrelated tests; it cannot be combined with a profile or `--include-regular`.

The runner reuses [fixed RAR input preparation](../../docs/engineering/native-codecs.md), the pinned RAR7 data/notice checker and the project-owned ZIP64 generator. Public inputs keep their size, hash, response and provenance restrictions; no third-party decoder source or author executable is downloaded. `--rar-cache` accepts an existing prepared public-data directory or its original cache layout, and `--rar7-cache` accepts the prepared RAR7 `inputs` directory. `--offline` requires these verified inputs to be available and fails rather than silently skipping missing data. Mathematical unknown-size headers test rejection, not RAR algorithm compatibility.

The RAR entry-comment case also prepares small, commit-pinned RAR 1.4, 2.x and 3/4 archives, including password-protected samples. Their URLs, sizes and SHA-256 values are recorded with the test inputs; `--rar-cache` can supply these files for offline use.

Each attempt has its own directory below the specified `build/` output. TEMP/TMP/TMPDIR point to a private directory for that attempt, including on Windows. Reports retain the worker and test-binary hashes, source identities, exact case outcomes and logs. Timeouts stop the owned test process tree. Failed and unexecuted cases remain distinct from passes. The parent process's environment is not changed. Clean temporary attempts with [the repository cleanup script](../engineering/repository-hygiene.md#研发周期工件收尾) after preserving necessary receipts.

The desktop test entry and Release contract job call this same complete inventory after ordinary Rust checks. These automated results cover their actual worker/task paths, independently of GUI operation, other platforms or formal release acceptance.
