;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; From tree-sitter-vue 0.0.3: queries/injections.scm (after FarSub's plain <style>, so a lang= one wins).
((style_element
  (raw_text) @injection.content)
 (#set! injection.language "css"))

; JavaScript injection

(script_element
  (start_tag
    (tag_name))
  (raw_text) @injection.content
  (end_tag
    (tag_name))
  (#set! injection.language "javascript")
)

; Typescript injection

(component
  (script_element
    (start_tag
      (tag_name)
      (script_lang
        (ts_lang)))
    (raw_text) @injection.content
    (end_tag
      (tag_name))
  ) (#set! injection.language "typescript")
)
; Typescript injection

(component
  (script_element
    (start_tag
      (tag_name)
      (script_lang
        (tsx_lang)))
    (raw_text) @injection.content
    (end_tag
      (tag_name))
  ) (#set! injection.language "tsx")
)


; scss injection

(component
  (style_element
    (start_tag
      (tag_name)
      (style_lang
        (scss_val)))
    (raw_text) @injection.content
    (end_tag
      (tag_name))
    (#set! injection.language "scss")
  )
  )


; css injection

(component
  (style_element
    (start_tag
      (tag_name)
      (style_lang
        (css_val)))
    (raw_text)  @injection.content
    (end_tag
      (tag_name))
  ) (#set! injection.language "css")
)

;; {{ expressions }} in the template.
((interpolation (raw_text) @injection.content)
 (#set! injection.language "javascript"))
