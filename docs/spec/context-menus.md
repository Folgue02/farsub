# Context menus

- Right-click opens a context menu in the editor, sidebar (selects the row first), editor
  tabs, terminal and console. **Shift+F10** or the **Menu** key opens the same menu for
  the focused area at the cursor/selected row.
- Items are data: `[context.editor|sidebar|tab|terminal|console] items = [...]` in
  `menus.toml` (command ids, `"-"` separators); user files override per section.
- Keyboard: arrows move, Enter runs, a letter runs the item starting with it, Esc or a
  click outside closes. Disabled items are dimmed and skipped; items that apply only to some targets (Open This
  Project in New Window, for project files; Pin / Unpin Tab; Move Terminal into Editor
  Area / to Panel) are left out instead; a terminal tab's menu also leaves out the items
  that apply only to files, and separators left
  next to each other or at an end are dropped.
- It opens below the click, or above it when there's no room below. A menu taller than
  the window (a short window, zoomed in, many items) is as tall as the window and scrolls
  (decided 2026-12-14; its lower rows used to fall off the window): the wheel scrolls it,
  arrows at the top and bottom show there's more and scroll it while the pointer rests
  on them, and the keyboard keeps the selected item in view. Menu-bar dropdowns do the
  same, as tall as there's room below the menu bar; each opens scrolled to its top.
- The wheel over a popup or dialog is its own: the editor and the tab strip under it don't
  scroll (decided 2026-12-14; they did, being on the same layer as the popups).
- egui's own widget focus is never used: every key goes through the app's routing, so Tab
  never moves focus to (and Enter never "clicks") a menu-bar button.
- **Popups own the mouse** (decided 2026-11-18): a context menu, a menu bar dropdown,
  the completion list and the command palette take the mouse over their whole box (gaps
  and padding included); a dialog that dims the window (Keyboard Shortcuts, Language
  Servers, LSP Info, confirmations, the timer dialogs) takes it over the whole window.
  What's underneath doesn't react or show its cursor (no I-beam from the editor or
  terminal). The LSP hover popup is the exception: the mouse can move onto it to keep it
  open.
