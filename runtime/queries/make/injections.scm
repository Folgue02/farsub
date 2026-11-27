;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; Recipe lines are shell commands ($(VAR) references stay make's).
((shell_text) @injection.content
 (#set! injection.language "bash"))
