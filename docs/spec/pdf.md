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
- **The bar** at the bottom of the tab (decided 2026-12-17): ‹ previous page, the page
  number (click it and type one: Enter goes there, Esc leaves it; it's selected when
  clicked, so typing replaces it), "/ pages", › next page, then − zoom +, and Fit (fit
  the width). It's hidden when the pane is too narrow for it.
- **Outline:** Go to Symbol (Cmd+R) lists the PDF's outline (its bookmarks), indented by
  depth, with each entry's page; choosing one shows its heading near the top of the
  view. It opens on the section being read: the entry last chosen while the view hasn't
  moved since, else the last entry at or above the line a third of the way down. A PDF
  without an outline lists its pages instead. Named destinations and GoTo actions are
  followed; links to other files aren't.
- **Selecting text:** drag across text to select it (the view scrolls when dragging past
  its top or bottom); double-click selects a word, triple-click a line; a click clears
  it. The pointer is an I-beam over text. Select All (Cmd+A) selects the whole document.
  Copy (Cmd+C) copies the selection, with spaces between words and line breaks between
  lines (a blank line between pages). The text is read off each page in the background
  (pages in view as they're shown; the rest when a copy needs them), in the order the
  page draws it, which is reading order in most documents. Invisible text (the text
  layer of scanned pages) can be selected too. Text drawn as images or paths can't.
- The tab is titled with the file's name and has the file's icon. Its menu works as for
  any tab; Copy File Path, Reveal in Sidebar and Reveal in File Manager use the PDF.
  Typing and editing commands do nothing.
- A file changed on disk is read again (checked every second while the tab is shown),
  keeping the page and zoom. A file that can't be read, isn't a valid PDF or is
  password-protected shows why in the tab.
- Workspaces keep PDF tabs with their page and zoom.
- **Links** (decided 2026-12-18): a link to another place in the document jumps there
  (its line near the top of the view, like an outline entry); a web link (http, https,
  www., mailto) opens in the browser; other links (files, programs, other PDFs) aren't
  opened and say so. Over a link the pointer is a hand and a tooltip says where it goes
  ("Go to page 12", or the address). A page's links are read in the background with its
  text.
- **Jump Back** (Alt+-, or the mouse's back button over the page) returns to where the
  view was before the last link, outline entry or typed page number; repeated, further
  back (up to 100). With nothing left it goes back between files as usual. The bar's
  arrows and scrolling aren't jumps.
- Not yet: searching text, a sidebar outline, forms and annotations.
