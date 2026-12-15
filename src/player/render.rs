//! Video output through the libmpv render API.
//!
//! Slint's FemtoVG renderer owns the window's OpenGL context. Inside the
//! `BeforeRendering` phase of the rendering notifier that context is current,
//! so libmpv draws the current video frame into a framebuffer-backed texture
//! owned by [`VideoRenderer`]. The texture is handed to Slint as a borrowed
//! OpenGL image and composited like any other element, which keeps menus,
//! the controls overlay and panels drawn above the video without a second
//! native window.
//!
//! One texture is the render target. A new frame is drawn into it while
//! Slint is about to paint the window, so the image value only changes when
//! the window size does: new frames cause exactly one repaint each, which
//! libmpv requests through the update callback.
//!
//! Threading: libmpv calls the update callback from its own threads. The
//! callback only sets a flag and asks the UI thread for a redraw; all
//! `mpv_render_*` calls happen on the UI thread inside the notifier.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glow::HasContext;

use super::ffi::{self, mpv_render_context, mpv_render_param};
use super::mpv::Mpv;

/// The display-server connection libmpv needs for zero-copy hardware decoding
/// interop on Linux (VA-API with X11 or Wayland).
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code, reason = "made only on Linux and the BSDs"))]
pub enum NativeDisplay {
    X11(*mut c_void),
    Wayland(*mut c_void),
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("libmpv could not create an OpenGL render context ({0})")]
    Create(String),
    #[error("could not create the video texture: {0}")]
    Texture(String),
}

/// Shared between the renderer and libmpv's update callback.
struct UpdateSignal {
    pending: AtomicBool,
    notify: Box<dyn Fn() + Send + Sync>,
}

struct Target {
    framebuffer: glow::NativeFramebuffer,
    texture: glow::NativeTexture,
    width: u32,
    height: u32,
}

/// Owns libmpv's render context and the textures video is drawn into.
pub struct VideoRenderer {
    context: NonNull<mpv_render_context>,
    gl: glow::Context,
    target: Option<Target>,
    signal: Box<UpdateSignal>,
    /// Keeps the core alive until the render context is freed: libmpv
    /// requires the render context to be destroyed before its core.
    mpv: Arc<Mpv>,
}

const GL_RGBA8: c_int = 0x8058;

unsafe extern "C" fn get_proc_address_trampoline(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `ctx` points to the `&dyn Fn` passed to `VideoRenderer::new`,
    // which outlives `mpv_render_context_create`, the only time libmpv calls
    // this; `name` is a NUL-terminated function name.
    unsafe {
        let loader = &*ctx.cast::<&dyn Fn(&CStr) -> *const c_void>();
        loader(CStr::from_ptr(name)).cast_mut()
    }
}

unsafe extern "C" fn update_trampoline(ctx: *mut c_void) {
    // SAFETY: `ctx` is the boxed `UpdateSignal` owned by the renderer. It is
    // only dropped after `mpv_render_context_free`, which guarantees no
    // further callbacks.
    let signal = unsafe { &*ctx.cast::<UpdateSignal>() };
    // Coalesce bursts: one pending redraw request is enough.
    if !signal.pending.swap(true, Ordering::AcqRel) {
        (signal.notify)();
    }
}

