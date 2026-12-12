#include "../../dmsrc/api.dm"

/proc/print(_state_id, list/arguments)
	world.log << arguments.Join(" ")

/world/Topic(T, address)
	var/list/params = params2list(T)
	var/test_to_run = params["test"]
	if(test_to_run)
		try
			call("/proc/[test_to_run]")()
		catch(var/exception/e)
			return "[e]"

#define TEST(name, body, cleanup...) /proc/##name() \
{ \
	var/state = DREAMLUAU_NEW_STATE(); \
	var/error; \
	try \
	{ \
		##body \
	} \
	catch(var/e) \
	{ \
		error = e; \
	} \
	##cleanup \
	DREAMLUAU_KILL_STATE(state);\
	if(error) \
	{ \
		throw e; \
	} \
}

TEST(hello_world,
	DREAMLUAU_SET_PRINT_WRAPPER("/proc/print");\
	var/result = DREAMLUAU_LOAD(state, "print(\"Hello World!\")");\
	assert_result(result, "finished", 0),
	DREAMLUAU_SET_PRINT_WRAPPER(null);)

TEST(usr_pushing,
	var/mob/M = new();\
	DREAMLUAU_SET_USR_TO(M);\
	var/result_1 = DREAMLUAU_LOAD(state, "return dm.usr");\
	assert_result(result_1, "finished", list(M));\
	var/result_2 = DREAMLUAU_LOAD(state, "return dm.usr");\
	assert_result(result_2, "finished", list(null)))

TEST(calling,
	var/result_1 = DREAMLUAU_LOAD(state, "function foo() return \"foo\" end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("foo"), list());\
	assert_result(result_2, "finished", list("foo")))

TEST(sleeping,
	var/result_1 = DREAMLUAU_LOAD(state, "sleep() return \"foo\"");\
	assert_result(result_1, "sleep");\
	var/result_2 = DREAMLUAU_LOAD(state, "sleep() return \"bar\"");\
	assert_result(result_2, "sleep");\
	var/result_3 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_3, "finished", list("foo"));\
	var/result_4 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_4, "finished", list("bar")))

TEST(yielding,
	var/result_1 = DREAMLUAU_LOAD(state, "return coroutine.yield(\"foo\")");\
	assert_result(result_1, "yield", list("foo"));\
	var/result_2 = DREAMLUAU_LOAD(state, "return coroutine.yield(\"bar\")");\
	assert_result(result_2, "yield", list("bar"));\
	var/result_3 = DREAMLUAU_RESUME(state, 1, list("baz"));\
	assert_result(result_3, "finished", list("baz"));\
	var/result_4 = DREAMLUAU_RESUME(state, 0, list("quux"));\
	assert_result(result_4, "finished", list("quux")))

TEST(host_yield_after_sleep,
	var/child = DREAMLUAU_LOAD(state, "local co = coroutine.create(sleep); local ok = coroutine.resume(co); return coroutine.yield(ok, coroutine.status(co))");\
	assert_result(child, "yield", list(TRUE, "suspended"));\
	assert_result(DREAMLUAU_RESUME(state, child["index"], list("reply")), "finished", list("reply"));\
	var/failed = DREAMLUAU_LOAD(state, "local ok = pcall(table.sort, {2, 1}, sleep); return coroutine.yield(ok)");\
	assert_result(failed, "yield", list(FALSE));\
	assert_result(DREAMLUAU_RESUME(state, failed["index"], list(42)), "finished", list(42)))

/proc/get_wrapper()
	return "bar"

