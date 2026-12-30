# Glint startup patch

Upstream: Slint i-slint-backend-winit 1.18.1, obtained from the published crate.
Modified by the Glint project, then named PhotoViewer, on 2026-11-02.
Original sources and license notices are retained.

Glint uses only FemtoVG/OpenGL. Upstream's Windows preflight creates and
destroys a WGL window and context before creating the actual rendering context,
so that multi-renderer applications can choose another renderer early.

This application checks glCreateShader on the actual current context instead,
before FemtoVG loads any GL functions. Missing and Windows sentinel addresses
are rejected with the same unsupported-driver error. No driver capability check
is skipped. EGL can also validate the context it actually uses.

Modified files:
- renderer/femtovg.rs: remove the throwaway Windows probe call/module.
- renderer/femtovg/glcontext.rs: validate the actual context after make_current.
- winitwindowadapter.rs: turn off the window's DWM transitions before it is first
  shown, on 2026-12-25. Windows would fade it in for about 0.1 seconds. Glint turns
  them back on after the launch, so minimizing and maximizing are animated.

- lib.rs and renderer/femtovg/glcontext.rs: on Linux, the application can have the
  window before the driver is loaded, and keep back the driver's frames until they
  show the photo it has drawn there, on 2026-12-30 (`early_window`).

- winitwindowadapter.rs: a window without a frame gets none in full screen either,
  except on Windows, on 2026-12-30. Under X11, GNOME gave it a title bar instead of
  the full screen; under Wayland it came back 35 pixels lower each time.

This changes the timing of unsupported-driver failure. It is appropriate for
this single-renderer application; review the patch before adding other renderer
fallbacks or upgrading Slint. Do not edit Cargo's shared package cache.
