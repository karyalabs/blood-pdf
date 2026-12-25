//! The graphics card's side: buffers, the one shader, and reading the pixels back.

use std::{
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

use blood_pdf::{Bitmap, Document, Error, Tile};
use wgpu::{util::DeviceExt, BufferUsages};

use crate::{
    recording::Recording,
    tiles::{Band, View},
};

/// A page on the graphics card.
pub struct Page {
    recording: Recording,
    layers: wgpu::Buffer,
    pixels: wgpu::Buffer,
}

impl Page {
    pub fn recording(&self) -> &Recording { &self.recording }
}

/// Where the time of a frame went.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spent {
    /// Sorting shapes into tiles, on the processor.
    pub sort: Duration,
    /// Handing the result to the graphics card.
    pub send: Duration,
    /// Until the graphics card was done.
    pub draw: Duration,
    /// Copying the pixels out.
    pub fetch: Duration,
}

/// The pixels of a frame, still on the graphics card: rows of `stride` pixels, premultiplied RGBA8.
pub struct Frame<'a> {
    pub buffer: &'a wgpu::Buffer,
    pub stride: u32,
}

/// A connection to the graphics card. It draws one frame at a time; calls from other threads wait.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    name: String,
    threads: usize,
    /// The most bytes a buffer may have here.
    most: u64,
    work: Mutex<Work>,
}

/// Buffers that go from frame to frame, and grow as needed.
#[derive(Default)]
struct Work {
    slices: Vec<Slice>,
    view: Option<wgpu::Buffer>,
    tiles: Option<wgpu::Buffer>,
    commands: Option<wgpu::Buffer>,
    lines: Option<wgpu::Buffer>,
    out: Option<wgpu::Buffer>,
    back: Option<wgpu::Buffer>,
}

#[derive(Default)]
struct Slice {
    band: Band,
    /// The commands of its tiles one after the other, and where each tile's start.
    commands: Vec<u32>,
    starts: Vec<[u32; 2]>,
}

impl Slice {
    fn fill(&mut self, page: &Recording, view: View, rows: (usize, usize)) {
        self.band.fill(page, view, rows);
        self.commands.clear();
        self.starts.clear();
        for list in &self.band.commands {
            self.starts.push([self.commands.len() as u32, 0]);
            self.commands.extend_from_slice(list);
            self.commands.push(0);
        }
    }
}

/// `held`, or a new buffer in its place if it is too small.
fn room<'a>(device: &wgpu::Device, held: &'a mut Option<wgpu::Buffer>, bytes: u64, usage: BufferUsages) -> &'a wgpu::Buffer {
    let bytes = bytes.max(64).next_multiple_of(16);
    if held.as_ref().is_some_and(|b| b.size() < bytes) { *held = None; }
    held.get_or_insert_with(|| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.max(bytes / 4 * 5).next_multiple_of(16), usage, mapped_at_creation: false }))
}

