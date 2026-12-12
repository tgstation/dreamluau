#Changelog
## [0.3.1]

### Additions

- Added `table_hash(t)` for order-independent change detection on nested Luau tables. It returns a 16-digit hexadecimal fingerprint and checks up to 4,096 entries per call.
- Added `DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, globals)` to keep field reads like `memory.x` current when a host updates a table in place. Set it on the state that compiles the script, even if another state runs the bytecode.
- Added step budgets to limit a run by the number of Luau interrupt checks. Optimizations can skip checks at calls and loops. Time limits still apply alongside the budget.
  - `DREAMLUAU_SET_STEP_BUDGET(steps)` / `DREAMLUAU_CLEAR_STEP_BUDGET()` set a global default. `DREAMLUAU_SET_STATE_STEP_BUDGET(state, steps)` / `DREAMLUAU_CLEAR_STATE_STEP_BUDGET(state)` override it per state. Budgets must be at least 1.
  - Running out errors with `step budget reached`, or pauses the thread as `"sleep"` on states with preemptive yielding. `DREAMLUAU_AWAKEN` gives a fresh budget.
- Run results now include `"steps"`, and `DREAMLUAU_GET_STATE_STATS` includes `"total_steps"` and `"max_steps"`.
- Added `_exec.step_budget` and `_exec.steps_used` in Luau.
- Added `DREAMLUAU_TRY_COMPILE(state, code)`, which returns `list("status" = "ok", "bytecode" = ...)` or `list("status" = "error", "line" = ..., "message" = ...)` instead of throwing on a compile error. Luau only reports the first error and no column. `DREAMLUAU_COMPILE` still throws, unchanged.
- Added `DREAMLUAU_SET_STATE_FORBID_YIELD(state, forbid)` for callers that need an answer right away. While set, `sleep()` and any `coroutine.yield` that would pause the host raise a Luau error. `coroutine.isyieldable()` returns false on the host thread. Script-created coroutines can still yield to their caller. Previously parked threads stay queued. The setting cannot be combined with preemptive yielding or changed during a run. Limit errors on these states omit the advice to call `sleep` or `coroutine.yield`.

### Changes

- Loading source now counts compilation time toward the execution limit and reported elapsed time. A large script under a tight limit can fail before its first instruction, or pause on a state with preemptive yielding enabled. Precompile scripts when compilation should happen outside the execution budget.
- Preemption now pauses only the thread DM started. Previously, hitting a time limit inside a script-created coroutine could make `coroutine.resume` report success with no values. The child now gets a grace period to return. If it runs out, `coroutine.resume` returns false and the error.
- If you match execution errors by text, `cannot yield across C-call or metamethod boundary` is now `cannot yield across a coroutine, C-call or metamethod boundary`.

### Fixes

- If a queued thread finished, failed, or was closed from Luau, `DREAMLUAU_AWAKEN` and `DREAMLUAU_RESUME` now return `"error"` even when the deadline has expired. Previously, preemption could cause a panic or a false `"finished"` result.
- `DREAMLUAU_AWAKEN` now checks the deadline before running a sleeping script. Previously, even a script paused before its first line could change globals when awakened on an already expired tick.
- `DREAMLUAU_CALL_FUNCTION` and `DREAMLUAU_RESUME` now check time and step limits before entering Luau. Previously, a script could change state before its first interrupt, and a native function could finish without a check. With preemption enabled, pending arguments are saved for `DREAMLUAU_AWAKEN`.
- Fixed an issue where Luau callbacks invoked while loading a script could run outside the execution timer. These callbacks now also count toward the new step budget.
- Fixed `loadstring` and `package.loaders[1]` returning a function after a field lookup hit a time or step limit and exhausted any preemption grace period.
- A child coroutine calling `sleep()` or a failed sleep inside a callback could send the host's next `coroutine.yield()` to the sleep queue. DM now gets the expected yield index and can pass values back with `DREAMLUAU_RESUME`.
- A Rust callback panic could leave the execution timer running and expose the previous caller and traceback to later scripts. Dreamluau now restores the run state when a callback panics.

## [0.3.0]

### Breaking Changes

- `DREAMLUAU_CLEAR_REF_USERDATA` now takes a DM list (`DREAMLUAU_CLEAR_REF_USERDATA(list(...))`) instead of variadic arguments to avoid BYOND's `arglist()` refcount leak.
- Renamed the per-state execution limit macros in `dmsrc/api.dm` that were shadowing the global ones to `DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS`, `DREAMLUAU_SET_STATE_EXECUTION_LIMIT_SECS`, and `DREAMLUAU_CLEAR_STATE_EXECUTION_LIMIT`.

### Additions

