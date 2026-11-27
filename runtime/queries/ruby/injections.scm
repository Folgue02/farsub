;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; Heredocs named after a language: <<~SQL … SQL.
(heredoc_body
  (heredoc_content) @injection.content
  (heredoc_end) @injection.language)
