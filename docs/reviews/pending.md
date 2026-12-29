# Pending review findings

Found by independent review of the first step of the Linux port, on branch `linux-port` with base `e4150b4`. All are open and wait for a decision.

| ID | Priority | Where | When and what | Suggested remedy | Why deferred |
| --- | --- | --- | --- | --- | --- |
| LINUX-1 | P3 | `src/window_state.rs`, `largest_monitor` | Under Wayland the first photo waits for a connection to the X server, which some desktops start only then. The delay was not measured. | Ask Wayland for the monitors, or decode without waiting | Belongs to the Wayland step |
| LINUX-2 | P3 | `src/window_state.rs`, `Tracker::update` | Under Wayland the window's position cannot be read, so its size and maximized state are not saved either. | Save the size without a position | Belongs to the Wayland step |
| LINUX-3 | P3 | `src/hand_over.rs`, `perform` | Setting the desktop picture writes `wallpaper.jpg` to the settings folder before Linux refuses it. | Implement it, or refuse first | Goes away once Linux can do it |
| LINUX-4 | P3 | `src/linux/x11.rs`, `Display::scale` | winit reads the scale from XSETTINGS before `Xft.dpi`; the early window reads only the latter. Where they differ, the photo jumps when Glint's window takes over. | Read XSETTINGS first | Needs a test on a scaled display |
| LINUX-5 | decision | `docs/architecture.md` | It describes Glint as a Windows application and does not mention the port. | Link `docs/linux.md` once the port is merged | The branch is not released |
