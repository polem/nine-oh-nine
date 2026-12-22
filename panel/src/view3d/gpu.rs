//! Off-screen wgpu renderer used by GPUI: a shadow pass, an MSAA color pass and a readback into
//! the BGRA frame GPUI's image element uploads.

use std::sync::mpsc;

use bytemuck::{Pod, Zeroable};
use wgpu::{
    AddressMode, Backends, BindGroupDescriptor, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType,
    BlendComponent, BlendFactor, BlendOperation, BlendState, BufferBindingType, BufferDescriptor, BufferUsages, Color, ColorTargetState, ColorWrites,
    CommandEncoderDescriptor, CompareFunction, DepthBiasState, DepthStencilState, Device, DeviceDescriptor, Extent3d, Features, FilterMode,
    FragmentState, IndexFormat, Instance, InstanceDescriptor, Limits, LoadOp, MapMode, MemoryHints, MultisampleState, Operations, PipelineLayoutDescriptor,
    PollType, PowerPreference, PrimitiveState, PrimitiveTopology, Queue, RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, RequestAdapterOptions, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp,
    TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType,
    TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension, VertexAttribute, VertexBufferLayout, VertexFormat, VertexState, VertexStepMode,
};

use super::decal;
use super::layout::{IMAGE_HEIGHT, IMAGE_WIDTH};
use super::mesh::{self, Vertex};
use super::{PixelOrder, ViewState};

/// gpui reads `RenderImage` pixels as BGRA.
const INK_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
const SAMPLE_COUNT: u32 = 4;
const RENDER_WIDTH: u32 = IMAGE_WIDTH * 2;
const RENDER_HEIGHT: u32 = IMAGE_HEIGHT * 2;

const SHADER: &str = include_str!("shader.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    eye: [f32; 4],
    key_dir: [f32; 4],
    fill_dir: [f32; 4],
    tuning: [f32; 4],
}

#[derive(Clone, Copy)]
struct Mat4([[f32; 4]; 4]);

impl Mat4 {
    fn mul(self, other: Mat4) -> Mat4 {
        let mut out = [[0.0; 4]; 4];
        for row in 0..4 {
            for col in 0..4 {
                out[row][col] = (0..4).map(|k| self.0[row][k] * other.0[k][col]).sum();
            }
        }
        Mat4(out)
    }

    fn columns(self) -> [[f32; 4]; 4] {
        let mut out = [[0.0; 4]; 4];
        for col in 0..4 {
            for row in 0..4 {
                out[col][row] = self.0[row][col];
            }
        }
        out
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / length, v[1] / length, v[2] / length]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Mat4 {
    let forward = normalize([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]]);
    let right = normalize(cross(forward, up));
    let true_up = cross(right, forward);
    Mat4([
        [right[0], right[1], right[2], -dot(right, eye)],
        [true_up[0], true_up[1], true_up[2], -dot(true_up, eye)],
        [-forward[0], -forward[1], -forward[2], dot(forward, eye)],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y * 0.5).tan();
    Mat4([
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), near * far / (near - far)],
        [0.0, 0.0, -1.0, 0.0],
    ])
}

