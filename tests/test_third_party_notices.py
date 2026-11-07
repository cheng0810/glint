from pathlib import Path
import tempfile
import unittest
from unittest import mock

import third_party_notices as notices


class ChosenLicense(unittest.TestCase):
    def test_a_fixed_preference_decides_between_alternatives(self):
        self.assertEqual(notices.chosen_license('Apache-2.0 OR MIT'), 'MIT')
        self.assertEqual(notices.chosen_license('MIT/Apache-2.0'), 'MIT')
        self.assertEqual(notices.chosen_license('BSD-3-Clause OR Apache-2.0'), 'BSD-3-Clause')
        self.assertEqual(notices.chosen_license('CC0-1.0 OR Apache-2.0'), 'Apache-2.0')

    def test_slint_uses_its_gpl_option(self):
        expression = 'GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0'
        self.assertEqual(notices.chosen_license(expression), 'GPL-3.0-only')

    def test_combined_licenses_stay_combined(self):
        self.assertEqual(notices.chosen_license('Apache-2.0 AND MIT'), 'Apache-2.0 AND MIT')


class SelectFiles(unittest.TestCase):
    def test_only_the_chosen_license_file_is_used(self):
        names = ['LICENSE-APACHE', 'LICENSE-MIT']
        self.assertEqual(notices.select_files(names, 'MIT OR Apache-2.0'), ['LICENSE-MIT'])

    def test_a_plain_license_file_stands_for_the_choice(self):
        names = ['LICENSE-APACHE.md', 'LICENSE.md']
        self.assertEqual(notices.select_files(names, 'MIT OR Apache-2.0'), ['LICENSE.md'])

    def test_copyright_files_are_always_kept(self):
        names = ['COPYRIGHT', 'LICENSE-APACHE', 'LICENSE-MIT']
        self.assertEqual(notices.select_files(names, 'MIT OR Apache-2.0'), ['COPYRIGHT', 'LICENSE-MIT'])

    def test_every_file_counts_for_one_license_or_a_combination(self):
        names = ['LICENSE', 'LICENSE-LIBM-MIT']
        self.assertEqual(notices.select_files(names, 'MIT'), names)
        self.assertEqual(notices.select_files(names, 'Apache-2.0 AND MIT'), names)


class LicenseTexts(unittest.TestCase):
    def package(self, folder, name='sample', version='1.0.0', license_name='MIT'):
        return {'name': name, 'version': version, 'license': license_name,
                'manifest_path': str(Path(folder) / 'Cargo.toml')}

    def test_text_ignores_line_endings_and_trailing_spaces(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'LICENSE'
            path.write_bytes(b'\xef\xbb\xbfOne  \r\nTwo\r\n\r\n')
            self.assertEqual(notices.read_text(path), 'One\nTwo')

    def test_a_copying_file_keeps_its_copyright_lines(self):
        names = ['COPYING', 'LICENSE-APACHE', 'LICENSE-MIT']
        self.assertEqual(notices.select_files(names, 'MIT OR Apache-2.0'), ['COPYING', 'LICENSE-MIT'])

    def test_unfilled_templates_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'LICENSE').write_text('Copyright (c) <year> <copyright holders>')
            with self.assertRaises(ValueError):
                notices.license_texts(self.package(folder))

    def test_a_package_without_a_license_file_is_refused(self):
        with tempfile.TemporaryDirectory() as folder, self.assertRaises(ValueError):
            notices.license_texts(self.package(folder))

    def test_a_stale_package_key_is_refused(self):
        labels = {*notices.MISSING_FILES, *notices.EXTRA_FILES, *notices.SOURCE_BLOCKS}
        notices.check_keys(labels)
        for label in labels:
            with self.subTest(label), self.assertRaises(ValueError):
                notices.check_keys(labels - {label})

    def test_building_checks_the_package_keys(self):
        with mock.patch.object(notices, 'shipped_packages', return_value=[]):
            with self.assertRaises(ValueError):
                notices.build()

    def test_source_comments_keep_their_terms_without_comment_marks(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'notice.rs').write_text('code\n// First\n//   Second\n// Last\ncode\n')
            block = notices.source_block(self.package(folder), ('notice.rs', 'First', 'Last'))
            self.assertEqual(block, 'First\n  Second\nLast')

    def test_source_copyrights_are_listed_once_per_holder(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'src').mkdir()
            (Path(folder) / 'src/a.rs').write_text('// Copyright 2020 Someone\n// Copyright 2021 Someone\nlet copyright = 1;\n')
            (Path(folder) / 'src/b.rs').write_text('// Copyright 2019 Known\n')
            found = notices.source_copyrights(self.package(folder), 'Copyright 2019 Known')
            self.assertEqual(found, ['Copyright 2020 Someone'])

    def test_extra_files_are_added_to_the_chosen_text(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'LICENSE').write_text('Main')
            (Path(folder) / 'nested').mkdir()
            (Path(folder) / 'nested/LICENSE').write_text('Nested')
            notices.EXTRA_FILES['sample 1.0.0'] = ('nested/LICENSE',)
            self.addCleanup(notices.EXTRA_FILES.pop, 'sample 1.0.0')
            self.assertEqual(notices.license_texts(self.package(folder)), ['Main', 'Nested'])


if __name__ == '__main__':
    unittest.main()
