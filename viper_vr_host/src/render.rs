//! Draws a copied game picture into an image of the headset's swapchain: one triangle over the
//! whole target, with the change of colour encoding the two formats need.
//!
//! Everything here runs on the headset thread, on a command queue of its own (the one the OpenXR
//! session was made with), never on the queue Darner presents with.

use std::ffi::c_void;
use std::mem::ManuallyDrop;

use windows::core::{s, w, Interface, HRESULT, PCSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use crate::capture::Frame;
use crate::log;

/// Command allocators (and descriptors) the draws rotate through.
const ALLOCATORS: usize = 4;

const SHADER: &str = r#"
Texture2D src : register(t0);
SamplerState smp : register(s0);
cbuffer C : register(b0) { uint src_linear; uint dst_srgb; };

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

V vs(uint id : SV_VertexID) {
    V o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

float3 to_linear(float3 c) {
    float3 lo = c / 12.92;
    float3 hi = pow(abs((c + 0.055) / 1.055), 2.4);
    return lerp(lo, hi, step(0.04045, c));
}

float3 to_srgb(float3 c) {
    float3 lo = c * 12.92;
    float3 hi = 1.055 * pow(abs(c), 1.0 / 2.4) - 0.055;
    return lerp(lo, hi, step(0.0031308, c));
}

float4 ps(V i) : SV_Target {
    float3 c = saturate(src.SampleLevel(smp, i.uv, 0).rgb);
    // The target stores what is written as it is (dst_srgb = 0) or encodes it itself (1); the
    // source holds encoded values (src_linear = 0) or linear ones (1).
    if (src_linear != 0 && dst_srgb == 0) c = to_srgb(c);
    if (src_linear == 0 && dst_srgb != 0) c = to_linear(c);
    return float4(c, 1.0);
}
"#;

/// The source holds linear values (the others the title presents with hold encoded ones).
pub(crate) fn is_linear_source(format: DXGI_FORMAT) -> bool {
    format == DXGI_FORMAT_R16G16B16A16_FLOAT
}

/// The target encodes what is written to it.
pub(crate) fn is_srgb_target(format: DXGI_FORMAT) -> bool {
    format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB || format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
}

struct Targets {
    /// The runtime's images (ours to draw into between acquire and release).
    images: Vec<ID3D12Resource>,
    heap: ID3D12DescriptorHeap,
    rtv_size: usize,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
    pso: ID3D12PipelineState,
}

pub(crate) struct Renderer {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    root: ID3D12RootSignature,
    vs: Vec<u8>,
    ps: Vec<u8>,
    srv_heap: ID3D12DescriptorHeap,
    srv_size: usize,
    allocators: Vec<ID3D12CommandAllocator>,
    /// Per allocator: the card is done with its last list once the read fence reaches this.
    allocator_busy: [u64; ALLOCATORS],
    next_allocator: usize,
    list: ID3D12GraphicsCommandList,
    /// Signalled on `queue` after every draw.
    read_fence: ID3D12Fence,
    last_signalled: u64,
    event: HANDLE,
    /// Source textures of draws the card may not have finished.
    keep: Vec<(u64, ID3D12Resource)>,
    targets: Option<Targets>,
}

type SerializeRootSignature = unsafe extern "system" fn(
    *const D3D12_ROOT_SIGNATURE_DESC,
    i32,
    *mut *mut c_void,
    *mut *mut c_void,
) -> HRESULT;

fn blob_bytes(blob: &ID3DBlob) -> Vec<u8> {
    // SAFETY: the blob owns `GetBufferSize` bytes at `GetBufferPointer`.
    unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
            .to_vec()
    }
}

unsafe fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let r = D3DCompile(
        SHADER.as_ptr().cast(),
        SHADER.len(),
        s!("viper_vr_host"),
        None,
        None,
        entry,
        target,
        0,
        0,
        &mut code,
        Some(&mut errors),
    );
    match (r, code) {
        (Ok(()), Some(code)) => Ok(blob_bytes(&code)),
        (r, _) => {
            let text = errors
                .map(|e| String::from_utf8_lossy(&blob_bytes(&e)).into_owned())
                .unwrap_or_default();
            Err(format!(
                "the shader did not compile ({:?}): {}",
                r.err(),
                text.trim()
            ))
        }
    }
}