fn orthographic(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    Mat4([
        [2.0 / (right - left), 0.0, 0.0, -(right + left) / (right - left)],
        [0.0, 2.0 / (top - bottom), 0.0, -(top + bottom) / (top - bottom)],
        [0.0, 0.0, -1.0 / (far - near), -near / (far - near)],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn globals() -> Globals {
    let aspect = RENDER_WIDTH as f32 / RENDER_HEIGHT as f32;
    // A 30° lens 1791 units above the panel shows 960 units of depth: one world unit is 0.9375
    // logical pixels, with just enough perspective to give height to the controls.
    let eye = [0.0, 480.0 / (15.0_f32.to_radians()).tan(), 0.001];
    let view = look_at(eye, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let projection = perspective(30.0_f32.to_radians(), aspect, 50.0, 4000.0);
    let view_proj = projection.mul(view);

    let key_dir = normalize([-0.45, 0.8, -0.42]);
    let fill_dir = normalize([0.55, 0.62, 0.52]);
    let light_eye = [key_dir[0] * 1050.0, key_dir[1] * 1050.0 - 10.0, key_dir[2] * 1050.0];
    let light_view = look_at(light_eye, [0.0, -10.0, 0.0], [0.0, 1.0, 0.0]);
    let light_proj = orthographic(-910.0, 910.0, -780.0, 780.0, 1.0, 2300.0);
    let light_vp = light_proj.mul(light_view);

    Globals {
        view_proj: view_proj.columns(),
        light_vp: light_vp.columns(),
        eye: [eye[0], eye[1], eye[2], 1.0],
        key_dir: [key_dir[0], key_dir[1], key_dir[2], 0.0],
        fill_dir: [fill_dir[0], fill_dir[1], fill_dir[2], 0.0],
        tuning: [1.0, 0.0016, 0.0, 0.0],
    }
}

fn texture(device: &Device, label: &str, width: u32, height: u32, format: TextureFormat, usage: TextureUsages) -> wgpu::Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn multisampled_texture(device: &Device, label: &str, width: u32, height: u32, format: TextureFormat) -> wgpu::Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: SAMPLE_COUNT,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn view(texture: &wgpu::Texture) -> TextureView {
    texture.create_view(&TextureViewDescriptor::default())
}

struct Targets {
    msaa_color: TextureView,
    depth: TextureView,
    resolved: TextureView,
    resolved_texture: wgpu::Texture,
    readback: wgpu::Buffer,
}

impl Targets {
    fn new(device: &Device, format: TextureFormat) -> Self {
        let msaa = multisampled_texture(device, "tr909-msaa", RENDER_WIDTH, RENDER_HEIGHT, format);
        let depth = multisampled_texture(device, "tr909-depth", RENDER_WIDTH, RENDER_HEIGHT, DEPTH_FORMAT);
        let msaa_color = view(&msaa);
        let depth_view = depth.create_view(&TextureViewDescriptor::default());
        let resolved_texture = texture(device, "tr909-resolved", RENDER_WIDTH, RENDER_HEIGHT, format, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
        let resolved = view(&resolved_texture);
        let readback = device.create_buffer(&BufferDescriptor {
            label: Some("tr909-readback"),
            size: (RENDER_WIDTH * 4 * RENDER_HEIGHT) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { msaa_color, depth: depth_view, resolved, resolved_texture, readback }
    }
}

fn target_state(format: TextureFormat, blend: Option<BlendState>) -> ColorTargetState {
    ColorTargetState { format, blend, write_mask: ColorWrites::ALL }
}

pub struct Renderer {
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    glow_pipeline: RenderPipeline,
    shadow_pipeline: RenderPipeline,
    bind_group: wgpu::BindGroup,
    shadow_bind_group: wgpu::BindGroup,
    panel_texture: wgpu::Texture,
    display_texture: wgpu::Texture,
    shadow_view: TextureView,
    targets: Targets,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: u64,
    index_buffer: wgpu::Buffer,
    index_capacity: u64,
    panel_group: usize,
    display_text: String,
}

impl Renderer {
    pub fn new(order: PixelOrder) -> Self {
        let format = match order {
            PixelOrder::Rgba => TextureFormat::Rgba8UnormSrgb,
            PixelOrder::Bgra => TextureFormat::Bgra8UnormSrgb,
        };
        pollster::block_on(Self::create(format))
    }

    async fn create(format: TextureFormat) -> Self {
        let mut instance_descriptor = InstanceDescriptor::new_without_display_handle();
        instance_descriptor.backends = Backends::all();
        let instance = Instance::new(instance_descriptor);
        let adapter = instance
            .request_adapter(&RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, compatible_surface: None, force_fallback_adapter: false, ..Default::default() })
            .await
            .expect("a wgpu adapter for the 3D view");
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                label: Some("tr909-3d"),
                required_features: Features::empty(),
                required_limits: Limits::default(),
                memory_hints: MemoryHints::Performance,
                ..Default::default()
            })
            .await
            .expect("a wgpu device for the 3D view");

        let shader = device.create_shader_module(ShaderModuleDescriptor { label: Some("tr909-3d-shader"), source: ShaderSource::Wgsl(SHADER.into()) });

        // Bind group layouts: the main pass sees the globals, both textures and the shadow map;
        // the shadow pass only needs the globals.
        let main_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("tr909-main-layout"),
            entries: &[
                BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None },
                BindGroupLayoutEntry { binding: 2, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                BindGroupLayoutEntry { binding: 3, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None },
                BindGroupLayoutEntry { binding: 4, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Depth, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None },
                BindGroupLayoutEntry { binding: 5, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(wgpu::SamplerBindingType::Comparison), count: None },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("tr909-shadow-layout"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });

        let main_pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("tr909-main-pipeline-layout"),
            bind_group_layouts: &[Some(&main_layout)],
            immediate_size: 0,
        });
        let shadow_pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("tr909-shadow-pipeline-layout"),
            bind_group_layouts: &[Some(&shadow_layout)],
            immediate_size: 0,
        });

        let attributes = [
            VertexAttribute { format: VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            VertexAttribute { format: VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            VertexAttribute { format: VertexFormat::Float32x3, offset: 24, shader_location: 2 },
            VertexAttribute { format: VertexFormat::Float32x2, offset: 36, shader_location: 3 },
            VertexAttribute { format: VertexFormat::Float32x4, offset: 44, shader_location: 4 },
        ];
        let vertex_layout = VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: VertexStepMode::Vertex, attributes: &attributes };

        let primitive = PrimitiveState { topology: PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("tr909-main-pipeline"),
            layout: Some(&main_pipeline_layout),
            vertex: VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[Some(vertex_layout.clone())] },
            fragment: Some(FragmentState { module: &shader, entry_point: Some("fs_main"), compilation_options: Default::default(), targets: &[Some(target_state(format, None))] }),
            primitive,
            depth_stencil: Some(DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Less),
                stencil: Default::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState { count: SAMPLE_COUNT, ..MultisampleState::default() },
            multiview_mask: None,
            cache: None,
        });
        let additive = BlendState {
            color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
            alpha: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
        };
        let glow_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("tr909-glow-pipeline"),
            layout: Some(&main_pipeline_layout),
            vertex: VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[Some(vertex_layout.clone())] },
            fragment: Some(FragmentState { module: &shader, entry_point: Some("fs_glow"), compilation_options: Default::default(), targets: &[Some(target_state(format, Some(additive)))] }),
            primitive,
            depth_stencil: Some(DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState { count: SAMPLE_COUNT, ..MultisampleState::default() },
            multiview_mask: None,
            cache: None,
        });
        let shadow_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("tr909-shadow-pipeline"),
            layout: Some(&shadow_pipeline_layout),
            vertex: VertexState { module: &shader, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &[Some(vertex_layout)] },
            fragment: None,
            primitive,
            depth_stencil: Some(DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Less),
                stencil: Default::default(),
                bias: DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let globals_buffer = device.create_buffer(&BufferDescriptor { label: Some("tr909-globals"), size: std::mem::size_of::<Globals>() as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        queue.write_buffer(&globals_buffer, 0, bytemuck::bytes_of(&globals()));

        let panel_texture = texture(&device, "tr909-panel-ink", decal::TEX_WIDTH, decal::TEX_HEIGHT, INK_FORMAT, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let display_texture = texture(&device, "tr909-display", decal::DISPLAY_WIDTH, decal::DISPLAY_HEIGHT, INK_FORMAT, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let shadow_texture = texture(&device, "tr909-shadow-map", SHADOW_SIZE, SHADOW_SIZE, DEPTH_FORMAT, TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING);
        let shadow_view = view(&shadow_texture);

        let linear_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("tr909-linear"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let shadow_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("tr909-shadow-sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            compare: Some(CompareFunction::LessEqual),
            ..Default::default()
        });

        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("tr909-main-bind-group"),
            layout: &main_layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view(&panel_texture)) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&linear_sampler) },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&view(&display_texture)) },
                BindGroupEntry { binding: 4, resource: BindingResource::TextureView(&shadow_view) },
                BindGroupEntry { binding: 5, resource: BindingResource::Sampler(&shadow_sampler) },
            ],
        });
        let shadow_bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("tr909-shadow-bind-group"),
            layout: &shadow_layout,
            entries: &[BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() }],
        });

        let vertex_capacity = 4 * 1024 * 1024;
        let index_capacity = 1 * 1024 * 1024;
        let vertex_buffer = device.create_buffer(&BufferDescriptor { label: Some("tr909-vertices"), size: vertex_capacity, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        let index_buffer = device.create_buffer(&BufferDescriptor { label: Some("tr909-indices"), size: index_capacity, usage: BufferUsages::INDEX | BufferUsages::COPY_DST, mapped_at_creation: false });

        let targets = Targets::new(&device, format);
        let mut renderer = Self {
            device,
            queue,
            pipeline,
            glow_pipeline,
            shadow_pipeline,
            bind_group,
            shadow_bind_group,
            panel_texture,
            display_texture,
            shadow_view,
            targets,
            vertex_buffer,
            vertex_capacity,
            index_buffer,
            index_capacity,
            panel_group: usize::MAX,
            display_text: String::new(),
        };
        renderer.upload_panel(0);
        renderer.upload_display("");
        renderer
    }

    fn upload_panel(&mut self, group: usize) {
        let bytes = decal::panel_ink(group);
        self.queue.write_texture(
            TexelCopyTextureInfo { texture: &self.panel_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(decal::TEX_WIDTH * 4), rows_per_image: Some(decal::TEX_HEIGHT) },
            Extent3d { width: decal::TEX_WIDTH, height: decal::TEX_HEIGHT, depth_or_array_layers: 1 },
        );
        self.panel_group = group;
    }

    fn upload_display(&mut self, text: &str) {
        let bytes = decal::display_glass(text);
        self.queue.write_texture(
            TexelCopyTextureInfo { texture: &self.display_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(decal::DISPLAY_WIDTH * 4), rows_per_image: Some(decal::DISPLAY_HEIGHT) },
            Extent3d { width: decal::DISPLAY_WIDTH, height: decal::DISPLAY_HEIGHT, depth_or_array_layers: 1 },
        );
        self.display_text = text.to_string();
    }

    pub fn render(&mut self, state: &ViewState) -> Vec<u8> {
        if state.instrument_group != self.panel_group {
            self.upload_panel(state.instrument_group);
        }
        if state.display != self.display_text {
            self.upload_display(&state.display);
        }

        let mesh = mesh::build(state);
        let vertex_bytes: &[u8] = bytemuck::cast_slice(&mesh.vertices);
        let index_bytes: &[u8] = bytemuck::cast_slice(&mesh.indices);
        if vertex_bytes.len() as u64 > self.vertex_capacity {
            self.vertex_capacity = (vertex_bytes.len() as u64 * 3 / 2).next_power_of_two();
            self.vertex_buffer = self.device.create_buffer(&BufferDescriptor { label: Some("tr909-vertices"), size: self.vertex_capacity, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        }
        if index_bytes.len() as u64 > self.index_capacity {
            self.index_capacity = (index_bytes.len() as u64 * 3 / 2).next_power_of_two();
            self.index_buffer = self.device.create_buffer(&BufferDescriptor { label: Some("tr909-indices"), size: self.index_capacity, usage: BufferUsages::INDEX | BufferUsages::COPY_DST, mapped_at_creation: false });
        }
        self.queue.write_buffer(&self.vertex_buffer, 0, vertex_bytes);
        self.queue.write_buffer(&self.index_buffer, 0, index_bytes);
        // Globals are static for the fixed camera, uploaded once at creation.

        let mut encoder = self.device.create_command_encoder(&CommandEncoderDescriptor { label: Some("tr909-frame") });

        // 1. The key light's depth map.
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("tr909-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.shadow_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.opaque_indices, 0, 0..1);
        }

        // 2. The opaque machine and additive LED/display halos, resolved from 4× MSAA.
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("tr909-color-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &self.targets.msaa_color,
                    depth_slice: None,
                    resolve_target: Some(&self.targets.resolved),
                    ops: Operations { load: LoadOp::Clear(Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }), store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), IndexFormat::Uint32);
            pass.set_pipeline(&self.pipeline);
            pass.draw_indexed(0..mesh.opaque_indices, 0, 0..1);
            if (mesh.indices.len() as u32) > mesh.opaque_indices {
                pass.set_pipeline(&self.glow_pipeline);
                pass.draw_indexed(mesh.opaque_indices..mesh.indices.len() as u32, 0, 0..1);
            }
        }

        let bytes_per_row = RENDER_WIDTH * 4;
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo { texture: &self.targets.resolved_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            TexelCopyBufferInfo { buffer: &self.targets.readback, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(RENDER_HEIGHT) } },
            Extent3d { width: RENDER_WIDTH, height: RENDER_HEIGHT, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = self.targets.readback.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(PollType::wait_indefinitely()).expect("wait for the 3D readback");
        receiver.recv().expect("readback callback").expect("map the 3D frame");
        let mapped = slice.get_mapped_range().expect("mapped frame");
        let pixels = mapped.to_vec();
        drop(mapped);
        self.targets.readback.unmap();
        pixels
    }
}
