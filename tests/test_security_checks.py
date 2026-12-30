"""Failure-path checks for the release security gate; no application launches."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import security_check as gate


class SecurityGateTests(unittest.TestCase):
    def setUp(self):
        scratch = gate.ROOT / '.codex/tmp/security-gate-tests'
        scratch.mkdir(parents=True, exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(dir=scratch)
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.root_patch = patch.object(gate, 'ROOT', self.root)
        self.root_patch.start()
        self.addCleanup(self.root_patch.stop)
        self.codecs = self.root / 'assets/codecs/heif'
        self.codecs.mkdir(parents=True)
        (self.codecs / 'sample.dll').write_bytes(b'expected codec bytes')
        digest = hashlib.sha256(b'expected codec bytes').hexdigest()
        (self.codecs / 'SHA256SUMS').write_text(f'{digest}  sample.dll\n')

    def test_native_integrity_accepts_exact_payload(self):
        self.assertEqual(gate.check_native(), ['sample.dll'])

    def test_changed_native_binary_is_rejected(self):
        (self.codecs / 'sample.dll').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'checksum mismatch'):
            gate.check_native()

    def test_unlisted_native_binary_is_rejected(self):
        (self.codecs / 'extra.dll').write_bytes(b'unlisted')
        with self.assertRaisesRegex(ValueError, 'exactly the DLL payload'):
            gate.check_native()

    def test_bad_cached_scanner_is_rejected_without_network_or_execution(self):
        cache = self.root / '.tools/security/downloads'
        cache.mkdir(parents=True)
        (cache / gate.TOOLS['audit'][0].rsplit('/', 1)[-1]).write_bytes(b'tampered zip')
        with patch.object(gate.urllib.request, 'urlopen') as network:
            with self.assertRaisesRegex(ValueError, 'archive hash mismatch'):
                gate.scanner('audit', self.root)
            network.assert_not_called()

    @staticmethod
    def report(*found):
        entries = [{'advisory': {'id': i}, 'package': {'name': name}} for i, name in found]
        return {'database': {'advisory-count': 1}, 'vulnerabilities': {'count': len(entries), 'list': entries}}

    def test_only_reviewed_vulnerabilities_outside_the_windows_build_pass(self):
        known = ('RUSTSEC-2026-0724', 'zbus')
        accepted = patch.object(gate, 'NOT_ON_WINDOWS', dict([known]))
        with accepted, patch.object(gate, 'windows_packages', return_value={'glint', 'slint'}):
            self.assertEqual(gate.check_advisories(self.report(), 0), [])
            self.assertEqual(gate.check_advisories(self.report(known), 1), [known])
            for report, exit_code in ((self.report(), 1), (self.report(known), 0)):
                with self.assertRaisesRegex(ValueError, 'advisory check failed'):
                    gate.check_advisories(report, exit_code)
            for other in (('RUSTSEC-2099-0001', 'zbus'), ('RUSTSEC-2026-0724', 'image')):
                with self.assertRaisesRegex(ValueError, 'advisory check failed'):
                    gate.check_advisories(self.report(known, other), 1)
        with accepted, patch.object(gate, 'windows_packages', return_value={'glint', 'slint', 'zbus'}):
            with self.assertRaisesRegex(ValueError, 'part of the Windows build'):
                gate.check_advisories(self.report(known), 1)

    def test_a_warning_without_an_advisory_is_described(self):
        package = {'name': 'serde', 'version': '1.0.229'}
        self.assertEqual(gate.describe('yanked', {'package': package, 'advisory': None}),
                         'REVIEW yanked: serde 1.0.229')
        self.assertEqual(gate.describe('unmaintained', {'package': package, 'advisory': {'id': 'RUSTSEC-1'}}),
                         'REVIEW unmaintained: RUSTSEC-1 serde 1.0.229')

    def test_every_package_of_both_windows_targets_is_listed(self):
        tree = 'glint v1.4.0 (C:\\glint)\nslint v1.18.1\nzbus v5.19.0 (*)\n\nzbus_macros v5.19.0 (proc-macro)\n'
        with patch.object(gate, 'checked', return_value=subprocess.CompletedProcess([], 0, stdout=tree)) as run:
            self.assertEqual(gate.windows_packages(), {'glint', 'slint', 'zbus', 'zbus_macros'})
        command = ' '.join(run.call_args.args[0])
        for part in ('--target x86_64-pc-windows-gnu', '--target x86_64-pc-windows-msvc', '-e all', '--all-features', '--locked'):
            self.assertIn(part, command)

    def test_an_incomplete_package_list_is_rejected(self):
        with patch.object(gate, 'checked', return_value=subprocess.CompletedProcess([], 0, stdout='', stderr='')):
            with self.assertRaisesRegex(ValueError, 'incomplete'):
                gate.windows_packages()

    def test_zero_scanned_commits_fails_even_with_success_exit_code(self):
        git_count = subprocess.CompletedProcess([], 0, stdout='45\n', stderr='')
        empty_scan = subprocess.CompletedProcess([], 0, stdout='', stderr='INF 0 commits scanned.\nINF no leaks found\n')
        with patch.object(gate, 'checked', return_value=git_count), \
                patch.object(gate.subprocess, 'run', return_value=empty_scan):
            with self.assertRaisesRegex(ValueError, 'scanned no commits'):
                gate.scan_secrets('scanner-not-executed', self.root)


if __name__ == '__main__':
    unittest.main()
