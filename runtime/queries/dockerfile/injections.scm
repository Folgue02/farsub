;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; RUN, CMD and ENTRYPOINT in shell form.
((shell_command) @injection.content
 (#set! injection.language "bash")
 (#set! injection.include-children))
