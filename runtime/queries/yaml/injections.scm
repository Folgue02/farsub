;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; Shell commands in CI files: run:, script:, before_script:, after_script:.
(block_mapping_pair
  key: (flow_node) @_key
  value: (flow_node (plain_scalar (string_scalar) @injection.content))
  (#any-of? @_key "run" "script" "before_script" "after_script")
  (#set! injection.language "bash"))

(block_mapping_pair
  key: (flow_node) @_key
  value: (block_node (block_scalar) @injection.content)
  (#any-of? @_key "run" "script" "before_script" "after_script")
  (#set! injection.language "bash")
  (#offset! @injection.content 0 1 0 0))