impl VideoRenderer {
    /// Create the render context for `mpv`.
    ///
    /// `notify` runs on libmpv's threads whenever a new frame is ready and
    /// must only schedule a redraw (it must not call into libmpv).
    ///
    /// # Safety
    ///
    /// Must be called from Slint's rendering notifier, with the window's
    /// OpenGL context current and `get_proc_address` resolving functions of
    /// that context. The renderer must only be used, and dropped, while that
    /// same context is current.
    pub unsafe fn new(
        mpv: Arc<Mpv>,
        get_proc_address: &dyn Fn(&CStr) -> *const c_void,
        display: Option<NativeDisplay>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<VideoRenderer, RenderError> {
        let api = mpv.api();
        // SAFETY: the context is current and `get_proc_address` belongs to it.
        let gl = unsafe { glow::Context::from_loader_function_cstr(|name| get_proc_address(name)) };

        let mut loader: &dyn Fn(&CStr) -> *const c_void = get_proc_address;
        let mut init = ffi::mpv_opengl_init_params {
            get_proc_address: Some(get_proc_address_trampoline),
            get_proc_address_ctx: (&raw mut loader).cast::<c_void>(),
            extra_exts: std::ptr::null(),
        };
        let mut params = vec![
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_API_TYPE,
                data: ffi::MPV_RENDER_API_TYPE_OPENGL.as_ptr().cast_mut().cast::<c_void>(),
            },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, data: (&raw mut init).cast() },
        ];
        match display {
            Some(NativeDisplay::X11(pointer)) => {
                params.push(mpv_render_param { type_: ffi::MPV_RENDER_PARAM_X11_DISPLAY, data: pointer });
            }
            Some(NativeDisplay::Wayland(pointer)) => {
                params.push(mpv_render_param { type_: ffi::MPV_RENDER_PARAM_WL_DISPLAY, data: pointer });
            }
            None => {}
        }
        params.push(mpv_render_param { type_: ffi::MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() });

        let mut raw = std::ptr::null_mut();
        // SAFETY: the core is initialised, the GL context is current, and
        // every parameter (including `init` and `loader`) outlives the call.
        let code = unsafe { (api.render_context_create)(&raw mut raw, mpv.raw(), params.as_mut_ptr()) };
        let context = match NonNull::new(raw) {
            Some(context) if code >= 0 => context,
            _ => return Err(RenderError::Create(ffi::error_string(code))),
        };

        let signal = Box::new(UpdateSignal { pending: AtomicBool::new(false), notify: Box::new(notify) });
        // SAFETY: the context is live and `signal` outlives it (dropped after
        // `mpv_render_context_free` in `Drop`).
        unsafe {
            (api.render_context_set_update_callback)(
                context.as_ptr(),
                Some(update_trampoline),
                (&raw const *signal).cast_mut().cast::<c_void>(),
            );
        }

        Ok(VideoRenderer { context, gl, target: None, signal, mpv })
    }

    /// Render the current video frame at `width`×`height` physical pixels if
    /// libmpv has a new frame or `force` is set (for example after a resize).
    ///
    /// Returns the new image to display, or `None` to keep the previous one.
    /// Must be called inside the rendering notifier (context current).
    pub fn render(&mut self, width: u32, height: u32, force: bool) -> Result<Option<slint::Image>, RenderError> {
        let api = self.mpv.api();
        self.signal.pending.store(false, Ordering::Release);
        // SAFETY: called on the render thread with the context current.
        let flags = unsafe { (api.render_context_update)(self.context.as_ptr()) };
        let has_frame = flags & ffi::MPV_RENDER_UPDATE_FRAME != 0;
        let size_changed = self.target.as_ref().is_none_or(|target| target.width != width || target.height != height);
        if width == 0 || height == 0 || !(has_frame || force || size_changed) {
            return Ok(None);
        }

        self.ensure_target(width, height)?;
        let Some(target) = self.target.as_ref() else { return Ok(None) };

        let saved = GlState::save(&self.gl);
        // SAFETY: plain state changes on the current context. libmpv expects
        // the OpenGL defaults for everything it does not set itself.
        unsafe { GlState::reset_for_mpv(&self.gl) };

        let mut fbo = ffi::mpv_opengl_fbo {
            fbo: target.framebuffer.0.get() as c_int,
            w: width as c_int,
            h: height as c_int,
            internal_format: GL_RGBA8,
        };
        let mut flip_y: c_int = 0;
        // Never wait for the frame's display time: this is the UI thread.
        let mut block: c_int = 0;
        let mut params = [
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_OPENGL_FBO, data: (&raw mut fbo).cast() },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_FLIP_Y, data: (&raw mut flip_y).cast() },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME, data: (&raw mut block).cast() },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
        ];
        // SAFETY: context current, target framebuffer complete, parameters
        // outlive the call.
        let code = unsafe { (api.render_context_render)(self.context.as_ptr(), params.as_mut_ptr()) };
        saved.restore(&self.gl);
        if code < 0 {
            tracing::warn!(error = %ffi::error_string(code), "libmpv failed to render a frame");
            return Ok(None);
        }

        if !size_changed {
            // Same texture as before, now holding the new frame.
            return Ok(None);
        }
        // SAFETY: the texture belongs to the window's context, holds RGBA
        // data and lives until this renderer is dropped (inside the
        // notifier's teardown, after the last frame using it).
        // With FLIP_Y off, libmpv writes the top row of the picture first, so
        // the texture's first row is the top of the image.
        let image = unsafe {
            slint::BorrowedOpenGLTextureBuilder::new_gl_2d_rgba_texture(target.texture.0, [width, height].into())
                .origin(slint::BorrowedOpenGLTextureOrigin::TopLeft)
                .build()
        };
        Ok(Some(image))
    }

    fn ensure_target(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        if let Some(target) = &self.target
            && target.width == width
            && target.height == height
        {
            return Ok(());
        }
        let gl = &self.gl;
        let previous_texture = GlState::current_texture(gl);
        let previous_framebuffer = GlState::current_framebuffer(gl);
        // SAFETY: object creation and setup on the current context; previous
        // bindings are restored before returning.
        unsafe {
            let (texture, framebuffer) = match self.target.take() {
                Some(target) => (target.texture, target.framebuffer),
                None => (
                    gl.create_texture().map_err(RenderError::Texture)?,
                    gl.create_framebuffer().map_err(RenderError::Texture)?,
                ),
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                width as i32,
                height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            // Start from black so a resize never flashes uninitialised memory.
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.bind_framebuffer(glow::FRAMEBUFFER, previous_framebuffer);
            gl.bind_texture(glow::TEXTURE_2D, previous_texture);
            if status == glow::FRAMEBUFFER_COMPLETE {
                self.target = Some(Target { framebuffer, texture, width, height });
                Ok(())
            } else {
                gl.delete_framebuffer(framebuffer);
                gl.delete_texture(texture);
                Err(RenderError::Texture(format!("framebuffer incomplete (0x{status:x})")))
            }
        }
    }
}