unsafe fn root_signature(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
    // Resolved by hand: Darner loads d3d12.dll late and its own way, and this DLL must not pull
    // it in at load time through an import of its own.
    let module =
        GetModuleHandleW(w!("d3d12.dll")).map_err(|e| format!("d3d12.dll is not loaded: {e}"))?;
    let Some(f) = GetProcAddress(module, s!("D3D12SerializeRootSignature")) else {
        return Err("d3d12.dll has no D3D12SerializeRootSignature".into());
    };
    let serialize: SerializeRootSignature = std::mem::transmute(f);

    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: 2,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        BorderColor: D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK,
        MinLOD: 0.0,
        MaxLOD: 0.0,
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };
    let mut blob: *mut c_void = std::ptr::null_mut();
    let mut errors: *mut c_void = std::ptr::null_mut();
    let hr = serialize(
        &desc,
        D3D_ROOT_SIGNATURE_VERSION_1.0,
        &mut blob,
        &mut errors,
    );
    if !errors.is_null() {
        drop(ID3DBlob::from_raw(errors));
    }
    if hr.is_err() || blob.is_null() {
        return Err(format!("D3D12SerializeRootSignature: {hr:?}"));
    }
    let blob = ID3DBlob::from_raw(blob);
    device
        .CreateRootSignature(0, &blob_bytes(&blob))
        .map_err(|e| format!("CreateRootSignature: {e}"))
}