TEST(reading,
	var/obj/O = new();\
	O.name = "foo";\
	var/result_1 = DREAMLUAU_LOAD(state, "function read(thing, var) return thing\[var\] end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("read"), list(O, "name"));\
	assert_result(result_2, "finished", list("foo"));\
	DREAMLUAU_SET_VAR_GET_WRAPPER("get_wrapper");\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("read"), list(O, "name"));\
	assert_result(result_3, "finished", list("bar")),
	DREAMLUAU_SET_VAR_GET_WRAPPER(null);)

/proc/set_wrapper(datum/D, var_name)
	D.vars[var_name] = "baz"

TEST(writing,
	var/obj/O = new();\
	var/result_1 = DREAMLUAU_LOAD(state, "function write(thing, var, value) thing\[var\] = value end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("write"), list(O, "name", "foo"));\
	assert_result(result_2, "finished", 0);\
	ASSERT_EQ(O.name, "foo");\
	DREAMLUAU_SET_VAR_SET_WRAPPER("set_wrapper");\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("write"), list(O, "name", "bar"));\
	assert_result(result_3, "finished", 0);\
	ASSERT_EQ(O.name, "baz"),
	DREAMLUAU_SET_VAR_SET_WRAPPER(null);)

TEST(variants,
	var/result_1 = DREAMLUAU_LOAD(state, "return function() end, coroutine.create(function() end)");\
	assert_result(result_1, "finished", variants = list("function", "thread"));\
	var/result_2 = DREAMLUAU_LOAD(state, "return {\"foo\", \"bar\", \"baz\"}");\
	assert_result(result_2, "finished", list("foo", "bar", "baz")))

TEST(clear_ref_userdata,
	var/obj/O1 = new();\
	var/obj/O2 = new();\
	var/base_1 = refcount(O1);\
	var/base_2 = refcount(O2);\
	var/result_1 = DREAMLUAU_LOAD(state, "function hold(x, y) held_1 = x; held_2 = y end; function read_held() return held_1.name end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("hold"), list(O1, O2));\
	assert_result(result_2, "finished", 0);\
	ASSERT_EQ(refcount(O1), base_1 + 1);\
	ASSERT_EQ(refcount(O2), base_2 + 1);\
	DREAMLUAU_CLEAR_REF_USERDATA(list(O1, O2));\
	ASSERT_EQ(refcount(O1), base_1);\
	ASSERT_EQ(refcount(O2), base_2);\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("read_held"));\
	assert_result(result_3, "error", errmsg = "destructed"))

TEST(refcount_borrowing,
	var/obj/O = new();\
	O.name = "borrow_test";\
	var/list/L = list(O, "x");\
	var/base_o = refcount(O);\
	var/base_l = refcount(L);\
	var/result_1 = DREAMLUAU_LOAD(state, "function poke(o, l) local s = tostring(o); local eq = (o == o); local n = #l; local seen = 0; for _, _ in l do seen += 1 end; local f = list.filter(l, '/obj'); local t = list.to_table(l); return s, eq, n, seen, dm.is_valid_ref(o), #f, t\[1\] == o end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("poke"), list(O, L));\
	assert_result(result_2, "finished", list("the borrow_test", 1, 2, 2, 1, 1, 1));\
	DREAMLUAU_COLLECT_GARBAGE(state);\
	ASSERT_EQ(refcount(O), base_o);\
	ASSERT_EQ(refcount(L), base_l))

TEST(pointers,
	var/x = "hello";\
	var/obj/O = new();\
	var/result_1 = DREAMLUAU_LOAD(state, "function test_ptr(p, o) local before = pointer.read(p); pointer.write(p, 'world'); return before, pointer.unwrap(p), pointer.unwrap(o) == o end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("test_ptr"), list(&x, O));\
	assert_result(result_2, "finished", list("hello", "world", 1));\
	ASSERT_EQ(x, "world"))

TEST(pseudo_lists,
	var/mob/M = new();\
	var/obj/O = new(M);\
	O.name = "inside_mob";\
	var/result_1 = DREAMLUAU_LOAD(state, "function inspect(m) local t = list.to_table(m.contents); local f = list.filter(m.contents, '/obj'); return tostring(t\[1\]), #f, tostring(f\[1\]) end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("inspect"), list(M));\
	assert_result(result_2, "finished", list("the inside_mob", 1, "the inside_mob")))

TEST(execution_limits,
	var/result_default = DREAMLUAU_LOAD(state, "return _exec.limit");\
	assert_result(result_default, "finished", list(100));\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 25);\
	var/result_millis = DREAMLUAU_LOAD(state, "return _exec.limit");\
	assert_result(result_millis, "finished", list(25));\
	var/result_timeout = DREAMLUAU_LOAD(state, "while true do end");\
	assert_result(result_timeout, "error", errmsg = "execution limit reached");\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_SECS(state, 0.25);\
	var/result_secs = DREAMLUAU_LOAD(state, "return _exec.limit");\
	assert_result(result_secs, "finished", list(250));\
	DREAMLUAU_CLEAR_STATE_EXECUTION_LIMIT(state);\
	var/result_cleared = DREAMLUAU_LOAD(state, "return _exec.limit");\
	assert_result(result_cleared, "finished", list(100)))

/proc/capture_traceback()
	return DREAMLUAU_GET_TRACEBACK(1)

TEST(traceback,
	var/obj/O = new();\
	O.name = "trace_obj";\
	var/result_1 = DREAMLUAU_LOAD(state, "function inner_fn(msg, count, obj) return dm.global_procs.capture_traceback() end; function outer_fn(obj) return inner_fn('hi', 42, obj) end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("outer_fn"), list(O));\
	assert_result(result_2, "finished", 1);\
	var/trace = result_2["return_values"][1];\
	ASSERT_EQ_MSG(trace, "inner fn(\"hi\", 42, the trace_obj (/obj)) \[input:1\]\nouter fn(the trace_obj (/obj)) \[input:1\]", "unexpected traceback: [trace]"))

TEST(require_module,
	fdel("test_req_mod.luau");\
	fdel("test_req_dir/sub_mod.luau");\
	text2file("return 123", "test_req_mod.luau");\
	text2file("return 456", "test_req_dir/sub_mod.luau");\
	var/result_1 = DREAMLUAU_LOAD(state, "return package.path");\
	assert_result(result_1, "finished", list("?.luau;?.lua"));\
	var/result_2 = DREAMLUAU_LOAD(state, "return require('test_req_mod')");\
	assert_result(result_2, "finished", list(123));\
	var/result_3 = DREAMLUAU_LOAD(state, "return package.loaded\['test_req_mod'\]");\
	assert_result(result_3, "finished", list(123));\
	world.SetConfig("env", "LUAU_PATH", "test_req_dir/?.luau");\
	var/result_4 = DREAMLUAU_LOAD(state, "return package.path, require('sub_mod')");\
	assert_result(result_4, "finished", list("test_req_dir/?.luau", 456));\
	world.SetConfig("env", "LUAU_PATH", "");\
	var/result_5 = DREAMLUAU_LOAD(state, "return require('test_req_dir.sub_mod')");\
	assert_result(result_5, "error", errmsg = "module 'test_req_dir.sub_mod' not found");\
	var/result_6 = DREAMLUAU_LOAD(state, "return require('')");\
	assert_result(result_6, "error", errmsg = "module '' not found"),
	world.SetConfig("env", "LUAU_PATH", null);\
	fdel("test_req_mod.luau");\
	fdel("test_req_dir/sub_mod.luau");\
	fdel("test_req_dir/");)

TEST(empty_call_path,
	var/caught = "";\
	try\
		DREAMLUAU_CALL_FUNCTION(state, list(), list());\
	catch(var/exception/err)\
		caught = err.name;\
	ASSERT_FINDTEXT(caught, "function path cannot be empty", "expected empty path error, got: [caught]"))

TEST(double_kill_state,
	var/extra = DREAMLUAU_NEW_STATE();\
	DREAMLUAU_KILL_STATE(extra);\
	var/caught = "";\
	try\
		DREAMLUAU_KILL_STATE(extra);\
	catch(var/exception/err)\
		caught = err.name;\
	ASSERT_FINDTEXT(caught, "No state at index", "expected missing state error, got: [caught]"))

TEST(table_conversion_edge_cases,
	var/result_1 = DREAMLUAU_LOAD(state, "return { \[0\] = function() end }");\
	assert_result(result_1, "finished", 1);\
	var/result_2 = DREAMLUAU_LOAD(state, "return { \[1e12\] = 'big', 'first' }");\
	assert_result(result_2, "finished", list(list("first"))))

TEST(invalid_datum_indexing,
	var/obj/O = new();\
	var/result_1 = DREAMLUAU_LOAD(state, "function bad_utf8(o) return o\['\\255'\] end; function bad_key(o) return o\[{}\] end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("bad_utf8"), list(O));\
	assert_result(result_2, "error", errmsg = "Invalid UTF-8");\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("bad_key"), list(O));\
	assert_result(result_3, "error", errmsg = "can only be indexed by string,"))

TEST(mutable_exec_globals,
	DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, list("memory"));\
	var/result_1 = DREAMLUAU_LOAD(state, "function get_limit() return _exec.limit end; function get_next_yield() return _exec.next_yield_index end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("get_limit"), list());\
	assert_result(result_2, "finished", list(100));\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 42);\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("get_limit"), list());\
	assert_result(result_3, "finished", list(42));\
	var/result_4 = DREAMLUAU_CALL_FUNCTION(state, list("get_next_yield"), list());\
	assert_result(result_4, "finished", list(0));\
	var/result_5 = DREAMLUAU_LOAD(state, "return coroutine.yield()");\
	assert_result(result_5, "yield", 0);\
	var/result_6 = DREAMLUAU_CALL_FUNCTION(state, list("get_next_yield"), list());\
	assert_result(result_6, "finished", list(1)))

TEST(isolated_hardening,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	ASSERT_EQ(DREAMLUAU_IS_ISOLATED(state), 1);\
	var/result_1 = DREAMLUAU_LOAD(state, "return dm == nil, list == nil, pointer == nil, package == nil, require == nil");\
	assert_result(result_1, "finished", list(1, 1, 1, 1, 1));\
	var/globals = DREAMLUAU_GET_GLOBALS(state);\
	ASSERT(islist(globals));\
	var/caught = "";\
	try\
		DREAMLUAU_LOAD(state, ascii2text(5) + "not_text_bytecode");\
	catch(var/exception/err)\
		caught = err.name;\
	ASSERT_FINDTEXT(caught, "syntax error", "expected text-mode syntax error, got: [caught]"))

TEST(memory_limits,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	var/usage = DREAMLUAU_GET_STATE_MEMORY_USAGE(state);\
	ASSERT(usage > 0);\
	ASSERT(usage < 4194304);\
	DREAMLUAU_SET_STATE_MEMORY_LIMIT(state, usage + 65536);\
	var/result_oom = DREAMLUAU_LOAD(state, "local s = 'a'; while true do s ..= s end");\
	assert_result(result_oom, "error", errmsg = "not enough memory");\
	DREAMLUAU_COLLECT_GARBAGE(state);\
	DREAMLUAU_CLEAR_STATE_MEMORY_LIMIT(state);\
	var/result_ok = DREAMLUAU_LOAD(state, "return 1 + 1");\
	assert_result(result_ok, "finished", list(2)))

TEST(table_hash_unchanged,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	var/result = DREAMLUAU_LOAD(state, "local t = {a = 1, b = {x = false}, c = 'cat'}; local h = table_hash(t); local u = {c = 'cat'}; u.b = {x = false}; u.a = 1; return #h, h == table_hash(t), h == table_hash(u)");\
	assert_result(result, "finished", list(16, TRUE, TRUE)))

TEST(table_hash_nested_change,
	var/result = DREAMLUAU_LOAD(state, "local t = {a = {b = {count = 1}}}; local before = table_hash(t); t.a.b.count = 2; return before ~= table_hash(t)");\
	assert_result(result, "finished", list(TRUE)))

TEST(table_hash_limits,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	var/cycle = DREAMLUAU_LOAD(state, "local x = {a = 1}; local t = {x, x}; x.parent = t; return table_hash(t) == table_hash({{a = 1}, {a = 1}})");\
	assert_result(cycle, "finished", list(TRUE));\
	var/deep = DREAMLUAU_LOAD(state, "local x = {a = 1, child = {b = 1}}; local t = x; for i = 1, 6 do t = {t} end; local h = table_hash(t); x.child.b = 2; assert(h == table_hash(t)); x.a = 2; return h ~= table_hash(t)");\
	assert_result(deep, "finished", list(TRUE));\
	var/big = DREAMLUAU_LOAD(state, "local s = string.rep('a', 200000); local t = {s = s}; local h = table_hash(t); assert(h == table_hash({s = s})); t.s = s:sub(1, -2) .. 'b'; return h ~= table_hash(t)");\
	assert_result(big, "finished", list(TRUE));\
	var/wide = DREAMLUAU_LOAD(state, "local t = {table.create(4095, true)}; table_hash(t); t.extra = function() end; return table_hash(t)");\
	assert_result(wide, "error", errmsg = "table_hash exceeds entry limit"))

TEST(isolated_conversion_caps,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_PRINT_WRAPPER("/proc/print");\
	var/result_sparse = DREAMLUAU_LOAD(state, "return { \[10000000\] = 1 }");\
	assert_result(result_sparse, "finished", variants = list("error"));\
	ASSERT_FINDTEXT(result_sparse["return_values"][1], "conversion entry limit", "unexpected sparse error: [result_sparse["return_values"][1]]");\
	var/result_wide = DREAMLUAU_LOAD(state, "local t = {}; for i = 1, 5000 do t\[i\] = i end; return t");\
	assert_result(result_wide, "finished", variants = list("error"));\
	ASSERT_FINDTEXT(result_wide["return_values"][1], "conversion entry limit", "unexpected wide error: [result_wide["return_values"][1]]");\
	var/result_deep = DREAMLUAU_LOAD(state, "local t = {}; for i = 1, 50 do t = { t } end; print(t)");\
	assert_result(result_deep, "error", errmsg = "nesting depth exceeds limit"),
	DREAMLUAU_SET_PRINT_WRAPPER(null);)

/proc/api_echo(state_id, list/arguments)
	return list("state" = state_id, "first" = arguments[1], "count" = length(arguments))

/proc/api_add(state_id, list/arguments)
	return arguments[1] + arguments[2]

/obj/test_door
	name = "Bridge Door"
	var/locked = TRUE
	var/secret = "hunter2"

/proc/lua_door_open(state_id, obj/test_door/target, list/arguments)
	if(arguments[1] == "override")
		target.locked = FALSE
	return list("opened" = !target.locked, "state" = state_id)

/proc/lua_obj_ping(state_id, obj/target, list/arguments)
	return "ping:[target.name]"

/proc/api_unwrap_door(state_id, list/arguments)
	var/obj/test_door/D = arguments[1]
	if(!istype(D))
		return "not_a_door"
	return D.secret

TEST(isolated_list_deep_copy,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	var/mob/M = new();\
	var/list/nested = list("a" = 10, "inner" = list(1, 2, 3), "hidden" = M);\
	var/list/cyclic = list("label" = "loop");\
	cyclic["self"] = cyclic;\
	var/result_1 = DREAMLUAU_LOAD(state, "function inspect(t, c) return t.a, t.inner\[2\], t.hidden == nil, c.label, c.self == c end; function wait_pkt() local p = coroutine.yield(); return p.msg, p.nums\[1\] end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("inspect"), list(nested, cyclic));\
	assert_result(result_2, "finished", list(10, 2, 1, "loop", 1));\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("wait_pkt"), list());\
	assert_result(result_3, "yield", 0);\
	var/result_4 = DREAMLUAU_RESUME(state, result_3["index"], list(list("msg" = "ok", "nums" = list(99))));\
	assert_result(result_4, "finished", list("ok", 99)))

TEST(isolated_apis,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_DEFINE_API("test_kit", list(\
		"echo" = /proc/api_echo,\
		"math_ext" = list("add" = /proc/api_add),\
	));\
	DREAMLUAU_LOAD_API(state, "test_kit");\
	DREAMLUAU_SET_GLOBAL(state, "CONFIG", list("tag" = "unit-7"));\
	var/result_1 = DREAMLUAU_LOAD(state, "local r = echo(CONFIG.tag, 42); return r.state == _state_id, r.first, r.count, math_ext.add(3, 4)");\
	assert_result(result_1, "finished", list(1, "unit-7", 2, 7));\
	var/result_ro = DREAMLUAU_LOAD(state, "math_ext.add = nil");\
	assert_result(result_ro, "error", errmsg = "readonly");\
	var/result_cap = DREAMLUAU_LOAD(state, "echo({ \[10000000\] = 1 })");\
	assert_result(result_cap, "error", errmsg = "conversion entry limit"),
	DREAMLUAU_DEFINE_API("test_kit", null);)

TEST(limited_objects,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_DEFINE_API("door_helpers", list("unwrap_door" = /proc/api_unwrap_door));\
	DREAMLUAU_DEFINE_OBJECT_API("generic_obj", /obj, list(\
		"read_vars" = list("name"),\
		"methods" = list("ping" = /proc/lua_obj_ping),\
	));\
	DREAMLUAU_DEFINE_OBJECT_API("door_control", /obj/test_door, list(\
		"read_vars" = list("name", "locked"),\
		"methods" = list("open" = /proc/lua_door_open),\
	));\
	DREAMLUAU_LOAD_API(state, "door_helpers");\
	DREAMLUAU_LOAD_OBJECT_API(state, "generic_obj");\
	DREAMLUAU_LOAD_OBJECT_API(state, "door_control");\
	var/obj/test_door/D = new();\
	var/obj/O = new();\
	O.name = "crate";\
	var/mob/M = new();\
	var/base_d = refcount(D);\
	var/result_1 = DREAMLUAU_LOAD(state, "function test_all(doors, o, m) local d = doors\[1\]; local before = d.locked; local res = d:open('override'); return d.name, before, d.locked, res.opened, o:ping(), m == nil, unwrap_door(d), d end; function bad_var(d) return d.secret end; function bad_write(d) d.name = 'x' end; function bad_self(d, o) return d.open(o) end; function hold(d) held_door = d end; function use_held() return held_door.name end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("test_all"), list(list(D), O, M));\
	assert_result(result_2, "finished", list("Bridge Door", 1, 0, 1, "ping:crate", 1, "hunter2", D));\
	result_2 = null;\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("bad_var"), list(D));\
	assert_result(result_3, "error", errmsg = "not accessible");\
	var/result_4 = DREAMLUAU_CALL_FUNCTION(state, list("bad_write"), list(D));\
	assert_result(result_4, "error", errmsg = "cannot modify fields");\
	var/result_5 = DREAMLUAU_CALL_FUNCTION(state, list("bad_self"), list(D, O));\
	assert_result(result_5, "error", errmsg = "expected limited object");\
	var/result_6 = DREAMLUAU_CALL_FUNCTION(state, list("hold"), list(D));\
	assert_result(result_6, "finished", 0);\
	ASSERT_EQ(refcount(D), base_d + 1);\
	DREAMLUAU_CLEAR_REF_USERDATA(list(D));\
	ASSERT_EQ(refcount(D), base_d);\
	var/result_7 = DREAMLUAU_CALL_FUNCTION(state, list("use_held"), list());\
	assert_result(result_7, "error", errmsg = "destructed"),
	DREAMLUAU_DEFINE_API("door_helpers", null);\
	DREAMLUAU_DEFINE_OBJECT_API("generic_obj", null, null);\
	DREAMLUAU_DEFINE_OBJECT_API("door_control", null, null);)

TEST(dm_truthiness,
	var/obj/O = new();\
	var/list/L = list();\
	var/result_1 = DREAMLUAU_LOAD(state, "function check(o, l) return is_true(nil), is_true(false), is_true(true), is_true(0), is_true(1), is_true(''), is_true('0'), is_true({}), is_true(o), is_true(l) end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("check"), list(O, L));\
	assert_result(result_2, "finished", list(0, 0, 1, 0, 1, 0, 1, 1, 1, 1));\
	var/iso = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_DEFINE_OBJECT_API("truth_obj", /obj, list("read_vars" = list("name")));\
	DREAMLUAU_LOAD_OBJECT_API(iso, "truth_obj");\
	var/result_3 = DREAMLUAU_LOAD(iso, "function check_iso(o) held = o; return is_true(0), is_true(''), is_true('0'), is_true(o) end; function check_held() return is_true(held) end");\
	assert_result(result_3, "finished", 0);\
	var/result_4 = DREAMLUAU_CALL_FUNCTION(iso, list("check_iso"), list(O));\
	assert_result(result_4, "finished", list(0, 0, 1, 1));\
	DREAMLUAU_CLEAR_REF_USERDATA(list(O));\
	var/result_5 = DREAMLUAU_CALL_FUNCTION(iso, list("check_held"), list());\
	assert_result(result_5, "finished", list(0));\
	DREAMLUAU_KILL_STATE(iso),\
	DREAMLUAU_DEFINE_OBJECT_API("truth_obj", null, null);)

TEST(preemptive_yielding,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/result_1 = DREAMLUAU_LOAD(state, "local sum = 0; while not stop do sum += 1 end; local mid = sum; while stop < 2 do sum += 1 end; return mid, sum");\
	assert_result(result_1, "sleep");\
	DREAMLUAU_SET_GLOBAL(state, "stop", 1);\
	var/result_2 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_2, "sleep");\
	DREAMLUAU_SET_GLOBAL(state, "stop", 2);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000);\
	var/result_3 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_3, "finished", 2);\
	ASSERT(result_3["return_values"][1] > 0);\
	ASSERT(result_3["return_values"][2] > result_3["return_values"][1]);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5);\
	var/result_unyieldable = DREAMLUAU_LOAD(state, "table.sort({1, 2}, function() while true do end end)");\
	assert_result(result_unyieldable, "error", errmsg = "cannot yield");\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, FALSE);\
	var/result_err = DREAMLUAU_LOAD(state, "while true do end");\
	assert_result(result_err, "error", errmsg = "execution limit reached"))

TEST(library_constants,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_DEFINE_CONSTANTS("dir", list("NORTH" = 1, "SOUTH" = 2, "LABEL" = "compass"));\
	DREAMLUAU_LOAD_CONSTANTS(state, "dir");\
	var/result_1 = DREAMLUAU_LOAD(state, "function static_read() return dir.NORTH, dir.LABEL end; function dynamic_read(k) return dir\[k\] end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("static_read"), list());\
	assert_result(result_2, "finished", list(1, "compass"));\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("dynamic_read"), list("SOUTH"));\
	assert_result(result_3, "finished", list(2));\
	var/result_ro = DREAMLUAU_LOAD(state, "dir.NORTH = 99");\
	assert_result(result_ro, "error", errmsg = "readonly");\
	var/result_shadow = DREAMLUAU_LOAD(state, "dir = { NORTH = 999, LABEL = 'mutated' }; return static_read()");\
	assert_result(result_shadow, "finished", list(1, "compass")),
	DREAMLUAU_DEFINE_CONSTANTS("dir", null);)

/proc/step_gc_until_cycles(state, target_cycles)
	var/steps = 0
	var/cycles = 0
	while(cycles < target_cycles && steps < 10000)
		steps++
		if(DREAMLUAU_STEP_GARBAGE(state))
			cycles++
	return list("steps" = steps, "cycles" = cycles)

TEST(incremental_gc_step,
	var/obj/O = new();\
	var/base_o = refcount(O);\
	var/result_1 = DREAMLUAU_LOAD(state, "function hold(x) held = x end; function drop() held = nil end");\
	assert_result(result_1, "finished", 0);\
	var/result_2 = DREAMLUAU_CALL_FUNCTION(state, list("hold"), list(O));\
	assert_result(result_2, "finished", 0);\
	ASSERT_EQ(refcount(O), base_o + 1);\
	var/result_3 = DREAMLUAU_CALL_FUNCTION(state, list("drop"), list());\
	assert_result(result_3, "finished", 0);\
	var/list/run = step_gc_until_cycles(state, 2);\
	ASSERT_EQ(run["cycles"], 2);\
	ASSERT(run["steps"] >= 2);\
	ASSERT_EQ(refcount(O), base_o))

var/global/last_warn_state = null
var/global/list/last_warn_args = null

/proc/test_warn(state_id, list/arguments)
	last_warn_state = state_id
	last_warn_args = arguments

TEST(warn_wrapper,
	last_warn_state = null;\
	last_warn_args = null;\
	var/result_unset = DREAMLUAU_LOAD(state, "warn('oops')");\
	assert_result(result_unset, "error", errmsg = "warn wrapper is not set");\
	DREAMLUAU_SET_WARN_WRAPPER("/proc/test_warn");\
	var/result_ok = DREAMLUAU_LOAD(state, "warn('heads up', 42)");\
	assert_result(result_ok, "finished", 0);\
	ASSERT_EQ(last_warn_state, state);\
	ASSERT(deep_compare_list(last_warn_args, list("heads up", 42), "warn args"));\
	DREAMLUAU_SET_WARN_WRAPPER(null);\
	var/result_cleared = DREAMLUAU_LOAD(state, "warn('after clear')");\
	assert_result(result_cleared, "error", errmsg = "warn wrapper is not set"),
	DREAMLUAU_SET_WARN_WRAPPER(null);)

TEST(tick_deadline,
	var/result_unset = DREAMLUAU_LOAD(state, "return _exec.tick_remaining");\
	assert_result(result_unset, "finished", list(null));\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(1000);\
	var/result_rem = DREAMLUAU_LOAD(state, "return _exec.tick_remaining");\
	assert_result(result_rem, "finished", 1);\
	ASSERT(isnum(result_rem["return_values"][1]) && result_rem["return_values"][1] > 0 && result_rem["return_values"][1] <= 1000);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(5);\
	var/result_1 = DREAMLUAU_LOAD(state, "local sum = 0; while not stop do sum += 1 end; local mid = sum; while stop < 2 do sum += 1 end; return mid, sum");\
	assert_result(result_1, "sleep");\
	ASSERT(isnum(result_1["elapsed_ms"]) && result_1["elapsed_ms"] >= 0);\
	DREAMLUAU_SET_GLOBAL(state, "stop", 1);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(5);\
	var/result_2 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_2, "sleep");\
	DREAMLUAU_SET_GLOBAL(state, "stop", 2);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(5000);\
	var/result_3 = DREAMLUAU_AWAKEN(state);\
	assert_result(result_3, "finished", 2);\
	ASSERT(result_3["return_values"][1] > 0);\
	ASSERT(result_3["return_values"][2] > result_3["return_values"][1]);\
	ASSERT(isnum(result_3["elapsed_ms"]) && result_3["elapsed_ms"] >= 0);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, FALSE);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(0);\
	var/result_err = DREAMLUAU_LOAD(state, "local sum = 0; for i = 1, 10000 do sum += 1 end; return sum");\
	assert_result(result_err, "error", errmsg = "execution limit reached");\
	ASSERT(isnum(result_err["elapsed_ms"]) && result_err["elapsed_ms"] >= 0);\
	DREAMLUAU_CLEAR_TICK_DEADLINE();\
	var/result_cleared = DREAMLUAU_LOAD(state, "return _exec.tick_remaining");\
	assert_result(result_cleared, "finished", list(null)),
	DREAMLUAU_CLEAR_TICK_DEADLINE();)

TEST(tick_deadline_before_run,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	assert_result(DREAMLUAU_LOAD(state, "function record(t) called = t.x; return called end; resumed = coroutine.yield(); return resumed"), "yield");\
	var/list/payload = list("x" = 42);\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(0);\
	assert_result(DREAMLUAU_LOAD(state, "started = true; return started"), "sleep", 0);\
	assert_result(DREAMLUAU_AWAKEN(state), "sleep", 0);\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("record"), list(payload)), "sleep", 0);\
	assert_result(DREAMLUAU_RESUME(state, 0, list("reply")), "sleep", 0);\
	payload["x"] = 99;\
	var/list/stats = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(stats["sleeping_threads"], 3);\
	ASSERT_EQ(stats["yielded_threads"], 0);\
	DREAMLUAU_CLEAR_TICK_DEADLINE();\
	assert_result(DREAMLUAU_LOAD(state, "return started, called, resumed"), "finished", list(null, null, null));\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(TRUE));\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(42));\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list("reply"));\
	assert_no_threads(state),
	DREAMLUAU_CLEAR_TICK_DEADLINE();)

TEST(preempt_stale_threads,
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	assert_result(DREAMLUAU_LOAD(state, "sleeper = coroutine.running(); sleep(); error('boom')"), "sleep");\
	assert_result(DREAMLUAU_LOAD(state, "yielder = coroutine.running(); coroutine.yield(); error('boom')"), "yield");\
	assert_result(DREAMLUAU_LOAD(state, "closed = coroutine.running(); sleep()"), "sleep");\
	assert_result(DREAMLUAU_LOAD(state, "local a = coroutine.resume(sleeper); local b = coroutine.resume(yielder); return a, b, coroutine.close(closed)"), "finished", list(FALSE, FALSE, TRUE));\
	DREAMLUAU_SET_TICK_DEADLINE_MILLIS(0);\
	assert_result(DREAMLUAU_AWAKEN(state), "error", errmsg = "coroutine is non-resumable");\
	assert_result(DREAMLUAU_RESUME(state, 0, list()), "error", errmsg = "coroutine is non-resumable");\
	assert_result(DREAMLUAU_AWAKEN(state), "error", errmsg = "coroutine is non-resumable");\
	assert_no_threads(state),
	DREAMLUAU_CLEAR_TICK_DEADLINE();)

TEST(execution_limit_before_run,
	assert_result(DREAMLUAU_LOAD(state, "function record() called = true end; inspect = coroutine.isyieldable; sleep(); woke = true"), "sleep");\
	assert_result(DREAMLUAU_LOAD(state, "coroutine.yield(); resumed = true"), "yield");\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 0);\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("record")), "error", errmsg = "execution limit reached");\
	assert_result(DREAMLUAU_RESUME(state, 0, list()), "error", errmsg = "execution limit reached");\
	assert_result(DREAMLUAU_AWAKEN(state), "error", errmsg = "execution limit reached");\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("inspect")), "error", errmsg = "execution limit reached");\
	DREAMLUAU_CLEAR_STATE_EXECUTION_LIMIT(state);\
	assert_result(DREAMLUAU_LOAD(state, "return called, resumed, woke"), "finished", list(null, null, null));\
	assert_no_threads(state))

/proc/try_bad_opt_level(state)
	try
		DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 3)
	catch(var/exception/e)
		return "[e]"
	return null

TEST(optimization_level,
	var/bad = try_bad_opt_level(state);\
	ASSERT_FINDTEXT(bad, "optimization level must be 0, 1, or 2", "expected opt level error, got: [bad]");\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 1);\
	var/result_o1 = DREAMLUAU_LOAD(state, "local function inner_fn(x) return x + 1 end; local function outer_fn() local y = inner_fn(nil); return y end; local _, tb = xpcall(outer_fn, debug.traceback); return tb");\
	assert_result(result_o1, "finished", 1);\
	ASSERT_FINDTEXT(result_o1["return_values"][1], "inner_fn", "expected inner_fn in O1 traceback");\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 2);\
	var/result_o2 = DREAMLUAU_LOAD(state, "local function inner_fn(x) return x + 1 end; local function outer_fn() local y = inner_fn(nil); return y end; local _, tb = xpcall(outer_fn, debug.traceback); return tb");\
	assert_result(result_o2, "finished", 1);\
	ASSERT(!findtext(result_o2["return_values"][1], "inner_fn"));\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 0);\
	var/result_o0 = DREAMLUAU_LOAD(state, "return 2 + 2");\
	assert_result(result_o0, "finished", list(4)))

