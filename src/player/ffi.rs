//! Raw libmpv client and render API bindings.
//!
//! libmpv is not linked at build time. It is opened at runtime with
//! `libloading`, which keeps the build free of mpv headers and import
//! libraries and lets Irys show a readable error when the library is missing
//! instead of failing inside the dynamic loader.
//!
//! The declarations mirror `client.h`, `render.h` and `render_gl.h` of the mpv
//! client API (version 2.x, compatible with the 1.x sonames for the subset used
//! here). Only the functions and types Irys needs are declared.

#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_double, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libloading::Library;

/// Opaque `mpv_handle`.
#[repr(C)]
pub struct mpv_handle {
    _private: [u8; 0],
}

/// Opaque `mpv_render_context`.
#[repr(C)]
pub struct mpv_render_context {
    _private: [u8; 0],
}

// mpv_error
pub const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;

// mpv_format
pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;
pub const MPV_FORMAT_NODE: c_int = 6;
pub const MPV_FORMAT_NODE_ARRAY: c_int = 7;
pub const MPV_FORMAT_NODE_MAP: c_int = 8;
pub const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

// mpv_event_id
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_IDLE: c_int = 11;
pub const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub const MPV_EVENT_AUDIO_RECONFIG: c_int = 18;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_EVENT_QUEUE_OVERFLOW: c_int = 24;

// mpv_end_file_reason
pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub const MPV_END_FILE_REASON_REDIRECT: c_int = 5;

// mpv_log_level
pub const MPV_LOG_LEVEL_FATAL: c_int = 10;
pub const MPV_LOG_LEVEL_ERROR: c_int = 20;
pub const MPV_LOG_LEVEL_WARN: c_int = 30;
pub const MPV_LOG_LEVEL_INFO: c_int = 40;

// mpv_render_param_type
pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub const MPV_RENDER_PARAM_X11_DISPLAY: c_int = 8;
pub const MPV_RENDER_PARAM_WL_DISPLAY: c_int = 9;
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

/// `MPV_RENDER_API_TYPE_OPENGL`
pub const MPV_RENDER_API_TYPE_OPENGL: &std::ffi::CStr = c"opengl";

/// `MPV_RENDER_UPDATE_FRAME`: a new video frame must be rendered.
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1 << 0;

#[repr(C)]
#[derive(Clone, Copy)]
pub union mpv_node_u {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: c_double,
    pub list: *mut mpv_node_list,
    pub ba: *mut mpv_byte_array,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_node {
    pub u: mpv_node_u,
    pub format: c_int,
}

#[repr(C)]
pub struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}

#[repr(C)]
pub struct mpv_byte_array {
    pub data: *mut c_void,
    pub size: usize,
}

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

/// Leading fields of `mpv_event_end_file`. Newer API versions append more
/// fields; only the two present in every version are read.
#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
}

#[repr(C)]
pub struct mpv_render_param {
    pub type_: c_int,
    pub data: *mut c_void,
}

pub type GetProcAddressFn = unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void;

#[repr(C)]
pub struct mpv_opengl_init_params {
    pub get_proc_address: Option<GetProcAddressFn>,
    pub get_proc_address_ctx: *mut c_void,
    /// Removed in client API 2.0, but libmpv 1.x reads it as a string of
    /// extra OpenGL extensions, so it must be there and null.
    pub extra_exts: *const c_char,
}

#[repr(C)]
pub struct mpv_opengl_fbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

pub type RenderUpdateFn = unsafe extern "C" fn(cb_ctx: *mut c_void);

