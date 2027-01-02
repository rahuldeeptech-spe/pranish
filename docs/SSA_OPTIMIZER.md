# SSA Optimizer Documentation  
*Location:* `docs/SSA_OPTIMIZER.md`  

---  

## Overview  

The Pranish self‑host SSA optimizer resides in `selfhost/ir.pn`. It performs a series of classic and domain‑specific passes that transform the intermediate representation (IR) while preserving semantics. The passes are applied sequentially, each operating on the same SSA form, allowing aggressive transformations without breaking later analyses.

| Pass | Goal | Main Implementation Details |
|------|------|------------------------------|
| **Constant Folding** | Evaluate constant expressions at compile time. | - Recursively evaluate `BinOp`, `UnaryOp`, `Call` nodes.<br>- Replace with `IntLit`/`FloatLit` or `StringLit` when possible.<br>- Propagate resulting constants to use sites. |
| **Copy Propagation** | Eliminate redundant moves of the same value. | - Track the defining definition of each SSA variable.<br>- Replace uses of a variable with the definition’s value when they are copies.<br>- Insert `Phi` nodes as needed to maintain SSA invariants. |
| **Common Subexpression Elimination (CSE)** | Remove duplicate computations of the same pure expression. | - Compute a hash of the expression’s operands and operator.<br>- Use a map (`CSECache`) to store previously computed results.<br>- Replace later occurrences with the earlier definition; handle `Phi` nodes carefully. |
| **Algebraic Simplification** | Apply algebraic identities to simplify expressions. | - Recognize patterns such as `x + 0 → x`, `x * 1 → x`, `x - x → 0`, etc.<br>- Use a set of rewrite rules; each rule may produce a new node that feeds back into the worklist. |
| **Strength Reduction** | Replace expensive operations with cheaper equivalents. | - `x * 2 → x + x`, `x * 4 → x + x + x + x`, etc.<br>- `i % 2 → (i & 1)`, `i / 2 → (i >> 1)` for known constants.<br>- Insert new temporary variables for repeated subexpressions. |
| **Dead Code Elimination (DCE)** | Remove unreachable or unused code. | - Perform a reverse‑postorder walk to mark *dead* definitions (no live successors).<br>- Delete dead nodes and rewire the SSA graph; update `Phi` arguments accordingly. |
| **Map.get ?? default `__rt_map_has` safety** | Safe map lookup with default handling. | - Implements a runtime‑checked `Map.get` operation that returns a default when the key is absent.<br>- Inserts a guard (`if (map.containsKey(k)) … else …`) to avoid undefined behavior.<br>- The guard is lowered to a `Branch` that jumps to the default path when the map lookup fails, preserving SSA form. |

---

## Pass Execution Order  

1. **Constant Folding** – simplifies expressions early, enabling more opportunities for the subsequent passes.  
2. **Copy Propagation** – removes redundant moves, often making CSE and algebraic simplification more effective.  
3. **CSE** – collapses duplicate pure computations; may create new constant values that feed back into Constant Folding.  
4. **Algebraic Simplification** – rewrites expressions using domain‑specific identities; can produce new constants or expose strength‑reduction opportunities.  
5. **Strength Reduction** – replaces expensive ops (multiplication, division, modulo) with cheaper integer/bit operations.  
6. **DCE** – cleans up any dead code introduced or left over by earlier passes.  
7. **Map.get ?? default `__rt_map_has` safety** – final safety‑oriented pass that guarantees well‑defined behavior for map lookups, inserting necessary runtime checks without breaking SSA invariants.

---

## Detailed Pass Descriptions  

### 1. Constant Folding  

* **When to run:** Immediately after IR construction, before any structural transformations.  
* **Algorithmic steps:**  
  1. Traverse the worklist depth‑first.  
  2. For each node, attempt to evaluate its operands if they are already constants.  
  3. If the node’s operation is pure and the evaluation succeeds, replace the node with a literal (`IntLit`, `FloatLit`, `StringLit`).  
  4. Record the new literal in a `ConstMap` for fast lookup by later passes.  

* **Safety:** No side‑effects are introduced; only pure computations are folded.  

### 2. Copy Propagation  

* **Key idea:** An SSA variable is *dead* after its defining statement unless it is a `Phi`.  
* **Procedure:**  
  1. Maintain a `defMap: Var → DefiningNode`.  
  2. When processing a `Move` (`x = y`), set `defMap[x] = defMap[y]`.  
  3. For each use of `x`, replace it with `defMap[y]` if `y` is not a `Phi`.  
  4. Insert a new `Phi` node if a variable’s definition changes across control‑flow joins.  

