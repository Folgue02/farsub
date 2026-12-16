# PDF tabs

Decided 2026-12-16.

- Opening a PDF (from the sidebar, Goto Anything, File › Open, the command line, Reopen
  Closed File or a link in a Markdown preview) shows it in a tab of its own instead of
  refusing it as a binary file. A file counts as a PDF when its name ends in `.pdf` (any
  case) or it starts with `%PDF-`. Opening it again goes to its tab.
- Pages are rendered by hayro (pure Rust, no system library) in a background thread per
  open PDF: only the pages in view, plus one ahead and one behind, at the zoom and the
  screen's pixel density. Each page shows white until it arrives; after a zoom the old
  image is shown stretched until the sharp one comes. Very large zooms render at most
  4096 pixels on a page's longer side and stretch beyond that.
- The pages sit one under another, centered, on a dark backdrop. By default they fit the
  pane's width (following it when the pane is resized).
- **Scrolling:** the wheel, the scrollbar (drag the thumb or click the track), ↑/↓,
  Page Up/Down and Space, Home/End and Cmd+Home/End. ←/→ go to the previous or next
  page. When the pages are wider than the pane, Shift+wheel (or a horizontal wheel)
  scrolls sideways.
- **Zoom:** View: Zoom In / Zoom Out (Cmd+= / Cmd+-) and Cmd+wheel or a pinch over the
  pages zoom the PDF (25%–800%), not the editor font. View: Reset Zoom fits the width
  again. 100% is the printed size.
- **Go to page:** Goto Line (Ctrl+G) in a PDF tab asks for a page number.
- The status bar shows "Page 3 of 12" (the page a third of the way down the view) and
  the zoom, with "(fit width)" while fitting.
- The tab is titled with the file's name and has the file's icon. Its menu works as for
  any tab; Copy File Path, Reveal in Sidebar and Reveal in File Manager use the PDF.
  Typing and editing commands do nothing.
- A file changed on disk is read again (checked every second while the tab is shown),
  keeping the page and zoom. A file that can't be read, isn't a valid PDF or is
  password-protected shows why in the tab.
- Workspaces keep PDF tabs with their page and zoom.
- Not yet: selecting, copying or searching text, clickable links, the outline (table of
  contents), forms and annotations.
