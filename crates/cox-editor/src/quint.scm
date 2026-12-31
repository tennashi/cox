; What is drawn how in Quint: tree-sitter-quint has the grammar alone. Of
; two patterns that capture the same code, the later wins.

[
  "module" "import" "from" "as" "export" "const" "var" "type" "assume"
  "pure" "val" "def" "action" "run" "temporal" "nondet"
  "if" "else" "match" "all" "any"
] @keyword

(operator_definition
  qualifier: _ @keyword)

[ "and" "or" "iff" "implies" "leadsTo" ] @keyword

[
  "=" "==" "!=" "<" "<=" ">" ">=" "+" "-" "*" "/" "%" "^" "=>" "->" "..."
  "'"
] @operator

[ "(" ")" "[" "]" "{" "}" "," ":" ";" "|" "." "::" ] @punctuation

(comment) @comment
(documentation_comment) @comment
(hashbang) @comment
(string_literal) @string
(integer_literal) @number
(boolean_literal) @boolean

(name_reference name: (identifier) @variable)
(primed_identifier name: _ @variable)
(variable_declaration name: _ @variable)
(parameter name: _ @variable)
(annotated_parameter name: _ @variable)
(lambda_expression parameter: _ @variable)
(tuple_pattern element: _ @variable)
(nondet_binding name: _ @variable)
(match_arm parameter: _ @variable)

(constant_declaration name: _ @constant)
(instance_override name: _ @constant)
(value_definition name: _ @constant)
(assumption_declaration name: _ @constant)

(operator_definition name: _ @function)
(ufcs_call_expression method: _ @function)
(call_expression
  function: (name_reference name: (identifier) @function))
(call_expression
  function: (namespace_access_expression member: (identifier) @function .))

(primitive_type) @type.builtin
[ "Set" "List" ] @type.builtin
(type_variable) @type
(named_type name: _ @type)
(type_application constructor: _ @type)
(type_alias_declaration name: _ @type)
(uninterpreted_type_declaration name: _ @type)

(sum_type_variant name: _ @constructor)
(match_arm variant: _ @constructor)

(record_type_field name: _ @property)
(record_literal_field name: _ @property)
(record_pattern field: _ @property)
(field_access_expression field: _ @property)
