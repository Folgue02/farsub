# Completion (LSP)

- Opens automatically as a word is typed, from its first letter (decided 2026-12-20; it
  used to wait for 3), after a server trigger character, or with Ctrl+Space.
- **Nothing is selected when the list opens.** Ctrl+N / Ctrl+P select the next/previous
  item. On Windows/Linux these keys only navigate while the list is open (otherwise they are
  Cmd+N / Cmd+P = New File / Goto Anything). Mouse click selects and accepts.
- **Accepting inserts** (decided 2026-12-20): the item replaces the word up to the
  cursor; what's after the cursor stays (`getName` at `get|Value` gives `getNameValue`).
  It used to swallow the rest of the word too.
- **The list** (decided 2026-12-20): each row shows the kind icon, the name with its
  signature dim right after it (`jsonString(Object value)`), and where it comes from dim
  at the right end (`com.fasterxml.jackson.annotation`), from the server's
  `labelDetails`. The list is as wide as its rows, up to the editor's width; when they
  don't fit, the signature and then the name end in "…", and the origin is cut from the
  left (`…jackson.annotation`) or left out. Texts never overlap. When more items match
  than the 10 rows show, a thin scrollbar at the right edge says so, its thumb following
  the selection (it's only an indicator, like the command palette's).
- **The selected item's panel** (decided 2026-12-20): beside the list (under or over it
  when there's no room) the selected item's detail, highlighted as code, and its
  documentation, asked from the server (`completionItem/resolve`) when the list left
  them out. A detail that only repeats the row (`java.lang.String` for `String` from
  `java.lang`) isn't shown; with nothing else there is no panel. Nothing is selected
  when the list opens, so the panel appears with Ctrl+N / Ctrl+P.
- Enter / Tab accept the selected item. With nothing selected they behave normally
  (newline / indent) and close the list. Esc closes it. Arrow keys and Page Up/Down move
  the editor cursor and close the list. Typing more characters refilters the list and
  clears the selection again.
- **Typos and Backspace** (decided 2026-12-20): when nothing matches what was typed, the
  list hides but isn't dropped; deleting the typo shows it again. Deleting back to a
  shorter word than the list was asked for (e.g. Ctrl+Space at `sa`, then Backspace)
  asks the server again, since its list was only for the longer word; meanwhile what it
  sent is filtered. While the list is hidden, Esc and Ctrl+N / Ctrl+P do their usual
  work. Moving off the word, or typing a character that isn't part of a word, closes it.
- **Multi-line items** (fixed 2026-12-20): an item spanning several lines (jdtls's
  method stubs: `@Override`, the signature, the body) is written relative to where it
  goes. Each line after the first gets that line's indentation, and the item's own
  leading tabs (one level each) and spaces become the file's indentation (spaces or
  tabs). An item the server marks `insertTextMode` asIs goes in unchanged.
- **Partial lists** (fixed 2026-12-20): a server may send only some of the matches and
  say so (`isIncomplete`; jdtls stops at 50, so after `@` it lists 50 of the hundreds of
  annotations in a Spring project). While a list is partial, each typed or deleted
  character asks the server again instead of only filtering what it sent, so `@Id`
  finds `jakarta.persistence.Id`. Only the answer to the newest request is shown; a late
  answer to an older one is dropped.
- **Order** (decided 2026-12-19): items that start with what was typed come first, in
  the server's own order (`sortText`: it knows what fits here, so typing `UUI` in Java
  puts `java.util.UUID` before Jackson's and Hibernate's `UUID…` classes); the other
  items follow by how well they fuzzy-match.
- Accepting an item also makes its additional edits (a server's auto-import: a new `use`
  line, or an existing one rewritten). The cursor ends right after the completed text:
  lines added above it move it down, edits after it don't move it (fixed 2026-11-24).
- Each item shows a kind icon, then the label and detail (the server's `detail`, else its
  `labelDetails.description`, such as the module an auto-import comes from). The icons are VS Code's
  **Codicons** (decided 2026-11-18; CC BY 4.0, bundled as `runtime/fonts/codicon.ttf` and
  credited in Help › Licenses), picked per kind as VS Code does (method cube, variable,
  field, property, class, struct, interface, enum, namespace, keyword, snippet, file,
  folder…), colored by group: purple callables, blue values and members, orange types,
  grey the rest. (Visual Studio's own Image Library isn't used: its license only covers
  apps built with Visual Studio.)
