# Menus and keys

- macOS: native menu bar. Native shortcuts only come from global/editor bindings and each
  key combination is registered once (a sidebar-only binding must never capture a key
  while typing — e.g. Cmd+X always cuts text in the editor).
- macOS, **holding a menu shortcut** (decided 2026-11-20): the first press goes through
  the menu bar (its menu flashes); repeats while the key is held go straight to the
  window and run through the key bindings. Through the menu, each repeat flashed the
  menu and key repeat lagged (holding Cmd+X to cut line after line).
- Windows/Linux: in-window menu bar; F10 opens the in-window menus everywhere.
- **Opening and saving use the system's file dialogs** (decided 2026-11-15): Cmd+O = File
  › Open File…, File › Open Folder…, Project › Open Project… / Add Folder… / Save Project
  As…, and Save As (also Save on an untitled file). The typed prompt with Tab completion
  stays available as "File: Open Path… (type it)". Open Folder has no default key
  (Cmd+O used to open a folder or a file in one typed prompt).
- **No file chooser** (decided 2026-12-14): on Linux the dialogs come from the desktop
  portal (xdg-desktop-portal with a backend that has a file chooser, like -gtk or -kde),
  else from `zenity`. With neither, every request (open, save, add folder, install a
  package or grammar, search in a folder) asks for a typed path instead, in the prompt
  with Tab completion, titled "… (no system file chooser found)"; the console says once
  what to install. (Without the check the dialogs returned nothing, as if cancelled.)
- An Alt+letter (or digit) that no binding takes types nothing on Windows/Linux (decided
  2026-12-14: the system sends the plain letter there, so Alt+F used to type "f"). On
  macOS it types what Option composes ("ƒ"). AltGr characters still type.
- Cursor movement, selection and deletion are keymap commands (`move_word_left`,
  `select_to_line_end`, `delete_word_left`, … in `keymap.toml`) with platform defaults:
  macOS Option = word, Cmd = line/document, Ctrl+A/E = line start/end; Windows/Linux
  Ctrl = word, Ctrl+Home/End = document. Nothing about them is hard-coded.
- On macOS, Cmd and Ctrl are different keys in bindings (`Cmd+A` ≠ `Ctrl+A`); on
  Windows/Linux both mean Ctrl.
- Keymap viewer: Cmd+Shift+/ lists all bindings; user overrides in `keymap.toml`
  (`command = ""` unbinds, `platforms` limits), edited with Preferences: Key Bindings
  (File › Key Bindings…) beside the defaults; see [Editor](editor.md). File › Open Config
  Folder ("Preferences: Open FarSub's Config Folder") opens the folder holding them in a
  new window.
- **Every shortcut shown comes from the keymap** (decided 2026-11-16): menus, context
  menus, the palette, the find panel, the empty window's hints, the menu bar's hint and
  status messages. They show this platform's names ("Cmd" becomes Ctrl on Windows and
  Linux) and follow rebinding; a hint for an unbound command is left out. No key label is
  written into the code.
