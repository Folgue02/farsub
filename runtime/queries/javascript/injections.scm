;; FarSub: which nodes hold code in another language (see src/highlight.rs).
;; Tagged template strings: html`<p>${x}</p>`, css`…`, sql`…`.
(call_expression
  function: [
    (identifier) @injection.language
    (member_expression
      property: (property_identifier) @injection.language)
  ]
  arguments: (template_string (string_fragment) @injection.content)
  (#any-of? @injection.language "html" "css" "sql" "xml" "svg" "graphql" "gql" "markdown" "md"))
