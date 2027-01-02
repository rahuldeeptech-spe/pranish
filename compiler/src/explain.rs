use crate::diag::Lang;

pub const ALL: &[(&str, &str, &str, &str)] = &[
    ("E0001", "A character that the language does not use.", "ऐसा अक्षर जो भाषा में इस्तेमाल नहीं होता।", ""),
    ("E0002", "Pranish uses the words `and`, `or`, `not` instead of `&&`, `||`, `!`.", "Pranish में `&&`, `||`, `!` की जगह `and`, `or`, `not` लिखते हैं।", "if ready and not done { print(\"go\") }"),
    ("E0003", "Text starts and ends with `\"` on the same line, or with `\"\"\"` across lines.", "टेक्स्ट एक ही लाइन में `\"` से, या कई लाइनों में `\"\"\"` से शुरू और खत्म होता है।", "let name = \"Asha\""),
    ("E0004", "A new line ends a statement, so `;` and commas between cases are not needed.", "नई लाइन से स्टेटमेंट खत्म हो जाता है, इसलिए `;` या केस के बीच कॉमा की ज़रूरत नहीं है।", ""),
    ("E0005", "A number or an escape such as `\\n` is written in a form that is not known.", "संख्या या `\\n` जैसा एस्केप ग़लत तरीके से लिखा है।", "let n = 1_000_000\nlet h = 0xFF"),
    ("E0006", "Names show what they are: `lower_case` for values and functions, `CamelCase` for types, `UPPER_CASE` for constants.", "नाम से पता चलता है कि वह क्या है: वैल्यू और फ़ंक्शन `lower_case`, टाइप `CamelCase`, कॉन्स्टेंट `UPPER_CASE`।", "const MAX_USERS: i64 = 10\nstruct UserList { total: i64 }"),
    ("E0007", "This word has a fixed meaning in the language, so it cannot be a name. Keywords have Hindi synonyms and spelling variants too, such as जो for if and ढांचा for struct; `pranish words --all` lists every form.", "इस शब्द का भाषा में तय मतलब है, इसलिए यह नाम नहीं बन सकता। Keywords के हिंदी समानार्थी और वर्तनी के रूप भी होते हैं, जैसे if के लिए जो और struct के लिए ढांचा; सारे रूप `pranish words --all` दिखाता है।", ""),
    ("E0008", "Very deep nesting is hard to read, so the compiler sets a limit. Move the inner part into its own function.", "बहुत गहरी नेस्टिंग पढ़ने में मुश्किल होती है, इसलिए सीमा है। अंदर का हिस्सा अलग फ़ंक्शन में रखें।", ""),
    ("E0009", "Every `{` needs a matching `}`.", "हर `{` के लिए एक `}` चाहिए।", ""),
    ("E0010", "The compiler expected something else at this place. The message says what.", "इस जगह कंपाइलर को कुछ और चाहिए था। संदेश में लिखा है क्या।", ""),
    ("E0011", "This word comes from another language. The help line shows the Pranish form.", "यह शब्द किसी दूसरी भाषा का है। सुझाव में Pranish वाला रूप है।", ""),
    ("E0012", "Every parameter states its type, so readers know how to call the function.", "हर पैरामीटर का टाइप लिखा जाता है, ताकि पता रहे कि फ़ंक्शन कैसे कॉल करना है।", "fn add(a: i64, b: i64) -> i64 { return a + b }"),
    ("E0013", "Compare two values at a time and join the results with `and`.", "एक बार में दो वैल्यू की तुलना करें और नतीजों को `and` से जोड़ें।", "if 0 < x and x < 10 { }"),
    ("E0014", "A variable always has a value from the start.", "वेरिएबल की शुरू से ही एक वैल्यू होती है।", "var total = 0"),
    ("E0015", "A call that gives a value needs `let name = ... catch`, so the value has a place to go. `catch` alone is for calls that give nothing.", "जिस कॉल से वैल्यू मिलती है, उसके लिए `let name = ... catch` लिखें। अकेला `catch` उन कॉल के लिए है जो कुछ नहीं लौटातीं।", "let text = fs.read_text(\"a.txt\") catch e {\n  print(e)\n  return\n}"),
    ("E0016", "`=` stores a value and `==` compares.", "`=` वैल्यू रखता है और `==` तुलना करता है।", "if age == 18 { }"),
    ("E0017", "A new line would end the `if`, so `else` goes on the line of the closing `}`.", "नई लाइन से `if` खत्म हो जाता है, इसलिए `else` उसी `}` वाली लाइन में आता है।", "if a { } else { }"),
    ("E0018", "A type describes values. To get a value, fill in its fields.", "टाइप बताता है कि वैल्यू कैसी होगी। वैल्यू पाने के लिए फ़ील्ड भरें।", "let u = User { name: \"Asha\" }"),
    ("E0020", "`UPPER_CASE` names are constants, and a single capital letter counts as one. Types mix capital and small letters.", "`UPPER_CASE` नाम कॉन्स्टेंट होते हैं, और अकेला बड़ा अक्षर भी वही माना जाता है। टाइप में बड़े और छोटे दोनों अक्षर होते हैं।", "struct Node { value: i64 }"),
    ("E0021", "Every non-empty line in a multiline text must start with at least the same indentation as the closing `\"\"\"`.", "बहु-लाइन टेक्स्ट की हर गैर-खाली लाइन की शुरुआत में कम से कम उतना ही इंडेंट होना चाहिए जितना बंद करने वाले `\"\"\"` से पहले है।", "let s = \"\"\"\n  hello\n  world\n  \"\"\""),
    ("E0100", "The name was not found. It may be a typing mistake, or it was created inside another block.", "यह नाम नहीं मिला। शायद टाइपिंग की ग़लती है, या यह किसी दूसरे ब्लॉक में बना था।", ""),
    ("E0101", "The value has a different type from the one this place needs. Pranish never converts silently.", "इस जगह जो टाइप चाहिए, वैल्यू का टाइप उससे अलग है। Pranish चुपचाप टाइप नहीं बदलता।", "let n: i64 = 5\nlet s = \"${n}\""),
    ("E0102", "This operator does not work on this type.", "यह ऑपरेटर इस टाइप पर नहीं चलता।", "let full = \"${first} ${last}\""),
    ("E0103", "Each integer type holds a fixed range. Choose a larger type.", "हर इंटीजर टाइप की एक सीमा होती है। बड़ा टाइप चुनें।", "let big: i64 = 3_000_000_000"),
    ("E0104", "The type name is not known. Common ones: `i64`, `f64`, `bool`, `str`, `[i64]`, `str?`.", "यह टाइप नहीं पता। आम टाइप: `i64`, `f64`, `bool`, `str`, `[i64]`, `str?`।", ""),
    ("E0105", "`let` values and plain parameters never change. Use `var`, or a `mut` parameter.", "`let` की वैल्यू और साधारण पैरामीटर बदलते नहीं हैं। `var` या `mut` पैरामीटर लिखें।", "fn add_one(mut n: i64) { n += 1 }\n\nvar x = 1\nadd_one(mut x)"),
    ("E0106", "Two things in the same place share a name. Rename one.", "एक ही जगह दो चीज़ों का नाम एक जैसा है। एक का नाम बदलें।", ""),
    ("E0107", "A value that holds itself would need endless space. A list has a fixed size, so it can hold the inner values.", "जो वैल्यू अपने ही अंदर हो, उसे अनंत जगह चाहिए। लिस्ट का आकार तय है, इसलिए अंदर की वैल्यू उसमें रखें।", "struct Folder {\n  name: str\n  inside: [Folder]\n}"),
    ("E0109", "`import std.fs` uses a standard module. `import shapes` reads the file `shapes.pn` next to the main file, and `import forms.login` reads `forms/login.pn`.", "`import std.fs` स्टैंडर्ड मॉड्यूल लाता है। `import shapes` मुख्य फ़ाइल के पास की `shapes.pn` पढ़ता है, और `import forms.login` से `forms/login.pn`।", "import std.fs\nimport shapes"),
    ("E0110", "A function that promises a value must return one on every path.", "जो फ़ंक्शन वैल्यू देने का वादा करता है, उसे हर रास्ते पर वैल्यू लौटानी होगी।", "fn sign(n: i64) -> i64 {\n  if n < 0 { return -1 }\n  return 1\n}"),
    ("E0111", "The `return` does not match the function's result type.", "`return` फ़ंक्शन के रिटर्न टाइप से मेल नहीं खाता।", ""),
    ("E0112", "`break` and `continue` control a `while` or `for` loop.", "`break` और `continue` सिर्फ़ `while` या `for` लूप में चलते हैं।", ""),
    ("E0113", "`for` works on a range such as `0..10` or on a list.", "`for`, `0..10` जैसी रेंज या लिस्ट पर चलता है।", "for i in 0..10 { print(i) }"),
    ("E0114", "The program starts at `fn main()`. It may be marked `fails`.", "प्रोग्राम `fn main()` से शुरू होता है। उस पर `fails` लिखा जा सकता है।", "fn main() fails { }"),
    ("E0115", "A program needs a starting point.", "प्रोग्राम को शुरू होने की जगह चाहिए।", "fn main() { print(\"Namaste\") }"),
    ("E0116", "`self` is the value a method is called on.", "`self` वह वैल्यू है जिस पर मेथड कॉल होता है।", "impl User {\n  fn hello(self) { print(self.name) }\n}"),
    ("E0117", "The compiler cannot guess the type here. Write it.", "यहाँ टाइप का अंदाज़ा नहीं लग सकता। उसे लिख दें।", "var names: [str] = []"),
    ("E0118", "Functions are called with `( )`. Passing a function as a value arrives in v0.3.", "फ़ंक्शन `( )` से कॉल होते हैं। फ़ंक्शन को वैल्यू की तरह देना v0.3 में आएगा।", ""),
    ("E0119", "`as` is only for conversions that can never lose anything.", "`as` सिर्फ़ उन बदलावों के लिए है जिनमें कुछ खोता नहीं।", "let small = i32.from(big) ?? 0"),
    ("E0120", "The struct has no field with this name.", "इस struct में इस नाम का फ़ील्ड नहीं है।", ""),
    ("E0121", "The enum has no case with this name.", "इस enum में इस नाम का केस नहीं है।", ""),
    ("E0122", "Every field gets a value when a struct is made.", "struct बनाते समय हर फ़ील्ड को वैल्यू देनी होती है।", ""),
    ("E0123", "The number of values does not match the definition.", "वैल्यू की गिनती परिभाषा से मेल नहीं खाती।", ""),
    ("E0124", "With `|` only one side matches, so a name could be left without a value.", "`|` में एक ही तरफ़ मेल खाती है, इसलिए नाम बिना वैल्यू रह सकता है।", ""),
    ("E0125", "When `match` is used as a value, each case must give one.", "जब `match` को वैल्यू की तरह इस्तेमाल करें, हर केस को वैल्यू देनी होगी।", "let word = match n {\n  1 => \"one\"\n  _ => \"many\"\n}"),
    ("E0126", "`match` must handle every possibility, so nothing is forgotten. The message shows an example that is missing.", "`match` में हर संभावना आनी चाहिए, ताकि कुछ छूटे नहीं। संदेश में छूटा हुआ उदाहरण है।", ""),
    ("E0127", "Constants are ready before the program starts, so they cannot run your functions.", "कॉन्स्टेंट प्रोग्राम शुरू होने से पहले तैयार होते हैं, इसलिए वे आपके फ़ंक्शन नहीं चला सकते।", "const DAY: i64 = 24 * 60 * 60"),
    ("E0128", "Dividing by zero has no answer.", "शून्य से भाग का कोई उत्तर नहीं होता।", ""),
    ("E0129", "A map finds values by comparing keys, so keys are simple values: text, whole numbers or `bool`.", "मैप कुंजी की तुलना करके वैल्यू ढूँढता है, इसलिए कुंजी साधारण होती है: टेक्स्ट, पूरी संख्या या `bool`।", "var ages: Map<str, i64> = Map.new()\nages[\"Asha\"] = 30"),
    ("E0131", "Names are private to their file. `pub` shares a function, type, constant or field with other files.", "नाम अपनी फ़ाइल तक ही सीमित रहते हैं। `pub` से फ़ंक्शन, टाइप, कॉन्स्टेंट या फ़ील्ड दूसरी फ़ाइलों में चलते हैं।", "pub struct Point { pub x: i64, pub y: i64 }\npub fn origin() -> Point { return Point { x: 0, y: 0 } }"),
    ("E0201", "The call can fail, and the program must say what happens then.", "यह कॉल फ़ेल हो सकती है, और प्रोग्राम को बताना होगा कि तब क्या हो।", "let a = i64.parse(text)?          // pass the error up\nlet b = i64.parse(text) ?? 0      // use a default\nlet c = i64.parse(text) catch e { // handle it here\n  print(e)\n  return\n}"),
    ("E0202", "A function lists the errors it can pass on after `fails`.", "फ़ंक्शन जो एरर आगे भेज सकता है, वे `fails` के बाद लिखे जाते हैं।", "fn load(p: str) -> str fails IoError {\n  return fs.read_text(p)?\n}"),
    ("E0203", "There is nothing to handle, because this can never fail or be missing.", "यहाँ संभालने को कुछ नहीं, क्योंकि यह फ़ेल या खाली नहीं हो सकता।", ""),
    ("E0204", "After `catch` or `else` the variable must have a value, so the block may not simply end.", "`catch` या `else` के बाद वेरिएबल में वैल्यू होनी चाहिए, इसलिए ब्लॉक यूँ ही खत्म नहीं हो सकता।", ""),
    ("E0205", "`?` passes on errors. `??` gives a default for an error or a missing value.", "`?` एरर आगे भेजता है। `??` एरर या खाली वैल्यू के लिए डिफ़ॉल्ट देता है।", ""),
    ("E0132", "A bound says what a type parameter can do, so only types that can do it fit.", "bound बताता है कि टाइप पैरामीटर क्या कर सकता है, इसलिए वही टाइप चलता है जो यह कर सके।", "fn all<T: Show>(items: [T]) { }"),
    ("E0133", "`impl Show for User` must have exactly the functions of `interface Show`, written the same way.", "`impl Show for User` में `interface Show` के ठीक वही फ़ंक्शन, उसी रूप में होने चाहिए।", "impl Show for User {\n  fn show(self) -> str { return self.name.clone() }\n}"),
    ("E0134", "C code is outside what Pranish checks, so every call to it stands inside `unsafe { }` where a reader sees it.", "C का कोड Pranish की जाँच से बाहर है, इसलिए उसका हर कॉल `unsafe { }` के अंदर होता है, ताकि पढ़ने वाले को दिखे।", "unsafe { puts(\"namaste\") }"),
    ("E0135", "A C function takes and returns only simple values: numbers, `bool`, `str`, `[u8]` and `ffi.Ptr`.", "C का फ़ंक्शन सिर्फ़ सादी वैल्यू लेता और लौटाता है: संख्या, `bool`, `str`, `[u8]` और `ffi.Ptr`।", "extern \"C\" {\n  header \"string.h\"\n  fn strlen(text: str) -> usize\n}"),
    ("E0136", "`header`, `library` and `source` name the C files a program needs.", "`header`, `library` और `source` बताते हैं कि प्रोग्राम को कौन-सी C फ़ाइलें चाहिए।", "header \"math.h\"\nlibrary \"m\""),
    ("E0137", "A function value keeps its own copy of numbers, `bool`, text and functions. A list, map or struct cannot go inside it.", "फ़ंक्शन वैल्यू संख्या, `bool`, text और फ़ंक्शन की अपनी कॉपी रखती है। लिस्ट, map या struct उसके अंदर नहीं जा सकते।", "let count = names.len()\nlet big = sizes.filter(fn(x) => x > count)"),
    ("E0138", "Nothing around this function says what its parameter is, so write the type.", "आसपास कुछ नहीं बताता कि पैरामीटर किस टाइप का है, इसलिए टाइप लिखें।", "let double = fn(x: i64) => x * 2"),
    ("E0139", "Only a function that just reads its arguments and cannot fail can be stored or passed around.", "सिर्फ़ वही फ़ंक्शन रखा या भेजा जा सकता है जो अपने arguments को बस पढ़े और fail न हो।", "let parse = fn(s: str) => s.parse_i64() ?? 0"),
    ("E0140", "A value written inside quotes of the SQL text would become part of the text. It is sent to the database by itself, so no quotes are written.", "SQL के कोट के अंदर लिखी वैल्यू टेक्स्ट का हिस्सा बन जाती। वैल्यू database को अलग से जाती है, इसलिए कोट नहीं लिखते।", "conn.exec(sql\"DELETE FROM users WHERE name = ${name}\")?"),
    ("E0141", "SQL text holds one statement, and every value in it is written as `${...}`.", "SQL टेक्स्ट में एक ही statement होता है, और हर वैल्यू `${...}` से लिखी जाती है।", "conn.query(sql\"SELECT name FROM users WHERE age > ${least}\")?"),
    ("E0150", "A task must end before the block that started it ends, so `spawn` is written inside `scope { }`.", "task को उस block से पहले खत्म होना होता है जिसने उसे शुरू किया, इसलिए `spawn` को `scope { }` के अंदर लिखते हैं।", "scope {\n  spawn work(1)\n}"),
    ("E0151", "A database connection, a web request or a C pointer belongs to the task that opened it.", "database कनेक्शन, web request या C pointer उसी task का होता है जिसने उसे खोला।", "scope {\n  spawn {\n    print(\"open the database here, inside the task\")\n  }\n}"),
    ("E0152", "Every task works on its own copy, so two tasks can never change the same value by accident. To share a value, put it in a `Mutex`, or send results through a `Channel`.", "हर task अपनी कॉपी पर काम करता है, इसलिए दो task गलती से एक ही वैल्यू नहीं बदल सकते। साझा करने के लिए `Mutex` में रखें, या नतीजे `Channel` से भेजें।", "let total = Mutex.new(0)\nscope {\n  spawn {\n    total.with(fn(mut n) => { n += 1 })\n  }\n}"),
    ("E0153", "A task that can fail must be waited for, or nobody would ever see its error.", "जो task फ़ेल हो सकता है उसका इंतज़ार करना ज़रूरी है, वरना उसका एरर कोई नहीं देखेगा।", "scope {\n  let t = spawn load()\n  print(t.wait()?)\n}"),
    ("E0154", "Inside `with` the lock is held. Leaving early or starting tasks there would be a trap, so the block runs straight to its end.", "`with` के अंदर ताला लगा रहता है। वहाँ से बीच में निकलना या task शुरू करना जाल बन जाता, इसलिए block सीधा अंत तक चलता है।", "var found = 0\ntotal.with(fn(mut n) => { found = n })\nif found > 0 { return }"),
    ("E0155", "`spawn` starts a task from a call of your own function, or from a block.", "`spawn` आपके अपने फ़ंक्शन की कॉल से, या किसी block से task शुरू करता है।", "scope {\n  spawn work(1)\n  spawn { print(2) }\n}"),
    ("E0156", "An arena lives only until the end of its `arena` block, so it cannot be returned, stored, moved or given to a task. Pass it as `mut name: Arena<T>` or keep `Handle<T>` values.", "अखाड़ा सिर्फ़ अपने `arena` ब्लॉक के अंत तक रहता है, इसलिए इसे लौटाया, कहीं रखा, `take` से भेजा या task को नहीं दिया जा सकता। इसे `mut name: Arena<T>` से भेजें या `Handle<T>` रखें।", "arena nodes {\n  let h = nodes.add(1)\n  print(nodes[h])\n}"),
    ("E0157", "A fixed array `[T; N]` has a whole-number size `N` from 1 to 4096. Use a list `[T]` if the size is larger or changes.", "फिक्स्ड ऐरे `[T; N]` का आकार `N` 1 से 4096 के बीच की पूरी संख्या होता है। बड़ा या बदलने वाला आकार हो तो लिस्ट `[T]` लिखें।", "let grid: [i64; 4] = [0; 4]"),
    ("E0158", "A constant index on a fixed array `[T; N]` must be from `0` to `N - 1`.", "फिक्स्ड ऐरे `[T; N]` का स्थिर इंडेक्स `0` से `N - 1` के बीच होना चाहिए।", "let a: [i64; 3] = [10, 20, 30]\nprint(a[2])"),
    ("E0160", "A package file gives a name, a version and folders on this computer. A dependency is a local path. Nothing is downloaded and no script runs.", "पैकेज फ़ाइल में नाम, वर्शन और इस कंप्यूटर के फ़ोल्डर होते हैं। निर्भरता एक स्थानीय पथ है। कुछ डाउनलोड नहीं होता और कोई स्क्रिप्ट नहीं चलती।", "[package]\nname = \"money\"\nversion = \"0.1.0\"\n\n[dependencies]\nrate = { path = \"../rate\" }"),
    ("E0161", "The path is a folder next to the file that wrote it. That folder has its own pranish.toml, and the name there is the name you import.", "पथ उस फ़ाइल के पास का फ़ोल्डर है जिसने उसे लिखा। उस फ़ोल्डर की अपनी pranish.toml होती है, और वहाँ का नाम वही है जिसे आप import करते हैं।", "money = { path = \"../money\" }"),
    ("E0162", "Packages may use each other, but the chain must not return to a package already in it.", "पैकेज एक दूसरे का इस्तेमाल कर सकते हैं, पर सिलसिला ऐसे पैकेज पर वापस नहीं आ सकता जो उसमें पहले से है।", ""),
    ("E0163", "pranish.lock stores each package's name, version, path and a SHA-256 of its .pn files. If a file changed, run `pranish lock` again before check, run, build or test.", "pranish.lock हर पैकेज का नाम, वर्शन, पथ और उसकी .pn फ़ाइलों का SHA-256 रखती है। फ़ाइल बदलने पर check, run, build या test से पहले फिर `pranish lock` चलाएँ।", "pranish lock main.pn"),
    ("E0164", "Attributes such as `@packed`, `@align(N)`, `@section(\"...\")`, `@interrupt` and `@no_mangle` must match the declaration kind and arguments they allow.", "`@packed`, `@align(N)`, `@section(\"...\")`, `@interrupt` और `@no_mangle` जैसे एट्रिब्यूट सही डिक्लेरेशन और सही मान के साथ ही लगते हैं।", "@packed\nstruct Header {\n  magic: u32\n}"),
    ("E0165", "`asm` requires a plain text literal and `addr_of` requires a variable, field or element.", "`asm` को सादा टेक्स्ट लिटरल चाहिए और `addr_of` को वेरिएबल, फ़ील्ड या एलिमेंट चाहिए।", "unsafe {\n  asm(\"nop\")\n  let p = addr_of(x)\n}"),
    ("E0170", "A function's `needs` clause lists the capabilities it is allowed to use (`Fs`, `Net`, `Env`, `Proc`, `Ffi` for C code and assembly, or `Pure` for none).", "फ़ंक्शन का `needs` बताता है कि वह कौन-सी क्षमताएँ इस्तेमाल कर सकता है (`Fs`, `Net`, `Env`, `Proc`, या बिना किसी क्षमता के लिए `Pure`)।", "fn read_cfg() -> str fails IoError needs Fs {\n  return fs.read_text(\"cfg.txt\")?\n}"),
    ("E0172", "Deferred code runs when its block is left, so it cannot leave the block itself: no `return`, `break`, `continue`, `fail`, `?` or another `defer` inside it.", "defer वाला कोड block छोड़ते समय चलता है, इसलिए वह खुद block नहीं छोड़ सकता: उसके अंदर `return`, `break`, `continue`, `fail`, `?` या दूसरा `defer` नहीं चलता।", "defer { print(\"closed\") }"),
    ("E0206", "Errors are enums, so a caller can handle each case.", "एरर enum होते हैं, ताकि हर केस को संभाला जा सके।", "enum AppError { NotFound(str) }"),
    ("E0301", "Lists and structs have one owner. After you give one away, the old name is empty.", "लिस्ट और struct का एक ही मालिक होता है। किसी को दे देने के बाद पुराना नाम खाली हो जाता है।", "let a = [1, 2]\nlet b = a.clone()\nprint(a, b)"),
    ("E0302", "Reading a value is a loan. Only the owner may give it away; you can give a copy.", "वैल्यू पढ़ना उधार लेने जैसा है। उसे सिर्फ़ मालिक दे सकता है; आप कॉपी दे सकते हैं।", "fn keep(xs: [i64]) -> [i64] { return xs.clone() }"),
    ("E0303", "A value may not change while something else is reading it.", "जब कोई वैल्यू को पढ़ रहा हो, तब वह बदल नहीं सकती।", "for x in items.clone() { items.push(x) }"),
    ("E0304", "`mut` and `take` are written at the call too, so a reader sees that the value changes or leaves.", "`mut` और `take` कॉल पर भी लिखे जाते हैं, ताकि पढ़ने वाले को दिखे कि वैल्यू बदलेगी या चली जाएगी।", "sort_all(mut items)\nsave(take items)"),
    ("E0900", "This is planned but this version does not have it yet. See docs/ROADMAP.md.", "यह योजना में है पर इस वर्शन में नहीं है। docs/ROADMAP.md देखें।", ""),
    ("W0001", "An unused variable is often a mistake.", "जिस वेरिएबल का इस्तेमाल न हो, वह अक्सर ग़लती होती है।", ""),
    ("W0002", "`let` tells readers that the value stays the same.", "`let` से पता चलता है कि वैल्यू वही रहेगी।", ""),
    ("W0003", "The code above always leaves, so this part is never reached.", "ऊपर का कोड हमेशा बाहर निकल जाता है, इसलिए यह हिस्सा कभी नहीं चलता।", ""),
    ("W0004", "A value was computed and then dropped.", "वैल्यू निकाली गई पर इस्तेमाल नहीं हुई।", ""),
    ("W0005", "Cases are tried from top to bottom, so this one never runs.", "केस ऊपर से नीचे देखे जाते हैं, इसलिए यह कभी नहीं चलेगा।", ""),
    ("L0001", "A `bool` value already holds `true` or `false`, so comparing it to a boolean literal is redundant.", "`bool` वैल्यू में पहले से `true` या `false` होता है, इसलिए उसे बूलियन से तुलना करना अनावश्यक है।", "if ready { print(\"go\") }\nif not done { print(\"wait\") }"),
    ("L0002", "An `if` that only returns `true` and `false` can return the boolean condition directly.", "जो `if` सिर्फ़ `true` और `false` लौटाता है, वह सीधे शर्त लौटा सकता है।", "fn is_positive(n: i64) -> bool {\n  return n > 0\n}"),
    ("L0003", "An empty `if`, `else`, `for` or `while` block does nothing and may be unfinished code.", "खाली `if`, `else`, `for` या `while` ब्लॉक कुछ नहीं करता और अधूरा कोड हो सकता है।", ""),
    ("L0004", "An empty `catch` block silently drops an error. Handle it, or name the error starting with `_` to ignore it on purpose.", "खाली `catch` ब्लॉक एरर को चुपचाप छोड़ देता है। इसे संभालें, या जानबूझकर छोड़ने के लिए नाम `_` से शुरू करें।", "save() catch _ignored {}"),
    ("L0005", "When `i` is only used as `xs[i]`, iterating directly over `xs` is simpler and avoids index errors.", "जब `i` का उपयोग सिर्फ़ `xs[i]` में हो, तो सीधे `xs` पर लूप चलाना आसान है और इंडेक्स की ग़लती से बचाता है।", "for item in items {\n  print(item)\n}"),
    ("L0006", "Both sides of `and`, `or`, `==` or `!=` are identical, which is usually a typing mistake.", "`and`, `or`, `==` या `!=` के दोनों तरफ़ एक ही शर्त है, जो अक्सर टाइपिंग की ग़लती होती है।", ""),
    ("L0007", "Very long function bodies are harder to read and maintain. Split part of the logic into helper functions.", "बहुत बड़े फ़ंक्शन पढ़ने और संभालने में कठिन होते हैं। कुछ हिस्सा छोटे सहायक फ़ंक्शनों में बाँटें।", ""),
    ("L0008", "A function with many parameters is easy to call in the wrong order. Group related parameters into a `struct`.", "बहुत ज़्यादा पैरामीटर वाले फ़ंक्शन को ग़लत क्रम में कॉल करना आसान है। मिलते-जुलते पैरामीटर `struct` में रखें।", "struct Config { host: str, port: i64 }"),
    ("L0009", "Importing the same module twice in one file is redundant and can hide which name is meant.", "एक फ़ाइल में एक ही मॉड्यूल दो बार इंपोर्ट करना अनावश्यक है और कौन-सा नाम मतलब है यह छुपा सकता है।", "import std.list"),
];

pub fn explain(code: &str, lang: Lang) -> Option<String> {
    let c = code.to_uppercase();
    let (n, en, hi, ex) = ALL.iter().find(|e| e.0 == c)?;
    let mut o = format!("{n}: {}\n", if lang == Lang::Hi { hi } else { en });
    if !ex.is_empty() {
        o += if lang == Lang::Hi { "\nउदाहरण:\n" } else { "\nExample:\n" };
        for l in ex.lines() {
            o += &format!("  {l}\n");
        }
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_code_is_explained() {
        let all = [include_str!("lexer.rs"), include_str!("parser.rs"), include_str!("check.rs"), include_str!("moves.rs"), include_str!("package.rs"), include_str!("lint.rs")].concat();
        for part in all.split("Diag::new(\"").skip(1) {
            assert!(super::ALL.iter().any(|e| e.0 == &part[..5]), "{} has no explanation", &part[..5]);
        }
    }
}
