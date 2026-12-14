# Goto Anything (Cmd+P)

- Lists the project's files, **excluding** gitignored files (in or outside a git
  repository), hidden files and the project's exclude patterns.
- The file list is read in the background the first time Goto Anything opens and kept.
  It's read again on the next open after the folder watcher reports files created,
  deleted or renamed (including by other programs), or after the sidebar refreshes
  (e.g. coming back to the window). (Decided 2026-12-07: the list used to be kept until
  the project changed, so files made outside FarSub showed in the sidebar but not here.)
- A project folder with `index = false` (decided 2026-11-18, for slow network folders)
  isn't read in the background: Goto Anything offers the files the sidebar has listed
  so far (open a folder in the sidebar to add its files), and the title says "unindexed
  folders: listed files only". Find in Files still searches it when asked (in the
  background).
- Each file is a two-line row: its icon, the file name larger and bold,
  and the path below it in a smaller dim font. Fuzzy-match characters are highlighted in
  both lines. Switch Open File uses the same rows.
- Every palette (Goto Anything, the Command Palette, symbols, themes…) shows up to 12
  rows (9 file rows). The wheel scrolls the list without moving the selection, and a
  thin bar at the right shows where you are (decided 2026-12-14; the list used to follow
  the selection only). Moving the selection with the keys brings it into view; typing
  starts again at the top.
