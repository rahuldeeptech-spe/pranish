const PREC = {
  ASSIGN: 1,
  COALESCE: 2,
  OR: 3,
  AND: 4,
  BIT_OR: 5,
  BIT_XOR: 6,
  BIT_AND: 7,
  COMPARE: 8,
  RANGE: 9,
  SHIFT: 10,
  ADD: 11,
  MUL: 12,
  UNARY: 13,
  POSTFIX: 14,
  CALL: 15,
};

function kw(...spellings) {
  return choice(...spellings);
}

function commaSep(rule) {
  return optional(commaSep1(rule));
}

function commaSep1(rule) {
  return seq(rule, repeat(seq(",", rule)), optional(","));
}

module.exports = grammar({
  name: "pranish",

  extras: $ => [
    /[ \t\r\n]+/,
    $.line_comment,
  ],

  word: $ => $.identifier,

  conflicts: $ => [
    [$.primary_expression, $.struct_literal],
    [$.type_identifier, $.identifier],
    [$.function_item, $.method_signature],
  ],

  rules: {
    source_file: $ => repeat($._top_item),

    _top_item: $ => choice(
      $.import_item,
      $.const_item,
      $.struct_item,
      $.enum_item,
      $.interface_item,
      $.impl_item,
      $.extern_item,
      $.function_item,
      $.test_item,
    ),

    attribute: $ => seq(
      "@",
      field("name", $.identifier),
      optional(seq("(", commaSep($.expression), ")")),
    ),

    visibility: $ => kw("pub", "खुला", "प्रकट", "सार्वजनिक"),

    import_item: $ => seq(
      kw("import", "लाओ", "आनय", "आयात"),
      field("path", $.module_path),
      optional(seq(kw("as", "जैसे", "इव", "बतौर"), field("alias", $.identifier))),
    ),

    module_path: $ => seq(
      $.identifier,
      repeat(seq(".", $.identifier)),
    ),

    const_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("const", "स्थिर", "नित्य", "अचर", "comptime", "संकलनकाल", "सङ्कलनकाल", "type", "प्रकार", "प्रकारः", "किस्म"),
      field("name", $.const_identifier),
      ":",
      field("type", $.type),
      "=",
      field("value", $.expression),
    ),

    generic_params: $ => seq(
      "<",
      commaSep1($.generic_param),
      ">",
    ),

    generic_param: $ => seq(
      field("name", $.type_identifier),
      optional(seq(":", $.type_bounds)),
    ),

    type_bounds: $ => seq(
      $.type_identifier,
      repeat(seq("+", $.type_identifier)),
    ),

    struct_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("struct", "ढाँचा", "रचना", "संरचना"),
      field("name", $.type_identifier),
      optional($.generic_params),
      "{",
      repeat($.field_declaration),
      "}",
    ),

    field_declaration: $ => seq(
      optional($.visibility),
      field("name", $.identifier),
      ":",
      field("type", $.type),
      optional(","),
    ),

    enum_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("enum", "विकल्प", "विकल्प"),
      field("name", $.type_identifier),
      optional($.generic_params),
      "{",
      repeat($.enum_variant),
      "}",
    ),

    enum_variant: $ => seq(
      field("name", $.type_identifier),
      optional(seq("(", commaSep($.type), ")")),
      optional(","),
    ),

    interface_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("interface", "अनुबंध", "सन्धि", "समझौता"),
      field("name", $.type_identifier),
      optional($.generic_params),
      "{",
      repeat($.method_signature),
      "}",
    ),

    method_signature: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("fn", "फलन", "विधि", "फ़ंक्शन"),
      field("name", $.identifier),
      optional($.generic_params),
      $.parameter_list,
      optional(seq("->", field("return_type", $.type))),
      optional($.fails_clause),
      optional($.needs_clause),
    ),

    impl_item: $ => seq(
      repeat($.attribute),
      kw("impl", "लागू", "साधय", "कार्यान्वयन"),
      optional($.generic_params),
      field("target", $.type),
      optional(seq(kw("for", "हर", "प्रति", "प्रत्येक"), field("for_type", $.type))),
      "{",
      repeat($.function_item),
      "}",
    ),

    extern_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("extern", "बाहरी", "बाह्य"),
      optional($.string_literal),
      choice(
        $.method_signature,
        seq("{", repeat($.method_signature), "}"),
      ),
    ),

    function_item: $ => seq(
      repeat($.attribute),
      optional($.visibility),
      kw("fn", "फलन", "विधि", "फ़ंक्शन"),
      field("name", $.identifier),
      optional($.generic_params),
      $.parameter_list,
      optional(seq("->", field("return_type", $.type))),
      optional($.fails_clause),
      optional($.needs_clause),
      field("body", $.block),
    ),

    fails_clause: $ => seq(
      kw("fails", "विफलता", "स्खलति", "असफलता"),
      optional(choice(
        $.type,
        seq("(", commaSep1($.type), ")"),
      )),
    ),

    needs_clause: $ => seq(
      kw("needs", "ज़रूरत", "अपेक्षा", "आवश्यकता"),
      commaSep1($.type_identifier),
    ),

    test_item: $ => seq(
      kw("test", "जाँच", "परीक्षा", "परीक्षण", "परख"),
      field("name", $.string_literal),
      field("body", $.block),
    ),

    parameter_list: $ => seq(
      "(",
      commaSep($.parameter),
      ")",
    ),

    parameter: $ => choice(
      seq(
        optional(choice(kw("mut", "बदल", "विकार्य"), kw("take", "सौंपो", "आदान"))),
        kw("self", "खुद", "स्व", "स्वयं"),
      ),
      seq(
        optional(choice(kw("mut", "बदल", "विकार्य"), kw("take", "सौंपो", "आदान"))),
        field("name", $.identifier),
        ":",
        field("type", $.type),
      ),
    ),

    type: $ => choice(
      $.optional_type,
      $.list_type,
      $.array_type,
      $.tuple_type,
      $.fn_type,
      $.generic_type,
      $.primitive_type,
      $.qualified_type,
      $.type_identifier,
    ),

    optional_type: $ => prec(PREC.POSTFIX, seq($.type, "?")),

    list_type: $ => seq("[", $.type, "]"),

    array_type: $ => seq("[", $.type, ";", $.integer_literal, "]"),

    tuple_type: $ => seq("(", commaSep($.type), ")"),

    fn_type: $ => seq(
      kw("fn", "फलन", "विधि", "फ़ंक्शन"),
      "(",
      commaSep($.type),
      ")",
      optional(seq("->", $.type)),
    ),

    generic_type: $ => seq(
      choice($.qualified_type, $.type_identifier, $.primitive_type),
      "<",
      commaSep1($.type),
      ">",
    ),

    qualified_type: $ => seq(
      $.identifier,
      ".",
      $.type_identifier,
    ),

    primitive_type: $ => choice(
      kw("i8", "पूर्ण8", "अङ्क8"),
      kw("i16", "पूर्ण16", "अङ्क16"),
      kw("i32", "पूर्ण32", "अङ्क32"),
      kw("i64", "पूर्णांक", "पूर्णाङ्क"),
      kw("u8", "धन8", "धनाङ्क8"),
      kw("u16", "धन16", "धनाङ्क16"),
      kw("u32", "धन32", "धनाङ्क32"),
      kw("u64", "धन64", "धनाङ्क64"),
      kw("usize", "सूचकांक", "सूचकाङ्क"),
      kw("f32", "दशमलव32", "दशांश32"),
      kw("f64", "दशमलव", "दशांश"),
      kw("bool", "तर्क", "तार्किक"),
      kw("str", "पाठ", "वाक्य"),
      kw("Map", "कोश", "कोश"),
      kw("Self", "खुदप्रकार", "स्वप्रकार"),
    ),

    block: $ => seq(
      "{",
      repeat($._statement),
      "}",
    ),

    _statement: $ => choice(
      $.let_statement,
      $.var_statement,
      $.return_statement,
      $.fail_statement,
      $.break_statement,
      $.continue_statement,
      $.if_statement,
      $.while_statement,
      $.for_statement,
      $.scope_statement,
      $.arena_statement,
      $.unsafe_statement,
      $.defer_statement,
      $.assert_statement,
      $.match_statement,
      $.expression_statement,
    ),

    let_statement: $ => seq(
      kw("let", "मान", "अस्तु"),
      field("pattern", $.pattern),
      optional(seq(":", field("type", $.type))),
      "=",
      field("value", $.expression),
      optional($.catch_clause),
    ),

    var_statement: $ => seq(
      kw("var", "चर", "चल"),
      field("name", $.identifier),
      optional(seq(":", field("type", $.type))),
      "=",
      field("value", $.expression),
      optional($.catch_clause),
    ),

    catch_clause: $ => seq(
      kw("catch", "पकड़ो", "गृहाण", "पकड़"),
      optional($.identifier),
      choice($.block, $.expression),
    ),

    return_statement: $ => prec.right(seq(
      kw("return", "लौटाओ", "प्रतिदेहि", "वापस", "लौटा"),
      optional($.expression),
    )),

    fail_statement: $ => seq(
      kw("fail", "विफल", "स्खल", "चूक", "असफल"),
      $.expression,
    ),

    break_statement: $ => kw("break", "रुको", "विरम", "बस", "रोक"),

    continue_statement: $ => kw("continue", "आगे", "अनुवर्त", "अगला", "जारी"),

    if_statement: $ => seq(
      kw("if", "अगर", "यदि", "जो"),
      field("condition", $.expression),
      field("consequence", $.block),
      optional(seq(
        kw("else", "वरना", "अन्यथा"),
        field("alternative", choice($.if_statement, $.block)),
      )),
    ),

    while_statement: $ => seq(
      kw("while", "जबतक", "यावत्"),
      field("condition", $.expression),
      field("body", $.block),
    ),

    for_statement: $ => seq(
      kw("for", "हर", "प्रति", "प्रत्येक"),
      field("pattern", $.pattern),
      kw("in", "में", "अन्तः", "भीतर"),
      field("iterable", $.expression),
      field("body", $.block),
    ),

    scope_statement: $ => seq(
      kw("scope", "दायरा", "क्षेत्र"),
      $.block,
    ),

    arena_statement: $ => seq(
      kw("arena", "अखाड़ा", "रङ्ग"),
      optional($.identifier),
      $.block,
    ),

    unsafe_statement: $ => seq(
      kw("unsafe", "कच्चा", "असुरक्षित"),
      $.block,
    ),

    defer_statement: $ => seq(
      kw("defer", "बादमें", "पश्चात्"),
      choice($.block, $.expression),
    ),

    assert_statement: $ => seq(
      kw("assert", "पक्का", "प्रतिज्ञा", "सुनिश्चित"),
      $.expression,
      optional(seq(",", $.expression)),
    ),

    match_statement: $ => seq(
      kw("match", "मिलाओ", "अन्वय", "मिलान"),
      field("value", $.expression),
      "{",
      repeat($.match_arm),
      "}",
    ),

    match_arm: $ => seq(
      field("pattern", $.pattern),
      "=>",
      field("body", choice($.block, $.expression)),
      optional(","),
    ),

    pattern: $ => choice(
      $.variant_pattern,
      $.tuple_pattern,
      $.literal,
      $.identifier,
      "_",
    ),

    variant_pattern: $ => seq(
      optional($.type_identifier),
      ".",
      choice(
        $.type_identifier,
        kw("Some", "कुछ", "किञ्चित्"),
        kw("None", "कुछनहीं", "रिक्त"),
      ),
      optional(seq("(", commaSep($.pattern), ")")),
    ),

    tuple_pattern: $ => seq("(", commaSep($.pattern), ")"),

    expression_statement: $ => seq($.expression, optional(";")),

    expression: $ => choice(
      $.assignment_expression,
      $.binary_expression,
      $.unary_expression,
      $.spawn_expression,
      $.if_expression,
      $.match_expression,
      $.lambda_expression,
      $.postfix_expression,
      $.primary_expression,
    ),

    assignment_expression: $ => prec.right(PREC.ASSIGN, seq(
      field("left", $.expression),
      field("operator", choice("=", "+=", "-=", "*=", "/=")),
      field("right", $.expression),
    )),

    binary_expression: $ => choice(
      prec.left(PREC.COALESCE, seq($.expression, "??", $.expression)),
      prec.left(PREC.OR, seq($.expression, kw("or", "या", "अथवा"), $.expression)),
      prec.left(PREC.AND, seq($.expression, kw("and", "और", "तथा", "एवं"), $.expression)),
      prec.left(PREC.BIT_OR, seq($.expression, "|", $.expression)),
      prec.left(PREC.BIT_XOR, seq($.expression, "^", $.expression)),
      prec.left(PREC.BIT_AND, seq($.expression, "&", $.expression)),
      prec.left(PREC.COMPARE, seq($.expression, choice("==", "!=", "<", "<=", ">", ">="), $.expression)),
      prec.left(PREC.RANGE, seq($.expression, "..", $.expression)),
      prec.left(PREC.SHIFT, seq($.expression, choice("<<", ">>"), $.expression)),
      prec.left(PREC.ADD, seq($.expression, choice("+", "-", "+%", "-%", "+|", "-|"), $.expression)),
      prec.left(PREC.MUL, seq($.expression, choice("*", "/", "%", "*%"), $.expression)),
    ),

    unary_expression: $ => prec(PREC.UNARY, seq(
      choice("-", "~", kw("not", "नहीं", "नहि"), kw("take", "सौंपो", "आदान")),
      $.expression,
    )),

    spawn_expression: $ => prec(PREC.UNARY, seq(
      kw("spawn", "शुरू", "सृज", "आरंभ"),
      choice($.block, $.expression),
    )),

    if_expression: $ => prec.right(seq(
      kw("if", "अगर", "यदि", "जो"),
      $.expression,
      $.block,
      kw("else", "वरना", "अन्यथा"),
      choice($.if_expression, $.block),
    )),

    match_expression: $ => seq(
      kw("match", "मिलाओ", "अन्वय", "मिलान"),
      $.expression,
      "{",
      repeat($.match_arm),
      "}",
    ),

    lambda_expression: $ => seq(
      kw("fn", "फलन", "विधि", "फ़ंक्शन"),
      $.parameter_list,
      optional(seq("->", $.type)),
      $.block,
    ),

    postfix_expression: $ => choice(
      prec(PREC.CALL, seq(
        field("function", $.expression),
        optional(seq("<", commaSep1($.type), ">")),
        "(",
        commaSep($.call_argument),
        ")",
      )),
      prec(PREC.POSTFIX, seq($.expression, "[", $.expression, "]")),
      prec(PREC.POSTFIX, seq($.expression, ".", $.identifier)),
      prec(PREC.POSTFIX, seq($.expression, "?")),
      prec(PREC.POSTFIX, seq($.expression, kw("as", "जैसे", "इव", "बतौर"), $.type)),
    ),

    call_argument: $ => choice(
      seq(field("name", $.identifier), ":", field("value", $.expression)),
      $.expression,
    ),

    primary_expression: $ => choice(
      $.literal,
      $.struct_literal,
      $.list_literal,
      $.tuple_expression,
      $.variant_expression,
      $.builtin_call_name,
      kw("self", "खुद", "स्व", "स्वयं"),
      $.const_identifier,
      $.type_identifier,
      $.identifier,
    ),

    builtin_call_name: $ => choice(
      kw("print", "लिखो", "मुद्रय", "छापो", "बताओ"),
      kw("panic", "घबराओ", "त्रस्य"),
      kw("new", "नया", "नव", "नवीन"),
      kw("Ord", "क्रमयोग्य", "क्रमार्ह"),
      kw("Key", "कुंजीयोग्य", "कुञ्चिकार्ह"),
    ),

    struct_literal: $ => seq(
      choice($.qualified_type, $.type_identifier),
      "{",
      commaSep($.field_initializer),
      "}",
    ),

    field_initializer: $ => seq(
      field("name", $.identifier),
      ":",
      field("value", $.expression),
    ),

    list_literal: $ => seq("[", commaSep($.expression), "]"),

    tuple_expression: $ => seq("(", commaSep($.expression), ")"),

    variant_expression: $ => seq(
      ".",
      choice(
        $.type_identifier,
        kw("Some", "कुछ", "किञ्चित्"),
        kw("None", "कुछनहीं", "रिक्त"),
      ),
      optional(seq("(", commaSep($.expression), ")")),
    ),

    literal: $ => choice(
      $.boolean_literal,
      $.float_literal,
      $.integer_literal,
      $.tagged_string_literal,
      $.multiline_string_literal,
      $.string_literal,
    ),

    boolean_literal: $ => choice(
      kw("true", "सही", "सत्य", "सच"),
      kw("false", "गलत", "असत्य", "झूठ"),
    ),

    integer_literal: $ => token(choice(
      /0x[0-9a-fA-F_]+/,
      /0b[01_]+/,
      /0o[0-7_]+/,
      /[0-9०-९][0-9०-९_]*/,
    )),

    float_literal: $ => token(
      /[0-9०-९][0-9०-९_]*\.[0-9०-९][0-9०-९_]*/,
    ),

    tagged_string_literal: $ => seq(
      field("tag", choice("sql", "html", "b")),
      choice($.multiline_string_literal, $.string_literal),
    ),

    multiline_string_literal: $ => seq(
      '"""',
      repeat(choice(
        $.string_interpolation,
        /[^"$\\]+/,
        $.escape_sequence,
        "$",
      )),
      '"""',
    ),

    string_literal: $ => seq(
      '"',
      repeat(choice(
        $.string_interpolation,
        /[^"$\\\n]+/,
        $.escape_sequence,
        "$",
      )),
      '"',
    ),

    string_interpolation: $ => seq("${", $.expression, "}"),

    escape_sequence: $ => token.immediate(/\\["\\ntr0$]|\\x[0-9a-fA-F]{2}|\\u\{[0-9a-fA-F]+\}/),

    const_identifier: $ => /[A-Z][A-Z0-9_]+/,

    type_identifier: $ => /[A-Z][a-zA-Z0-9_]*/,

    identifier: $ => /[a-z_ऀ-ॿ][a-zA-Z0-9_ऀ-ॿ]*/,

    line_comment: $ => token(seq("//", /[^\n]*/)),
  },
});