impl Gpu {
    /// Finds a graphics card. `None` when there is none, or only one that is imitated by the processor; `BLOOD_PDF_SOFTWARE_GPU` lets those
    /// count too, for tests.
    pub fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() };
        let adapter = pollster::block_on(instance.request_adapter(&options)).ok()?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu && std::env::var_os("BLOOD_PDF_SOFTWARE_GPU").is_none() { return None; }
        if !adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) { return None; }
        let limits = adapter.limits();
        let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
        let module = device.create_shader_module(wgpu::include_wgsl!("fine.wgsl"));
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("pdf tiles"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        Some(Self { device, queue, pipeline, name: format!("{} ({:?})", info.name, info.backend), threads, most, work: Mutex::default() })
    }

    /// The graphics card's name.
    pub fn name(&self) -> &str { &self.name }

    /// How many threads sort shapes into tiles; up to 8 if not set.
    pub fn set_threads(&mut self, threads: usize) { self.threads = threads.max(1); }

    /// Notes page `page` of `doc` for drawing at about `scale` pixels per point. `None` when only the processor can draw it. Curves are
    /// cut into lines finely enough for that size, and pictures have as many pixels as it needs; much larger, note it again.
    pub fn page(&self, doc: &Document, page: usize, scale: f64) -> Result<Option<Page>, Error> {
        let (width, height) = doc.page_pixels(page, scale)?;
        let words = doc.record_tile(page, scale, Tile { x: 0, y: 0, width, height })?;
        Ok(words.and_then(|words| self.upload(Recording::new(&words)?)))
    }

    fn upload(&self, recording: Recording) -> Option<Page> {
        if recording.pixels.len() as u64 * 4 > self.most { return None; }
        // A buffer has to have something in it.
        let store = |words: &[u32]| {
            let contents = if words.is_empty() { bytemuck::cast_slice(&[0u32; 8]) } else { bytemuck::cast_slice(words) };
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage: BufferUsages::STORAGE })
        };
        Some(Page { layers: store(&recording.layers), pixels: store(&recording.pixels), recording })
    }

    /// Draws `tile` of page `page` like [`Document::render_tile`], on the graphics card if it takes the page and else on the processor.
    pub fn draw(&self, doc: &Document, page: usize, scale: f64, tile: Tile) -> Result<Bitmap, Error> {
        let view = View { scale: 1.0, x: 0.0, y: 0.0, width: tile.width, height: tile.height };
        if let Some(noted) = doc.record_tile(page, scale, tile)?.and_then(|words| self.upload(Recording::new(&words)?)) {
            let mut rgba = Vec::new();
            if self.read(&noted, view, &mut rgba).is_some() { return Ok(Bitmap { width: tile.width, height: tile.height, rgba }); }
        }
        doc.render_tile(page, scale, tile)
    }

    /// Draws `view` of `page` and copies its pixels into `out`. `None` when it does not fit on the graphics card, or that fails.
    pub fn read(&self, page: &Page, view: View, out: &mut Vec<u8>) -> Option<Spent> {
        let bytes = view.width as usize * view.height as usize * 4;
        self.run(page, view, true, |back| {
            let (send, receive) = mpsc::channel();
            back.map_async(wgpu::MapMode::Read, .., move |r| { let _ = send.send(r); });
            self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
            receive.recv().ok()?.ok()?;
            let drawn = Instant::now();
            let mapped = back.get_mapped_range(..).ok()?;
            let (row, stride) = (view.width as usize * 4, stride_of(view) as usize * 4);
            out.clear();
            out.reserve(bytes);
            for line in mapped.chunks(stride).take(view.height as usize) { out.extend_from_slice(&line[..row]); }
            drop(mapped);
            back.unmap();
            Some(drawn)
        })
    }

    /// Draws `view` of `page` and hands `show` the pixels where they are, for a host that puts them on the screen with this card.
    /// The graphics card may still be at work on them.
    pub fn show(&self, page: &Page, view: View, show: impl FnOnce(Frame<'_>)) -> Option<Spent> {
        self.run(page, view, false, |buffer| {
            show(Frame { buffer, stride: stride_of(view) });
            Some(Instant::now())
        })
    }

    /// The device and queue frames are drawn with.
    pub fn device(&self) -> (&wgpu::Device, &wgpu::Queue) { (&self.device, &self.queue) }

    /// Draws a frame and lets `finish` have the buffer it is in, one that can be read back if `back` is set. `finish` answers when the graphics card was done.
    fn run(&self, page: &Page, view: View, back: bool, finish: impl FnOnce(&wgpu::Buffer) -> Option<Instant>) -> Option<Spent> {
        let start = Instant::now();
        let size = u64::from(stride_of(view)) * u64::from(view.height) * 4;
        if size == 0 || size > self.most || !view.scale.is_finite() || view.scale <= 0.0 || !view.x.is_finite() || !view.y.is_finite() { return None; }
        let (across, down) = (view.width.div_ceil(16), view.height.div_ceil(16));
        if across.max(down) > self.device.limits().max_compute_workgroups_per_dimension { return None; }
        let work = &mut *self.work.lock().unwrap_or_else(|e| e.into_inner());

        // Slices of the same height; a few more than threads, since some have more in them.
        let threads = self.threads.min(down as usize);
        let count = if threads < 2 { 1 } else { (threads * 3).min(down as usize) };
        work.slices.resize_with(count, Slice::default);
        let rows = |i: usize| (i * down as usize / count, (i + 1) * down as usize / count);
        if threads < 2 { work.slices[0].fill(&page.recording, view, rows(0)); } else {
            let next = Mutex::new(work.slices.iter_mut().enumerate());
            let fill = || loop {
                let one = next.lock().unwrap_or_else(|e| e.into_inner()).next();
                let Some((i, slice)) = one else { return };
                slice.fill(&page.recording, view, rows(i));
            };
            std::thread::scope(|s| {
                for _ in 1..threads { s.spawn(fill); }
                fill();
            });
        }
        let sorted = Instant::now();

        let (mut commands, mut lines) = (0u32, 0u32);
        for s in &mut work.slices {
            for start in &mut s.starts { *start = [start[0] + commands, lines]; }
            commands = commands.checked_add(s.commands.len() as u32)?;
            lines = lines.checked_add(s.band.lines.len() as u32)?;
        }
        if u64::from(commands) * 4 > self.most || u64::from(lines) * 8 > self.most { return None; }
        let input = BufferUsages::STORAGE | BufferUsages::COPY_DST;
        let d = &self.device;
        let tiles_to = room(d, &mut work.tiles, u64::from(across * down) * 8, input);
        let commands_to = room(d, &mut work.commands, u64::from(commands) * 4, input);
        let lines_to = room(d, &mut work.lines, u64::from(lines) * 8, input);
        let out = room(d, &mut work.out, size, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let view_to = room(d, &mut work.view, 32, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
        let (mut a, mut b, mut c) = (0, 0, 0);
        for s in &work.slices {
            let (starts, commands, lines): (&[u8], &[u8], &[u8]) = (bytemuck::cast_slice(&s.starts), bytemuck::cast_slice(&s.commands), bytemuck::cast_slice(&s.band.lines));
            self.queue.write_buffer(tiles_to, a, starts);
            self.queue.write_buffer(commands_to, b, commands);
            if !lines.is_empty() { self.queue.write_buffer(lines_to, c, lines); }
            (a, b, c) = (a + starts.len() as u64, b + commands.len() as u64, c + lines.len() as u64);
        }
        let about = [view.width, view.height, stride_of(view), across, view.scale.to_bits(), view.x.to_bits(), view.y.to_bits(), u32::from(page.recording.blank)];
        self.queue.write_buffer(view_to, 0, bytemuck::cast_slice(&about));

        let all = [view_to, tiles_to, commands_to, lines_to, &page.layers, &page.pixels, out];
        let entries: Vec<_> = all.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = d.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(across, down, 1);
        }
        let result = if back {
            let to = room(d, &mut work.back, size, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
            encoder.copy_buffer_to_buffer(out, 0, to, 0, size);
            to
        } else { out };
        self.queue.submit([encoder.finish()]);
        let sent = Instant::now();
        let drawn = finish(result)?;
        Some(Spent { sort: sorted - start, send: sent - sorted, draw: drawn - sent, fetch: drawn.elapsed() })
    }
}

/// Pixels from one row to the next; textures take rows of whole 256 bytes.
fn stride_of(view: View) -> u32 { view.width.next_multiple_of(64) }