* **Interaction:** May create new `Phi` nodes, which are handled by later passes (especially CSE).  

### 3. Common Subexpression Elimination (CSE)  

* **Cache key:** Hash of the operation and its operand values (or symbolic placeholders).  
* **Steps:**  
  1. For each expression, compute its key.  
  2. If the key exists in `CSECache`, replace the current node’s use with the cached definition.  
  3. Otherwise, insert the current node into the cache.  

* **Handling Phis:** Use a *canonical* representation for `Phi` arguments; if all incoming values are identical, treat the `Phi` as a constant.  

### 4. Algebraic Simplification  

* **Rewrite rules** (examples):  

  - `x + 0 → x`  
  - `x - 0 → x`  
  - `x * 1 → x`  
  - `x / 1 → x`  
  - `x * 0 → 0`  
  - `x - x → 0`  

* **Implementation:** Apply rules iteratively until a fix‑point is reached. Each successful rewrite creates a new node, which is added back to the worklist.  

* **Constraint:** Only apply rules that preserve semantics (no overflow assumptions unless explicitly documented).  

### 5. Strength Reduction  

* **Target patterns:**  

  - `x * c` where `c` is a power of two → shift (`x << n`).  
  - `x * 2 → x + x`, `x * 4 → x + x + x + x`, etc.  
  - `x / 2 → x >> 1`, `x % 2 → (x & 1)`.  

* **Procedure:**  
  1. Detect constant multiplier/divisor.  
  2. Create a new temporary (`tmp`) for the reduced expression.  
  3. Replace all uses of the original expression with `tmp`.  

* **Note:** Strength reduction may increase the number of temporaries; DCE will later clean up any dead ones.  

### 6. Dead Code Elimination (DCE)  

* **Liveness analysis:** Perform a backward pass from the exit block, marking definitions that have live successors.  
* **Removal:** Delete any node that is not reachable from a live definition (including orphan `Phi` nodes).  
* **SSA fix‑up:** After deletion, re‑link `Phi` arguments; missing arguments are replaced by a `Phi` that defines a constant (e.g., `0`).  

### 7. Map.get ?? default `__rt_map_has` Safety  

* **Purpose:** Guarantees that a map lookup never yields an undefined value, which could lead to memory‑safety violations in the runtime.  
* **Implementation details:**  

  1. The IR representation of a map lookup is a `Call` to a runtime helper `__rt_map_get`.  
  2. The helper returns either the found value or a sentinel indicating “absent”.  
  3. A subsequent `Branch` decides whether to use the found value or the supplied default.  

* **SSA impact:** The branch introduces a new control‑flow join; `Phi` nodes may be required to merge the two possible values. The pass ensures that the resulting `Phi` respects the map’s element type.  

* **Safety guarantee:** The generated code always evaluates to a defined value, preventing use‑after‑free or out‑of‑bounds accesses that could arise from an absent key.  

---

## Integration Points  

* **Pass pipeline** is defined in `selfhost/ir.pn` as a `List<Pass>`.  
* Each pass implements the interface `Pass { fun run(state: OptimizationState): OptimizationState }`.  
* The `OptimizationState` contains the SSA graph, a worklist, and auxiliary maps (`ConstMap`, `CSECache`, `defMap`, etc.).  

---

## Performance Considerations  

* **Worklist ordering** matters: constant folding first reduces the size of the graph, making later passes faster.  
* **Cache reuse**: `CSECache` and `ConstMap` are cleared only at the start of the pipeline; they retain values across passes to avoid recomputation.  
* **Memory pressure**: DCE may temporarily increase the number of temporaries; the SSA representation is compact, but large functions may need heap‑allocated temporaries for intermediate results.  

---

## Testing & Validation  

* **Unit tests** for each pass are located in `selfhost/ir_test.rs`.  
* **Regression suite** runs the full pipeline on a set of benchmark IR files and verifies that the final output matches the reference assembly.  
* **Safety checks** ensure that the `__rt_map_has` pass never produces a `null` or uninitialized value; sanitizers are enabled in CI.  

---

## Conclusion  

The Pranish self‑host SSA optimizer provides a robust, composable set of transformations that improve performance and correctness of generated code. By following the documented order and respecting the safety constraints—especially the final map‑lookup guard—developers can reliably extend or modify the pipeline while preserving the guarantees of SSA form.  

---  

*Generated on 2025‑11‑03.*