impl Renderer {
    /// A queue of its own on the game's device, and everything that does not depend on the
    /// headset's swapchain.
    pub(crate) unsafe fn new(device: &ID3D12Device) -> Result<Renderer, String> {
        let e = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                Priority: D3D12_COMMAND_QUEUE_PRIORITY_NORMAL.0,
                Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
                NodeMask: 0,
            })
            .map_err(e("CreateCommandQueue"))?;
        let root = root_signature(device)?;
        let vs = compile(s!("vs"), s!("vs_5_0"))?;
        let ps = compile(s!("ps"), s!("ps_5_0"))?;
        let srv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: ALLOCATORS as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .map_err(e("CreateDescriptorHeap"))?;
        let srv_size = device
            .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
            as usize;
        let mut allocators = Vec::new();
        for _ in 0..ALLOCATORS {
            allocators.push(
                device
                    .CreateCommandAllocator::<ID3D12CommandAllocator>(
                        D3D12_COMMAND_LIST_TYPE_DIRECT,
                    )
                    .map_err(e("CreateCommandAllocator"))?,
            );
        }
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocators[0], None)
            .map_err(e("CreateCommandList"))?;
        list.Close().map_err(e("Close"))?;
        let read_fence: ID3D12Fence = device
            .CreateFence(0, D3D12_FENCE_FLAG_NONE)
            .map_err(e("CreateFence"))?;
        let event = CreateEventW(None, false, false, None).map_err(e("CreateEventW"))?;
        Ok(Renderer {
            device: device.clone(),
            queue,
            root,
            vs,
            ps,
            srv_heap,
            srv_size,
            allocators,
            allocator_busy: [0; ALLOCATORS],
            next_allocator: 0,
            list,
            read_fence,
            last_signalled: 0,
            event,
            keep: Vec::new(),
            targets: None,
        })
    }

    pub(crate) fn queue(&self) -> &ID3D12CommandQueue {
        &self.queue
    }

    pub(crate) fn read_fence(&self) -> &ID3D12Fence {
        &self.read_fence
    }

    /// The headset swapchain's images (`raw`: `ID3D12Resource` pointers the runtime owns).
    pub(crate) unsafe fn set_targets(
        &mut self,
        raw: &[*mut c_void],
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        self.clear_targets();
        let e = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let mut images = Vec::new();
        for p in raw {
            let Some(res) = ID3D12Resource::from_raw_borrowed(p) else {
                return Err("the runtime gave a null swapchain image".into());
            };
            images.push(res.clone());
        }
        let heap: ID3D12DescriptorHeap = self
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: images.len().max(1) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                NodeMask: 0,
            })
            .map_err(e("CreateDescriptorHeap (targets)"))?;
        let rtv_size = self
            .device
            .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)
            as usize;
        let start = heap.GetCPUDescriptorHandleForHeapStart();
        for (i, image) in images.iter().enumerate() {
            // The format is given: runtimes make their images typeless.
            let desc = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_RTV {
                        MipSlice: 0,
                        PlaneSlice: 0,
                    },
                },
            };
            self.device.CreateRenderTargetView(
                image,
                Some(&desc),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: start.ptr + i * rtv_size,
                },
            );
        }

        let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: a copy of the pointer without a reference of its own, never dropped.
            pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(&self.root)),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: self.vs.as_ptr().cast(),
                BytecodeLength: self.vs.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: self.ps.as_ptr().cast(),
                BytecodeLength: self.ps.len(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        pso_desc.BlendState.RenderTarget[0].RenderTargetWriteMask =
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        pso_desc.RTVFormats[0] = format;
        let pso: ID3D12PipelineState = self
            .device
            .CreateGraphicsPipelineState(&pso_desc)
            .map_err(e("CreateGraphicsPipelineState"))?;

        self.targets = Some(Targets {
            images,
            heap,
            rtv_size,
            format,
            width,
            height,
            pso,
        });
        Ok(())
    }

    /// Lets go of the headset swapchain's images (before that swapchain is destroyed).
    pub(crate) fn clear_targets(&mut self) {
        if self.targets.is_some() {
            self.wait_idle(500);
            self.targets = None;
        }
    }

    fn completed(&self) -> u64 {
        // SAFETY: a plain call on a live fence.
        unsafe { self.read_fence.GetCompletedValue() }
    }

    /// A draw can be recorded now (an allocator the card has finished with is free).
    pub(crate) fn ready(&mut self) -> bool {
        let done = self.completed();
        self.keep.retain(|(value, _)| *value > done);
        self.targets.is_some() && self.allocator_busy[self.next_allocator] <= done
    }

    /// Draws `frame` into image `index` of the targets, after the present side's copy into it
    /// (`copy_fence` at the frame's value) is done on the card; `value`: what the read fence is
    /// signalled with afterwards, in every case (the present side waits for it before it writes
    /// that texture again).
    pub(crate) unsafe fn draw(
        &mut self,
        index: usize,
        frame: &Frame,
        copy_fence: &ID3D12Fence,
        value: u64,
    ) -> Result<(), String> {
        let recorded = self.record(index, frame);
        let mut result = recorded.map_err(|e| format!("recording the draw: {e}"));
        if result.is_ok() {
            match self.list.cast::<ID3D12CommandList>() {
                Ok(list) => {
                    if let Err(e) = self.queue.Wait(copy_fence, frame.fence_value) {
                        result = Err(format!("ID3D12CommandQueue::Wait: {e}"));
                    } else {
                        self.queue.ExecuteCommandLists(&[Some(list)]);
                        self.allocator_busy[self.next_allocator] = value;
                        self.next_allocator = (self.next_allocator + 1) % ALLOCATORS;
                        self.keep.push((value, frame.tex.clone()));
                    }
                }
                Err(e) => result = Err(format!("the command list: {e}")),
            }
        }
        match self.queue.Signal(&self.read_fence, value) {
            Ok(()) => self.last_signalled = value,
            Err(e) => result = result.and(Err(format!("ID3D12CommandQueue::Signal: {e}"))),
        }
        result
    }

    unsafe fn record(&mut self, index: usize, frame: &Frame) -> windows::core::Result<()> {
        let Some(t) = self.targets.as_ref() else {
            return Err(windows::core::Error::empty());
        };
        if index >= t.images.len() {
            return Err(windows::core::Error::empty());
        }
        let a = self.next_allocator;
        let allocator = &self.allocators[a];
        allocator.Reset()?;
        self.list.Reset(allocator, &t.pso)?;
        let list = &self.list;

        let mut srv_cpu = self.srv_heap.GetCPUDescriptorHandleForHeapStart();
        srv_cpu.ptr += a * self.srv_size;
        let mut srv_gpu = self.srv_heap.GetGPUDescriptorHandleForHeapStart();
        srv_gpu.ptr += (a * self.srv_size) as u64;
        let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: frame.format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 0.0,
                },
            },
        };
        self.device
            .CreateShaderResourceView(&frame.tex, Some(&srv), srv_cpu);

        let rtv = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: t.heap.GetCPUDescriptorHandleForHeapStart().ptr + index * t.rtv_size,
        };
        let constants: [u32; 2] = [
            u32::from(is_linear_source(frame.format)),
            u32::from(is_srgb_target(t.format)),
        ];
        list.SetGraphicsRootSignature(&self.root);
        list.SetDescriptorHeaps(&[Some(self.srv_heap.clone())]);
        list.SetGraphicsRootDescriptorTable(0, srv_gpu);
        list.SetGraphicsRoot32BitConstants(1, 2, constants.as_ptr().cast(), 0);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: t.width as f32,
            Height: t.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT {
            left: 0,
            top: 0,
            right: t.width as i32,
            bottom: t.height as i32,
        }]);
        // The image is handed over as a render target and goes back as one (XR_KHR_D3D12_enable).
        list.OMSetRenderTargets(1, Some(&rtv), false, None);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list.DrawInstanced(3, 1, 0, 0);
        list.Close()
    }

    /// Waits (at most `ms`) until the card has finished every draw sent. Returns whether it has.
    pub(crate) fn wait_idle(&mut self, ms: u32) -> bool {
        // SAFETY: plain calls on live objects; the event is ours.
        unsafe {
            if self.completed() < self.last_signalled {
                if self
                    .read_fence
                    .SetEventOnCompletion(self.last_signalled, self.event)
                    .is_err()
                {
                    return false;
                }
                if WaitForSingleObject(self.event, ms) != WAIT_OBJECT_0 {
                    log!("headset: the card did not finish the last draw in {ms} ms");
                    return false;
                }
            }
        }
        self.keep.clear();
        true
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        if !self.wait_idle(1000) {
            // Rather leaked than freed under the card.
            for (_, tex) in self.keep.drain(..) {
                std::mem::forget(tex);
            }
            if let Some(t) = self.targets.take() {
                std::mem::forget(t);
            }
        }
        // SAFETY: the event is ours and no longer waited on.
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}