/proc/check_memory_import(compiler_state, expected)
	var/execution_state = DREAMLUAU_NEW_STATE(TRUE)
	try
		assert_result(DREAMLUAU_LOAD(execution_state, "memory = {x = 1}"), "finished", 0)
		var/bytecode = DREAMLUAU_COMPILE(compiler_state, "function read_memory() return memory.x end")
		assert_result(DREAMLUAU_LOAD_BYTECODE(execution_state, bytecode), "finished", 0)
		assert_result(DREAMLUAU_LOAD(execution_state, "memory.x = 2"), "finished", 0)
		assert_result(DREAMLUAU_CALL_FUNCTION(execution_state, list("read_memory")), "finished", list(expected))
	catch(var/e)
		DREAMLUAU_KILL_STATE(execution_state)
		throw e
	DREAMLUAU_KILL_STATE(execution_state)

TEST(mutable_globals_control,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 1);\
	check_memory_import(state, 1))

TEST(mutable_globals_bytecode,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 1);\
	DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, list("memory", "server_memory"));\
	check_memory_import(state, 2))

TEST(mutable_globals_source,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, list("memory"));\
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 1);\
	assert_result(DREAMLUAU_LOAD(state, "memory = {x = 1}; server_memory = {x = 1}"), "finished", 0);\
	assert_result(DREAMLUAU_LOAD(state, "function first() return memory.x, server_memory.x end"), "finished", 0);\
	DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, list("server_memory"));\
	assert_result(DREAMLUAU_LOAD(state, "function second() return memory.x, server_memory.x end"), "finished", 0);\
	DREAMLUAU_SET_STATE_MUTABLE_GLOBALS(state, list());\
	assert_result(DREAMLUAU_LOAD(state, "function reset() return memory.x, server_memory.x, _exec.limit end"), "finished", 0);\
	assert_result(DREAMLUAU_LOAD(state, "memory.x = 2; server_memory.x = 2"), "finished", 0);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 42);\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("first")), "finished", list(2, 1));\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("second")), "finished", list(1, 2));\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("reset")), "finished", list(1, 1, 42)))