/// The resolved libmpv entry points.
///
/// Function pointers stay valid for as long as `_library` is loaded, which is
/// the lifetime of the process because the table lives in a `OnceLock`.
pub struct Api {
    _library: Library,
    /// Where the library was loaded from (or the name the loader resolved).
    pub source: String,
    pub client_api_version: unsafe extern "C" fn() -> c_ulong,
    pub error_string: unsafe extern "C" fn(error: c_int) -> *const c_char,
    pub create: unsafe extern "C" fn() -> *mut mpv_handle,
    pub initialize: unsafe extern "C" fn(ctx: *mut mpv_handle) -> c_int,
    pub terminate_destroy: unsafe extern "C" fn(ctx: *mut mpv_handle),
    pub set_option_string:
        unsafe extern "C" fn(ctx: *mut mpv_handle, name: *const c_char, data: *const c_char) -> c_int,
    pub command_async:
        unsafe extern "C" fn(ctx: *mut mpv_handle, reply_userdata: u64, args: *mut *const c_char) -> c_int,
    pub command_node_async:
        unsafe extern "C" fn(ctx: *mut mpv_handle, reply_userdata: u64, args: *mut mpv_node) -> c_int,
    pub set_property_async: unsafe extern "C" fn(
        ctx: *mut mpv_handle,
        reply_userdata: u64,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int,
    pub get_property:
        unsafe extern "C" fn(ctx: *mut mpv_handle, name: *const c_char, format: c_int, data: *mut c_void) -> c_int,
    pub observe_property:
        unsafe extern "C" fn(ctx: *mut mpv_handle, reply_userdata: u64, name: *const c_char, format: c_int) -> c_int,
    pub request_log_messages: unsafe extern "C" fn(ctx: *mut mpv_handle, min_level: *const c_char) -> c_int,
    pub wait_event: unsafe extern "C" fn(ctx: *mut mpv_handle, timeout: c_double) -> *mut mpv_event,
    pub free_node_contents: unsafe extern "C" fn(node: *mut mpv_node),
    pub render_context_create: unsafe extern "C" fn(
        res: *mut *mut mpv_render_context,
        mpv: *mut mpv_handle,
        params: *mut mpv_render_param,
    ) -> c_int,
    pub render_context_set_update_callback:
        unsafe extern "C" fn(ctx: *mut mpv_render_context, callback: Option<RenderUpdateFn>, callback_ctx: *mut c_void),
    pub render_context_update: unsafe extern "C" fn(ctx: *mut mpv_render_context) -> u64,
    pub render_context_render:
        unsafe extern "C" fn(ctx: *mut mpv_render_context, params: *mut mpv_render_param) -> c_int,
    pub render_context_free: unsafe extern "C" fn(ctx: *mut mpv_render_context),
}

/// Why libmpv could not be made available.
#[derive(Debug, Clone, thiserror::Error)]
pub enum LoadError {
    #[error("libmpv could not be found (tried: {})", tried.join(", "))]
    NotFound { tried: Vec<String> },
    #[error("{source_name} is missing the `{symbol}` function; libmpv 0.34 or newer is required")]
    MissingSymbol { source_name: String, symbol: &'static str },
    #[error("{source_name} provides client API {major}.{minor}; Irys needs 1.109 or newer")]
    TooOld { source_name: String, major: u64, minor: u64 },
}

static API: OnceLock<Result<Api, LoadError>> = OnceLock::new();

/// Load libmpv on first use and return its function table.
pub fn api() -> Result<&'static Api, LoadError> {
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

#[cfg(windows)]
const LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll", "libmpv.dll"];
#[cfg(target_os = "macos")]
const LIBRARY_NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];
#[cfg(all(unix, not(target_os = "macos")))]
const LIBRARY_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

/// Locations searched by full path before the system loader is asked.
///
/// An explicit `IRYS_LIBMPV` override comes first (useful for packagers and
/// development), then the directories a portable or bundled build ships the
/// library in. Searching by full path on Windows also keeps the current
/// directory out of the DLL search order.
fn bundled_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("IRYS_LIBMPV") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.canonicalize().ok())
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        let mut dirs = vec![exe_dir.clone()];
        if cfg!(all(unix, not(target_os = "macos"))) {
            dirs.push(exe_dir.join("../lib/irys"));
            dirs.push(exe_dir.join("../lib"));
        }
        for dir in dirs {
            for name in LIBRARY_NAMES {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates
}

fn open_system_library(name: &str) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{
            LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS,
            Library as WinLibrary,
        };
        // SAFETY: loading libmpv runs its initialisers, which have no
        // preconditions. The search is restricted to the application
        // directory, System32 and explicitly added directories so a DLL in the
        // current working directory can never be picked up.
        unsafe {
            WinLibrary::load_with_flags(
                name,
                LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS,
            )
            .map(Library::from)
        }
    }
    #[cfg(not(windows))]
    {
        // SAFETY: as above; libmpv's initialisers have no preconditions.
        unsafe { Library::new(name) }
    }
}

