"""Validate both packages and exercise install/update/uninstall on a background desktop.

The installer test uses a unique AppId, registry names, settings folder and no shortcuts, so an
existing installation is untouched, and it verifies that default file associations do not change.
Requires Python 3.9+ on Windows.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import time
import uuid
import winreg
import zipfile

from background_run import run

ROOT = Path(__file__).resolve().parent


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_payload(folder, manifest):
    for item in manifest['files']:
        path = folder / item['path']
        if not path.resolve().is_relative_to(folder.resolve()):
            raise ValueError('Manifest path escapes package')
        if sha256(path) != item['sha256']:
            raise ValueError(f'Payload mismatch: {item["path"]}')


def build_folders_in(data, folders):
    """The folders of the computer that built the package which the file names, in UTF-8 or UTF-16."""
    def named(folder, encoding):
        parts = [re.escape(part.encode(encoding)) for part in re.split(r'[\\/]+', str(folder))]
        wide = rb'\0' if encoding == 'utf-16-le' else b''
        # Either slash, also doubled, and no longer name that only starts the same way.
        separator = rb'(?:[\\/]' + wide + rb'){1,2}'
        return re.search(separator.join(parts) + rb'(?![\w-]' + wide + rb')', data, re.IGNORECASE)
    return [str(folder) for folder in folders
            if any(named(folder, encoding) for encoding in ('utf-8', 'utf-16-le'))]


def clean_env():
    # Ensure the package cannot accidentally borrow DLLs from the dev toolchain.
    env = dict(os.environ, PATH=os.environ['SystemRoot'] + r'\System32;' + os.environ['SystemRoot'])
    env.pop('GLINT_SELF_TEST', None)
    return env


def smoke_launch(executable, scratch, label):
    env = clean_env()
    for name, photo in [('empty', None), ('png', scratch / 'sample.png'), ('heic', ROOT / 'tests/fixtures/sample.heic')]:
        output = scratch / f'{label}-{name}.json'
        env['GLINT_BENCH'] = str(output)
        if photo is None:
            env['GLINT_BENCH_EMPTY'] = '1'
        else:
            env.pop('GLINT_BENCH_EMPTY', None)
        run([str(executable)] + ([str(photo)] if photo else []), cwd=scratch, env=env, timeout=20)
        data = json.loads(output.read_text(encoding='utf-8'))
        assert data['first_frame_ms'] > 0
        if photo:
            assert data['first_photo_frame_ms'] >= data['first_frame_ms']


def registry_exists(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY):
            return True
    except FileNotFoundError:
        return False


def registry_value(key, name=''):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as handle:
            return winreg.QueryValueEx(handle, name)[0]
    except FileNotFoundError:
        return None


def supported_extensions():
    source = (ROOT / 'src/formats.rs').read_text(encoding='utf-8')
    arms = source[source.index('.as_str()'):source.index('_ => None')]
    return sorted(re.findall(r'"([a-z0-9]+)"(?= *(?:\||=>))', arms))


def default_handlers():
    """Everything that decides which application opens each supported extension."""
    explorer = r'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts'
    state = {}
    for extension in supported_extensions():
        choice = rf'{explorer}\.{extension}\UserChoice'
        state[extension] = (registry_value(rf'Software\Classes\.{extension}'),
                            registry_value(choice, 'ProgId'), registry_value(choice, 'Hash'))
    return state


def check_registration(identity, install_dir, scratch):
    prog_id = f'{identity}.Image'
    capabilities = rf'Software\{identity}\Capabilities'
    assert registry_value(r'Software\RegisteredApplications', identity) == capabilities
    assert registry_value(capabilities, 'ApplicationName') == 'Glint'
    for extension in supported_extensions():
        assert registry_value(rf'{capabilities}\FileAssociations', f'.{extension}') == prog_id
        assert registry_value(rf'Software\Classes\.{extension}\OpenWithProgids', prog_id) == ''
    # Launch exactly what Explorer would run, with a path that needs quoting.
    command = registry_value(rf'Software\Classes\{prog_id}\shell\open\command')
    photo = scratch / 'sample photo.png'
    photo.write_bytes((scratch / 'sample.png').read_bytes())
    arguments = [part.strip('"') for part in shlex.split(command, posix=False)]
    assert arguments[0] == str(install_dir / 'glint.exe') and arguments[1:] == ['%1']
    output = scratch / 'registered-open.json'
    run([arguments[0], str(photo)], cwd=scratch, timeout=20,
        env=dict(clean_env(), GLINT_BENCH=str(output)))
    assert json.loads(output.read_text(encoding='utf-8'))['first_photo_frame_ms'] > 0


def extension_keys():
    """The extension keys that exist already, and so never belong to this run."""
    keys = []
    for extension in supported_extensions():
        keys += [rf'Software\Classes\.{extension}', rf'Software\Classes\.{extension}\OpenWithProgids']
    return {key: registry_exists(key) for key in keys}


def registration_leftovers(identity, uninstall_key, keys_before):
    prog_id = f'{identity}.Image'
    found = [key for key in (rf'Software\Classes\{prog_id}', rf'Software\{identity}', uninstall_key)
             if registry_exists(key)]
    if registry_value(r'Software\RegisteredApplications', identity) is not None:
        found.append('RegisteredApplications')
    for key, existed in keys_before.items():
        if not existed and registry_exists(key):
            found.append(key)
        if key.endswith('OpenWithProgids') and registry_value(key, prog_id) is not None:
            found.append(rf'{key}\{prog_id}')
    return found


def delete_tree(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_ALL_ACCESS) as handle:
            while True:
                try:
                    child = winreg.EnumKey(handle, 0)
                except OSError:
                    break
                delete_tree(rf'{key}\{child}')
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        pass


def delete_value(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as handle:
            winreg.DeleteValue(handle, name)
    except FileNotFoundError:
        pass


def delete_if_empty(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            subkeys, values, _ = winreg.QueryInfoKey(handle)
        if subkeys == 0 and values == 0:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        pass


def remove_test_registration(identity, uninstall_key, keys_before):
    """Cleans up after a failed install or uninstall, touching only what this run created."""
    assert re.fullmatch('GlintTest\\.[0-9a-f]{32}', identity)
    prog_id = f'{identity}.Image'
    delete_tree(rf'Software\Classes\{prog_id}')
    delete_tree(rf'Software\{identity}')
    delete_tree(uninstall_key)
    delete_value(r'Software\RegisteredApplications', identity)
    for key in keys_before:
        if key.endswith('OpenWithProgids'):
            delete_value(key, prog_id)
    # Children precede their parents in this mapping's reverse order.
    for key, existed in reversed(list(keys_before.items())):
        if not existed:
            delete_if_empty(key)


def shortcut_state():
    # Use Windows' resolved shell folders, including redirected Desktop locations.
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders') as key:
        programs = Path(winreg.QueryValueEx(key, 'Programs')[0])
        desktop = Path(winreg.QueryValueEx(key, 'Desktop')[0])
    paths = [programs / 'Glint/Glint.lnk', desktop / 'Glint.lnk']
    return {str(path): sha256(path) if path.exists() else None for path in paths}


def main():
    if not __debug__:
        raise RuntimeError('Package verification requires Python assertions; do not use -O.')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package_dir', type=Path)
    parser.add_argument('--iscc', type=Path, default=ROOT / '.tools/inno/ISCC.exe')
    parser.add_argument('--static-only', action='store_true',
                        help='Verify hashes/payload only; do not launch applications or installers')
    args = parser.parse_args()
    package_dir = args.package_dir.resolve()
    identity = 'GlintTest.' + uuid.uuid4().hex
    scratch = ROOT / '.codex/tmp/package-test' / identity.rsplit('.', 1)[1]
    scratch.mkdir(parents=True)
    print(f'Package test evidence: {scratch}', flush=True)
    checked_names = set()
    for line in (package_dir / 'SHA256SUMS.txt').read_text().splitlines():
        digest, name = line.split('  ', 1)
        assert name not in checked_names and re.fullmatch('[0-9a-f]{64}', digest)
        assert Path(name).name == name and sha256(package_dir / name) == digest
        checked_names.add(name)
    archives = list(package_dir.glob('*-portable.zip'))
    assert len(archives) == 1, 'Choose one version directory'
    expected_setup = archives[0].name.removesuffix('-portable.zip') + '-setup.exe'
    assert checked_names == {archives[0].name, expected_setup}, 'Checksum list must cover both packages exactly'
    with zipfile.ZipFile(archives[0]) as archive:
        for item in archive.infolist():
            assert (scratch / item.filename).resolve().is_relative_to(scratch)
        archive.extractall(scratch)
    payload = scratch / archives[0].name.removesuffix('-portable.zip')
    manifest = json.loads((payload / 'package-manifest.json').read_text(encoding='utf-8-sig'))
    version = manifest['version']
    assert archives[0].name == f'Glint-{version}-windows-x64-portable.zip'
    listed = [item['path'] for item in manifest['files']]
    actual = {p.relative_to(payload).as_posix() for p in payload.rglob('*') if p.is_file()}
    assert len(listed) == len(set(listed)), 'Duplicate payload manifest entry'
    assert 'LICENSE.txt' in listed, 'Packages must carry the project license'
    assert 'THIRD-PARTY-NOTICES.txt' in listed, 'Packages must carry the dependency notices'
    assert actual == set(listed) | {'package-manifest.json'}, 'Manifest does not cover exactly the payload'
    verify_payload(payload, manifest)
    for path in payload.rglob('*'):
        if path.is_file():
            found = build_folders_in(path.read_bytes(), (ROOT, Path.home()))
            assert not found, f'{path.name} names a folder of this computer: {found}'
    assert sha256(payload / 'glint.exe') == sha256(ROOT / 'target/release/glint.exe')
    for path in (ROOT / 'assets/codecs/heif').rglob('*'):
        if path.is_file():
            assert sha256(payload / 'codecs/heif' / path.relative_to(ROOT / 'assets/codecs/heif')) == sha256(path)
    assert not (payload / 'gui-tests.exe').exists()
    if args.static_only:
        result = 'PASS: static package hashes and payload identity only; no launch/install verification.\n'
        (scratch / 'result.txt').write_text(result, encoding='utf-8')
        print(result.strip())
        return
    (scratch / 'sample.png').write_bytes(base64.b64decode(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='))
    smoke_launch(payload / 'glint.exe', scratch, 'portable')

    settings = scratch / 'settings'
    settings.mkdir()
    saved = [settings / name for name in ('window.txt', 'sort.txt', 'settings.txt', 'colors.txt', 'folders.txt', 'marks/0.txt')]
    (settings / 'marks').mkdir()
    saved += [settings / 'update.txt', settings / 'update/Glint-setup.exe']
    for file in saved:
        file.parent.mkdir(exist_ok=True)
        file.write_text('must be removed by uninstall')
    installer_dir = scratch / 'installer'
    installer_dir.mkdir()
    subprocess.run([str(args.iscc.resolve()), '/Q', f'/DPayloadDir={payload}',
                    f'/DOutputDir={installer_dir}', f'/DAppVersion={version}',
                    f'/DNumericVersion={version.split("-")[0]}', f'/DAppIdentity={identity}',
                    f'/DRegistryName={identity}', f'/DSettingsFolder={settings}',
                    str(ROOT / 'packaging/windows.iss')], check=True)
    setup = installer_dir / f'Glint-{version}-windows-x64-setup.exe'
    install_dir = scratch / 'installed'
    registry_key = rf'Software\Microsoft\Windows\CurrentVersion\Uninstall\{identity}_is1'
    assert not registry_exists(registry_key)
    common = ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS', '/TASKS=']
    shortcuts_before = shortcut_state()
    handlers_before = default_handlers()
    real_settings = Path(os.environ['LOCALAPPDATA']) / 'Glint/window.txt'
    had_settings = real_settings.exists()
    keys_before = extension_keys()
    assert len(handlers_before) == 10, 'Update the installer when supported formats change'
    try:
        relaunched = scratch / 'relaunched.json'
        photo = scratch / 'a photo.png'
        photo.write_bytes((scratch / 'sample.png').read_bytes())
        # The later ones start Glint again with the exact argument of an update from within Glint:
        # with a photo, and without one.
        for iteration, reopen in enumerate(('', f' /RELAUNCH="{photo}"', ' /RELAUNCH="-"')):
            env = dict(os.environ)
            env.pop('GLINT_BENCH_EMPTY', None)
            if reopen:
                relaunched.unlink(missing_ok=True)
                env['GLINT_BENCH'] = str(relaunched)
            if '"-"' in reopen:
                env['GLINT_BENCH_EMPTY'] = '1'
            run([str(setup), *common, f'/DIR={install_dir}', f'/LOG={scratch / ("install-"+str(iteration)+".log")}'],
                cwd=scratch, env=env, timeout=60, unquoted=reopen)
            if reopen:
                deadline = time.monotonic() + 20
                while not (relaunched.exists() and relaunched.read_text(encoding='utf-8').endswith('}')):
                    assert time.monotonic() < deadline, 'The installer did not start Glint again'
                    time.sleep(0.2)
                assert json.loads(relaunched.read_text(encoding='utf-8'))['first_frame_ms'] > 0
                # Its files stay in use until it has closed.
                time.sleep(2)
            else:
                assert not relaunched.exists(), 'The installer started Glint without being asked'
            assert shortcut_state() == shortcuts_before, 'Packaging test changed a real application shortcut'
            assert default_handlers() == handlers_before, 'Installer changed a default application'
            assert registry_exists(registry_key)
            verify_payload(install_dir, manifest)
            if iteration == 0:
                smoke_launch(install_dir / 'glint.exe', scratch, 'installed')
                check_registration(identity, install_dir, scratch)
                (install_dir / 'user-photo.txt').write_text('must survive update and uninstall')
        assert (install_dir / 'user-photo.txt').read_text() == 'must survive update and uninstall'
        assert all(file.exists() for file in saved), 'Updating removed the saved settings'
    finally:
        uninstaller = install_dir / 'unins000.exe'
        try:
            if uninstaller.exists():
                run([str(uninstaller), '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART',
                     f'/LOG={scratch / "uninstall.log"}'], cwd=scratch, env=dict(os.environ), timeout=60)
        finally:
            # Record what the uninstaller missed before removing it from the real registry.
            leftovers = []
            try:
                leftovers = registration_leftovers(identity, registry_key, keys_before)
            finally:
                remove_test_registration(identity, registry_key, keys_before)
        assert shortcut_state() == shortcuts_before, 'Uninstall changed a real application shortcut'
        assert default_handlers() == handlers_before, 'Uninstall changed a default application'
    assert not leftovers, f'Uninstall left registration behind: {leftovers}'
    assert not (install_dir / 'glint.exe').exists()
    assert not settings.exists(), 'Uninstall left the saved window placement behind'
    assert real_settings.exists() or not had_settings, 'The test removed the real window placement'
    assert (install_dir / 'user-photo.txt').is_file()
    result = 'PASS: package hashes, complete HEIC payload, portable/installed PNG and HEIC launches, file-type registration and its launch command, unchanged default applications, reinstall with a restart, uninstall, user-file and real-shortcut preservation; isolated desktop, unique test AppId.\n'
    (scratch / 'result.txt').write_text(result, encoding='utf-8')
    print(result.strip())


if __name__ == '__main__':
    main()
