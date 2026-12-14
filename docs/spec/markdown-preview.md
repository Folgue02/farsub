# Markdown preview

Decided 2026-12-07.

- **Markdown: Open Preview** (Cmd+Shift+V; View › Markdown Preview) turns the current
  Markdown file's tab into its preview, in the same place, titled "Preview README.md"
  (decided 2026-12-14; it used to open as another tab beside the file). Running it again
  in the preview turns it back into the file, caret and scroll where they were, so the
  key toggles. The file's tab isn't offered by Reopen Closed File. A file with unsaved
  changes keeps its tab (closing it would lose them): the preview opens as a tab beside
  it, and the status bar says so. From a preview whose file is open in another tab
  (to the side, or with unsaved changes), it goes to that tab.
- **Markdown: Open Preview to the Side** (Cmd+Alt+V; View › Markdown Preview to the
  Side) shows the preview in the next column (adding one if the layout has fewer; from
  the last possible column, the one to the left). The file keeps focus, so typing
  updates the preview beside it.
- One preview per file: either command reuses it, moving it to where it was asked for.
- The preview renders the file's current text, unsaved edits included (re-read when the
  file changes). It shows headings, emphasis, lists, task lists, tables, block quotes,
  links (open in the browser), images (PNG, JPEG, GIF; relative paths from the file's
  folder) and code blocks with a copy button.
- It's a view tab, like a terminal tab or the pomodoro tab: read-only, typing and editing
  commands do nothing there. The workspace keeps it (decided 2026-12-14; a side preview
  used to come back as an empty column): the file it shows, its group and its place among
  the tabs. Restored, it links to its file's tab again if that's open.
- Its tab's right-click menu is a file tab's (decided 2026-12-14): Close Other Tabs and
  Close Tabs to the Right work there (and in terminal tabs), and Copy File Path, Reveal
  in Sidebar and Reveal in File Manager use the previewed file.
- It lives on its own (decided 2026-12-08): closing the file's tab leaves the preview
  open, showing the file as saved on disk and re-reading it when it changes there.
  Reopening the file links them again (live edits). Only an unsaved new file's preview
  closes with it, having nothing left to show.
- **Links** (decided 2026-12-13): a link to another Markdown file (relative to the
  previewed file, or a `file://` URL) opens that file in the same preview tab, retitled
  "Preview <name>"; `other.md#section` opens it at that heading. `#section` scrolls to a
  heading of the file (anchors as GitHub makes them: lowercase, punctuation dropped,
  spaces to dashes, repeats numbered -1, -2; top-level headings only). A link to another
  text file (a script, source, a config) opens it in an editor tab, as Open File would
  (decided 2026-12-14; it used to open in its own app), and the preview stays as it was.
  Anything else local (an image, a PDF, a folder) opens in its own app; a missing file says "No such file: …"; web links go
  to the browser. A followed file that's open in a tab is shown live from it, else from
  disk.
- **Breadcrumbs**: once a link has been followed, a bar above the text lists the files
  followed to get here, "README.md › docs/guide.md › docs/api.md" (paths relative to the
  project; hover for the full path). Clicking one goes back to it and drops the ones after
  it. Following a link always adds to the trail, also back to a file already in it. Each
  file keeps its own scroll position.
- Open Preview in a preview that followed links goes to the file it's showing now;
  running it on the original file again opens a new preview of it.
- Text can be selected with the mouse and copied with Cmd+C or Edit › Copy: in a preview
  tab the Copy (and Cut) command has the preview copy its selected text rather than the
  tab's empty buffer (on macOS the menu bar takes Cmd+C before the window sees the key,
  so the command is the only way it arrives). Paste and Select All do nothing there.
- Only for Markdown files (by language, else by extension: md, markdown, mdown, mkd);
  elsewhere the commands say "Markdown preview is for Markdown files".
- Drawn with the theme's colors, in a centered column at most ~860px wide, text two
  points larger than the editor font size and code in the editor font. Text is in the
  UI font (`ui_font`); bold text and headings down to `###` are in its bold face and
  also drawn brighter (pure white or black). egui has no bold of its own and its
  Markdown renderer only brightens bold text, so FarSub carries a copy of that renderer
  (`vendor/egui_commonmark_backend`, the change marked "FarSub" in `src/misc.rs`) that
  draws bold in the `bold` font family; a UI font without a bold face falls back to
  brightness only.
- Tables sit in a bordered frame: the header row is bold on a tinted band with a rule
  under it, every other body row after the first is striped, columns are 28px apart and
  follow the `:--`/`:-:`/`--:` alignment. A table wider than the column scrolls sideways.
  Cells keep code, emphasis, strikethrough and links. (Decided 2026-12-07:
  `egui_commonmark` draws tables with no gap between columns and a plain header, so
  top-level tables are drawn by FarSub; tables nested in lists or quotes still use its
  drawing.)
- The preview doesn't scroll along with the editor; each scrolls on its own.
- Rendering: the `egui_commonmark` crate. Characters the built-in proportional font lacks
  fall back to the monospace fonts (arrows and such); the code blocks' copy button icons
  (🗐, ✔) come from the bundled codicons, mapped to those characters.
