"""Run the dedicated Slint integration binary on isolated desktops, of Windows or of Linux."""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import shutil
import sys
import uuid

LINUX = sys.platform == 'linux'
if LINUX:
    from background_run_linux import run
else:
    from background_run import run


ROOT = Path(__file__).resolve().parent
SETTINGS = 'glint' if LINUX else 'Glint'


def prepare():
    """A folder of its own, so that the parts can run at the same time."""
    sandbox = ROOT / '.codex/tmp/gui' / uuid.uuid4().hex
    (sandbox / 'test-output').mkdir(parents=True)
    env = dict(os.environ, GLINT_SELF_TEST='1', LOCALAPPDATA=str(sandbox), XDG_CONFIG_HOME=str(sandbox))
    placement = sandbox / SETTINGS / 'window.txt'
    placement.parent.mkdir()
    placement.write_text('130 90 1120 760 0\n', encoding='ascii')
    # The texts it checks are the Chinese ones, whatever language Windows is in.
    (placement.parent / 'settings.txt').write_text('language=zh\n', encoding='ascii')
    for name in ('GLINT_BENCH', 'GLINT_BENCH_EMPTY', 'GLINT_README', 'GLINT_TEST_EDITING', 'GLINT_TEST_VIEWING'):
        env.pop(name, None)
    print(f'GUI artifacts: {sandbox}', flush=True)
    return sandbox, env


def finish(sandbox, arguments, env):
    try:
        run(arguments, cwd=sandbox, env=env, timeout=320 if LINUX else 165)
    finally:
        report = sandbox / 'test-output/self-test.txt'
        result = report.read_text(encoding='utf-8') if report.exists() else 'nothing'
        print(result.strip(), flush=True)
    if not result.startswith('PASS:'):
        raise RuntimeError(f'Integration did not report success: {result}')


def everything(executable):
    sandbox, env = prepare()
    # The drop regression needs an existing, unsupported file named Cargo.toml.
    shutil.copyfile(ROOT / 'Cargo.toml', sandbox / 'Cargo.toml')
    finish(sandbox, [str(executable)], env)
    saved = (sandbox / SETTINGS / 'window.txt').read_text(encoding='ascii').split()
    if saved != ['130', '90', '1000', '700', '1']:
        raise RuntimeError(f'Window placement was not kept: {saved}')


def editing(executable):
    """The eraser, the menus of the editor and copying from it, on a photo opened with --edit."""
    sandbox, env = prepare()
    photo = sandbox / 'photos/van.jpg'
    photo.parent.mkdir()
    shutil.copyfile(ROOT / 'assets/readme/photos/IMG_0414.jpg', photo)
    finish(sandbox, [str(executable), '--edit', str(photo)], dict(env, GLINT_TEST_EDITING='1'))


def viewing(executable):
    """The corners, the photo number, holding for 100% and the controls in full screen."""
    sandbox, env = prepare()
    finish(sandbox, [str(executable)], dict(env, GLINT_TEST_VIEWING='1'))


def main():
    executable = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / f'target/release/gui-tests{"" if LINUX else ".exe"}').resolve()
    if not executable.is_file():
        raise FileNotFoundError('Build the integration binary first, as docs/development.md describes.')
    parts = [part for part in (everything, editing, viewing) if len(sys.argv) < 3 or part.__name__ in sys.argv[2:]]
    if LINUX:
        # Each GNOME takes some of the few folder watches that a user may have.
        for part in parts:
            part(executable)
        return
    with ThreadPoolExecutor() as pool:
        for part in [pool.submit(part, executable) for part in parts]:
            part.result()


if __name__ == '__main__':
    main()
