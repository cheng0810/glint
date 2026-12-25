from pathlib import PureWindowsPath
import unittest

from package_test import build_folders_in


class BuildFolderTests(unittest.TestCase):
    folders = (PureWindowsPath(r'C:\Work\Glint'), PureWindowsPath(r'C:\Users\someone'))

    def test_finds_every_way_a_path_is_written(self):
        for text in (r'C:\Work\Glint\src\lib.rs', r'c:\\work\\glint\\src', 'C:/Work/Glint/src'):
            for data in (text.encode(), text.encode('utf-16-le')):
                self.assertEqual(build_folders_in(b'\x01' + data, self.folders), [r'C:\Work\Glint'])

    def test_finds_folders_with_other_letters(self):
        folder = PureWindowsPath('C:/Users/王小明')
        for encoding in ('utf-8', 'utf-16-le'):
            self.assertEqual(build_folders_in('C:\\Users\\王小明\\a.rs'.encode(encoding), (folder,)), [str(folder)])

    def test_accepts_longer_names(self):
        self.assertEqual(build_folders_in(rb'C:\Users\someone2\a.rs C:\Work\Glint-old', self.folders), [])

    def test_accepts_remapped_paths(self):
        self.assertEqual(build_folders_in(rb'glint\src\lib.rs cargo\registry\src', self.folders), [])


if __name__ == '__main__':
    unittest.main()
