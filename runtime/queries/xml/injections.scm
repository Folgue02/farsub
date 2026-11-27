;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; <style> and <script> in SVG and other XML.
((element
  (STag (Name) @_tag)
  (content) @injection.content)
 (#eq? @_tag "style")
 (#set! injection.language "css")
 (#set! injection.include-children))

((element
  (STag (Name) @_tag)
  (content) @injection.content)
 (#eq? @_tag "script")
 (#set! injection.language "javascript")
 (#set! injection.include-children))
