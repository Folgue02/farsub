;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; From tree-sitter-html 0.23.2: queries/injections.scm
((script_element
  (raw_text) @injection.content)
 (#set! injection.language "javascript"))

((style_element
  (raw_text) @injection.content)
 (#set! injection.language "css"))
