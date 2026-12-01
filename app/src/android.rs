#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::mem::transmute;
use std::ptr;

use crate::engine;
use gazette_core::{api, json};
use std::path::Path;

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

fn native(
    env: Env,
    dir: JObject,
    arg: JObject,
    operation: impl FnOnce(&engine::Engine, &[u8]) -> Result<json::Value, String>,
) -> JObject {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let directory = unsafe { read_bytes(env, dir) };
        let directory = std::str::from_utf8(&directory).map_err(|e| e.to_string())?;
        if directory.is_empty() {
            return Err("저장소 경로가 없음".into());
        }
        let engine = engine::global(Path::new(directory))?;
        let arg = unsafe { read_bytes(env, arg) };
        operation(&engine, &arg)
    }));
    let value = match result {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => api::error(e),
        Err(_) => api::error("앱 내부 오류"),
    };
    unsafe { new_bytes(env, json::to_string(&value).as_bytes()) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Native_feed(
    env: Env,
    _class: JObject,
    dir: JObject,
    query: JObject,
) -> JObject {
    native(env, dir, query, |e, arg| e.call(api::Op::Feed, arg))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Native_event(
    env: Env,
    _class: JObject,
    dir: JObject,
    event: JObject,
) -> JObject {
    native(env, dir, event, |e, arg| e.call(api::Op::Event, arg))
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Native_refresh(
    env: Env,
    _class: JObject,
    dir: JObject,
    force: u8,
) -> JObject {
    let out = native(env, dir, ptr::null_mut(), |e, _| e.refresh(force != 0));
    update_widgets();
    out
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Native_exportBackup(
    env: Env,
    _class: JObject,
    dir: JObject,
) -> JObject {
    native(env, dir, ptr::null_mut(), |e, _| e.export_backup())
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_io_github_damorisu_gazette_Native_importBackup(
    env: Env,
    _class: JObject,
    dir: JObject,
    backup: JObject,
) -> JObject {
    native(env, dir, backup, |e, arg| {
        let text = std::str::from_utf8(arg).map_err(|e| e.to_string())?;
        let value = json::parse(text).map_err(|e| e.to_string())?;
        e.import_backup(&value)
    })
}

#[cfg(not(target_os = "android"))]
fn update_widgets() {}

#[cfg(target_os = "android")]
pub use platform::{backup, open_link, update_widgets};

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use std::sync::Mutex;
    static APP: Mutex<Option<slint::android::AndroidApp>> = Mutex::new(None);

    #[repr(C)]
    union Argument {
        object: JObject,
        #[allow(dead_code)]
        wide: i64,
    }

    macro_rules! jni {
        ($env:expr, $index:expr, $signature:ty) => {{
            #[allow(unused_unsafe)]
            let pointer = unsafe { transmute::<*const c_void, $signature>(function($env, $index)) };
            pointer
        }};
    }

    unsafe fn method(
        env: Env,
        class: JObject,
        name: &std::ffi::CStr,
        signature: &std::ffi::CStr,
        static_method: bool,
    ) -> JObject {
        let get = jni!(
            env,
            if static_method { 113 } else { 33 },
            unsafe extern "C" fn(
                Env,
                JObject,
                *const std::ffi::c_char,
                *const std::ffi::c_char,
            ) -> JObject
        );
        unsafe { get(env, class, name.as_ptr(), signature.as_ptr()) }
    }

    unsafe fn class(env: Env, name: &std::ffi::CStr) -> JObject {
        let find = jni!(
            env,
            6,
            unsafe extern "C" fn(Env, *const std::ffi::c_char) -> JObject
        );
        unsafe { find(env, name.as_ptr()) }
    }

    unsafe fn string(env: Env, value: &str) -> JObject {
        let utf16: Vec<u16> = value.encode_utf16().collect();
        let create = jni!(
            env,
            163,
            unsafe extern "C" fn(Env, *const u16, i32) -> JObject
        );
        unsafe { create(env, utf16.as_ptr(), utf16.len() as i32) }
    }

    unsafe fn object_call(
        env: Env,
        object: JObject,
        method: JObject,
        args: &[Argument],
    ) -> JObject {
        let call = jni!(
            env,
            36,
            unsafe extern "C" fn(Env, JObject, JObject, *const Argument) -> JObject
        );
        unsafe { call(env, object, method, args.as_ptr()) }
    }

    unsafe fn app_class(env: Env, activity: JObject, name: &str) -> JObject {
        let activity_class = unsafe { class(env, c"android/app/Activity") };
        let loader_method = unsafe {
            method(
                env,
                activity_class,
                c"getClassLoader",
                c"()Ljava/lang/ClassLoader;",
                false,
            )
        };
        let loader = unsafe { object_call(env, activity, loader_method, &[]) };
        let loader_class = unsafe { class(env, c"java/lang/ClassLoader") };
        let load = unsafe {
            method(
                env,
                loader_class,
                c"loadClass",
                c"(Ljava/lang/String;)Ljava/lang/Class;",
                false,
            )
        };
        let name = unsafe { string(env, name) };
        unsafe { object_call(env, loader, load, &[Argument { object: name }]) }
    }

    fn attached(operation: impl FnOnce(Env, JObject)) {
        let Some(app) = APP.lock().ok().and_then(|app| app.clone()) else {
            return;
        };
        unsafe {
            let vm = app.vm_as_ptr() as Env;
            let get = jni!(vm, 6, unsafe extern "C" fn(Env, *mut Env, i32) -> i32);
            let mut env: Env = ptr::null_mut();
            let was_attached = get(vm, &mut env, 0x00010006) == 0;
            if !was_attached {
                let attach = jni!(
                    vm,
                    4,
                    unsafe extern "C" fn(Env, *mut Env, *mut c_void) -> i32
                );
                if attach(vm, &mut env, ptr::null_mut()) != 0 {
                    return;
                }
            }
            let push = jni!(env, 19, unsafe extern "C" fn(Env, i32) -> i32);
            let pop = jni!(env, 20, unsafe extern "C" fn(Env, JObject) -> JObject);
            if push(env, 64) == 0 {
                operation(env, app.activity_as_ptr() as JObject);
                if pending_exception(env) {
                    eprintln!("Android 연결 호출 실패");
                }
                pop(env, ptr::null_mut());
            } else {
                pending_exception(env);
            }
            if !was_attached {
                let detach = jni!(vm, 5, unsafe extern "C" fn(Env) -> i32);
                detach(vm);
            }
        }
    }

    fn static_context(name: &str, method_name: &std::ffi::CStr) {
        attached(|env, activity| unsafe {
            let class = app_class(env, activity, name);
            if class.is_null() || pending_exception(env) {
                return;
            }
            let id = method(
                env,
                class,
                method_name,
                c"(Landroid/content/Context;)V",
                true,
            );
            if id.is_null() || pending_exception(env) {
                return;
            }
            let call = jni!(
                env,
                143,
                unsafe extern "C" fn(Env, JObject, JObject, *const Argument)
            );
            call(env, class, id, [Argument { object: activity }].as_ptr());
        });
    }

    pub fn update_widgets() {
        static_context("io.github.damorisu.gazette.GazetteWidget", c"updateAll");
    }

    pub fn open_link(url: &str) {
        attached(|env, activity| unsafe {
            let uri_class = class(env, c"android/net/Uri");
            let parse = method(
                env,
                uri_class,
                c"parse",
                c"(Ljava/lang/String;)Landroid/net/Uri;",
                true,
            );
            let call = jni!(
                env,
                116,
                unsafe extern "C" fn(Env, JObject, JObject, *const Argument) -> JObject
            );
            let url = string(env, url);
            let uri = call(env, uri_class, parse, [Argument { object: url }].as_ptr());
            let intent_class = class(env, c"android/content/Intent");
            let constructor = method(
                env,
                intent_class,
                c"<init>",
                c"(Ljava/lang/String;Landroid/net/Uri;)V",
                false,
            );
            let action = string(env, "android.intent.action.VIEW");
            let create = jni!(
                env,
                30,
                unsafe extern "C" fn(Env, JObject, JObject, *const Argument) -> JObject
            );
            let intent = create(
                env,
                intent_class,
                constructor,
                [Argument { object: action }, Argument { object: uri }].as_ptr(),
            );
            start_activity(env, activity, intent);
        });
    }

    unsafe fn start_activity(env: Env, activity: JObject, intent: JObject) {
        if unsafe { pending_exception(env) } || intent.is_null() {
            return;
        }
        let activity_class = unsafe { class(env, c"android/app/Activity") };
        let start = unsafe {
            method(
                env,
                activity_class,
                c"startActivity",
                c"(Landroid/content/Intent;)V",
                false,
            )
        };
        let call = jni!(
            env,
            63,
            unsafe extern "C" fn(Env, JObject, JObject, *const Argument)
        );
        unsafe {
            call(env, activity, start, [Argument { object: intent }].as_ptr());
        }
    }

    pub fn backup(import: bool) {
        attached(|env, activity| unsafe {
            let backup = app_class(env, activity, "io.github.damorisu.gazette.BackupActivity");
            let intent_class = class(env, c"android/content/Intent");
            let constructor = method(
                env,
                intent_class,
                c"<init>",
                c"(Landroid/content/Context;Ljava/lang/Class;)V",
                false,
            );
            let create = jni!(
                env,
                30,
                unsafe extern "C" fn(Env, JObject, JObject, *const Argument) -> JObject
            );
            let intent = create(
                env,
                intent_class,
                constructor,
                [Argument { object: activity }, Argument { object: backup }].as_ptr(),
            );
            let put = method(
                env,
                intent_class,
                c"putExtra",
                c"(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                false,
            );
            let key = string(env, "mode");
            let mode = string(env, if import { "import" } else { "export" });
            object_call(
                env,
                intent,
                put,
                &[Argument { object: key }, Argument { object: mode }],
            );
            start_activity(env, activity, intent);
        });
    }

    #[unsafe(no_mangle)]
    pub fn android_main(app: slint::android::AndroidApp) {
        let Some(dir) = app.internal_data_path() else {
            eprintln!("앱 저장소 경로가 없음");
            return;
        };
        if let Ok(mut current) = APP.lock() {
            *current = Some(app.clone());
        }
        slint::android::init_with_event_listener(app, |event| {
            use slint::android::android_activity::{MainEvent, PollEvent};
            if matches!(event, PollEvent::Main(MainEvent::Resume { .. })) {
                crate::ui::notify_resume();
            } else if matches!(event, PollEvent::Main(MainEvent::Pause)) {
                crate::ui::notify_pause();
            }
        })
        .expect("Slint Android 초기화 실패");
        static_context("io.github.damorisu.gazette.RefreshJob", c"schedule");
        if let Err(error) = crate::ui::run(&dir, false) {
            eprintln!("{error}");
        }
    }
}