fn load() -> Result<Api, LoadError> {
    let mut tried = Vec::new();
    let mut opened = None;

    for path in bundled_candidates() {
        if !path.is_file() {
            continue;
        }
        let shown = path.display().to_string();
        // SAFETY: see `open_system_library`.
        match unsafe { Library::new(&path) } {
            Ok(library) => {
                opened = Some((library, shown));
                break;
            }
            Err(error) => {
                tracing::warn!(%error, path = %shown, "found libmpv but could not load it");
                tried.push(shown);
            }
        }
    }

    if opened.is_none() {
        for name in LIBRARY_NAMES {
            match open_system_library(name) {
                Ok(library) => {
                    opened = Some((library, (*name).to_owned()));
                    break;
                }
                Err(_) => tried.push((*name).to_owned()),
            }
        }
    }

    let (library, source) = opened.ok_or(LoadError::NotFound { tried })?;
    let api = resolve(library, source)?;

    // SAFETY: `mpv_client_api_version` takes no arguments and only returns a
    // constant compiled into the library.
    // `c_ulong` is 32 bits on Windows and already 64 bits elsewhere.
    #[allow(clippy::useless_conversion)]
    let version = u64::from(unsafe { (api.client_api_version)() });
    let (major, minor) = (version >> 16, version & 0xffff);
    if (major, minor) < (1, 109) {
        return Err(LoadError::TooOld { source_name: api.source.clone(), major, minor });
    }
    tracing::info!(source = %api.source, "loaded libmpv client API {major}.{minor}");
    Ok(api)
}

fn resolve(library: Library, source: String) -> Result<Api, LoadError> {
    macro_rules! symbol {
        ($name:literal) => {{
            // SAFETY: the symbol is looked up by its exact C name and cast to
            // the prototype declared in the mpv headers for that name.
            match unsafe { library.get(concat!($name, "\0").as_bytes()) } {
                Ok(symbol) => *symbol,
                Err(_) => {
                    return Err(LoadError::MissingSymbol { source_name: source, symbol: $name });
                }
            }
        }};
    }

    Ok(Api {
        client_api_version: symbol!("mpv_client_api_version"),
        error_string: symbol!("mpv_error_string"),
        create: symbol!("mpv_create"),
        initialize: symbol!("mpv_initialize"),
        terminate_destroy: symbol!("mpv_terminate_destroy"),
        set_option_string: symbol!("mpv_set_option_string"),
        command_async: symbol!("mpv_command_async"),
        command_node_async: symbol!("mpv_command_node_async"),
        set_property_async: symbol!("mpv_set_property_async"),
        get_property: symbol!("mpv_get_property"),
        observe_property: symbol!("mpv_observe_property"),
        request_log_messages: symbol!("mpv_request_log_messages"),
        wait_event: symbol!("mpv_wait_event"),
        free_node_contents: symbol!("mpv_free_node_contents"),
        render_context_create: symbol!("mpv_render_context_create"),
        render_context_set_update_callback: symbol!("mpv_render_context_set_update_callback"),
        render_context_update: symbol!("mpv_render_context_update"),
        render_context_render: symbol!("mpv_render_context_render"),
        render_context_free: symbol!("mpv_render_context_free"),
        _library: library,
        source,
    })
}

/// mpv's description of an error code.
pub fn error_string(code: c_int) -> String {
    match api() {
        Ok(api) => {
            // SAFETY: `mpv_error_string` returns a pointer to a static,
            // NUL-terminated string for every input value.
            let text = unsafe { std::ffi::CStr::from_ptr((api.error_string)(code)) };
            text.to_string_lossy().into_owned()
        }
        Err(_) => format!("mpv error {code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, size_of};

    #[test]
    fn struct_layouts_match_the_c_headers() {
        // 64-bit layouts from the mpv headers.
        if size_of::<usize>() == 8 {
            assert_eq!(size_of::<mpv_node>(), 16);
            assert_eq!(size_of::<mpv_node_list>(), 24);
            assert_eq!(size_of::<mpv_byte_array>(), 16);
            assert_eq!(size_of::<mpv_event>(), 24);
            assert_eq!(size_of::<mpv_event_property>(), 24);
            assert_eq!(size_of::<mpv_render_param>(), 16);
            // Three fields for client API 1.x, which reads one more than 2.x.
            assert_eq!(size_of::<mpv_opengl_init_params>(), 24);
        }
        assert_eq!(size_of::<mpv_opengl_fbo>(), 16);
        assert_eq!(align_of::<mpv_node>(), 8);
    }
}