impl Drop for VideoRenderer {
    fn drop(&mut self) {
        let api = self.mpv.api();
        // SAFETY: called with the context current (the renderer is dropped in
        // the notifier's teardown). Freeing the render context first stops
        // update callbacks before `signal` is dropped, and happens before the
        // core is destroyed because `self.mpv` is released afterwards.
        unsafe {
            (api.render_context_free)(self.context.as_ptr());
            if let Some(target) = self.target.take() {
                self.gl.delete_framebuffer(target.framebuffer);
                self.gl.delete_texture(target.texture);
            }
        }
    }
}

/// The OpenGL state touched around a libmpv render call.
///
/// Slint expects the notifier to leave the context as it found it, while
/// libmpv expects standard defaults. Everything either side may depend on is
/// captured here and restored afterwards.
struct GlState {
    framebuffer: Option<glow::NativeFramebuffer>,
    read_framebuffer: Option<glow::NativeFramebuffer>,
    viewport: [i32; 4],
    scissor_box: [i32; 4],
    program: Option<glow::NativeProgram>,
    vertex_array: Option<glow::NativeVertexArray>,
    array_buffer: Option<glow::NativeBuffer>,
    active_texture: u32,
    texture_unit0: Option<glow::NativeTexture>,
    blend_func: [u32; 4],
    blend_equation: [u32; 2],
    unpack_alignment: i32,
    pack_alignment: i32,
    capabilities: [(u32, bool); 5],
}

const CAPABILITIES: [u32; 5] = [glow::BLEND, glow::SCISSOR_TEST, glow::STENCIL_TEST, glow::DEPTH_TEST, glow::CULL_FACE];

impl GlState {
    fn current_texture(gl: &glow::Context) -> Option<glow::NativeTexture> {
        // SAFETY: a plain query on the current context.
        unsafe { gl.get_parameter_texture(glow::TEXTURE_BINDING_2D) }
    }

