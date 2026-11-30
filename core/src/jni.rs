#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::mem::transmute;
use std::ptr;

use crate::Core;
use crate::api;

pub type JObject = *mut c_void;
pub type Env = *mut *const *const c_void;

const EXCEPTION_CLEAR: usize = 17;
const GET_ARRAY_LENGTH: usize = 171;
const NEW_BYTE_ARRAY: usize = 176;
const GET_BYTE_ARRAY_REGION: usize = 200;
const SET_BYTE_ARRAY_REGION: usize = 208;
const EXCEPTION_CHECK: usize = 228;

type GetArrayLength = unsafe extern "C" fn(Env, JObject) -> i32;
type NewByteArray = unsafe extern "C" fn(Env, i32) -> JObject;
type GetByteArrayRegion = unsafe extern "C" fn(Env, JObject, i32, i32, *mut i8);
type SetByteArrayRegion = unsafe extern "C" fn(Env, JObject, i32, i32, *const i8);
type ExceptionCheck = unsafe extern "C" fn(Env) -> u8;
type ExceptionClear = unsafe extern "C" fn(Env);

unsafe fn function(env: Env, index: usize) -> *const c_void {
    unsafe { *(*env).add(index) }
}

unsafe fn pending_exception(env: Env) -> bool {
    let check =
        unsafe { transmute::<*const c_void, ExceptionCheck>(function(env, EXCEPTION_CHECK)) };
    if unsafe { check(env) } == 0 {
        return false;
    }
    let clear =
        unsafe { transmute::<*const c_void, ExceptionClear>(function(env, EXCEPTION_CLEAR)) };
    unsafe { clear(env) };
    true
}

unsafe fn read_bytes(env: Env, array: JObject) -> Vec<u8> {
    if array.is_null() {
        return Vec::new();
    }
    let length =
        unsafe { transmute::<*const c_void, GetArrayLength>(function(env, GET_ARRAY_LENGTH)) };
    let len = unsafe { length(env, array) }.max(0);
    let mut buf = vec![0u8; len as usize];
    if len > 0 {
        let region = unsafe {
            transmute::<*const c_void, GetByteArrayRegion>(function(env, GET_BYTE_ARRAY_REGION))
        };
        unsafe { region(env, array, 0, len, buf.as_mut_ptr().cast()) };
        if unsafe { pending_exception(env) } {
            return Vec::new();
        }
    }
    buf
}

unsafe fn new_bytes(env: Env, data: &[u8]) -> JObject {
    let Ok(len) = i32::try_from(data.len()) else {
        return ptr::null_mut();
    };
    let create = unsafe { transmute::<*const c_void, NewByteArray>(function(env, NEW_BYTE_ARRAY)) };
    let array = unsafe { create(env, len) };
    let failed = unsafe { pending_exception(env) };
    if array.is_null() || failed {
        return ptr::null_mut();
    }
    if len > 0 {
        let region = unsafe {
            transmute::<*const c_void, SetByteArrayRegion>(function(env, SET_BYTE_ARRAY_REGION))
        };
        unsafe { region(env, array, 0, len, data.as_ptr().cast()) };
        if unsafe { pending_exception(env) } {
            return ptr::null_mut();
        }
    }
    array
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Core_open(
    env: Env,
    _class: JObject,
    dir: JObject,
) -> i64 {
    let dir = unsafe { read_bytes(env, dir) };
    match api::open(&dir) {
        Some(core) => Box::into_raw(Box::new(core)) as i64,
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Core_close(
    _env: Env,
    _class: JObject,
    handle: i64,
) {
    if handle != 0 {
        drop(unsafe { Box::from_raw(handle as *mut Core) });
    }
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Core_call(
    env: Env,
    _class: JObject,
    handle: i64,
    op: i32,
    arg: JObject,
    body: JObject,
    now: i64,
    flag: u8,
) -> JObject {
    let arg = unsafe { read_bytes(env, arg) };
    let body = unsafe { read_bytes(env, body) };
    let out = match unsafe { (handle as *mut Core).as_mut() } {
        Some(core) => api::respond(core, op, &arg, &body, now, flag != 0),
        None => crate::json::to_string(&api::error("NULL 코어")),
    };
    unsafe { new_bytes(env, out.as_bytes()) }
}
