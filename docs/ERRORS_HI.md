# Pranish Compiler Error Reference (Hindi / English)

| Code | Hindi | English | Fix |
|------|-------|---------|-----|
| E0004 | अर्धविराम आवश्यक नहीं है (नई पंक्ति कथन समाप्त करती है) | Semicolons not needed (newline ends statement) | Remove semicolon |
| E0007 | आरक्षित कीवर्ड पहचानकर्ता नहीं हो सकता | Reserved keyword cannot be identifier | Rename identifier |
| E0010 | अप्रत्याशित टोकन / सिंटैक्स त्रुटि | Unexpected token / syntax error | Check syntax/braces |
| E0100 | स्कोप में नाम नहीं मिला | Name not found in scope | Declare or fix typo |
| E0102 | ऑपरेटर प्रकार के लिए समर्थित नहीं (उदा. स्ट्रिंग पर +) | Operator unsupported for type (e.g. + on str) | Use string interpolation or matching types |
| E0126 | गैर-व्यापक मिलान | Non-exhaustive match | Add missing variant or _ arm |
| E0302 | मूव के बाद उपयोग | Use after move | Use .clone() or borrow |
| E0303 | एक ही कॉल में म्यूटेटिंग उधार का अलियासिंग | Aliasing mut borrow in same call | Copy to local let first |
