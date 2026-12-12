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
	ASSERT_EQ(reset["sleeping_threads"], 1))
