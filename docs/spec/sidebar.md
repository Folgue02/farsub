# Sidebar

- **Dot files** (decided 2026-12-20): files and folders whose names start with a dot
  (`.env`, `.github`, `.gitignore`) are listed by default (`show_hidden_files = true`).
  A project hides them with `show_hidden_files = false` in its `[settings]` (the global
  config can too), and its exclude patterns still hide single names. The `.` key flips
  it for the window, and the session remembers that. `.git` is never listed.
- **Scrolling sideways** (decided 2026-12-19): names wider than the sidebar (long Java
  class names, deep folders) scroll into view sideways with a trackpad or Shift+wheel,
  up to the end of the widest row on screen. When nothing is too wide, it doesn't move,
  and when rows get narrower (a folder closes, the sidebar is widened) the view comes back
  so no space is left empty. Row highlights still span the whole width.
- Files and folders matched by `.gitignore` (and `.git/info/exclude`) are listed but
  **dimmed**, as in VS Code; everything inside an ignored folder counts as
  ignored. This works whether or not the folder is a git repository.
- **Slow (network) drives** (decided 2026-11-18, for Samba shares and other slow mounts):
  folders are listed in a background thread, one folder at a time as you open it, so
  the window never waits on the drive. A rebuild of the tree waits up to 60 ms in all for
  listings (a local folder is done by then, so it shows at once); a folder that takes
  longer shows a dim "loading…" after its name and fills in when it arrives. Refreshing
  (after saves and file operations) keeps the old entries on screen until the new
  listing is in. Revealing a file waits for the folders on the way. Each listing is one
  request to the drive: entry types come with the listing (only symlinks are looked up,
  to see whether they point at a folder), and the .gitignore files are read from the
  listed folder and its parents. A folder whose listing fails closes.
- **Changes made outside FarSub show up by themselves** (decided 2026-11-25): files and
  folders created, renamed or deleted by another program (a terminal, including FarSub's
  own, git, a build) appear in the open folders without a refresh, about 150 ms later;
  a burst of changes (a checkout, a build) lists each folder once. Only open folders are
  listed again; the old entries stay on screen until the new listing is in. A changed
  `.gitignore` refreshes the whole tree (what's dimmed can change below it). Reading a
  file is not a change, nor are new times or permissions (decided 2026-12-14: on Linux
  inotify reports reads, and listing a folder reads its `.gitignore`, so the tree
  refreshed itself without end, and folders wouldn't close since each refresh cut their
  closing short; a refresh now finishes a folder's closing). On macOS and
  Windows each project folder is watched as a whole; on Linux each open folder is
  watched on its own (watching a whole tree there costs one watch per subfolder).
  Folders that can't be watched (network drives often report nothing; the system's
  watch limit) still refresh when the window **regains focus**, and with Sidebar:
  Refresh (F5 or Shift+R in the sidebar).

- Every project folder is a top-level node. Keyboard: arrows/hjkl move and fold, Enter
  opens, Space marks, `a` (or Cmd+N) new, `r` rename/move, `c`/`x`/`p` copy/cut/paste,
  `D` duplicate, `y` copy path, `d`/Delete trash (asks), `.` hidden files.
- Renaming or moving (`r`, cut and paste) asks the running language servers what else
  has to change, and offers to update that code too (Java packages and imports, import
  paths): see [Language servers](language-servers.md).
- **New…** (Sidebar menu, the sidebar's right-click menu, `a`) makes a file or a folder
  in the selected folder (or the selected file's folder), decided 2026-12-17 (they used
  to be New File and New Folder). A name ending in `/` makes a folder (`docs/img/`);
  anything else a file, which opens (`src/util.rs`). Folders on the way that don't exist
  are made too. A name that exists says so and makes nothing. Old keymaps and menus
  naming `sidebar_new_file` or `sidebar_new_folder` get New.
- Hover highlight; folders open/close with a slide + rotating arrow animation.
- Rows react when the mouse button goes **down** (a folder opens/closes, a file is
  selected), not on release; double-click opens a file. Editor tabs, the bottom panel's
  tabs and the menu-bar titles also react on press (decided 2026-11-15, like VS
  Code). Buttons (a tab's ×, menu items, the find panel's and status bar's buttons) still
  act on release, so moving away before letting go cancels. A tab's × closes only if
  the press was on it too.
- **Opening a file reveals it** (decided 2026-11-16; `reveal_opened_file`, default on):
  opening a file to look at it (Goto Anything, File › Open, a Find in Files result, Go
  to Definition; also when it's already open) selects it in the sidebar, expanding its
  folders, and scrolls it into view. Focus stays in the editor. Files opened in the
  background (Replace in Files, LSP edits, restoring the session) and switching tabs
  don't move the sidebar. With the setting off, View: Reveal File in Sidebar still does
  it on demand.
- **No folder, no sidebar** (decided 2026-11-18): a window with no folder open (an empty
  window, the settings window, a project or session without folders) starts with the
  sidebar hidden, whatever `show_sidebar` or the last session says. Toggle Sidebar
  (Cmd+B) still opens it, showing "No folder open"; opening or adding a folder shows it,
  and removing the last folder hides it.
