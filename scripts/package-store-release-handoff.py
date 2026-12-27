"""Package a Store MSIX from the verified Windows Release runtime handoff."""
import json
import os
from pathlib import Path

import desktop
import release_handoff


def main():
    if os.environ.get('RUNNER_OS') != 'Windows' or os.environ.get('RUNNER_ARCH') != 'X64':
        raise ValueError('Store packaging requires the Windows x64 Release runner')
    names = ('XDZIP_STORE_MSIX_NAME', 'XDZIP_STORE_MSIX_PUBLISHER',
             'XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME')
    values = [os.environ.get(name, '').strip() for name in names]
    if not all(values):
        raise ValueError('Missing Store package identity variables')
    release_handoff.unpack('windows')
    args = desktop.parser().parse_args(['verify', '--kind', 'msix', '--output-dir', 'build/review',
                                        '--msix-channel', 'store', '--msix-name', values[0],
                                        '--msix-publisher', values[1],
                                        '--msix-publisher-display-name', values[2]])
    workflow = desktop.Workflow(args, system='windows')
    # The handoff and runtime receipt verify the same clean source and every payload hash.
    packaged = workflow.msix_package()
    workflow.save('package-msix', packaged)
    result = workflow.verify()
    workflow.save('store-msix-verify', result)
    report = json.loads((workflow.output / 'windows-msix.json').read_text(encoding='utf-8'))
    if report['channel'] != 'store' or report['signed'] is not False:
        raise ValueError('Unexpected Store channel or signing status')
    print('Verified Store MSIX ' + report['version'] + ' SHA-256 ' + report['sha256'])


if __name__ == '__main__':
    main()
