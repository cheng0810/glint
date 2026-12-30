"""Write or check the notices for code compiled into glint.exe.

Usage: python third_party_notices.py [--check | --linux FILE]
--linux writes those of the Linux version, which are made with each package and not kept here.
The HEIC runtime carries its own notices in assets/codecs/heif/licenses.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'packaging/THIRD-PARTY-NOTICES.txt'
OVERRIDES = ROOT / 'packaging/third-party'
TARGETS = ('x86_64-pc-windows-gnu', 'x86_64-pc-windows-msvc')
LINUX_TARGETS = ('x86_64-unknown-linux-gnu',)
# One fixed choice keeps the file stable when a package offers several licenses.
PREFERENCE = ('MIT', 'Zlib', 'BSD-3-Clause', 'BSD-2-Clause', 'ISC', 'BSL-1.0', 'Apache-2.0', 'Unicode-3.0')
# Published packages that leave out their license file or its copyright line.
# Keyed by version, so an update has to be looked at again.
MISSING_FILES = {
    'clipboard-win 5.4.3': 'clipboard-win.txt',
    'const-field-offset 0.2.1': 'slint-support-crates.txt',
    'lyon_algorithms 1.0.22': 'lyon.txt',
    'lyon_extra 1.1.0': 'lyon.txt',
    'lyon_geom 1.0.20': 'lyon.txt',
    'lyon_path 1.0.19': 'lyon.txt',
    'taffy 0.10.1': 'taffy.txt',
    'vtable 0.5.0': 'slint-support-crates.txt',
}
# Notices that the chosen license file does not carry: vendored code, or the only copyright line.
EXTRA_FILES = {
    'adler2 2.0.1': ('LICENSE-0BSD',),
    'tinyvec 1.13.3': ('LICENSE-ZLIB.md',),
    'tracing-core 0.1.36': ('src/spin/LICENSE',),
}
# License terms kept only in a source comment: (file, first line, last line).
SOURCE_BLOCKS = {
    'color_quant 1.1.0': ('src/lib.rs', 'NeuQuant Neural-Net', '*/'),
    'cursor-icon 1.2.0': ('src/lib.rs', 'This file contains a portion', 'END OF W3C SHORT NOTICE'),
    'image 0.25.10': ('src/codecs/jpeg/transform.rs', 'fdct is a Rust translation', 'assumed by the product vendor'),
    'winit 0.30.13': ('src/keyboard.rs', 'This file contains a substantial portion', 'END OF W3C SHORT NOTICE'),
}
LINKED_RUNTIMES = (
    ('Rust standard library', 'See text', 'rust-standard-library.txt'),
    ('MinGW-w64 runtime', 'See text', 'mingw-w64-runtime.txt'),
)
# Linked into the Linux version. libheif and libde265 are built from the archives in assets/codecs/heif/source.
LINUX_DECODER = (
    ('libheif 1.23.7', 'LGPL-3.0-or-later', ('libheif-COPYING',)),
    ('libde265 1.1.3', 'LGPL-3.0-or-later', ('libde265-COPYING',)),
    ('GNU C++ standard library', 'GPL-3.0-or-later WITH GCC-exception-3.1', ('GPL-3.0', 'GCC-RUNTIME-EXCEPTION')),
)
LICENSE_NAME = re.compile(r'licen[cs]e|copying|copyright|notice|unlicense', re.I)
ALWAYS_KEPT = re.compile(r'copying|copyright|notice|third-party', re.I)
SOURCE_COPYRIGHT = re.compile(r'(portions )?copyright\b.*(\d{4}|\(c\)|©)|©\s*\d{4}', re.I)
FILE_MARKS = {'MIT': 'mit', 'Apache-2.0': 'apache', 'Zlib': 'zlib', 'BSD-3-Clause': 'bsd', 'BSD-2-Clause': 'bsd',
              'ISC': 'isc', 'BSL-1.0': 'bsl', 'Unlicense': 'unlicense', 'CC0-1.0': 'cc0', '0BSD': '0bsd'}


def cargo(*args):
    executable = ROOT / '.tools/rust/bin/cargo.exe'
    env = dict(os.environ)
    options = ['--locked']
    if executable.exists():
        env['CARGO_HOME'] = str(ROOT / '.cargo-home')
        env['PATH'] = str(executable.parent) + os.pathsep + env['PATH']
    if (ROOT / '.tools/cargo-local.toml').exists():
        options += ['--offline', '--config', '.tools/cargo-local.toml']
    program = str(executable) if executable.exists() else shutil.which('cargo')
    if not program:
        sys.exit('Install Rust so that cargo is on PATH.')
    result = subprocess.run([program, *args, *options], cwd=ROOT, env=env,
                            capture_output=True, text=True, encoding='utf-8')
    if result.returncode:
        sys.exit(f'cargo {args[0]} failed:\n{result.stderr}')
    return result.stdout


def shipped_packages(targets=TARGETS):
    """Runtime dependencies only: build tools and proc macros never reach the executable."""
    names = set()
    for target in targets:
        tree = cargo('tree', '--target', target, '-e', 'normal,no-proc-macro', '--prefix', 'none',
                     '--no-dedupe', '--format', '{p}')
        names |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    metadata = json.loads(cargo('metadata', '--format-version', '1'))
    packages = {(p['name'], 'v' + p['version']): p for p in metadata['packages']}
    return sorted((packages[n] for n in names if n[0] != 'glint'), key=lambda p: (p['name'], p['version']))


def alternatives(expression):
    return [part.strip(' ()') for part in re.split(r' OR |/', expression)]


def chosen_license(expression):
    if ' AND ' in expression:
        return expression
    options = alternatives(expression)
    if 'GPL-3.0-only' in options:
        return 'GPL-3.0-only'
    return next((name for name in PREFERENCE if name in options), options[0])


def select_files(names, expression):
    """The files that state the chosen license, from all the license files in a package."""
    choice = chosen_license(expression)
    options = alternatives(expression)
    if ' AND ' in expression or len(options) == 1:
        return sorted(names)
    mark = FILE_MARKS.get(choice, choice.lower())
    other_marks = [FILE_MARKS.get(o, o.lower()) for o in options if o != choice]
    picked = [n for n in names if mark in n.lower()]
    if not picked:
        picked = [n for n in names if not any(m in n.lower() for m in other_marks)]
    return sorted(set(picked) | {n for n in names if ALWAYS_KEPT.search(n)})


def read_text(path):
    data = path.read_bytes()
    try:
        text = data.decode('utf-8-sig')
    except UnicodeDecodeError:
        text = data.decode('latin-1')
    return '\n'.join(line.rstrip() for line in text.replace('\r\n', '\n').splitlines()).strip()


def license_texts(package):
    label = f'{package["name"]} {package["version"]}'
    folder = Path(package['manifest_path']).parent
    extras = [read_text(folder / name) for name in EXTRA_FILES.get(label, ())]
    if label in MISSING_FILES:
        return [read_text(OVERRIDES / MISSING_FILES[label]), *extras]
    paths = {f.name: f for f in folder.iterdir() if f.is_file() and LICENSE_NAME.search(f.name)}
    if (folder / 'LICENSES').is_dir():
        paths.update({f.name: f for f in (folder / 'LICENSES').iterdir() if f.is_file()})
    chosen = select_files(paths, package['license'])
    if not chosen:
        raise ValueError(f'No license text for {label}; add it to MISSING_FILES')
    texts = [read_text(paths[name]) for name in chosen]
    if any('<year>' in text or '<copyright holders>' in text for text in texts):
        raise ValueError(f'{label} ships an unfilled license template; add it to MISSING_FILES')
    return [*texts, *extras]


def source_block(package, block):
    name, first, last = block
    lines = read_text(Path(package['manifest_path']).parent / name).splitlines()
    start = next(i for i, line in enumerate(lines) if first in line)
    end = next(i for i, line in enumerate(lines) if i >= start and last in line)
    block = (re.sub(r'^\s*// ?', '', line) for line in lines[start:end + 1])
    return '\n'.join(line for line in block if line != '*/')


def source_copyrights(package, known):
    """Copyright statements that only source files carry, once per holder."""
    source = Path(package['manifest_path']).parent / 'src'
    found = {}
    for path in sorted(source.rglob('*')) if source.is_dir() else ():
        if path.suffix not in ('.rs', '.c', '.h'):
            continue
        for line in read_text(path).splitlines():
            statement = line.strip(' /*!#')
            if len(statement) < 140 and SOURCE_COPYRIGHT.match(statement) and statement not in known:
                found.setdefault(re.sub(r'[\d/,-]', '', statement), statement)
    return sorted(found.values())


def check_keys(labels):
    for key in (*MISSING_FILES, *EXTRA_FILES, *SOURCE_BLOCKS):
        if key not in labels:
            raise ValueError(f'{key} is no longer shipped; review its notices and update the key')


def build(linux=False):
    packages = shipped_packages(LINUX_TARGETS) if linux else shipped_packages()
    if not linux:
        check_keys({f'{p["name"]} {p["version"]}' for p in packages})
    users = {}
    rows = []
    for package in packages:
        label = f'{package["name"]} {package["version"]}'
        license_name = package['license']
        if not license_name:
            raise ValueError(f'{label} declares no license')
        choice = chosen_license(license_name)
        rows.append(f'{label}: {choice}')
        if choice == 'GPL-3.0-only':
            continue
        for text in license_texts(package):
            users.setdefault(text, []).append(label)
        if label in SOURCE_BLOCKS:
            users.setdefault(source_block(package, SOURCE_BLOCKS[label]), []).append(label)
    for label, choice, name in LINKED_RUNTIMES[:1] if linux else LINKED_RUNTIMES:
        rows.append(f'{label}: {choice}')
        users.setdefault(read_text(OVERRIDES / name), []).append(label)
    if linux:
        label = 'Fluent UI System Icons'
        rows.append(f'{label}: MIT')
        users.setdefault(read_text(ROOT / 'assets/linux/FLUENT-LICENSE.txt'), []).append(label)
        label = 'Inter 4.1'
        rows.append(f'{label}: OFL-1.1')
        users.setdefault(read_text(ROOT / 'assets/linux/INTER-LICENSE.txt'), []).append(label)
        licenses = ROOT / 'assets/codecs/heif/licenses'
        for label, choice, names in LINUX_DECODER:
            rows.append(f'{label}: {choice}')
            for name in names:
                users.setdefault(read_text(licenses / name), []).append(label)
    known = '\n'.join(users)
    statements = []
    for package in packages:
        if chosen_license(package['license']) != 'GPL-3.0-only':
            found = source_copyrights(package, known)
            if found:
                statements += ['', f'{package["name"]} {package["version"]}', *found]
    lines = [
        'Glint third-party notices',
        '',
        'Glint is licensed under GPL-3.0-only; see LICENSE.txt. It includes the components below.',
        'Where a component offers several licenses, the one listed is used.',
        'Slint is used under GPL-3.0-only.' + ('' if linux else ' Notices for the HEIC runtime are in codecs/heif/licenses.'),
        'This software is based in part on the work of the Independent JPEG Group.',
        '',
        'Components',
        '',
        *rows,
        '',
        'Copyright statements in component source files',
        *statements,
        '',
        'License texts',
    ]
    for text, labels in sorted(users.items(), key=lambda item: item[1][0]):
        lines += ['', '=' * 72, 'Applies to: ' + ', '.join(labels), '=' * 72, '', text]
    return '\n'.join(lines) + '\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Fail if the notices are out of date')
    parser.add_argument('--linux', type=Path, metavar='FILE', help='Write the notices of the Linux version')
    arguments = parser.parse_args()
    if arguments.linux:
        arguments.linux.write_text(build(linux=True), encoding='utf-8')
        return
    expected = build()
    if arguments.check:
        current = OUTPUT.read_text(encoding='utf-8').replace('\r\n', '\n') if OUTPUT.exists() else ''
        if current != expected:
            sys.exit(f'{OUTPUT.name} is out of date; run python third_party_notices.py')
        print(f'PASS: {OUTPUT.name} matches the dependency tree.')
        return
    OUTPUT.write_bytes(expected.encode('utf-8'))
    print(f'Wrote {OUTPUT.relative_to(ROOT)}')


if __name__ == '__main__':
    main()
