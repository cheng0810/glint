"""Measure normal GUI executables through an isolated Windows desktop.

Usage: python benchmark.py EXE FOLDER_OR_DASH LABEL [--against BASELINE_EXE]
                           [--navigate STEPS:DWELL_MS] [--hold STEPS] [--thumbnails]
Raw samples go under test-output/bench. OS caches are not flushed.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import statistics

from background_run import run

ROOT = Path(__file__).resolve().parent
NAVIGATION = re.compile(r'[1-9][0-9]*:[0-9]+')
MARKERS = ('main_enter_ms', 'ui_created_ms', 'renderer_ready_ms',
           'before_render_ms', 'first_frame_ms')
STAGES = ('process_to_entry_ms', 'ui_construction_ms', 'ui_to_renderer_ms',
          'renderer_to_first_paint_ms', 'first_paint_ms')


def derive_stages(sample):
    """Derive durations within each launch, before aggregating distributions."""
    previous = 0
    stages = {}
    pairs = list(zip(MARKERS, STAGES))
    if 'first_photo_frame_ms' in sample:
        pairs.append(('first_photo_frame_ms', 'first_photo_after_window_ms'))
    for marker, stage in pairs:
        value = sample.get(marker)
        if (type(value) not in (int, float) or not math.isfinite(value)
                or value < previous):
            raise ValueError(f'Missing, non-finite or non-monotonic timestamp: {marker}')
        stages[stage] = value - previous
        previous = value
    return stages


def summarize(label, exe, folder, samples):
    summary = {
        'label': label, 'exe': str(exe), 'folder': str(folder) if folder else None,
        'exe_bytes': exe.stat().st_size,
        # Read binary content only after measurement to avoid priming its file cache.
        'exe_sha256': hashlib.sha256(exe.read_bytes()).hexdigest(),
        'method': 'Isolated background desktop, process creation to Slint AfterRendering; '
                  'excludes visible desktop presentation; caches not flushed',
        'initial_run': samples[0], 'repeated_runs': samples[1:],
    }
    for key in samples[0]:
        values = [sample[key] for sample in samples[1:]]
        summary[key] = {'median': statistics.median(values),
                        'min': min(values), 'max': max(values)}
    return summary


def identity(exe):
    info = exe.stat()
    return info.st_size, info.st_mtime_ns


def measure(exe, folder, label, *, against=None, output=None, repetitions=11, runner=run,
            navigate=None, thumbnails=False, hold=None):
    if not label.replace('-', '').replace('_', '').isalnum():
        raise ValueError('Use an alphanumeric label, hyphens or underscores')
    if repetitions < 2:
        raise ValueError('At least two launches are required')
    if navigate is not None and (folder is None or not NAVIGATION.fullmatch(navigate)):
        raise ValueError('Navigation needs a photo folder and STEPS:DWELL_MS')
    if thumbnails and (folder is None or navigate is not None):
        raise ValueError('Thumbnail timing needs a photo folder and no navigation')
    if hold is not None and (folder is None or navigate is not None or thumbnails or hold < 1):
        raise ValueError('Holding a key needs a photo folder, at least one step and no other workload')
    executables = [Path(exe).resolve()]
    if against is not None:
        executables.append(Path(against).resolve())
    if len(set(executables)) != len(executables):
        raise ValueError('Choose two different executable paths')
    originals = [identity(path) for path in executables]
    folder = Path(folder).resolve() if folder is not None else None
    output = Path(output) if output is not None else ROOT / 'test-output/bench'
    output.mkdir(parents=True, exist_ok=True)
    labels = [label, label + '-against'][:len(executables)]
    for name in labels:
        (output / f'{name}-summary.json').unlink(missing_ok=True)
    collected = [[] for _ in executables]
    order = []
    for iteration in range(repetitions):
        builds = list(range(len(executables)))
        if iteration % 2:
            builds.reverse()
        for build in builds:
            path = output / f'{labels[build]}-{iteration:02d}.json'
            path.unlink(missing_ok=True)
            env = dict(os.environ, GLINT_BENCH=str(path.resolve()))
            env.pop('GLINT_SELF_TEST', None)
            if folder is None:
                env['GLINT_BENCH_EMPTY'] = '1'
            else:
                env.pop('GLINT_BENCH_EMPTY', None)
            env.pop('GLINT_BENCH_NAV', None)
            if navigate is not None:
                env['GLINT_BENCH_NAV'] = navigate
            env.pop('GLINT_BENCH_HOLD', None)
            if hold is not None:
                env['GLINT_BENCH_HOLD'] = str(hold)
            env.pop('GLINT_BENCH_THUMBNAILS', None)
            if thumbnails:
                env['GLINT_BENCH_THUMBNAILS'] = '1'
            launch = runner([str(executables[build])] + ([str(folder)] if folder else []),
                            cwd=ROOT, env=env,
                            timeout=20 if navigate is None and hold is None and not thumbnails else 90)
            sample = json.loads(path.read_text(encoding='utf-8'))
            sample.update(derive_stages(sample))
            if folder is not None and 'first_photo_frame_ms' not in sample:
                raise ValueError('Photo launch did not record its first photo frame')
            if navigate is not None and 'nav_median_ms' not in sample:
                raise ValueError('Navigation launch did not record its browsing steps')
            if hold is not None and 'hold_step_ms' not in sample:
                raise ValueError('The held key did not record its steps')
            if thumbnails and 'thumbnails_ready_ms' not in sample:
                raise ValueError('Thumbnail launch did not record its completion')
            for key in ('request_to_creation_ms', 'create_process_return_ms'):
                value = launch.get(key)
                if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
                    raise ValueError(f'Invalid process launch timing: {key}')
                sample[key] = value
            sample['request_to_first_frame_ms'] = launch['request_to_creation_ms'] + sample['first_frame_ms']
            path.write_text(json.dumps(sample, indent=2), encoding='utf-8')
            collected[build].append(sample)
            order.append(labels[build])
            if identity(executables[build]) != originals[build]:
                raise RuntimeError('Executable changed during measurement')
    if [identity(path) for path in executables] != originals:
        raise RuntimeError('Executable changed during measurement')
    summaries = []
    for name, executable, samples in zip(labels, executables, collected):
        summary = summarize(name, executable, folder, samples)
        summary['launch_order'] = order
        (output / f'{name}-summary.json').write_text(json.dumps(summary, indent=2), encoding='utf-8')
        summaries.append(summary)
    return summaries


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('folder', help='Photo folder/file, or - for an empty window')
    parser.add_argument('label')
    parser.add_argument('--against', type=Path, help='Alternate launches with this baseline')
    parser.add_argument('--navigate', metavar='STEPS:DWELL_MS',
                        help='After the first photo, advance STEPS photos, pausing between them')
    parser.add_argument('--hold', type=int, metavar='STEPS',
                        help='After the first photo, hold the right arrow key for STEPS photos')
    parser.add_argument('--thumbnails', action='store_true',
                        help='Keep running until the visible thumbnails have loaded')
    args = parser.parse_args(argv)
    for summary in measure(args.exe, None if args.folder == '-' else Path(args.folder),
                           args.label, against=args.against, navigate=args.navigate,
                           thumbnails=args.thumbnails, hold=args.hold):
        print(json.dumps({key: value for key, value in summary.items()
                          if key not in ('repeated_runs', 'launch_order')}, indent=2))


if __name__ == '__main__':
    main()
