#Changelog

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
