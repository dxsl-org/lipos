// SPDX-License-Identifier: MIT OR Apache-2.0
//! GPU presenter (`wgpu` over Metal on iOS and Vulkan on Android): uploads
//! only damaged BGRA rows from Lipos's back buffer to a GPU texture and draws
//! one fullscreen triangle.

use std::rc::Rc;

use lipos::render::{BufferTarget, PixelRect, SharedTarget};

use crate::present::{resize_back, MobilePresent, RawSurface};

const SHADER: &str = r"
@group(0) @binding(0) var frame: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(frame, vec2<i32>(at.xy), 0);
    // Back buffer pixels are BGRA8888 uploaded verbatim into an Rgba8* texture.
    return vec4<f32>(c.bgr, 1.0);
}
";

struct FrameTexture {
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
}

/// Presents Lipos's CPU back buffer via `wgpu`.
///
/// Field drop order is intentional: `surface` drops before `raw`.
pub struct GpuPresenter {
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    frame: FrameTexture,
    pipeline: wgpu::RenderPipeline,
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    back: SharedTarget<BufferTarget>,
    size: (u32, u32),
    stale: bool,
    fresh: bool,
    raw: Rc<RawSurface>,
}

impl GpuPresenter {
    /// Attach a `wgpu` surface to `raw`. Refuses software adapters unless
    /// `allow_software` is `true`.
    pub fn new(
        raw: Rc<RawSurface>,
        back: SharedTarget<BufferTarget>,
        allow_software: bool,
    ) -> Result<Self, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = make_surface(&instance, &raw)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::LowPower,
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu && !allow_software {
            return Err(format!("only a software GPU ({})", info.name));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lipos-mobile present"),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU device: {e}"))?;
        let caps = surface.get_capabilities(&adapter);
        let format = pick_format(&caps.formats).ok_or("surface has no 8-bit RGB format")?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .ok_or("surface has no alpha mode")?
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: Vec::new(),
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        let pipeline = make_pipeline(&device, format);
        let frame = make_frame(&device, &pipeline, (1, 1), format);
        Ok(Self {
            surface: Some(surface),
            config,
            frame,
            pipeline,
            instance,
            device,
            queue,
            back,
            size: (0, 0),
            stale: false,
            fresh: true,
            raw,
        })
    }

    fn show(&mut self, rects: &[PixelRect]) -> Result<bool, String> {
        {
            let back = self.back.borrow();
            let full = [PixelRect {
                x: 0,
                y: 0,
                w: self.size.0,
                h: self.size.1,
            }];
            let rects = if std::mem::take(&mut self.fresh) {
                &full[..]
            } else {
                rects
            };
            for &rect in rects {
                upload_rect(
                    &self.queue,
                    &self.frame.texture,
                    back.pixels(),
                    self.size,
                    rect,
                );
            }
        }
        self.draw()
    }

    fn draw(&mut self) -> Result<bool, String> {
        use wgpu::CurrentSurfaceTexture as Got;
        if self.surface.is_none() {
            let s = make_surface(&self.instance, &self.raw)?;
            s.configure(&self.device, &self.config);
            self.surface = Some(s);
        }
        let mut got = self
            .surface
            .as_ref()
            .expect("surface present")
            .get_current_texture();
        if matches!(got, Got::Outdated | Got::Lost) {
            if let Some(s) = &self.surface {
                s.configure(&self.device, &self.config);
                got = s.get_current_texture();
            }
        }
        if matches!(got, Got::Lost) {
            // Drop old VkSurfaceKHR / CAMetalLayer surface BEFORE creating a new one.
            self.surface = None;
            let s = make_surface(&self.instance, &self.raw)?;
            s.configure(&self.device, &self.config);
            got = s.get_current_texture();
            self.surface = Some(s);
        }
        let (texture, suboptimal) = match got {
            Got::Success(t) => (t, false),
            Got::Suboptimal(t) => (t, true),
            Got::Occluded | Got::Timeout | Got::Outdated | Got::Lost => {
                self.stale = true;
                return Ok(false);
            }
            Got::Validation => return Err(String::from("GPU surface validation error")),
        };
        self.stale = false;
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.frame.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        if suboptimal {
            if let Some(s) = &self.surface {
                s.configure(&self.device, &self.config);
            }
        }
        Ok(true)
    }
}

impl MobilePresent for GpuPresenter {
    fn fits(&self, width: u32, height: u32) -> bool {
        let max = self.device.limits().max_texture_dimension_2d;
        width <= max && height <= max
    }

    fn is_stale(&self) -> bool {
        self.stale
    }

    fn resize(&mut self, width: u32, height: u32) -> bool {
        if !self.fits(width, height) {
            return false;
        }
        if !resize_back(&self.back, &mut self.size, width, height) {
            return false;
        }
        (self.config.width, self.config.height) = self.size;
        if let Some(s) = &self.surface {
            s.configure(&self.device, &self.config);
        }
        self.frame = make_frame(&self.device, &self.pipeline, self.size, self.config.format);
        self.fresh = true;
        true
    }

    fn present(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        if rects.is_empty() && !self.fresh {
            return if self.stale { self.draw() } else { Ok(false) };
        }
        self.show(&rects)
    }

    fn present_all(&mut self) -> Result<bool, String> {
        self.fresh = true;
        let rects = self.back.borrow_mut().take_damage_rects();
        self.show(&rects)
    }
}

fn make_surface(
    instance: &wgpu::Instance,
    raw: &RawSurface,
) -> Result<wgpu::Surface<'static>, String> {
    // SAFETY: Caller upholds `RawSurface` validity past `GpuPresenter` drop.
    unsafe {
        let target = wgpu::SurfaceTargetUnsafe::from_display_and_window(raw, raw)
            .map_err(|e| format!("surface handle: {e}"))?;
        instance.create_surface_unsafe(target)
    }
    .map_err(|e| format!("GPU surface: {e}"))
}

fn pick_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat as F;
    [
        F::Bgra8Unorm,
        F::Rgba8Unorm,
        F::Bgra8UnormSrgb,
        F::Rgba8UnormSrgb,
    ]
    .into_iter()
    .find(|f| formats.contains(f))
}

fn make_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("lipos-mobile present"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        ..Default::default()
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("lipos-mobile present"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn make_frame(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    (width, height): (u32, u32),
    surface: wgpu::TextureFormat,
) -> FrameTexture {
    // Rgba8* is mandatory across every WebGPU/Vulkan/Metal device; shader swizzles BGRA -> RGB.
    let format = if surface.has_srgb_suffix() {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lipos-mobile frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }],
    });
    FrameTexture { texture, bind }
}

fn upload_rect(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    pixels: &[u8],
    (width, height): (u32, u32),
    rect: PixelRect,
) {
    let span = |start: i32, len: u32, end: u32| {
        let a = i64::from(start).clamp(0, i64::from(end));
        let b = (i64::from(start) + i64::from(len)).clamp(0, i64::from(end));
        (b > a).then(|| (a as u32, (b - a) as u32))
    };
    let (Some((x, w)), Some((y, h))) = (span(rect.x, rect.w, width), span(rect.y, rect.h, height))
    else {
        return;
    };
    let start = (y as usize * width as usize + x as usize) * 4;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &pixels[start..],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}