TEST(bytecode_roundtrip,
	var/bytecode = DREAMLUAU_COMPILE(state, "return 1 + 2, \"foo\"");\
	ASSERT(istext(bytecode));\
	var/result_1 = DREAMLUAU_LOAD_BYTECODE(state, bytecode);\
	assert_result(result_1, "finished", list(3, "foo"));\
	var/result_2 = DREAMLUAU_LOAD_BYTECODE(state, bytecode);\
	assert_result(result_2, "finished", list(3, "foo")))

/proc/try_compile_syntax_error(state)
	try
		DREAMLUAU_COMPILE(state, "return +")
	catch(var/exception/e)
		return "[e]"
	return null

TEST(compile_syntax_error,
	var/error_message = try_compile_syntax_error(state);\
	ASSERT(error_message))

TEST(try_compile_error_line,
	var/list/result = DREAMLUAU_TRY_COMPILE(state, "local a = 1\nlocal b = )\nreturn a");\
	ASSERT_EQ(result["status"], "error");\
	ASSERT_EQ(result["line"], 2);\
	ASSERT_EQ(findtext(result["message"], "Expected"), 1))

TEST(try_compile_ok,
	var/list/result = DREAMLUAU_TRY_COMPILE(state, "return 1 + 2");\
	ASSERT_EQ(result["status"], "ok");\
	assert_result(DREAMLUAU_LOAD_BYTECODE(state, result["bytecode"]), "finished", list(3)))

