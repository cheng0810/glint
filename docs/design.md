# Design

How Glint looks, and why. Read this before changing anything in `ui/`.

## Shared rules

Glint, a photo viewer, and Glissade, a video player, are one series and both follow this section. A pull request only needs to change one of the two repositories. The maintainer keeps the other in step.

### Principles

- Both programs are translucent glass around one photo or film. Glint is the light of morning, Glissade the light of dusk.
- Shapes, sizes and behavior are shared. Colors come from the icon of each program.
- Let the layout explain. Add no secondary labels or descriptions that the layout already makes clear.
- Nothing may make the photo or film smaller, delay opening it, or need an extra click for something that took one before.

### What color means

| Look | Meaning | Where |
| --- | --- | --- |
| Gray (`hover`, `pressed`) | The pointer is here | Everything that can be clicked |
| One soft color (`selected`) | This is chosen | Strips, tabs, sorting, tools, toggled buttons |
| One clear color (`value`) | This was set to a value, or has the keyboard | Sliders, keyboard outline |
| Gradient | The light of the icon | The switch, the main button and the timeline of Glissade, nothing else |

### States

- **Normal:** a button on glass shows only its icon or words, without background, border or shadow.
- **Pointer over it:** `hover`. **Held down:** `pressed`. Both fade within 120 ms.
- **Selected:** `selected` with `selected-text`. Under the pointer it deepens to `selected-hover` and never loses its color.
- **Disabled:** 36% opacity, with no reaction to the pointer.
- **Keyboard:** a 2 px ring in `value` with a 2 px gap around the control, on buttons and sliders only after Tab, and on a text field whenever it is typed in. Enter presses what has it, and all other keys do what they do without it.

### Text

- **Font:** Segoe UI for Latin letters and digits, Microsoft JhengHei UI for Chinese. Both are part of Windows and neither is packaged. Windows chooses for characters that they do not have, and in place of a font that is missing.
- **Text written on a picture:** the same two in the weight below bold, Segoe UI Semibold and bold Microsoft JhengHei UI, on one baseline.
- **Icons:** Segoe MDL2 Assets. What it does not have is drawn in the same thin line.
- **Languages:** Traditional Chinese and English. The settings offer 自動, 中文 and English, in this order. 自動 follows Windows and is the default. A choice applies at once, without a restart.

### Words

- The same thing has the same name everywhere: 設定, 全螢幕 and 離開全螢幕, 復原, 語言, 自動檢查更新.
- A button is named after what it does. An entry that asks for something more before it acts ends in …, one character.
- Shortcuts are written without spaces, as in Ctrl+O.
- A message says what happened, and an error also why. It has no final period.
- English is written in sentence case. Names stand in 「」 in Chinese.
- Sizes are written as 1920 × 1080, facts are separated by · and times are 1:05, with hours only when there are some.

### Keys

- `Ctrl+O` opens, `Ctrl+,` opens and closes the settings, `F11` is full screen, `Ctrl+Z` undoes. Where a program has no such function, the key stays unused.
- `Esc` closes what lies on top, one thing at a time.
- `Tab` reaches every button, list row and field, and only those of a dialog while one is open. What a key of its own already does, such as the arrows for the thumbnails and the timeline, needs none. In a menu, `Tab` and the up and down arrows move, and `Enter` chooses.
- A click gives the keyboard back to the picture. After `Tab`, a control keeps it until it is gone or `Esc` is pressed.

### Window

- **Title:** the name of the file and then the program, as in lake.jpg — Glint, and only the program where nothing is open.
- **Title bar:** 32 px high, with the three buttons of Windows, 46 px wide each. A right-click opens the menu of the window. Full screen hides it.
- **One look:** the light or dark mode of Windows does not change it.
- **First start:** nothing is asked. Every setting has a default.

### Motion

- Fades of color take 120 ms, movements within a control 180 ms, ease-out. What takes the place of something else fades within 150 ms.
- With animations off in Windows, everything is there at once.

### Taking something back

- What can be undone happens at once, and its message offers 復原.
- What cannot be undone asks first. In the settings the button itself does: it turns into 確定清除？ in `danger`, and only the second press clears.

