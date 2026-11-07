import unittest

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


if __name__ == '__main__':
    unittest.main()