    fn current_framebuffer(gl: &glow::Context) -> Option<glow::NativeFramebuffer> {
        // SAFETY: a plain query on the current context.
        unsafe { gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING) }
    }

    /// OpenGL 3.0 / OpenGL ES 3.0 added vertex array objects and separate
    /// read/draw framebuffer bindings; older contexts must not query them.
    fn is_modern(gl: &glow::Context) -> bool {
        gl.version().major >= 3
    }

    fn save(gl: &glow::Context) -> GlState {
        let modern = Self::is_modern(gl);
        // SAFETY: queries on the current context only, limited to state the
        // context version supports.
        unsafe {
            let mut viewport = [0; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let mut scissor_box = [0; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor_box);
            let active_texture = gl.get_parameter_i32(glow::ACTIVE_TEXTURE) as u32;
            gl.active_texture(glow::TEXTURE0);
            let texture_unit0 = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            gl.active_texture(active_texture);
            GlState {
                framebuffer: gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING),
                read_framebuffer: if modern {
                    gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING)
                } else {
                    None
                },
                viewport,
                scissor_box,
                program: gl.get_parameter_program(glow::CURRENT_PROGRAM),
                vertex_array: if modern { gl.get_parameter_vertex_array(glow::VERTEX_ARRAY_BINDING) } else { None },
                array_buffer: gl.get_parameter_buffer(glow::ARRAY_BUFFER_BINDING),
                active_texture,
                texture_unit0,
                blend_func: [
                    gl.get_parameter_i32(glow::BLEND_SRC_RGB) as u32,
                    gl.get_parameter_i32(glow::BLEND_DST_RGB) as u32,
                    gl.get_parameter_i32(glow::BLEND_SRC_ALPHA) as u32,
                    gl.get_parameter_i32(glow::BLEND_DST_ALPHA) as u32,
                ],
                blend_equation: [
                    gl.get_parameter_i32(glow::BLEND_EQUATION_RGB) as u32,
                    gl.get_parameter_i32(glow::BLEND_EQUATION_ALPHA) as u32,
                ],
                unpack_alignment: gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
                pack_alignment: gl.get_parameter_i32(glow::PACK_ALIGNMENT),
                capabilities: CAPABILITIES.map(|capability| (capability, gl.is_enabled(capability))),
            }
        }
    }

    /// # Safety
    /// The context must be current.
    unsafe fn reset_for_mpv(gl: &glow::Context) {
        // SAFETY: guaranteed by the caller.
        unsafe {
            for capability in CAPABILITIES {
                gl.disable(capability);
            }
            gl.color_mask(true, true, true, true);
            gl.use_program(None);
            if Self::is_modern(gl) {
                gl.bind_vertex_array(None);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
        }
    }

    fn restore(&self, gl: &glow::Context) {
        // SAFETY: every value replayed here was read from this context by
        // `save`, so all names and enums are valid for it.
        let modern = Self::is_modern(gl);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.framebuffer);
            if modern && self.read_framebuffer != self.framebuffer {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, self.read_framebuffer);
            }
            let [x, y, w, h] = self.viewport;
            gl.viewport(x, y, w, h);
            let [x, y, w, h] = self.scissor_box;
            gl.scissor(x, y, w, h);
            for (capability, enabled) in self.capabilities {
                if enabled {
                    gl.enable(capability);
                } else {
                    gl.disable(capability);
                }
            }
            let [src_rgb, dst_rgb, src_alpha, dst_alpha] = self.blend_func;
            gl.blend_func_separate(src_rgb, dst_rgb, src_alpha, dst_alpha);
            gl.blend_equation_separate(self.blend_equation[0], self.blend_equation[1]);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, self.unpack_alignment);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, self.pack_alignment);
            gl.use_program(self.program);
            if modern {
                gl.bind_vertex_array(self.vertex_array);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, self.array_buffer);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture_unit0);
            gl.active_texture(self.active_texture);
        }
    }
}

/// Read the display-server connection of a Slint window for libmpv's
/// hardware decoding interop. Returns `None` where none is needed or the
/// handle type is not one libmpv accepts.
pub fn native_display(window: &slint::Window) -> Option<NativeDisplay> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
        let handle = window.window_handle();
        let display = handle.display_handle().ok()?;
        match display.as_raw() {
            RawDisplayHandle::Xlib(xlib) => xlib.display.map(|pointer| NativeDisplay::X11(pointer.as_ptr())),
            RawDisplayHandle::Wayland(wayland) => Some(NativeDisplay::Wayland(wayland.display.as_ptr())),
            _ => None,
        }
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = window;
        None
    }
}
