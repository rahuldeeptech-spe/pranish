(function_item) @local.scope
(block) @local.scope
(for_statement) @local.scope
(lambda_expression) @local.scope

(parameter name: (identifier) @local.definition)
(let_statement pattern: (pattern (identifier) @local.definition))
(var_statement name: (identifier) @local.definition)
(identifier) @local.reference