### Shapes

| Element | Shape |
| --- | --- |
| Bars, strips, switches, messages, tooltips, buttons | Capsule: the radius is half the height |
| Panels and dialogs | 24 to 26 px radius |
| Menus | 22 px radius, rows 12 px |

### Components

- **Toolbar:** one glass capsule. Bars in the same row have the same height.
- **Strip:** for two or three choices, and for tabs. A `track` capsule in which the chosen part has the `selected` color.
- **Switch:** for on and off, 46 × 24 px. The bead moves from x 6 to x 27 px and grows from 10 to 14 px in 180 ms, ease-out, and the light fades in with it. Each program draws its own light.
- **Slider:** a 4 px track and a white 16 px knob. The `value` color runs from the zero point to the knob, so a slider at zero has no color. A zero in the middle has a small mark. Beside it are a rounded number field that can be typed in and, once it was changed, a reset icon without background.
- **Main button:** at most one in a view, for the most likely action. Its gradient runs towards gold on the right, with dark words. When the pointer arrives, its colors flow from left to right through one mirrored cycle and end as they began, in about 2.5 s. It does not repeat while the pointer stays, and it does not move when animations are off in Windows.
- **Other buttons of a dialog:** a `quiet` background without border or shadow. Words that discard something are in `danger`.
- **Menu:** every row has an icon, its words, and its shortcut in `text-faint` on the right. It stays 8 px inside the window, and a click outside only closes it.
- **Settings:** a panel in the upper right corner that does not dim what is behind it. Every change applies at once. A cross, `Esc` or `Ctrl+,` closes it. There is no Done button.
- **Order of settings:** the language first, then what is used and seen most, where files go, the default program, updates and the version. Clearing a history is last, because it cannot be undone. With tabs, 一般 is the first one, followed by what the program does and then the keys.
- **Dialog:** in the middle over a dimmed window, only when an answer is needed before going on. It has 24 px of padding, a title of 20 px and buttons of 38 px, with the main button at the far right and 取消 to its left. `Esc` cancels, and a click outside does nothing.
- **Message:** a 44 px capsule with its words on the left and at most one action on the right in `action`. It leaves by itself: after 5 seconds, 7 with something to undo and 10 for a newer version. The time stands still while the pointer is on it or its action has the keyboard.
- **Tooltip:** a 28 px capsule after the pointer rests for 0.4 s, with the shortcut behind the words in `text-faint`. Above the control where there is room, otherwise below. Every button without visible words has one.

### Panels, updates and what is kept

- **One at a time:** opening a panel or menu on the right closes the one that is there.
- **Updates:** looked for once a day at most, after the photo or film is shown, and never while 自動檢查更新 is off. Nothing is downloaded before it is asked for. The message comes once for every version, and then the first row of the menu offers it.
- **Kept between runs:** the size and place of the window, the settings and the history, on this computer only.

### Start screen

What is shown before there is a photo or film. A program that opens neither has no start screen.

- **Scene:** the icon fills the window, with one glass card in the middle and no toolbar.
- **Card:** the main button with the settings on its right, and one line about the other ways to open something. What could not be opened is said above the main button in 16 px, and nowhere else.
- **Last opened:** below a line, in rows of one style. Under the pointer, or with the keyboard, a round button with a cross of 11 px takes one off the list, which can be undone. How many there are depends on the height of a row, so that the smallest window has room. The whole history is cleared in the settings, which ask once more.
- **Settings:** fade in within 150 ms. If they need the room of the card, it fades out meanwhile and comes back after them. Over a photo or film they are there at once.
- **Right-click:** a short menu to open something, for full screen and for the settings.
- **Opening something else later:** a button at the upper left, first in the toolbar, or in the title bar where there is no toolbar. The start screen has only its main button.

### Do not

- Use white, or a color of its own, for something that is selected.
- Let the pointer look like a selection.
- Give buttons on glass their own background, border or shadow, or put a circle inside a circle.
- Add a gradient or glow anywhere else.
- Move anything by itself. Movement answers the pointer or a change.
- Put words on a color with less than 4.5:1 contrast.

