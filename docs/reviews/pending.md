# Pending review findings

Found by independent reviews of the Linux port on branch `linux-port`, with base `e4150b4` unless noted. Those without another note are open and wait for a decision.

| ID | Priority | Where | When and what | Suggested remedy | Why deferred |
| --- | --- | --- | --- | --- | --- |
| LINUX-1 | P3 | `src/linux/window_state.rs`, `largest_monitor` | Under Wayland the first photo waits for a connection to the X server, which some desktops start only then. The delay was not measured. | Ask Wayland for the monitors, or decode without waiting | Belongs to the Wayland step |
| LINUX-2 | P3 | `src/window_state.rs`, `Tracker::update` | Under Wayland the window's position cannot be read, so its size and maximized state are not saved either. | Save the size without a position | Belongs to the Wayland step |
| LINUX-3 | P3 | `src/hand_over.rs`, `perform` | Setting the desktop picture writes `wallpaper.jpg` to the settings folder before Linux refuses it. | Implement it, or refuse first | Goes away once Linux can do it |
| LINUX-4 | P3, resolved | `src/linux/x11.rs` | The early window and Glint's own could differ in scale. | | The early window was removed from Linux |
| LINUX-5 | decision | `docs/architecture.md` | It describes Glint as a Windows application and does not mention the port. | Link `docs/linux.md` once the port is merged | The branch is not released |
| LINUX-6 | P3 | `src/opening.rs`, `install` | On an X11 touch screen, winit sends a pointer movement before the first touch. In full screen with faded controls, that shows them, and the tap then presses a control that was not visible yet. Found by reading, on the merge of `2ee4e89` into `67822e2`; not reproduced. | Ignore a pointer movement that a touch follows | Needs a touch screen to test |
