;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; The page around <?php ?> is HTML, read as one document.
((text) @injection.content
 (#set! injection.language "html")
 (#set! injection.combined))

;; From tree-sitter-php 0.25.1: queries/injections.scm (<<<SQL … SQL).
(heredoc
  (heredoc_body) @injection.content
  (heredoc_end) @injection.language)

(nowdoc
  (nowdoc_body) @injection.content
  (heredoc_end) @injection.language)
