(comment) @comment
(fence) @punctuation.special

; Mathematics: the whole formula, then the commands in it.
(inline_math) @string.special
(display_math) @string.special
((environment
  (begin (environment_name) @_name)) @string.special
  (#match? @_name "^(equation|align|gather)\\*?$"))

(command) @function
((command) @string.escape
  (#match? @string.escape "^\\\\[^A-Za-z]"))

["\\begin" "\\end"] @keyword
(environment_name) @type

(heading_command) @keyword
(title) @title

(verbatim_command) @function
(verbatim) @text.literal
(verbatim_body) @text.literal

["\\(" "\\)" "\\[" "\\]"] @punctuation.special
["{" "}" "[" "]"] @punctuation.bracket
(nonbreaking_space) @string.special.symbol
