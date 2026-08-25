use crate::params::{Params, ResPreset};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Uniforms {
    pub res: [u32; 2],
    pub ss: u32,
    pub flags: u32,
    pub cam_pos: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    pub fov_tan: f32,
    pub aspect: f32,
    pub r_in: f32,
    pub r_out: f32,
    pub glow: f32,
    pub noise_amp: f32,
    pub time: f32,
    pub seed: f32,
    pub esc_r: f32,
    pub max_steps: f32,
    pub star_dens: f32,
    pub _pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct DsUniforms {
    pub src: [u32; 2],
    pub dst: [u32; 2],
    pub _p: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ProbeUniforms {
    pub n: u32,
    pub mode: u32,
    pub max_steps: u32,
    pub _p: u32,
    pub b_lo: f32,
    pub b_hi: f32,
    pub r_start: f32,
    pub _p2: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HamUniforms {
    pub n: u32,
    pub steps: u32,
    pub _p0: u32,
    pub _p1: u32,
    pub lam: f32,
    pub h: f32,
    pub _p2: [f32; 2],
}

#[derive(Clone)]
pub struct GpuInfo {
    pub adapter_name: String,
    pub backend: String,
    pub device_type: String,
    pub preset: ResPreset,
    pub uma: bool,
    pub max_storage_mb: f32,
}

fn sabotage() -> (f32, f32, f32, f32, f32) {
    match std::env::var("BH_SABOTAGE").as_deref() {
        Ok("1") => (2.0, 0.35, 0.25, 200.0, 0.05),
        Ok("3") => (3.0, 0.90, 0.90, 0.0, 0.80),
        _ => (3.0, 0.35, 0.25, 200.0, 0.05),
    }
}

const TRACE_WGSL: &str = include_str!("wgsl/trace.wgsl");
const DS_WGSL: &str = include_str!("wgsl/downsample.wgsl");
const PROBE_WGSL: &str = include_str!("wgsl/probe.wgsl");
const HAM_WGSL: &str = include_str!("wgsl/hamilton.wgsl");

struct Pipelines {
    trace: wgpu::ComputePipeline,
    downsample: wgpu::ComputePipeline,
    probe: wgpu::ComputePipeline,
    hamilton: wgpu::ComputePipeline,
}

pub struct Readback {
    stage: Option<wgpu::Buffer>,
    buffer: wgpu::Buffer,
    size: u64,
}

impl Readback {
    fn label(&self) -> &'static str {
        if self.stage.is_none() {
            "uma-direct-map"
        } else {
            "staging-copy"
        }
    }

    fn enqueue_copy(&self, enc: &mut wgpu::CommandEncoder) {
        if let Some(st) = &self.stage {
            enc.copy_buffer_to_buffer(&self.buffer, 0, st, 0, self.size);
        }
    }

    fn blocking_read(&self, device: &wgpu::Device) -> Vec<u8> {
        let buf = self.stage.as_ref().unwrap_or(&self.buffer);
        let slice = buf.slice(..self.size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        wait_device(device);
        rx.recv()
            .expect("map callback dropped")
            .expect("buffer map failed");
        let view = slice
            .get_mapped_range()
            .unwrap_or_else(|e| panic!("get_mapped_range failed: {e:?}"));
        let bytes = view.to_vec();
        drop(view);
        buf.unmap();
        bytes
    }

    fn try_map_read(&self, device: &wgpu::Device) -> Option<Vec<u8>> {
        let buf = self.stage.as_ref().unwrap_or(&self.buffer);
        let slice = buf.slice(..self.size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r.is_ok());
        });
        wait_device(device);
        if !rx.recv().unwrap_or(false) {
            return None;
        }
        let view = slice.get_mapped_range().ok()?;
        let bytes = view.to_vec();
        drop(view);
        buf.unmap();
        Some(bytes)
    }
}

fn wait_device(device: &wgpu::Device) {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("GPU poll failed");
}

fn make_readback(
    device: &wgpu::Device,
    src: &wgpu::Buffer,
    size: u64,
    uma: bool,
    label: &str,
) -> Readback {
    if uma {
        Readback {
            stage: None,
            buffer: src.clone(),
            size,
        }
    } else {
        let stage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Readback {
            stage: Some(stage),
            buffer: src.clone(),
            size,
        }
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn make_module(device: &wgpu::Device, label: &str, src: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(src)),
    })
}

