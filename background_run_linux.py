"""Run a GUI process in a GNOME session of its own, on an X server without a screen."""
import os
import signal
import subprocess
import sys
import tempfile
import time

SCREEN = '1920x1080x24'
# Without the services of the desktop, which only cost time and watch files.
BUS = '''<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
'''


def run(args, *, cwd, env, timeout=60):
    with tempfile.TemporaryDirectory(prefix='glint-gui-') as home:
        env = dict(env, HOME=home, XDG_RUNTIME_DIR=f'{home}/run', XDG_CACHE_HOME=f'{home}/cache',
                   XDG_DATA_HOME=f'{cwd}/data', XDG_SESSION_TYPE='x11', XDG_CURRENT_DESKTOP='GNOME',
                   LIBGL_ALWAYS_SOFTWARE='1', GSETTINGS_BACKEND='memory')
        for name in ('GNOME_SHELL_SESSION_MODE', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET',
                     'DBUS_SESSION_BUS_ADDRESS', 'XAUTHORITY', 'SESSION_MANAGER'):
            env.pop(name, None)
        os.mkdir(env['XDG_RUNTIME_DIR'], 0o700)
        bus = f'{home}/bus.conf'
        with open(bus, 'w') as file:
            file.write(BUS)
        reader, writer = os.pipe()
        server = subprocess.Popen(['Xvfb', '-displayfd', str(writer), '-screen', '0', SCREEN, '-nolisten', 'tcp'],
                                  pass_fds=[writer], stderr=subprocess.DEVNULL)
        os.close(writer)
        try:
            with os.fdopen(reader) as number:
                env['DISPLAY'] = ':' + number.readline().strip()
            if env['DISPLAY'] == ':':
                raise RuntimeError('Xvfb did not start')
            session = subprocess.Popen(['dbus-run-session', f'--config-file={bus}', '--', sys.executable, __file__, *map(str, args)],
                                       cwd=cwd, env=env, start_new_session=True)
            try:
                code = session.wait(timeout)
            except subprocess.TimeoutExpired:
                raise TimeoutError('Background GUI test timed out') from None
            finally:
                # Also ends what the desktop started, which is in the same group.
                try:
                    os.killpg(session.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                session.wait()
            if code:
                raise subprocess.CalledProcessError(code, args)
        finally:
            server.kill()
            server.wait()


# The overview that GNOME starts with keeps the keyboard from windows, and the pointer waits in the middle of the
# screen, where it would touch them.
PREPARE = """
if (!Main.layoutManager._startingUp) {
    Main.overview.hide();
    imports.gi.Clutter.get_default_backend().get_default_seat().warp_pointer(global.screen_width - 1, global.screen_height - 1);
}
!Main.layoutManager._startingUp && !Main.overview.visible;
"""


def ready():
    answer = subprocess.run(['gdbus', 'call', '--session', '--dest', 'org.gnome.Shell', '--object-path',
                             '/org/gnome/Shell', '--method', 'org.gnome.Shell.Eval', PREPARE],
                            capture_output=True, text=True)
    return answer.stdout.strip() == "(true, 'true')"


def inside(args):
    # The real one would tell this GNOME when the session of the user is locked, and be told in turn.
    os.environ['DBUS_SYSTEM_BUS_ADDRESS'] = os.environ['DBUS_SESSION_BUS_ADDRESS']
    with open(os.path.join(os.environ['HOME'], 'desktop.txt'), 'w') as log:
        subprocess.Popen(['gnome-shell', '--x11', '--unsafe-mode'], stdout=log, stderr=log)
    deadline = time.monotonic() + 30
    while not ready():
        if time.monotonic() > deadline:
            raise TimeoutError('GNOME did not start')
        # GNOME finishes starting once it has nothing to do, so asking often would hold it up.
        time.sleep(1)
    # How soon a key held down repeats, in milliseconds, and then how often in a second.
    subprocess.run(['xset', 'r', 'rate', '100', '25'], check=True)
    return subprocess.run(args).returncode


if __name__ == '__main__':
    sys.exit(inside(sys.argv[1:]))
