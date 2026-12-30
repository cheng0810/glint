# Pending review findings

Found by independent reviews of the Linux port on branch `linux-port`, with base `e4150b4` unless noted. Those without another note are open and wait for a decision.

| ID | Priority | Where | When and what | Suggested remedy | Why deferred |
| --- | --- | --- | --- | --- | --- |
| LINUX-1 | P3, resolved | `src/linux/window_state.rs`, `largest_monitor` | Under Wayland the first photo waits for a connection to the X server, which some desktops start only then. The delay was not measured. | | Wayland no longer asks the X server; a larger window gets the whole photo |
| LINUX-2 | P3, resolved | `src/window_state.rs`, `Tracker::update` | Under Wayland the window's position cannot be read, so its size and maximized state are not saved either. | | The size and state are saved without a position |
| LINUX-3 | P3 | `src/hand_over.rs`, `perform` | Setting the desktop picture writes `wallpaper.jpg` to the settings folder before Linux refuses it. | Implement it | The menu entry is hidden on Linux |
| LINUX-4 | P3, resolved | `src/linux/x11.rs` | The early window and Glint's own could differ in scale. | | The early window was removed from Linux |
| LINUX-5 | decision | `docs/architecture.md` | It describes Glint as a Windows application and does not mention the port. | Link `docs/linux.md` once the port is merged | The branch is not released |
| LINUX-6 | P3 | `src/opening.rs`, `install` | On an X11 touch screen, winit sends a pointer movement before the first touch. In full screen with faded controls, that shows them, and the tap then presses a control that was not visible yet. Found by reading, on the merge of `2ee4e89` into `67822e2`; not reproduced. | Ignore a pointer movement that a touch follows | Needs a touch screen to test |
| LINUX-7 | P3 | `src/linux/recycle.rs`, `trash_for` | Found on base `3cb9f30` by reading. In a folder that is a bind mount of the same drive, deleting is refused, because the trash of the home folder looks reachable and is not. The photo stays. | Compare mounts instead of drives, with `statx` | Rare, and nothing is lost |
| LINUX-8 | P3 | `packaging/linux/install.sh` | Found on base `7669276`. Where `$XDG_DATA_HOME` or `$HOME` has an ampersand, a vertical bar or a backslash, `sed` writes a wrong or empty desktop entry. `--remove` still works. | Escape the paths before they are put in | Such paths are rare |
| LINUX-9 | P3 | `packaging/linux/package.sh` | Found on base `b12f59c`. With `CARGO_TARGET_DIR` outside the repository, the program names that folder. | Build packages to publish without it | The default folder is hidden |
| LINUX-10 | P3 | `packaging/linux/package.sh` | Found on base `b12f59c`. A space at the start of `RUSTFLAGS` stops the build. | Drop the empty first flag | Rare, and nothing wrong is built |
| LINUX-11 | P3 | `src/linux/text.rs`, `Writer::render` | Found on base `9addd14`. Marks far above the first line or below the last one are cut off, by 3 to 10 pixels with letters of 100 pixels in Thai, Arabic and Tibetan. The field looks the same while typing. | A margin above and below, as at the sides | Small, and none in Latin, Vietnamese, Chinese or Hindi |
