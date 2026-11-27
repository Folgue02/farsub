;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; From tree-sitter-md 0.5.4: queries/injections.scm (fenced code and HTML blocks).
(fenced_code_block
  (info_string
    (language) @injection.language)
  (code_fence_content) @injection.content)

((html_block) @injection.content
  (#set! injection.language "html"))

((minus_metadata) @injection.content
  (#set! injection.language "yaml"))

((plus_metadata) @injection.content
  (#set! injection.language "toml"))
