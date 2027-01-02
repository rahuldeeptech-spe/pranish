# Error Recovery Diagnostics

## 1. Deterministic Typo Suggestions (`closest()`)
The `closest()` function resolves user typos by applying a deterministic algorithm rooted in character-level edit distances. It excludes stochastic selection based on random seeding, ensuring that identical input strings consistently yield identical correction lists.

*   **Algorithm:** Computes Levenshtein distance.
*   **Resolution:** Returns the top-n candidates sorted by edit similarity.

## 2. Unclosed-Delimiter Detection
The parser actively tracks unmatched opening delimiters across script nodes, brackets, and quotes. When a delimiter (e.g., `(`, `[`, `{`, `"`) is detected without a corresponding close, the system generates an identifier for the opener and flags the syntax tree node.

## 3. Foreign-Container Context Hints
In instances where code blocks exist outside their logical or syntactic containers, the system offers structural hints. This applies when user input:
*   Resides within a code boundary (e.g., `<html>`) but lacks semantic context.
*   Introduces variable definitions lacking access modifiers.

## 4. JSON Diagnostic Format (`version=1`)

The system serializes recovery attempts and detected errors into the following JSON structure.

### Schema

```json
{
  "version": "1",
  "timestamp_utc": "2023-10-27T12:00:00Z",
  "errors": [
    {
      "type": "unclosed_delimiter",
      "start_pos": { "line": 10, "col": 5 },
      "message": "Unclosed parenthesis",
      "suggestion": "Append ')'"
    },
    {
      "type": "typo_correction",
      "input_token": "pranish", 
      "suggestion": "function",
      "confidence": 0.85
    },
    {
      "type": "foreign_container",
      "detected_context": "styling_block",
      "hint": "Wrap initialization in a class constructor."
    }
  ]
}
```