/proc/find_state_stats(list/all_stats, target_state)
	for(var/list/entry in all_stats)
		if(entry["state"] == target_state)
			return entry
	return null

TEST(state_stats,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	var/list/initial = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(initial["state"], state);\
	ASSERT_EQ(initial["isolated"], TRUE);\
	ASSERT_EQ(initial["memory_limit"], 4194304);\
	ASSERT_EQ(initial["run_count"], 0);\
	ASSERT(initial["memory_bytes"] > 0);\
	var/r_fin = DREAMLUAU_LOAD(state, "big = string.rep('x', 131072); return #big");\
	assert_result(r_fin, "finished", list(131072));\
	var/r_slp = DREAMLUAU_LOAD(state, "sleep()");\
	assert_result(r_slp, "sleep");\
	var/r_yld = DREAMLUAU_LOAD(state, "coroutine.yield()");\
	assert_result(r_yld, "yield");\
	var/r_err = DREAMLUAU_LOAD(state, "error('boom')");\
	assert_result(r_err, "error", errmsg = "boom");\
	var/r_drop = DREAMLUAU_LOAD(state, "big = nil");\
	assert_result(r_drop, "finished", 0);\
	DREAMLUAU_COLLECT_GARBAGE(state);\
	var/list/after = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(after["run_count"], 5);\
	ASSERT_EQ(after["sleep_count"], 1);\
	ASSERT_EQ(after["yield_count"], 1);\
	ASSERT_EQ(after["error_count"], 1);\
	ASSERT_EQ(after["sleeping_threads"], 1);\
	ASSERT_EQ(after["yielded_threads"], 1);\
	ASSERT(after["peak_memory_bytes"] > after["memory_bytes"]);\
	ASSERT(after["total_exec_ms"] >= after["max_exec_ms"]);\
	var/list/all_stats = DREAMLUAU_GET_ALL_STATS();\
	var/list/mine = find_state_stats(all_stats, state);\
	ASSERT(islist(mine));\
	ASSERT_EQ(mine["run_count"], 5);\
	DREAMLUAU_RESET_STATE_STATS(state);\
	var/list/reset = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(reset["run_count"], 0);\
	ASSERT_EQ(reset["sleep_count"], 0);\
	ASSERT_EQ(reset["yield_count"], 0);\
	ASSERT_EQ(reset["error_count"], 0);\
	ASSERT_EQ(reset["total_exec_ms"], 0);\
	ASSERT_EQ(reset["peak_memory_bytes"], reset["memory_bytes"]);\
	ASSERT_EQ(reset["sleeping_threads"], 1);\
	ASSERT_EQ(reset["total_steps"], 0);\
	ASSERT_EQ(reset["max_steps"], 0);\
	var/r_small = DREAMLUAU_LOAD(state, "for i = 1, 100 do end");\
	assert_result(r_small, "finished", 0);\
	var/r_large = DREAMLUAU_LOAD(state, "for i = 1, 300 do end");\
	assert_result(r_large, "finished", 0);\
	var/list/stepped = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT(r_large["steps"] > r_small["steps"]);\
	ASSERT_EQ(stepped["max_steps"], r_large["steps"]);\
	ASSERT_EQ(stepped["total_steps"], r_small["steps"] + r_large["steps"]))

