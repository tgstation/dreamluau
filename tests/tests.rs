#![allow(unused_must_use)]

#[cfg(debug_assertions)]
use glob::glob;
use portpicker::pick_unused_port;
use std::{
    borrow::Cow,
    env,
    ffi::CStr,
    fmt::Display,
    fs,
    io::{Error, Read, Result as IoResult, Write},
    net::{Ipv4Addr, TcpStream},
    ops::DerefMut,
    path::{PathBuf, MAIN_SEPARATOR_STR},
    process::{Child, Command},
    sync::{Once, OnceLock, RwLock, RwLockWriteGuard},
    thread::sleep,
    time::Duration,
};

fn byond_bin() -> PathBuf {
    PathBuf::from(std::env::var("BYOND_BIN").expect("environment variable BYOND_BIN"))
}

fn build() {
    let byond_bin = byond_bin();
    env::set_var(
        "CARGO_BUILD_TARGET",
        if cfg!(windows) {
            "i686-pc-windows-msvc"
        } else {
            "i686-unknown-linux-gnu"
        },
    );
    let dylib = if cfg!(debug_assertions) {
        test_cdylib::build_current_project()
    } else {
        // test-cdylib always invokes cargo build without --release.
        let status = Command::new(env!("CARGO"))
            .args(["build", "--locked", "--release"])
            .status()
            .unwrap();
        assert!(status.success());
        env::current_exe()
            .unwrap()
            .ancestors()
            .find(|dir| dir.ends_with("release"))
            .expect("release test executable")
            .join(format!(
                "{}dreamluau{}",
                env::consts::DLL_PREFIX,
                env::consts::DLL_SUFFIX
            ))
    };
    let dylib_path = dylib
        .to_str()
        .expect("target path is invalid UTF-8")
        .replace(MAIN_SEPARATOR_STR, "/");
    println!("{dylib_path}");
    let build_status = if cfg!(windows) {
        Command::new(byond_bin.join("dm.exe"))
    } else {
        let mut cmd = Command::new(byond_bin.join("byondexec"));
        cmd.arg(byond_bin.join("DreamMaker"));
        cmd
    }
    .arg(format!("-DDREAMLUAU=\"{dylib_path}\""))
    .arg(PathBuf::from_iter(["tests", "dm", "tests.dme"]))
    .status()
    .unwrap();
    if !build_status.success() {
        panic!("process exited with {:?}", build_status);
    }
}

fn free_port() -> &'static u16 {
    static FREE_PORT: OnceLock<u16> = OnceLock::new();
    FREE_PORT.get_or_init(|| pick_unused_port().expect("No open ports"))
}

fn topic_stream() -> RwLockWriteGuard<'static, TcpStream> {
    static TOPIC_STREAM: OnceLock<RwLock<TcpStream>> = OnceLock::new();
    TOPIC_STREAM
        .get_or_init(|| {
            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, *free_port())).unwrap();
            RwLock::new(stream)
        })
        .write()
        .unwrap()
}
#[derive(Clone, Debug, PartialEq)]
enum TopicResponse {
    Null,
    Float(f32),
    String(String),
}

impl Display for TopicResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Float(fl) => f.write_fmt(format_args!("{fl}")),
            Self::String(s) => f.write_str(s),
        }
    }
}

fn send_topic<S: DerefMut<Target = TcpStream>>(
    stream: &mut S,
    topic: &str,
) -> IoResult<TopicResponse> {
    let len = topic.len() + 6;
    if len > u16::MAX as usize {
        return Err(Error::other("payload size too large"));
    }
    stream.write_all(
        [0x00, 0x83]
            .into_iter()
            .chain((len as u16).to_be_bytes())
            .chain([0x00; 5])
            .chain(topic.bytes())
            .chain([0x00])
            .collect::<Vec<u8>>()
            .as_slice(),
    )?;
    stream.flush()?;
    let mut response = [0; 65535];
    let bytes_read = stream.read(&mut response[..])?;
    if bytes_read < 5 {
        return Err(Error::other("response too small"));
    }
    match response[4] {
        0x00 => Ok(TopicResponse::Null),
        0x2A => {
            if bytes_read > 9 {
                let mut float_bytes: [u8; 4] = Default::default();
                float_bytes.clone_from_slice(&response[5..9]);
                Ok(TopicResponse::Float(f32::from_be_bytes(float_bytes)))
            } else {
                Err(Error::other("response too small"))
            }
        }
        0x06 => {
            let mut length_bytes: [u8; 2] = Default::default();
            length_bytes.clone_from_slice(&response[2..4]);
            let string_length = (u16::from_be_bytes(length_bytes) - 1) as usize;
            if bytes_read < string_length + 5 {
                Err(Error::other("response too small"))
            } else {
                CStr::from_bytes_with_nul(&response[5..(5 + string_length)])
                    .map_err(Error::other)
                    .map(CStr::to_string_lossy)
                    .map(Cow::into_owned)
                    .map(TopicResponse::String)
            }
        }
        n => Err(Error::other(format!("unexpected response type {n}"))),
    }
}

