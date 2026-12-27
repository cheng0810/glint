"""Run a GUI process on an isolated Windows desktop without switching desktops."""
import ctypes as C
from ctypes import wintypes as W
import os
import subprocess
import uuid
import time


class STARTUPINFO(C.Structure):
    _fields_ = [
        ('cb', W.DWORD), ('lpReserved', W.LPWSTR), ('lpDesktop', W.LPWSTR),
        ('lpTitle', W.LPWSTR), ('dwX', W.DWORD), ('dwY', W.DWORD),
        ('dwXSize', W.DWORD), ('dwYSize', W.DWORD), ('dwXCountChars', W.DWORD),
        ('dwYCountChars', W.DWORD), ('dwFillAttribute', W.DWORD),
        ('dwFlags', W.DWORD), ('wShowWindow', W.WORD), ('cbReserved2', W.WORD),
        ('lpReserved2', C.c_void_p), ('hStdInput', W.HANDLE),
        ('hStdOutput', W.HANDLE), ('hStdError', W.HANDLE),
    ]


class PROCESS_INFORMATION(C.Structure):
    _fields_ = [('hProcess', W.HANDLE), ('hThread', W.HANDLE),
                ('dwProcessId', W.DWORD), ('dwThreadId', W.DWORD)]

class FILETIME(C.Structure):
    _fields_ = [('low', W.DWORD), ('high', W.DWORD)]

    def ticks(self):
        return (self.high << 32) | self.low


def run(args, *, cwd, env, timeout=60, unquoted=''):
    user = C.WinDLL('user32', use_last_error=True)
    kernel = C.WinDLL('kernel32', use_last_error=True)
    user.CreateDesktopW.argtypes = [W.LPCWSTR, C.c_void_p, C.c_void_p, W.DWORD, W.DWORD, C.c_void_p]
    user.CreateDesktopW.restype = W.HANDLE
    user.CloseDesktop.argtypes = [W.HANDLE]
    kernel.CreateProcessW.argtypes = [W.LPCWSTR, W.LPWSTR, C.c_void_p, C.c_void_p, W.BOOL,
                                    W.DWORD, C.c_void_p, W.LPCWSTR,
                                    C.POINTER(STARTUPINFO), C.POINTER(PROCESS_INFORMATION)]
    kernel.CreateProcessW.restype = W.BOOL
    kernel.WaitForSingleObject.argtypes = [W.HANDLE, W.DWORD]
    kernel.WaitForSingleObject.restype = W.DWORD
    kernel.GetExitCodeProcess.argtypes = [W.HANDLE, C.POINTER(W.DWORD)]
    kernel.TerminateProcess.argtypes = [W.HANDLE, W.UINT]
    kernel.CloseHandle.argtypes = [W.HANDLE]
    kernel.GetSystemTimePreciseAsFileTime.argtypes = [C.POINTER(FILETIME)]
    kernel.GetProcessTimes.argtypes = [W.HANDLE, C.POINTER(FILETIME), C.POINTER(FILETIME), C.POINTER(FILETIME), C.POINTER(FILETIME)]
    name = 'GlintTest_' + uuid.uuid4().hex
    desktop = user.CreateDesktopW(name, None, None, 0, 0x10000000, None)
    if not desktop:
        raise C.WinError(C.get_last_error())
    process = PROCESS_INFORMATION()
    try:
        startup = STARTUPINFO()
        startup.cb = C.sizeof(startup)
        startup.lpDesktop = 'winsta0\\' + name
        command = C.create_unicode_buffer(subprocess.list2cmdline([str(arg) for arg in args]) + unquoted)
        environment = C.create_unicode_buffer('\0'.join(f'{k}={v}' for k, v in sorted(env.items())) + '\0\0')
        requested = FILETIME()
        kernel.GetSystemTimePreciseAsFileTime(C.byref(requested))
        launch_time = time.perf_counter()
        if not kernel.CreateProcessW(str(args[0]), command, None, None, False, 0x400,
                                     environment, str(cwd), C.byref(startup), C.byref(process)):
            raise C.WinError(C.get_last_error())
        create_return_ms = (time.perf_counter() - launch_time) * 1000
        creation, exited, cpu_kernel, cpu_user = (FILETIME() for _ in range(4))
        if not kernel.GetProcessTimes(process.hProcess, C.byref(creation), C.byref(exited), C.byref(cpu_kernel), C.byref(cpu_user)):
            raise C.WinError(C.get_last_error())
        wait = kernel.WaitForSingleObject(process.hProcess, int(timeout * 1000))
        if wait != 0:
            kernel.TerminateProcess(process.hProcess, 124)
            kernel.WaitForSingleObject(process.hProcess, 5000)
            if wait == 0x102:
                raise TimeoutError('Background GUI test timed out')
            raise RuntimeError(f'Background process wait failed: {wait}')
        code = W.DWORD()
        if not kernel.GetExitCodeProcess(process.hProcess, C.byref(code)):
            raise C.WinError(C.get_last_error())
        if code.value:
            raise subprocess.CalledProcessError(code.value, args)
        return {
            'request_to_creation_ms': (creation.ticks() - requested.ticks()) / 10000,
            'create_process_return_ms': create_return_ms,
        }
    finally:
        if process.hThread:
            kernel.CloseHandle(process.hThread)
        if process.hProcess:
            kernel.CloseHandle(process.hProcess)
        user.CloseDesktop(desktop)


if __name__ == '__main__':
    import sys
    from pathlib import Path
    run([str(Path(sys.argv[1]).resolve()), *sys.argv[2:]], cwd=Path.cwd(), env=dict(os.environ))