## Glint

### Font

The shared fonts, with Microsoft JhengHei UI when the interface is Chinese. If Segoe UI is missing, Arial comes next. Text typed on a photo looks the same in every language of the interface and in the saved file.

### Colors

| Name | Value |
| --- | --- |
| Glass | `155deg, #fbfcff, #eef2f9`, translucent over the photo |
| `text` | `#30415a` |
| `text-faint` | `#546279` |
| `hover` | `#2a4a7a16` |
| `pressed` | `#2a4a7a2b` |
| `selected` | `#c5daf6` |
| `selected-hover` | `#b3cdf1` |
| `selected-text` | `#2b4a74` |
| `value` | `#5a9bec` |
| `action` | `#1b66cc` |
| `track` | `#5b708a22` |
| `quiet` | `#5b708a1f` |
| `danger` | `#b42318` |
| Main button | `90deg, #a9cdfb 0%, #cfe0f8 45%, #f3ead8 75%, #ffe3ae 100%`, words `#24446f` |

**Switch:** the sky of dawn, `90deg, #3085ef 0%, #8fb8f0 55%, #ffcf86 100%`, with a `#2a5fc48c` border, and a sun as the bead, `#fff3c4` with a `#ffe59acc` glow. Off, it is `#cdd5e1` with a white bead.

### Sizes

Toolbar buttons are 38 px high in a 50 px bar. Menu rows are 30 px high.

### Only in Glint

- **Start screen:** the sunrise of the icon fills the window. The card lists the last four folders. The sun is beside the card, never behind it. The toolbars come with the first photo. A launch that opens a photo does not show this screen.
- **Photo:** 14 px round corners while it is shown smaller than it is. From 100% on they are square, so that no pixel is missing, and also once it is larger than its space.
- **Buttons on the photo**, such as previous and next, keep one glass circle, because icons alone would be lost on a photo. Under the pointer the circle brightens instead of turning gray.
- **Thumbnail strip:** no boxes and no arrows of its own. The current photo is larger, 74 × 60 px instead of 58 × 50 px, with a short `#8fbbf3` line under it. A photo under the pointer grows slightly. Selected photos keep their blue check.
- **Selection:** nothing of it shows while nothing is selected. A selected photo has a round blue check in its corner, and the photos selected last lie on a small neat pile at the bottom left with their number. The pile opens a view of only those photos, with the actions for all of them at the top right. It is no album: there is no view of the whole folder.
- **The photo menu** is about the photo on screen alone. In the editor a right-click opens a short one: about the mark under the pointer, or else about the photo.
- **Holding:** the left button held for 200 ms in the middle of a reduced photo shows it at 100% at once, without an animation. Letting go, a key, another button, another photo and a window that is left all bring the earlier view back. At the sides, a press of any length changes the photo.
- **Full screen:** the controls and the pointer fade in 300 ms after the pointer has rested for 1.2 s, and return in 120 ms, or both at once if Windows has animations turned off. The photo keeps its size and place. Moving the mouse, a touch, `Tab`, a menu, a panel or work on files brings them back; changing photos does not. They stay while the pointer is on one of them, the zoom slider is held, one has the keyboard, something is typed, or a menu, dialog or panel is open. What tells the state of the photo, such as its check mark, and messages stay in sight.
- **Bottom line:** 11 px words without a bar. What is on the right takes only the room it needs, the progress of an export right beside the number of the photo. The number shows that it can be clicked only under the pointer. It is typed in its own place, in a 24 px field, and what is wrong with it is said to its left.
- **Messages** are at the bottom in the middle, above the thumbnails.
- **Pens** in the editor rise when they are chosen and get no background. The other tools use `selected`.
- **Eraser:** in place of the pointer, a 32 px circle whose edge is how far it reaches. What it would remove is drawn at 35%.
- **Color palette:** the colors and the sliders that show them are not restyled, because they show color itself.
- **Zoom:** the button that shows the whole photo is called 符合視窗 in Chinese and Fit in English.
- **The photo information panel** closes while the settings are open, because both are on the right.
