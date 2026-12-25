"""Run the dedicated Slint integration binary on an isolated Windows desktop."""
import os
from pathlib import Path
import shutil
import uuid

from background_run import run


def main():
    root = Path(__file__).resolve().parent
    executable = root / 'target/release/gui-tests.exe'
    if not executable.is_file():
        raise FileNotFoundError('Build the integration binary with build.cmd gui-test.')
    sandbox = root / '.codex/tmp/gui' / uuid.uuid4().hex
    sandbox.mkdir(parents=True)
    # The drop regression needs an existing, unsupported file named Cargo.toml.
    shutil.copyfile(root / 'Cargo.toml', sandbox / 'Cargo.toml')
    env = dict(os.environ, GLINT_SELF_TEST='1', LOCALAPPDATA=str(sandbox))
    placement = sandbox / 'Glint/window.txt'
    placement.parent.mkdir()
    placement.write_text('130 90 1120 760 0\n', encoding='ascii')
    # The texts it checks are the Chinese ones, whatever language Windows is in.
    (placement.parent / 'settings.txt').write_text('language=zh\n', encoding='ascii')
    env.pop('GLINT_BENCH', None)
    env.pop('GLINT_BENCH_EMPTY', None)
    env.pop('GLINT_README', None)
    print(f'GUI artifacts: {sandbox}', flush=True)
    run([str(executable)], cwd=sandbox, env=env, timeout=165)
    result = (sandbox / 'test-output/self-test.txt').read_text(encoding='utf-8')
    if not result.startswith('PASS:'):
        raise RuntimeError(f'Integration did not report success: {result}')
    saved = placement.read_text(encoding='ascii').split()
    if saved != ['130', '90', '1000', '700', '1']:
        raise RuntimeError(f'Window placement was not kept: {saved}')
    print(result.strip())


if __name__ == '__main__':
    main()