- Made isolated states (`DREAMLUAU_NEW_STATE(TRUE)`) usable for sandboxed user scripts:
  - Added reusable host API templates (`DREAMLUAU_DEFINE_API` / `DREAMLUAU_LOAD_API`) and direct global injection (`DREAMLUAU_SET_GLOBAL`).
  - Added restricted datum proxy templates per typepath (`DREAMLUAU_DEFINE_OBJECT_API` / `DREAMLUAU_LOAD_OBJECT_API`) with `read_vars` and `methods`.
  - Added compile-time constant libraries (`DREAMLUAU_DEFINE_CONSTANTS` / `DREAMLUAU_LOAD_CONSTANTS`) that fold static `lib.MEMBER` lookups into bytecode while still mounting a read-only table for dynamic access.
  - Plain DM `/list` and `/alist` values passed into isolated states are now deep-copied into Luau tables (preserving cycles) instead of turning into `nil`.
  - Stripped Luau's filesystem `require`, locked chunk loading to text-only, added per-state memory limits (`DREAMLUAU_SET_STATE_MEMORY_LIMIT`, `DREAMLUAU_CLEAR_STATE_MEMORY_LIMIT`, `DREAMLUAU_GET_STATE_MEMORY_USAGE`, defaulting to 4 MiB on isolated states), and capped table conversion at 32 depth / 4096 entries.
  - Added `DREAMLUAU_IS_ISOLATED(state)`.
- Added preemptive yielding (`DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE)`) so scripts hitting their execution limit pause as `"sleep"` and can be resumed across ticks with `DREAMLUAU_AWAKEN`.
- Added shared tick deadlines (`DREAMLUAU_SET_TICK_DEADLINE_MILLIS(ms)` / `DREAMLUAU_CLEAR_TICK_DEADLINE()`), `_exec.tick_remaining` in Luau, and `"elapsed_ms"` on run results.
- Added incremental garbage collection stepping via `DREAMLUAU_STEP_GARBAGE(state)`.
- Added per-state compiler optimization level switching via `DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, level)` (`0`, `1`, or `2`).
- Added per-state and global profiling stats via `DREAMLUAU_GET_STATE_STATS(state)`, `DREAMLUAU_GET_ALL_STATS()`, and `DREAMLUAU_RESET_STATE_STATS(state)`.
- Added `is_true(value)` (DM truthiness, available in both normal and isolated states) and `warn(...)` wired to `DREAMLUAU_SET_WARN_WRAPPER`.
- Added `dreamluau.d.luau` type definitions with doc comments for `luau-lsp`.
- `DREAMLUAU_GET_TRACEBACK` now includes `[<source>:<line>]` on every stack frame with line info.
- Added `DREAMLUAU_COMPILE`, which compiles Luau source to bytecode (returned as a base64 string), and `DREAMLUAU_LOAD_BYTECODE`, which runs it later without parsing or compiling again. Only pass `DREAMLUAU_LOAD_BYTECODE` strings returned by `DREAMLUAU_COMPILE` from the same dreamluau build.

### Changes

- Updated `meowtonin` to `0.5` and `mlua` to `0.12.3`, and switched `dmsrc/api.dm` to auto-generated bindings with cached `load_ext` handles.
- Performance and refcount cleanups: borrowing userdata where safe, avoiding refcount churn in `clear_ref_userdata`, pre-sizing Luau tables, using `rustc_hash`'s `FxHashMap`/`FxHashSet`, and replacing `thread_local!` with single-threaded statics.

### Fixes

- Fixed `list.to_table` on pseudo-lists (`contents`, `overlays`, etc.), non-UTF-8 datum indexing errors, empty call paths, double `kill_state`, and mutable `_exec` globals.
- Fixed the GitHub Actions CI/release workflow.

## [0.2.2]

### Changes

- Replaces `ahash` with `rustc-hash`.

## [0.2.1]

### Changes

- Bumps the `ahash` dependency.

## [0.2.0]

### Breaking Changes

- The `meowtonin` dependency depends on breaking changes made to byondapi in 516.1674. 1673 and earlier are no longer supported.

### Changes

- `DREAMLUAU_CLEAR_REF_USERDATA` is now a variadic function, accepting any number of arguments at once.

## [0.1.4]

### Additions

- Individual states can have an execution limit override set with `set_state_execution_limit_millis` and `set_state_execution_limit_secs`, and cleared with `clear_state_execution_limit`. A state's execution limit override takes precedence over the global execution limit.

## [0.1.3]

### Additions

- An optional argument `isolated` can now be passed to `DREAMLUAU_NEW_STATE`. The following changes are applied to a state initialized with a truthy value of `isolated`:
  - The `dm`, `list`, and `pointer` modules are not added to the global environment
  - Function call and thread resume arguments other than `null`, numbers, and strings, are converted to `nil`

## [0.1.2]

### Changes

- A more informative error message has been provided when attempting to convert destructed userdata to a BYOND value.

## [0.1.1]

### Fixes

- Bumps the dependency for `time`, fixing certain failures being experienced by users building it from source in their own CI workflows.

## [0.1.0]

- Initial Release
