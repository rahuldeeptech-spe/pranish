(line_comment) @comment

[
  "import" "लाओ" "आनय"
  "as" "जैसे" "इव"
  "pub" "खुला" "प्रकट"
  "const" "स्थिर" "नित्य"
  "struct" "ढाँचा" "रचना"
  "enum" "विकल्प"
  "interface" "अनुबंध" "सन्धि"
  "impl" "लागू" "साधय"
  "for" "हर" "प्रति"
  "extern" "बाहरी" "बाह्य"
  "fn" "फलन" "विधि"
  "test" "जाँच" "परीक्षा"
  "fails" "विफलता" "स्खलति"
  "needs" "ज़रूरत" "अपेक्षा"
  "let" "मान" "अस्तु"
  "var" "चर" "चल"
  "catch" "पकड़ो" "गृहाण"
  "else" "वरना" "अन्यथा"
  "return" "लौटाओ" "प्रतिदेहि"
  "fail" "विफल" "स्खल"
  "break" "रुको" "विरम"
  "continue" "आगे" "अनुवर्त"
  "if" "अगर" "यदि"
  "in" "में" "अन्तः"
  "while" "जबतक" "यावत्"
  "scope" "दायरा" "क्षेत्र"
  "arena" "अखाड़ा" "रङ्ग"
  "unsafe" "कच्चा" "असुरक्षित"
  "defer" "बादमें" "पश्चात्"
  "assert" "पक्का" "प्रतिज्ञा" "सुनिश्चित"
  "spawn" "शुरू" "सृज"
  "match" "मिलाओ" "अन्वय" "मिलान"
  "and" "और" "तथा" "एवं"
  "or" "या" "अथवा"
  "not" "नहीं" "नहि"
  "self" "खुद" "स्व" "स्वयं"
  "mut" "बदल" "विकार्य"
  "take" "सौंपो" "आदान"
  "आयात" "बतौर" "सार्वजनिक" "अचर" "किस्म" "संरचना" "समझौता" "कार्यान्वयन"
  "प्रत्येक" "फ़ंक्शन" "परीक्षण" "परख" "असफलता" "आवश्यकता" "पकड़"
  "वापस" "लौटा" "चूक" "असफल" "बस" "रोक" "अगला" "जारी" "जो" "भीतर"
  "आरंभ"
] @keyword

["सच" "झूठ"] @boolean
["छापो" "बताओ" "नवीन"] @function.builtin

(primitive_type) @type.builtin
(type_identifier) @type
(const_identifier) @constant
(boolean_literal) @boolean
(integer_literal) @number
(float_literal) @number.float
(string_literal) @string
(multiline_string_literal) @string
(tagged_string_literal tag: _ @string.special)
(escape_sequence) @string.escape
(attribute name: (identifier) @attribute)
(function_item name: (identifier) @function)
(method_signature name: (identifier) @function.method)
(parameter name: (identifier) @variable.parameter)
(field_declaration name: (identifier) @property)
(field_initializer name: (identifier) @property)
(builtin_call_name) @function.builtin