#define STEP_BUDGET_LOOP "n = 0; while true do n += 1 end"
#define STEP_BUDGET_CALL_LOOP "n = 0; local function bump(x) return x + 1 end; while true do n = bump(n) end"

// returns list(steps on the stop result, n when it stopped)
/proc/run_until_step_budget(state, code)
	var/result = DREAMLUAU_LOAD(state, code)
	assert_result(result, "error", errmsg = "step budget reached")
	var/n_result = DREAMLUAU_LOAD(state, "return n")
	assert_result(n_result, "finished", 1)
	return list(result["steps"], n_result["return_values"][1])

/proc/check_step_budget_repeatable(state, code)
	var/list/first = run_until_step_budget(state, code)
	ASSERT(first[2] > 0)
	for(var/i in 1 to 2)
		deep_compare_list(run_until_step_budget(state, code), first, "step budget stop")
	return first

/proc/check_under_step_budget(state)
	for(var/i in 1 to 20)
		var/result = DREAMLUAU_LOAD(state, "local s = 0; for i = 1, 100 do s += i end; return s")
		assert_result(result, "finished", list(5050))
		ASSERT(result["steps"] >= 100 && result["steps"] < 200)

/proc/try_zero_step_budget(state)
	try
		DREAMLUAU_SET_STATE_STEP_BUDGET(state, 0)
	catch(var/exception/e)
		return "[e]"
	return null

/proc/check_step_budget_opt_levels(state)
	for(var/level in 0 to 2)
		DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, level)
		check_step_budget_repeatable(state, STEP_BUDGET_CALL_LOOP)
	DREAMLUAU_SET_STATE_OPTIMIZATION_LEVEL(state, 1)

// bounded so a pause that never makes progress fails instead of hanging the suite
/proc/awaken_until_finished(state, max_awakens)
	for(var/i in 1 to max_awakens)
		var/result = DREAMLUAU_AWAKEN(state)
		if(result["status"] == "finished")
			return result
		assert_result(result, "sleep")
	return null

