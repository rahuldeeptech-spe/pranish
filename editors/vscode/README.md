# Pranish (.pn)

Works in VS Code 1.75 or newer and in editors built from the same source, such as RDCode.

- Colours and brackets
- Errors and warnings when a file is opened or saved, in English or Hindi (`pranish.messages`)
- Quick fixes where the compiler offers one
- **Pranish: Run this file** and **Pranish: Test this file**
- **Pranish: Debug this file**: click left of a line to set a breakpoint, step, and look at values and the call stack. Uses `lldb-dap` (on a Mac it comes with the Xcode command line tools; `pranish.lldbDap` names another one). Variables show with a number at the end, such as `name_3`
- Completion, a description on hover, go to definition and rename within a file, through `pranish lsp`
- `pranish.output`: show a running program in the terminal, or in a box of its own called Pranish Output (**Pranish: Stop the program in the output box**)
- **Pranish: Choose the language of the code**: English, हिन्दी or संस्कृत. You keep typing in English and each built-in word changes as you finish it. `fn ` becomes `फलन `. The open file is converted too. Undo brings the English word back.

The compiler must be installed: `cargo install --path compiler`.

Build the package with `python3 tools/vsix.py`, then open the Extensions panel, choose **... > Install from VSIX**, and select `pranish-0.5.0.vsix`.
