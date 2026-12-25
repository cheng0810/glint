"""Retake the README pictures on an isolated Windows desktop. Needs Pillow."""
import os
from pathlib import Path
import shutil
import sys
import uuid

from PIL import Image, ImageDraw

from background_run import run

ROOT = Path(__file__).resolve().parent
PICTURES = ROOT / 'assets/readme'
CORNER = 12  # Rounded like a window on Windows 11, at the scale below.
SCALE = 1.5
NAMES = ['adjust', 'annotate', 'compare', 'viewer']


def rounded(picture):
    picture = picture.convert('RGBA')
    mask = Image.new('L', (picture.width * 4, picture.height * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, mask.width - 1, mask.height - 1),
                                           int(CORNER * SCALE * 4), fill=255)
    picture.putalpha(mask.resize(picture.size, Image.LANCZOS))
    return picture


def take(executable, language):
    sandbox = ROOT / '.codex/tmp/gui' / uuid.uuid4().hex
    (sandbox / 'test-output').mkdir(parents=True)
    (sandbox / 'Glint').mkdir()
    (sandbox / 'Glint/window.txt').write_text('60 40 1680 1110 0\n', encoding='ascii')
    (sandbox / 'Glint/settings.txt').write_text(f'language={language}\n', encoding='ascii')
    photos = sandbox / 'photos'
    shutil.copytree(PICTURES / 'photos', photos)
    env = dict(os.environ, GLINT_SELF_TEST='1', GLINT_README='1', LOCALAPPDATA=str(sandbox),
               SLINT_SCALE_FACTOR=str(SCALE))
    env.pop('GLINT_BENCH', None)
    env.pop('GLINT_BENCH_EMPTY', None)
    run([str(executable), str(photos)], cwd=sandbox, env=env, timeout=60)
    pictures = sorted((sandbox / 'test-output').glob('*.png'))
    if [picture.stem for picture in pictures] != NAMES:
        raise RuntimeError(f'Expected {NAMES} in {sandbox}')
    for picture in pictures:
        target = PICTURES / f'{picture.stem}.{language}.webp'
        rounded(Image.open(picture)).save(target, quality=88, method=6)
        print(f'{target.relative_to(ROOT)}: {target.stat().st_size // 1024} KiB')


if __name__ == '__main__':
    program = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / 'target/release/gui-tests.exe')
    if not program.is_file():
        raise FileNotFoundError('Build the integration binary with build.cmd gui-test.')
    for code in ('en', 'zh'):
        take(program.resolve(), code)
