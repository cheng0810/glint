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

This changes the timing of unsupported-driver failure. It is appropriate for
this single-renderer application; review the patch before adding other renderer
fallbacks or upgrading Slint. Do not edit Cargo's shared package cache.