fn dreamdaemon() -> RwLockWriteGuard<'static, Child> {
    static DREAMDAEMON: OnceLock<RwLock<Child>> = OnceLock::new();
    static EXIT: Once = Once::new();
    EXIT.call_once(|| unsafe {
        extern "C" {
            fn atexit(cb: unsafe extern "C" fn());
        }
        extern "C" fn cleanup() {
            if let Some(Ok(mut dreamdaemon)) = DREAMDAEMON.get().map(RwLock::write) {
                dreamdaemon.kill();
            }
            #[cfg(debug_assertions)]
            for file in glob("tests/dm/meowtonin*.log").unwrap().flatten() {
                fs::remove_file(file);
            }
            fs::remove_file("tests/dm/tests.dmb");
            fs::remove_file("tests/dm/tests.int");
        }
        atexit(cleanup);
    });
    DREAMDAEMON
        .get_or_init(|| {
            build();
            let byond_bin = byond_bin();
            let lock = RwLock::new(
                if cfg!(windows) {
                    Command::new(byond_bin.join("dd.exe"))
                } else {
                    let mut cmd = Command::new(byond_bin.join("byondexec"));
                    cmd.arg(byond_bin.join("DreamDaemon"));
                    cmd
                }
                .arg(PathBuf::from_iter(["tests", "dm", "tests.dmb"]))
                .arg(free_port().to_string())
                .arg("-trusted")
                .arg("-invisible")
                .spawn()
                .unwrap(),
            );
            sleep(Duration::from_secs_f32(3.0));
            lock
        })
        .write()
        .unwrap()
}

macro_rules! simple_test {
    ($name:ident) => {
        #[test]
        fn $name() {
            dreamdaemon();
            let response = send_topic(
                &mut topic_stream(),
                format!("?test={}", stringify!($name)).as_str(),
            );
            assert_eq!(response.unwrap(), TopicResponse::Null)
        }
    };
}

simple_test!(hello_world);

simple_test!(bytecode_roundtrip);

simple_test!(compile_syntax_error);

simple_test!(try_compile_error_line);

simple_test!(try_compile_ok);

simple_test!(usr_pushing);

simple_test!(calling);

simple_test!(sleeping);

simple_test!(yielding);
simple_test!(host_yield_after_sleep);

simple_test!(reading);

simple_test!(writing);

simple_test!(variants);

simple_test!(clear_ref_userdata);

simple_test!(refcount_borrowing);

simple_test!(pointers);

simple_test!(pseudo_lists);

simple_test!(execution_limits);

simple_test!(traceback);

simple_test!(require_module);

simple_test!(empty_call_path);

simple_test!(double_kill_state);

simple_test!(table_conversion_edge_cases);

simple_test!(invalid_datum_indexing);

simple_test!(mutable_exec_globals);

simple_test!(isolated_hardening);

simple_test!(memory_limits);

simple_test!(isolated_conversion_caps);

simple_test!(table_hash_unchanged);
simple_test!(table_hash_nested_change);
simple_test!(table_hash_limits);

simple_test!(isolated_list_deep_copy);

simple_test!(isolated_apis);

simple_test!(limited_objects);

simple_test!(dm_truthiness);

simple_test!(preemptive_yielding);

simple_test!(library_constants);

simple_test!(incremental_gc_step);

simple_test!(warn_wrapper);

simple_test!(tick_deadline);
simple_test!(tick_deadline_before_run);
simple_test!(preempt_stale_threads);
simple_test!(execution_limit_before_run);

simple_test!(optimization_level);
simple_test!(mutable_globals_control);
simple_test!(mutable_globals_bytecode);
simple_test!(mutable_globals_source);

simple_test!(state_stats);

simple_test!(step_budget);
simple_test!(step_budget_global);
simple_test!(step_budget_reentry);
simple_test!(step_budget_reentrant_awaken);
simple_test!(step_budget_coroutine);

simple_test!(load_source_steps);
simple_test!(load_bytecode_steps);
simple_test!(load_deadline);
simple_test!(load_accounting);
simple_test!(load_unused_import);
simple_test!(load_pause);
simple_test!(load_hard_limit);
simple_test!(load_reentry);
simple_test!(load_nested_module);
simple_test!(loadstring_limits);

simple_test!(forbid_yield);
simple_test!(forbid_yield_reentry);
