"""Measure repeated launches; Windows process creation -> Slint AfterRendering.

Usage: python benchmark.py path/to/viewer.exe path/to/photo-folder label
Writes raw samples under test-output/bench. This does not flush OS caches.
"""
import json
import os
from pathlib import Path
import statistics
import sys
from background_run import run

exe = Path(sys.argv[1]).resolve()
folder = None if sys.argv[2] == '-' else Path(sys.argv[2]).resolve()
label = sys.argv[3]
if not label.replace('-', '').replace('_', '').isalnum():
    raise ValueError('Use an alphanumeric label')
root = Path(__file__).resolve().parent
output = root / 'test-output' / 'bench'
output.mkdir(parents=True, exist_ok=True)
samples = []
for i in range(11):
    path = output / f'{label}-{i:02d}.json'
    env = dict(os.environ, PHOTO_VIEWER_BENCH=str(path))
    env.pop('PHOTO_VIEWER_SELF_TEST', None)
    if folder is None:
        env['PHOTO_VIEWER_BENCH_EMPTY'] = '1'
    else:
        env.pop('PHOTO_VIEWER_BENCH_EMPTY', None)
    launch = run([str(exe)] + ([str(folder)] if folder else []), cwd=root, env=env, timeout=20)
    sample = json.loads(path.read_text())
    sample.update(launch)
    sample['request_to_first_frame_ms'] = launch['request_to_creation_ms'] + sample['first_frame_ms']
    path.write_text(json.dumps(sample, indent=2))
    samples.append(sample)
summary = {'label': label, 'exe': str(exe), 'folder': str(folder),
           'method': 'Isolated background desktop, Windows process creation to Slint AfterRendering; excludes visible desktop presentation; caches not flushed',
           'initial_run': samples[0], 'repeated_runs': samples[1:]}
for key in samples[0]:
    values = [s[key] for s in samples[1:]]
    summary[key] = {'median': statistics.median(values), 'min': min(values), 'max': max(values)}
(output / f'{label}-summary.json').write_text(json.dumps(summary, indent=2))
print(json.dumps({k: v for k, v in summary.items() if k != 'repeated_runs'}, indent=2))