TEST(step_budget,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000);\
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 1000);\
	var/list/stop = check_step_budget_repeatable(state, STEP_BUDGET_LOOP);\
	ASSERT_EQ(stop[1], 1001);\
	ASSERT_EQ(stop[2], 1001);\
	check_under_step_budget(state);\
	var/r_budget = DREAMLUAU_LOAD(state, "return _exec.step_budget");\
	assert_result(r_budget, "finished", list(1000));\
	var/r_used = DREAMLUAU_LOAD(state, "local a = _exec.steps_used; for i = 1, 50 do end; return _exec.steps_used - a");\
	assert_result(r_used, "finished", 1);\
	ASSERT(r_used["return_values"][1] >= 50 && r_used["return_values"][1] < 100);\
	var/zero = try_zero_step_budget(state);\
	ASSERT_FINDTEXT(zero, "step budget must be at least 1", "expected zero budget error, got: [zero]");\
	check_step_budget_opt_levels(state);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/r_sleep = DREAMLUAU_LOAD(state, "n = 0; while n < 2500 do n += 1 end; return n");\
	assert_result(r_sleep, "sleep");\
	var/r_mid = DREAMLUAU_LOAD(state, "return n");\
	assert_result(r_mid, "finished", list(1001));\
	var/r_done = awaken_until_finished(state, 3);\
	ASSERT(islist(r_done));\
	assert_result(r_done, "finished", list(2500));\
	var/r_unyieldable = DREAMLUAU_LOAD(state, "table.sort({1, 2}, function() while true do end end)");\
	assert_result(r_unyieldable, "error", errmsg = "step budget reached - cannot yield");\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, FALSE);\
	DREAMLUAU_CLEAR_STATE_STEP_BUDGET(state);\
	var/r_cleared = DREAMLUAU_LOAD(state, "for i = 1, 5000 do end; return _exec.step_budget, type(_exec.steps_used)");\
	assert_result(r_cleared, "finished", list(null, "number")))

TEST(step_budget_coroutine,
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 30);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/r = DREAMLUAU_LOAD(state, "local c = coroutine.create(function() for i = 1, 40 do end return 42 end); local ok, v = coroutine.resume(c); return ok, v, coroutine.status(c)");\
	assert_result(r, "sleep");\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(TRUE, 42, "dead")))

TEST(step_budget_global,
	DREAMLUAU_SET_STEP_BUDGET(1000);\
	var/r_global = DREAMLUAU_LOAD(state, "while true do end");\
	assert_result(r_global, "error", errmsg = "step budget reached");\
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 100000);\
	var/r_override = DREAMLUAU_LOAD(state, "for i = 1, 5000 do end");\
	assert_result(r_override, "finished", 0);\
	DREAMLUAU_CLEAR_STATE_STEP_BUDGET(state);\
	var/r_fallback = DREAMLUAU_LOAD(state, "for i = 1, 5000 do end");\
	assert_result(r_fallback, "error", errmsg = "step budget reached"),
	DREAMLUAU_CLEAR_STEP_BUDGET();)

var/global/list/reentry_inner_result = null

// Luau looks up probe.value at load time, even inside a function we never call.
/proc/prepare_load_probe(state, budget)
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000)
	assert_result(DREAMLUAU_LOAD(state, "hits = 0; probe = setmetatable({}, {__index = function() hits += 1; for i = 1, 50 do end; return 42 end})"), "finished", 0)
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, budget)

#define UNUSED_IMPORT "marker = true; function read_later() return probe.value end"

TEST(load_source_steps,
	prepare_load_probe(state, 10);\
	var/result = DREAMLUAU_LOAD(state, "return probe.value");\
	assert_result(result, "error", errmsg = "step budget reached");\
	ASSERT_EQ(result["steps"], 11))

TEST(load_bytecode_steps,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	prepare_load_probe(state, 10);\
	var/code = DREAMLUAU_COMPILE(state, "return probe.value");\
	var/result = DREAMLUAU_LOAD_BYTECODE(state, code);\
	assert_result(result, "error", errmsg = "step budget reached");\
	ASSERT_EQ(result["steps"], 11))

TEST(load_deadline,
	assert_result(DREAMLUAU_LOAD(state, "probe = setmetatable({}, {__index = function() local start = os.clock(); while os.clock() - start < 0.05 do end; return 42 end})"), "finished", 0);\
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5);\
	var/result = DREAMLUAU_LOAD(state, "return probe.value");\
	assert_result(result, "error", errmsg = "execution limit reached"))

TEST(load_accounting,
	DREAMLUAU_SET_STATE_EXECUTION_LIMIT_MILLIS(state, 5000);\
	assert_result(DREAMLUAU_LOAD(state, "probe = setmetatable({}, {__index = function() local start = os.clock(); while os.clock() - start < 0.005 do end; seen = _exec.steps_used; elapsed = _exec.time; return 42 end})"), "finished", 0);\
	DREAMLUAU_RESET_STATE_STATS(state);\
	var/result = DREAMLUAU_LOAD(state, "return probe.value, seen, elapsed");\
	assert_result(result, "finished", 3);\
	var/list/values = result["return_values"];\
	ASSERT_EQ(values[1], 42);\
	ASSERT(isnum(values[2]) && values[2] > 0 && result["steps"] > values[2]);\
	ASSERT(isnum(values[3]) && values[3] >= 4 && result["elapsed_ms"] >= values[3]);\
	var/list/stats = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(stats["run_count"], 1);\
	ASSERT_EQ(stats["total_steps"], result["steps"]);\
	ASSERT_EQ(stats["total_exec_ms"], result["elapsed_ms"]))

TEST(load_unused_import,
	prepare_load_probe(state, 10);\
	var/result = DREAMLUAU_LOAD(state, UNUSED_IMPORT);\
	assert_result(DREAMLUAU_LOAD(state, "return hits, marker"), "finished", list(1, null));\
	assert_result(result, "error", errmsg = "step budget reached"))

TEST(load_pause,
	prepare_load_probe(state, 40);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/result = DREAMLUAU_LOAD(state, "marker = true; return probe.value, hits", "paused");\
	assert_result(result, "sleep", 0);\
	ASSERT_EQ(result["name"], "paused");\
	var/list/stats = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(stats["sleeping_threads"], 1);\
	assert_result(DREAMLUAU_LOAD(state, "return hits, marker"), "finished", list(1, null));\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(42, 1));\
	assert_no_threads(state))

TEST(load_hard_limit,
	prepare_load_probe(state, 10);\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/result = DREAMLUAU_LOAD(state, UNUSED_IMPORT);\
	assert_result(result, "error", errmsg = "cannot yield");\
	ASSERT_EQ(result["steps"], 21);\
	assert_no_threads(state))

/proc/reenter_load(state)
	reentry_inner_result = DREAMLUAU_LOAD(state, UNUSED_IMPORT)

TEST(load_reentry,
	reentry_inner_result = null;\
	prepare_load_probe(state, 100);\
	DREAMLUAU_RESET_STATE_STATS(state);\
	var/result = DREAMLUAU_LOAD(state, "for i = 1, 60 do end; dm.global_procs.reenter_load(_state_id)");\
	assert_result(result, "error", errmsg = "step budget reached");\
	assert_result(reentry_inner_result, "error", errmsg = "step budget reached");\
	ASSERT(reentry_inner_result["steps"] > 1 && reentry_inner_result["steps"] < 50);\
	var/list/stats = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(stats["total_steps"], result["steps"]);\
	assert_result(DREAMLUAU_LOAD(state, "return hits, marker"), "finished", list(1, null)))

TEST(load_nested_module,
	prepare_load_probe(state, 10);\
	text2file(UNUSED_IMPORT, "test_req_limit.luau");\
	var/result = DREAMLUAU_LOAD(state, "return require('test_req_limit')");\
	assert_result(result, "error", errmsg = "step budget reached");\
	assert_result(DREAMLUAU_LOAD(state, "return hits, marker"), "finished", list(1, null));\
	assert_result(DREAMLUAU_LOAD(state, "loader = package.loaders\[1]"), "finished", 0);\
	var/direct = DREAMLUAU_CALL_FUNCTION(state, list("loader"), list("test_req_limit"));\
	assert_result(direct, "error", errmsg = "step budget reached"),
	fdel("test_req_limit.luau");)