fn uniforms_from(params: &Params, time: f32, w: u32, h: u32) -> Uniforms {
    let (pos, right, up, fwd) = params.camera();
    let mut flags = 0u32;
    if params.disk_active() {
        flags |= 1;
    }
    if params.lensing_on {
        flags |= 2;
    }
    if params.beaming_on {
        flags |= 4;
    }
    if params.stars_on {
        flags |= 8;
    }
    let esc_r = (60.0_f32)
        .max(params.cam_dist * 1.6)
        .max(params.r_out * 1.5);
    Uniforms {
        res: [w, h],
        ss: params.supersample.max(1),
        flags,
        cam_pos: [pos[0], pos[1], pos[2], 0.0],
        right: [right[0], right[1], right[2], 0.0],
        up: [up[0], up[1], up[2], 0.0],
        fwd: [fwd[0], fwd[1], fwd[2], 0.0],
        fov_tan: (params.fov_deg * 0.5).to_radians().tan(),
        aspect: w as f32 / h as f32,
        r_in: params.r_in,
        r_out: params.r_out,
        glow: params.glow,
        noise_amp: params.noise_amp,
        time,
        seed: params.seed as f32,
        esc_r,
        max_steps: 600.0,
        star_dens: params.star_dens,
        _pad: 0.0,
    }
}

pub struct Engine {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: GpuInfo,

    pipelines: Pipelines,
    trace_bgl: wgpu::BindGroupLayout,
    ds_bgl: wgpu::BindGroupLayout,

    field_w: u32,
    field_h: u32,
    sub_w: u32,
    sub_h: u32,

    field_buf: wgpu::Buffer,
    field_read: Readback,
    sub_buf: wgpu::Buffer,
    sub_read: Readback,
    trace_uni: wgpu::Buffer,
    ds_uni: wgpu::Buffer,
    trace_bg: wgpu::BindGroup,
    ds_bg: wgpu::BindGroup,

    probe_uni: wgpu::Buffer,
    ham_uni: wgpu::Buffer,
    probe_lanes: wgpu::Buffer,
    ham_lanes: wgpu::Buffer,
    probe_out: wgpu::Buffer,
    ham_out: wgpu::Buffer,
    probe_bg: wgpu::BindGroup,
    ham_bg: wgpu::BindGroup,

    timestamps_enabled: bool,
    ts_query: Option<wgpu::QuerySet>,
    ts_resolved: Option<wgpu::Buffer>,
    ts_read: Option<Readback>,
    last_gpu_ms: Option<f32>,
    gpu_pending: bool,
}

