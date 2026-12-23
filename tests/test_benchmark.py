import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import benchmark


def trace(entry=10, ui=15, renderer=100, before=102, frame=120):
    return dict(main_enter_ms=entry, ui_created_ms=ui, renderer_ready_ms=renderer,
                before_render_ms=before, first_frame_ms=frame)


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        root = Path(__file__).resolve().parents[1] / '.codex/tmp/benchmark-tests'
        root.mkdir(parents=True, exist_ok=True)
        temporary = tempfile.TemporaryDirectory(dir=root)
        self.folder = Path(temporary.name).resolve()
        assert self.folder.is_relative_to(root.resolve())
        self.addCleanup(temporary.cleanup)
        self.exe = self.folder / 'viewer.exe'
        self.exe.write_bytes(b'candidate one')
        self.other = self.folder / 'baseline.exe'
        self.other.write_bytes(b'candidate two')
        self.output = self.folder / 'results'

    def test_stages_use_each_sample_and_separate_initial_run(self):
        samples = [trace(frame=500), trace(ui=20, renderer=100),
                   trace(ui=10, renderer=200), trace(ui=15, renderer=150)]
        samples[2].update(before_render_ms=202, first_frame_ms=220)
        samples[3].update(before_render_ms=152, first_frame_ms=170)
        samples = [dict(sample, **benchmark.derive_stages(sample)) for sample in samples]
        result = benchmark.summarize('test', self.exe, None, samples)
        self.assertEqual(result['initial_run']['first_frame_ms'], 500)
        self.assertEqual(result['first_frame_ms']['median'], 170)
        self.assertEqual(result['ui_to_renderer_ms']['median'], 135)
        self.assertEqual(result['exe_sha256'], hashlib.sha256(b'candidate one').hexdigest())
        self.assertEqual(result['exe_bytes'], len(b'candidate one'))

    def test_navigation_is_passed_to_the_launch_and_required_in_its_report(self):
        launches = []

        def runner(args, cwd, env, timeout):
            launches.append((env.get('GLINT_BENCH_NAV'), timeout))
            sample = dict(trace(), first_photo_frame_ms=150, nav_median_ms=5.0)
            Path(env['GLINT_BENCH']).write_text(json.dumps(sample), encoding='utf-8')
            return dict(request_to_creation_ms=1, create_process_return_ms=2)

        result = benchmark.measure(self.exe, self.folder, 'browse', output=self.output,
                                   repetitions=2, runner=runner, navigate='3:400')
        self.assertEqual(launches, [('3:400', 90)] * 2)
        self.assertEqual(result[0]['nav_median_ms']['median'], 5.0)

    def test_navigation_without_steps_recorded_or_a_folder_is_rejected(self):
        def runner(args, cwd, env, timeout):
            sample = dict(trace(), first_photo_frame_ms=150)
            Path(env['GLINT_BENCH']).write_text(json.dumps(sample), encoding='utf-8')
            return dict(request_to_creation_ms=1, create_process_return_ms=2)

        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, self.folder, 'browse', output=self.output,
                              repetitions=2, runner=runner, navigate='3:400')
        for folder, navigate in [(None, '3:400'), (self.folder, '0:400'), (self.folder, 'x')]:
            with self.subTest(navigate=navigate), self.assertRaises(ValueError):
                benchmark.measure(self.exe, folder, 'browse', output=self.output,
                                  repetitions=2, runner=runner, navigate=navigate)

    def test_a_held_key_is_requested_and_required(self):
        steps = []

        def runner(args, cwd, env, timeout):
            steps.append(env.get('GLINT_BENCH_HOLD'))
            sample = dict(trace(), first_photo_frame_ms=150)
            if len(steps) <= 2:
                sample['hold_step_ms'] = 34.0
            Path(env['GLINT_BENCH']).write_text(json.dumps(sample), encoding='utf-8')
            return dict(request_to_creation_ms=1, create_process_return_ms=2)

        def measure(folder, **options):
            return benchmark.measure(self.exe, folder, 'hold', output=self.output,
                                     repetitions=2, runner=runner, **options)

        self.assertEqual(measure(self.folder, hold=40)[0]['hold_step_ms']['median'], 34.0)
        self.assertEqual(steps, ['40', '40'])
        with self.assertRaises(ValueError):
            measure(self.folder, hold=40)
        for folder, options in [(None, {'hold': 4}), (self.folder, {'hold': 0}),
                                (self.folder, {'hold': 4, 'navigate': '3:0'})]:
            with self.subTest(options=options), self.assertRaises(ValueError):
                measure(folder, **options)

    def test_thumbnail_timing_is_requested_and_required(self):
        recorded = []

        def runner(args, cwd, env, timeout):
            recorded.append((env.get('GLINT_BENCH_THUMBNAILS'), timeout))
            sample = dict(trace(), first_photo_frame_ms=150, thumbnails_ready_ms=400.0)
            if len(recorded) > 2:
                del sample['thumbnails_ready_ms']
            Path(env['GLINT_BENCH']).write_text(json.dumps(sample), encoding='utf-8')
            return dict(request_to_creation_ms=1, create_process_return_ms=2)

        result = benchmark.measure(self.exe, self.folder, 'thumbs', output=self.output,
                                   repetitions=2, runner=runner, thumbnails=True)
        self.assertEqual(recorded, [('1', 90)] * 2)
        self.assertEqual(result[0]['thumbnails_ready_ms']['median'], 400.0)
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, self.folder, 'thumbs', output=self.output,
                              repetitions=2, runner=runner, thumbnails=True)
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, None, 'thumbs', output=self.output,
                              repetitions=2, runner=runner, thumbnails=True)
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, self.folder, 'thumbs', output=self.output,
                              repetitions=2, runner=runner, thumbnails=True, navigate='3:0')

    def test_invalid_or_missing_timestamps_are_rejected(self):
        for field, value in [('main_enter_ms', -1), ('ui_created_ms', 9),
                             ('renderer_ready_ms', float('nan')),
                             ('before_render_ms', float('inf')),
                             ('first_frame_ms', True)]:
            sample = trace()
            sample[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                benchmark.derive_stages(sample)
        sample = trace()
        del sample['renderer_ready_ms']
        with self.assertRaises(ValueError):
            benchmark.derive_stages(sample)
        with self.assertRaises(ValueError):
            benchmark.derive_stages(dict(trace(), first_photo_frame_ms=119))
        self.assertEqual(benchmark.derive_stages(dict(trace(), first_photo_frame_ms=150))['first_photo_after_window_ms'], 30)

    def test_paired_runs_alternate_order_and_clear_stale_output(self):
        self.output.mkdir()
        (self.output / 'pair-00.json').write_text('{"stale":true}')
        calls = []

        def runner(args, *, cwd, env, timeout):
            path = Path(env['GLINT_BENCH'])
            self.assertFalse(path.exists())
            self.assertNotIn('GLINT_SELF_TEST', env)
            self.assertEqual(env['GLINT_BENCH_EMPTY'], '1')
            self.assertEqual(timeout, 20)
            calls.append(Path(args[0]).name)
            path.write_text(json.dumps(trace()))
            return {'request_to_creation_ms': 2, 'create_process_return_ms': 4}

        with patch.dict(os.environ, {'GLINT_SELF_TEST': '1'}):
            result = benchmark.measure(self.exe, None, 'pair', against=self.other,
                                       output=self.output, repetitions=3, runner=runner)
        self.assertEqual(calls, ['viewer.exe', 'baseline.exe', 'baseline.exe',
                                 'viewer.exe', 'viewer.exe', 'baseline.exe'])
        self.assertEqual(len(result), 2)
        self.assertEqual(result[0]['request_to_first_frame_ms']['median'], 122)
        self.assertTrue((self.output / 'pair-against-summary.json').exists())

    def test_missing_output_cannot_reuse_previous_success(self):
        self.output.mkdir()
        path = self.output / 'missing-00.json'
        path.write_text(json.dumps(trace()))
        summary = self.output / 'missing-summary.json'
        summary.write_text('{"stale":true}')
        with self.assertRaises(FileNotFoundError):
            benchmark.measure(self.exe, None, 'missing', output=self.output, repetitions=2,
                              runner=lambda *args, **kwargs: {})
        self.assertFalse(summary.exists())

    def test_photo_runs_clear_empty_flag_and_require_photo_marker(self):
        def runner(args, *, cwd, env, timeout):
            self.assertEqual(args[1], str(self.folder))
            self.assertNotIn('GLINT_BENCH_EMPTY', env)
            Path(env['GLINT_BENCH']).write_text(json.dumps(trace()))
            return {'request_to_creation_ms': 0, 'create_process_return_ms': 1}
        with patch.dict(os.environ, {'GLINT_BENCH_EMPTY': '1'}), self.assertRaises(ValueError):
            benchmark.measure(self.exe, self.folder, 'photo', output=self.output,
                              repetitions=2, runner=runner)

    def test_changed_executable_is_rejected(self):
        def runner(args, *, cwd, env, timeout):
            self.exe.write_bytes(b'changed executable')
            Path(env['GLINT_BENCH']).write_text(json.dumps(trace()))
            return {'request_to_creation_ms': 0, 'create_process_return_ms': 1}
        with self.assertRaises(RuntimeError):
            benchmark.measure(self.exe, None, 'changed', output=self.output,
                              repetitions=2, runner=runner)

    def test_bad_label_and_same_binary_comparison_fail_before_launch(self):
        for label in ['../escape', '', 'a/b']:
            with self.subTest(label=label), self.assertRaises(ValueError):
                benchmark.measure(self.exe, None, label, output=self.output)
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, None, 'same', against=self.exe, output=self.output)
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, None, 'one', output=self.output, repetitions=1)

    def test_invalid_launch_timing_is_rejected(self):
        def runner(args, *, cwd, env, timeout):
            Path(env['GLINT_BENCH']).write_text(json.dumps(trace()))
            return {'request_to_creation_ms': float('nan'), 'create_process_return_ms': 1}
        with self.assertRaises(ValueError):
            benchmark.measure(self.exe, None, 'invalid', output=self.output,
                              repetitions=2, runner=runner)

    def test_other_binary_changed_after_its_last_launch_is_rejected(self):
        calls = []
        def runner(args, *, cwd, env, timeout):
            calls.append(args)
            if len(calls) == 4:
                self.other.write_bytes(b'changed after its final sample')
            Path(env['GLINT_BENCH']).write_text(json.dumps(trace()))
            return {'request_to_creation_ms': 0, 'create_process_return_ms': 1}
        with self.assertRaises(RuntimeError):
            benchmark.measure(self.exe, None, 'changed', against=self.other,
                              output=self.output, repetitions=2, runner=runner)

    def test_command_line_forwards_empty_and_photo_targets(self):
        with patch.object(benchmark, 'measure', return_value=[]) as measure:
            benchmark.main([str(self.exe), '-', 'cli', '--against', str(self.other)])
            measure.assert_called_once_with(self.exe, None, 'cli', against=self.other, navigate=None,
                                             thumbnails=False, hold=None)
        with patch.object(benchmark, 'measure', return_value=[]) as measure:
            benchmark.main([str(self.exe), str(self.folder), 'cli'])
            measure.assert_called_once_with(self.exe, self.folder, 'cli', against=None, navigate=None,
                                             thumbnails=False, hold=None)


if __name__ == '__main__':
    unittest.main()