// Calling the alias from DM leaves no Luau return check to catch a swallowed error.
TEST(loadstring_limits,
	prepare_load_probe(state, 10);\
	assert_result(DREAMLUAU_LOAD(state, "compile = loadstring"), "finished", 0);\
	var/result = DREAMLUAU_CALL_FUNCTION(state, list("compile"), list("return probe.value"));\
	assert_result(result, "error", errmsg = "step budget reached");\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/over = DREAMLUAU_LOAD(state, "cached = loadstring('return probe.value')");\
	assert_result(over, "error", errmsg = "step budget reached - cannot yield");\
	assert_result(DREAMLUAU_LOAD(state, "return cached"), "finished", list(null));\
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 40);\
	var/within = DREAMLUAU_LOAD(state, "local f = loadstring('return probe.value'); return f()");\
	assert_result(within, "sleep");\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(42)))

#undef UNUSED_IMPORT

/proc/reenter_step_budget(state_id)
	reentry_inner_result = DREAMLUAU_CALL_FUNCTION(state_id, list("spin"))
	return reentry_inner_result["status"]

TEST(step_budget_reentry,
	reentry_inner_result = null;\
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 1000);\
	assert_result(DREAMLUAU_LOAD(state, "function spin() for i = 1, 600 do end end"), "finished", 0);\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("spin")), "finished", 0);\
	DREAMLUAU_RESET_STATE_STATS(state);\
	var/r_outer = DREAMLUAU_LOAD(state, "for i = 1, 600 do end; inner = dm.global_procs.reenter_step_budget(_state_id)");\
	assert_result(r_outer, "error", errmsg = "step budget reached");\
	assert_result(reentry_inner_result, "error", errmsg = "step budget reached");\
	ASSERT(reentry_inner_result["steps"] > 0 && reentry_inner_result["steps"] < 600);\
	var/list/stats = DREAMLUAU_GET_STATE_STATS(state);\
	ASSERT_EQ(stats["total_steps"], r_outer["steps"]))

/proc/awaken_at_step_limit(state_id)
	reentry_inner_result = DREAMLUAU_AWAKEN(state_id)

// The call into DM spends the last step. The sleeper should run up to its own return check.
TEST(step_budget_reentrant_awaken,
	reentry_inner_result = null;\
	assert_result(DREAMLUAU_LOAD(state, "sleep(); woke = true"), "sleep");\
	DREAMLUAU_SET_STATE_STEP_BUDGET(state, 1);\
	var/outer = DREAMLUAU_LOAD(state, "dm.global_procs.awaken_at_step_limit(_state_id)");\
	assert_result(outer, "error", errmsg = "step budget reached");\
	assert_result(reentry_inner_result, "error", errmsg = "step budget reached");\
	assert_result(DREAMLUAU_LOAD(state, "return woke"), "finished", list(TRUE)))

/proc/assert_no_threads(state)
	var/list/threads = DREAMLUAU_LIST_THREADS(state)
	ASSERT_EQ_MSG(length(threads["yields"]), 0, "expected no yielded threads, got [length(threads["yields"])]")
	ASSERT_EQ_MSG(length(threads["sleeps"]), 0, "expected no sleeping threads, got [length(threads["sleeps"])]")

TEST(forbid_yield,
	DREAMLUAU_KILL_STATE(state);\
	state = DREAMLUAU_NEW_STATE(TRUE);\
	DREAMLUAU_SET_STATE_FORBID_YIELD(state, TRUE);\
	assert_result(DREAMLUAU_LOAD(state, "local child = coroutine.wrap(coroutine.isyieldable); return coroutine.isyieldable(), child()"), "finished", list(FALSE, TRUE));\
	assert_result(DREAMLUAU_LOAD(state, "sleep() return 1"), "error", errmsg = "sleep() is not allowed");\
	assert_no_threads(state);\
	assert_result(DREAMLUAU_LOAD(state, "return coroutine.yield(1)"), "error", errmsg = "cannot pause the host");\
	assert_no_threads(state);\
	assert_result(DREAMLUAU_LOAD(state, "function process_signal() sleep() end"), "finished", 0);\
	assert_result(DREAMLUAU_CALL_FUNCTION(state, list("process_signal"), list()), "error", errmsg = "sleep() is not allowed");\
	assert_no_threads(state);\
	assert_result(DREAMLUAU_LOAD(state, "local co = coroutine.create(function(a) local b = coroutine.yield(a + 1) return b * 2 end); local _, v1 = coroutine.resume(co, 1); local _, v2 = coroutine.resume(co, 10); local gen = coroutine.wrap(function() for i = 1, 3 do coroutine.yield(i) end end); local sum = gen() + gen() + gen(); local slept = coroutine.resume(coroutine.create(sleep)); return v1, v2, sum, slept and 1 or 0"), "finished", list(2, 20, 6, 0));\
	assert_no_threads(state);\
	var/caught_preempt = "";\
	try\
		DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	catch(var/exception/err_preempt)\
		caught_preempt = err_preempt.name;\
	ASSERT_FINDTEXT(caught_preempt, "yields are forbidden", "expected preemptive error, got: [caught_preempt]");\
	DREAMLUAU_SET_STATE_FORBID_YIELD(state, FALSE);\
	assert_result(DREAMLUAU_LOAD(state, "local allowed; table.sort({2, 1}, function(a, b) allowed = coroutine.isyieldable(); return a < b end); return coroutine.isyieldable(), allowed"), "finished", list(TRUE, FALSE));\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, TRUE);\
	var/caught_forbid = "";\
	try\
		DREAMLUAU_SET_STATE_FORBID_YIELD(state, TRUE);\
	catch(var/exception/err_forbid)\
		caught_forbid = err_forbid.name;\
	ASSERT_FINDTEXT(caught_forbid, "preemptive yielding is enabled", "expected forbid error, got: [caught_forbid]");\
	DREAMLUAU_SET_STATE_PREEMPTIVE(state, FALSE);\
	assert_result(DREAMLUAU_LOAD(state, "sleep() return 1"), "sleep");\
	assert_result(DREAMLUAU_AWAKEN(state), "finished", list(1)))

var/global/list/forbid_yield_inner_result = null
var/global/forbid_yield_toggle_error = ""

/proc/run_unprotected_state(state_id)
	var/inner = DREAMLUAU_NEW_STATE()
	forbid_yield_inner_result = DREAMLUAU_LOAD(inner, "sleep()")
	DREAMLUAU_KILL_STATE(inner)

/proc/toggle_forbid_yield(state_id)
	try
		DREAMLUAU_SET_STATE_FORBID_YIELD(state_id, FALSE)
	catch(var/exception/err)
		forbid_yield_toggle_error = err.name

TEST(forbid_yield_reentry,
	forbid_yield_inner_result = null;\
	forbid_yield_toggle_error = "";\
	DREAMLUAU_SET_STATE_FORBID_YIELD(state, TRUE);\
	assert_result(DREAMLUAU_LOAD(state, "dm.global_procs.run_unprotected_state(_state_id) return coroutine.yield(1)"), "error", errmsg = "cannot pause the host");\
	assert_result(forbid_yield_inner_result, "sleep");\
	assert_no_threads(state);\
	assert_result(DREAMLUAU_LOAD(state, "dm.global_procs.toggle_forbid_yield(_state_id)"), "finished", 0);\
	ASSERT_FINDTEXT(forbid_yield_toggle_error, "while the state is running", "expected mid-run error, got: [forbid_yield_toggle_error]"))