impl Engine {
    pub fn new(field_w: u32, field_h: u32, sub_w: u32, sub_h: u32) -> Result<Self, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapters =
            pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let mut chosen: Option<wgpu::Adapter> = None;
        let mut seen: Vec<String> = Vec::new();
        for pass in 0..2 {
            for ad in &adapters {
                let info = ad.get_info();
                let compute = ad
                    .get_downlevel_capabilities()
                    .flags
                    .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
                seen.push(format!(
                    "\"{}\" type={:?} backend={:?} compute={compute}",
                    info.name, info.device_type, info.backend
                ));
                let prefer = pass == 0 && info.backend == wgpu::Backend::Vulkan;
                let any = pass == 1;
                if compute && (prefer || any) && chosen.is_none() {
                    chosen = Some(ad.clone());
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        let adapter = chosen.ok_or_else(|| {
            format!(
                "no COMPUTE-capable adapter found (need DownlevelFlags::COMPUTE_SHADERS); adapters seen: {}",
                seen.join("; ")
            )
        })?;

        let ainfo = adapter.get_info();
        let uma = ainfo.device_type == wgpu::DeviceType::IntegratedGpu
            && adapter
                .features()
                .contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);
        let timestamp_ok = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);

        let mut features = wgpu::Features::default();
        if uma {
            features |= wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;
        }
        if timestamp_ok {
            features |= wgpu::Features::TIMESTAMP_QUERY;
        }

        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("blackhole-device"),
                required_features: features,
                required_limits: limits.clone(),
                ..Default::default()
            },
        ))
        .map_err(|e| format!("request_device failed on \"{}\": {e}", ainfo.name))?;

        let preset = match ainfo.device_type {
            wgpu::DeviceType::Cpu => ResPreset::Fast,
            _ => ResPreset::Default,
        };
        let max_storage_mb = limits.max_storage_buffer_binding_size as f32 / (1024.0 * 1024.0);

        let (curve, step_h, step_max, step_c, _ham_h) = sabotage();
        let curve_s = format!("{curve}");
        let trace_src = TRACE_WGSL
            .replace("{CURVE}", &curve_s)
            .replace("{STEP_H}", &format!("{step_h}"))
            .replace("{STEP_C}", &format!("{step_c}"))
            .replace("{STEP_MAX}", &format!("{step_max}"))
            .replace("{MAXCAP}", "8192");
        let probe_src = PROBE_WGSL
            .replace("{CURVE}", &curve_s)
            .replace("{STEP_H}", &format!("{step_h}"))
            .replace("{STEP_C}", &format!("{step_c}"))
            .replace("{STEP_MAX}", &format!("{step_max}"));
        let ham_src = HAM_WGSL.replace("{CURVE}", &curve_s);

        let mod_trace = make_module(&device, "trace", &trace_src);
        let mod_ds = make_module(&device, "downsample", DS_WGSL);
        let mod_probe = make_module(&device, "probe", &probe_src);
        let mod_ham = make_module(&device, "hamilton", &ham_src);

        let trace_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("trace-bgl"),
            entries: &[uniform_entry(0), storage_entry(1, false)],
        });
        let ds_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ds-bgl"),
            entries: &[uniform_entry(0), storage_entry(1, true), storage_entry(2, false)],
        });
        let probe_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("probe-bgl"),
            entries: &[uniform_entry(0), storage_entry(1, false)],
        });
        let pl_trace = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            immediate_size: 0,
            label: Some("trace-pl"),
            bind_group_layouts: &[Some(&trace_bgl)],
                    });
        let pl_ds = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            immediate_size: 0,
            label: Some("ds-pl"),
            bind_group_layouts: &[Some(&ds_bgl)],
                    });
        let pl_probe = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            immediate_size: 0,
            label: Some("probe-pl"),
            bind_group_layouts: &[Some(&probe_bgl)],
                    });
        let mk_pipe = |label: &'static str, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipelines = Pipelines {
            trace: mk_pipe("trace-pipe", &mod_trace, &pl_trace),
            downsample: mk_pipe("ds-pipe", &mod_ds, &pl_ds),
            probe: mk_pipe("probe-pipe", &mod_probe, &pl_probe),
            hamilton: mk_pipe("ham-pipe", &mod_ham, &pl_probe),
        };

        let field_usage = field_usage_flags(uma);
        let field_size = (field_w as u64) * (field_h as u64) * 16;
        if field_size > limits.max_buffer_size
                || field_size > limits.max_storage_buffer_binding_size
            {
            return Err(format!(
                "field buffer {field_size} B exceeds adapter limits (max_buffer={}, max_storage_binding={})",
                limits.max_buffer_size, limits.max_storage_buffer_binding_size
            ));
        }
        let field_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("field"),
            size: field_size,
            usage: field_usage,
            mapped_at_creation: false,
        });
        let field_read =
            make_readback(&device, &field_buf, field_size, uma, "field-stage");

        let sub_w = sub_w.max(1);
        let sub_h = sub_h.max(1);
        let sub_size = (sub_w as u64) * (sub_h as u64) * 16;
        let sub_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("subpixels"),
            size: sub_size,
            usage: field_usage,
            mapped_at_creation: false,
        });
        let sub_read = make_readback(&device, &sub_buf, sub_size, uma, "sub-stage");

        let trace_uni = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trace-uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ds_uni = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ds-uniforms"),
            size: std::mem::size_of::<DsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let trace_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trace-bg"),
            layout: &trace_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: trace_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: field_buf.as_entire_binding(),
                },
            ],
        });
        let ds_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds-bg"),
            layout: &ds_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ds_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: field_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sub_buf.as_entire_binding(),
                },
            ],
        });

        let lane_bytes: u64 = 256 * 16;
        let lane_usage = wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST;
        let probe_uni = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe-uni"),
            size: std::mem::size_of::<ProbeUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ham_uni = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ham-uni"),
            size: std::mem::size_of::<HamUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let probe_lanes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe-lanes"),
            size: lane_bytes,
            usage: lane_usage,
            mapped_at_creation: false,
        });
        let ham_lanes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ham-lanes"),
            size: lane_bytes,
            usage: lane_usage,
            mapped_at_creation: false,
        });
        let out_usage = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
        let probe_out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe-out"),
            size: lane_bytes,
            usage: out_usage,
            mapped_at_creation: false,
        });
        let ham_out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ham-out"),
            size: lane_bytes,
            usage: out_usage,
            mapped_at_creation: false,
        });
        let probe_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe-bg"),
            layout: &probe_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: probe_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: probe_lanes.as_entire_binding(),
                },
            ],
        });
        let ham_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ham-bg"),
            layout: &probe_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ham_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: ham_lanes.as_entire_binding(),
                },
            ],
        });

        let (ts_query, ts_resolved, ts_read) = if timestamp_ok {
            let q = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("pass-timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            });
            let rb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ts-resolve"),
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let ts_stage = make_readback(&device, &rb, 16, uma, "ts-stage");
            (Some(q), Some(rb), Some(ts_stage))
        } else {
            (None, None, None)
        };

        let info = GpuInfo {
            adapter_name: ainfo.name.clone(),
            backend: format!("{:?}", ainfo.backend),
            device_type: format!("{:?}", ainfo.device_type),
            preset,
            uma,
            max_storage_mb,
        };

        Ok(Self {
            device,
            queue,
            info,
            pipelines,
            trace_bgl,
            ds_bgl,
            field_w,
            field_h,
            sub_w,
            sub_h,
            field_buf,
            field_read,
            sub_buf,
            sub_read,
            trace_uni,
            ds_uni,
            trace_bg,
            ds_bg,
            probe_uni,
            ham_uni,
            probe_lanes,
            ham_lanes,
            probe_out,
            ham_out,
            probe_bg,
            ham_bg,
            timestamps_enabled: timestamp_ok,
            ts_query,
            ts_resolved,
            ts_read,
            last_gpu_ms: None,
            gpu_pending: false,
        })
    }

    pub fn dims(&self) -> (u32, u32, u32, u32) {
        (self.field_w, self.field_h, self.sub_w, self.sub_h)
    }

    pub fn readback_path(&self) -> &'static str {
        self.sub_read.label()
    }

    pub fn has_timestamps(&self) -> bool {
        self.timestamps_enabled
    }

    pub fn last_gpu_ms(&self) -> Option<f32> {
        self.last_gpu_ms
    }

    pub fn resize_sub(&mut self, sw: u32, sh: u32) {
        let sw = sw.max(1);
        let sh = sh.max(1);
        if sw == self.sub_w && sh == self.sub_h {
            return;
        }
        let size = (sw as u64) * (sh as u64) * 16;
        self.sub_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("subpixels"),
            size,
            usage: Self::field_usage_static(self.info.uma),
            mapped_at_creation: false,
        });
        self.sub_read = make_readback(&self.device, &self.sub_buf, size, self.info.uma, "sub-stage");
        self.ds_bg = self.make_ds_bind_group();
        self.sub_w = sw;
        self.sub_h = sh;
    }

    pub fn resize_field(&mut self, w: u32, h: u32) {
        if w == self.field_w && h == self.field_h {
            return;
        }
        let size = (w as u64) * (h as u64) * 16;
        self.field_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("field"),
            size,
            usage: Self::field_usage_static(self.info.uma),
            mapped_at_creation: false,
        });
        self.field_read =
            make_readback(&self.device, &self.field_buf, size, self.info.uma, "field-stage");
        self.trace_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trace-bg"),
            layout: &self.trace_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.trace_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.field_buf.as_entire_binding(),
                },
            ],
        });
        self.ds_bg = self.make_ds_bind_group();
        self.field_w = w;
        self.field_h = h;
    }

    fn field_usage_static(uma: bool) -> wgpu::BufferUsages {
        let base = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        if uma {
            base | wgpu::BufferUsages::MAP_READ
        } else {
            base
        }
    }

    fn make_ds_bind_group(&self) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds-bg"),
            layout: &self.ds_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.ds_uni.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.field_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.sub_buf.as_entire_binding(),
                },
            ],
        })
    }

    pub fn render_frame(&mut self, params: &Params, time: f32) {
        let u = uniforms_from(params, time, self.field_w, self.field_h);
        self.queue.write_buffer(&self.trace_uni, 0, bytemuck::bytes_of(&u));
        self.queue.write_buffer(
            &self.ds_uni,
            0,
            bytemuck::bytes_of(&DsUniforms {
                src: [self.field_w, self.field_h],
                dst: [self.sub_w, self.sub_h],
                _p: [0; 2],
            }),
        );
        let mut enc =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        let tw = self.ts_query.as_ref().map(|q| wgpu::ComputePassTimestampWrites {
            query_set: q,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("trace+downsample"),
                timestamp_writes: tw,
            });
            pass.set_pipeline(&self.pipelines.trace);
            pass.set_bind_group(0, &self.trace_bg, &[]);
            pass.dispatch_workgroups(self.field_w.div_ceil(8), self.field_h.div_ceil(8), 1);
            pass.set_pipeline(&self.pipelines.downsample);
            pass.set_bind_group(0, &self.ds_bg, &[]);
            pass.dispatch_workgroups(self.sub_w.div_ceil(8), self.sub_h.div_ceil(8), 1);
        }
        self.sub_read.enqueue_copy(&mut enc);
        if self.gpu_pending && self.timestamps_enabled {
            if let (Some(q), Some(res)) = (&self.ts_query, &self.ts_resolved) {
                enc.resolve_query_set(q, 0..2, res, 0);
                if let Some(rb) = &self.ts_read {
                    rb.enqueue_copy(&mut enc);
                }
            }
        }
        let idx = self.queue.submit([enc.finish()]);
        let _ = idx;
        wait_device(&self.device);
        if self.timestamps_enabled {
            self.gpu_pending = true;
            if let Some(ts) = &self.ts_read {
                if let Some(bytes) = ts.try_map_read(&self.device) {
                    if bytes.len() >= 16 {
                        let ns: [u64; 2] = bytemuck::cast_slice(&bytes).try_into().unwrap_or([0; 2]);
                        if ns[1] > ns[0] {
                            self.last_gpu_ms = Some(((ns[1] - ns[0]) as f32) / 1e6);
                        }
                    }
                }
            }
        }
    }

    pub fn read_sub(&mut self) -> Vec<f32> {
        let bytes = self.sub_read.blocking_read(&self.device);
        bytemuck::cast_slice(&bytes).to_vec()
    }

    pub fn render_still(&mut self, params: &Params, time: f32) -> Vec<f32> {
        let u = uniforms_from(params, time, self.field_w, self.field_h);
        self.queue.write_buffer(&self.trace_uni, 0, bytemuck::bytes_of(&u));
        let mut enc =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("still") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("trace-still"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.trace);
            pass.set_bind_group(0, &self.trace_bg, &[]);
            pass.dispatch_workgroups(self.field_w.div_ceil(8), self.field_h.div_ceil(8), 1);
        }
        self.field_read.enqueue_copy(&mut enc);
        let _ = self.queue.submit([enc.finish()]);
        wait_device(&self.device);
        let bytes = self.field_read.blocking_read(&self.device);
        bytemuck::cast_slice(&bytes).to_vec()
    }

    pub fn run_probe(&mut self, uni: ProbeUniforms, lanes_in: &[[f32; 4]]) -> Vec<[f32; 4]> {
        self.queue.write_buffer(&self.probe_uni, 0, bytemuck::bytes_of(&uni));
        self.queue.write_buffer(
            &self.probe_lanes,
            0,
            bytemuck::cast_slice(lanes_in),
        );
        let mut enc =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("probe") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("probe-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.probe);
            pass.set_bind_group(0, &self.probe_bg, &[]);
            pass.dispatch_workgroups(uni.n.div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(
            &self.probe_lanes,
            0,
            &self.probe_out,
            0,
            (lanes_in.len() as u64) * 16,
        );
        let _ = self.queue.submit([enc.finish()]);
        wait_device(&self.device);
        self.map_out(&self.probe_out, lanes_in.len())
    }

    pub fn run_hamilton(&mut self, uni: HamUniforms, lanes_in: &[[f32; 4]]) -> Vec<[f32; 4]> {
        self.queue.write_buffer(&self.ham_uni, 0, bytemuck::bytes_of(&uni));
        self.queue.write_buffer(&self.ham_lanes, 0, bytemuck::cast_slice(lanes_in));
        let mut enc =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ham") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ham-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.hamilton);
            pass.set_bind_group(0, &self.ham_bg, &[]);
            pass.dispatch_workgroups(uni.n.div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&self.ham_lanes, 0, &self.ham_out, 0, (lanes_in.len() as u64) * 16);
        let _ = self.queue.submit([enc.finish()]);
        wait_device(&self.device);
        self.map_out(&self.ham_out, lanes_in.len())
    }

    fn map_out(&self, buf: &wgpu::Buffer, lanes: usize) -> Vec<[f32; 4]> {
        let slice = buf.slice(..(lanes as u64) * 16);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        wait_device(&self.device);
        rx.recv().expect("map dropped").expect("map failed");
        let view = slice
            .get_mapped_range()
            .unwrap_or_else(|e| panic!("get_mapped_range failed: {e:?}"));
        let mut out: Vec<[f32; 4]> = bytemuck::cast_slice(&view).to_vec();
        drop(view);
        buf.unmap();
        out.truncate(lanes);
        out
    }
}

fn field_usage_flags(uma: bool) -> wgpu::BufferUsages {
    let base = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
    if uma {
        base | wgpu::BufferUsages::MAP_READ
    } else {
        base
    }
}
