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
	DREAMLUAU_CALL(set_usr)(M);\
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
	ASSERT_EQ_MSG(trace, "inner fn(\"hi\", 42, the trace_obj (/obj))\nouter fn(the trace_obj (/obj))", "unexpected traceback: [trace]"))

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