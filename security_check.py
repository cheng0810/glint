"""Check pinned native files, Rust advisories and redacted Git/worktree secrets.

Windows/Python 3.9+. Downloads hash-pinned official scanners, never application
executables. Evidence stays under ignored repository-local scratch directories.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import urllib.request
import uuid
import zipfile

ROOT = Path(__file__).resolve().parent
TOOLS = {
    'audit': (
        'https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.22.2/cargo-audit-x86_64-pc-windows-msvc-v0.22.2.zip',
        '0a7316540862c13d954f648917ceacca593747baed6eec180fafa590be2710ab',
        'cargo-audit.exe'),
    'gitleaks': (
        'https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_windows_x64.zip',
        'd29144deff3a68aa93ced33dddf84b7fdc26070add4aa0f4513094c8332afc4e',
        'gitleaks.exe'),
}

# Reviewed vulnerabilities in packages of other systems, which stay in Cargo.lock. Each one is
# accepted only while the check itself finds that its package is not part of the Windows build.
# For example {'RUSTSEC-2026-0724': 'zbus'}. None is needed now.
NOT_ON_WINDOWS = {}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def scanner(name, scratch):
    url, expected, executable = TOOLS[name]
    cache = ROOT / '.tools/security/downloads'
    cache.mkdir(parents=True, exist_ok=True)
    archive = cache / url.rsplit('/', 1)[-1]
    if not archive.exists():
        with urllib.request.urlopen(url, timeout=60) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError(f'{name}: download hash mismatch')
        archive.write_bytes(data)
    if digest(archive) != expected:
        raise ValueError(f'{name}: cached archive hash mismatch')
    # Fresh extraction from the verified archive avoids trusting stale tool EXEs.
    destination = scratch / name
    destination.mkdir()
    with zipfile.ZipFile(archive) as bundle:
        for item in bundle.infolist():
            if not (destination / item.filename).resolve().is_relative_to(destination):
                raise ValueError('Tool archive path escapes destination')
        bundle.extractall(destination)
    matches = list(destination.rglob(executable))
    if len(matches) != 1:
        raise ValueError(f'{name}: expected one scanner executable')
    return str(matches[0])


def checked(command, **kwargs):
    return subprocess.run(command, cwd=ROOT, text=True, encoding='utf-8',
                          errors='replace', capture_output=True, check=True, **kwargs)


def check_native():
    folder = ROOT / 'assets/codecs/heif'
    listed = set()
    for line in (folder / 'SHA256SUMS').read_text(encoding='ascii').splitlines():
        expected, name = line.split('  ', 1)
        if Path(name).name != name or name in listed or not re.fullmatch('[0-9a-f]{64}', expected):
            raise ValueError('Invalid native checksum entry')
        listed.add(name)
        if digest(folder / name) != expected:
            raise ValueError(f'Native checksum mismatch: {name}')
    if listed != {p.name for p in folder.glob('*.dll')} or not listed:
        raise ValueError('Native checksums do not cover exactly the DLL payload')
    return sorted(listed)


def windows_packages():
    """Names of every package used to build or run Glint on Windows."""
    local = ROOT / '.tools/rust/bin/cargo.exe'
    # The local toolchain builds for gnu, the hosted one for msvc.
    command = [str(local) if local.exists() else 'cargo', 'tree', '--locked',
               '--target', 'x86_64-pc-windows-gnu', '--target', 'x86_64-pc-windows-msvc', '-e', 'all', '--all-features', '--prefix', 'none', '--format', '{p}']
    env = dict(os.environ)
    if local.exists():
        env['CARGO_HOME'] = str(ROOT / '.cargo-home')
        env['PATH'] = f'{local.parent}{os.pathsep}{env["PATH"]}'
        if (ROOT / '.tools/cargo-local.toml').exists():
            command += ['--offline', '--config', '.tools/cargo-local.toml']
    names = {line.split()[0] for line in checked(command, env=env).stdout.splitlines() if line.strip()}
    if not {'glint', 'slint'} <= names:
        raise ValueError('The list of Windows packages is incomplete')
    return names


def check_advisories(report, exit_code):
    """Accept only reviewed vulnerabilities of packages that are not in the Windows build."""
    if report['database']['advisory-count'] < 1:
        raise ValueError('Rust advisory check failed; inspect cargo-audit report')
    # The scanner reports every vulnerability through its exit code, and other failures too.
    if bool(exit_code) != bool(report['vulnerabilities']['list']):
        raise ValueError('Rust advisory check failed; inspect cargo-audit report')
    found = [(entry['advisory']['id'], entry['package']['name']) for entry in report['vulnerabilities']['list']]
    if report['vulnerabilities']['count'] != len(found) or any(NOT_ON_WINDOWS.get(i) != name for i, name in found):
        raise ValueError('Rust advisory check failed; inspect cargo-audit report')
    if found and {name for _, name in found} & windows_packages():
        raise ValueError('A package with a known vulnerability is part of the Windows build')
    return found


def describe(kind, warning):
    """One warning in a line. A withdrawn version has no advisory."""
    advisory = warning.get('advisory') or {}
    package = warning['package']
    return ' '.join(filter(None, [f'REVIEW {kind}:', advisory.get('id'), package['name'], package['version']]))


def scan_secrets(executable, scratch):
    git = ['git', '-c', f'safe.directory={ROOT.as_posix()}']
    count = int(checked([*git, 'rev-list', '--all', '--count']).stdout.strip())
    if count < 1:
        raise ValueError('Secret scan requires nonempty Git history')
    env = dict(os.environ)
    # Preserve any caller Git config entries while adding the ownership exception.
    index = int(env.get('GIT_CONFIG_COUNT', '0'))
    env.update({f'GIT_CONFIG_KEY_{index}': 'safe.directory',
                f'GIT_CONFIG_VALUE_{index}': ROOT.as_posix(), 'GIT_CONFIG_COUNT': str(index + 1)})
    common = ['--redact=100', '--no-banner', '--no-color', '--ignore-gitleaks-allow', '--report-format=json']
    history = subprocess.run([executable, 'git', *common, '--log-opts=--all',
                              f'--report-path={scratch / "history.json"}', str(ROOT)],
                             cwd=ROOT, env=env, text=True, encoding='utf-8', errors='replace', capture_output=True)
    log = history.stdout + history.stderr
    (scratch / 'history.log').write_text(log, encoding='utf-8')
    if history.returncode or not re.search(r'\b[1-9]\d* commits? scanned\b', log) or re.search(r'\b(?:ERR|FTL)\b', log):
        raise ValueError('Git secret scan failed or scanned no commits; inspect redacted history.log')
    worktree = scratch / 'worktree'
    worktree.mkdir()
    paths = checked([*git, 'ls-files', '-z', '--cached', '--others', '--exclude-standard']).stdout.split('\0')
    for name in set(filter(None, paths)):
        source = ROOT / name
        if not source.exists():
            continue  # Tracked deletion.
        if source.is_symlink() or not source.resolve().is_relative_to(ROOT):
            raise ValueError(f'Cannot scan external/symlink source: {name}')
        destination = worktree / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
    current = subprocess.run([executable, 'dir', *common,
                              f'--report-path={scratch / "worktree.json"}', str(worktree)],
                             cwd=ROOT, text=True, encoding='utf-8', errors='replace', capture_output=True)
    log = current.stdout + current.stderr
    (scratch / 'worktree.log').write_text(log, encoding='utf-8')
    if current.returncode or re.search(r'\b(?:ERR|FTL)\b', log):
        raise ValueError('Worktree secret scan failed; inspect redacted worktree.log')
    return count


def main():
    scratch = ROOT / '.codex/tmp/security-check' / uuid.uuid4().hex
    scratch.mkdir(parents=True)
    print(f'Security evidence: {scratch}', flush=True)
    native = check_native()
    audit = scanner('audit', scratch)
    result = subprocess.run([audit, 'audit', '--json', '--file', str(ROOT / 'Cargo.lock'),
                             '--db', str(ROOT / '.tools/security/advisory-db')],
                            cwd=ROOT, text=True, encoding='utf-8', errors='replace', capture_output=True)
    (scratch / 'cargo-audit.json').write_text(result.stdout, encoding='utf-8')
    (scratch / 'cargo-audit.log').write_text(result.stderr, encoding='utf-8')
    report = json.loads(result.stdout)
    elsewhere = check_advisories(report, result.returncode)
    commits = scan_secrets(scanner('gitleaks', scratch), scratch)
    summary = {'native_dlls': native, 'history_commits': commits,
               'rust_vulnerabilities': report['vulnerabilities']['count'], 'not_on_windows': elsewhere,
               'advisory_database': report['database'], 'warnings': report.get('warnings', {}),
               'scope': 'Dependency/native integrity/secrets only; not antivirus clearance or runtime verification.'}
    (scratch / 'summary.json').write_text(json.dumps(summary, indent=2), encoding='utf-8')
    print(f'PASS: native hashes, Rust advisories and secrets ({commits} commits + worktree).')
    for advisory, name in elsewhere:
        print(f'REVIEW not in the Windows build: {advisory} {name}')
    for kind, warnings in summary['warnings'].items():
        for warning in warnings:
            print(describe(kind, warning))


if __name__ == '__main__':
    main()
