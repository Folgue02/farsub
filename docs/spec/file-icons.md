# File icons

- File-type icons in the sidebar (folders get an open/closed folder), editor tabs, Goto
  Anything and Switch Open File. `file_icons = false` turns them off.
- Built-in icons are the languages' own logos where there is one (decided 2026-12-16):
  Devicon's SVGs (MIT, `runtime/icons/`, embedded in the binary) for Rust (also Cargo
  files), Python, JavaScript, React (`.jsx`, `.tsx`), TypeScript, JSON, npm, Markdown,
  shell, Go (also `go.mod`), C, C++, Java, Kotlin, Ruby, Lua, PHP, Swift, C#, HTML, CSS,
  Sass, YAML, Git files, Docker and TOML. They're rendered at the screen's pixel size, so
  they stay sharp at any `ui_scale`. Black logos that would vanish on dark themes (Rust,
  Markdown, shell, JSON, YAML) are drawn in the theme's text colour, and Lua's dark navy
  in a lighter Lua blue.
- Other file types (text, images, archives, lock files, SQL, XML, Makefile, LICENSE,
  `.env`, projects) get a drawn coloured badge with a 1–3 letter label, and unknown types
  a plain page. XML has only a word mark, unreadable at icon size, so it keeps its badge.
- The mapping is data: `runtime/icons.toml` (`[[icons]]` with `names` / `extensions`,
  `label`, `color`, and optionally `image` and `tint`; `[default]`, `folder_color`).
  `image` shows a logo instead of the badge (the badge is the fallback if it can't be
  read); `tint = "text"` draws it in the theme's text colour, `tint = "#RRGGBB"` in that
  colour. Exact names win over extensions, the longest extension wins (`.d.ts` beats
  `.ts`), and later rules win ties.
- **Icon packages:** any folder in `Packages/` with an `icons.toml` (installed with
  "Packages: Install Package (git URL)", "…from File…" or "…from Folder…") is an icon package. Its rules may use `image =
  "path.png"` (relative to the package) instead of a label, plus `folder_image` /
  `folder_open_image`, and `tint` as above. All packages load in name order after the
  built-ins, then the user's own `icons.toml` on top. `icon_theme = "<package>"` uses
  only that package (on top of the built-ins). Images are SVG (rendered sharp at any
  size) or PNG. Packages: Reload applies changes.
- Icon packages made for other editors (e.g. A File Icon) are **not** compatible: they map
  icons through that editor's syntax/theme preference files, a different format.
