//! Hardware-only D3D11 triangle pass for the compact host.
use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, HMODULE},
        Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*},
    },
    core::{Result, s},
};

struct Target {
    size: (u32, u32),
    backdrop: ID3D11Texture2D,
    color: ID3D11Texture2D,
    readback: Option<ID3D11Texture2D>,
    view: ID3D11RenderTargetView,
    depth: ID3D11DepthStencilView,
}
impl Target {
    fn new(device: &ID3D11Device, w: u32, h: u32, background: &[u8], cpu: bool) -> Result<Self> {
        let texture =
            |format, flags, usage, access, data: Option<&[u8]>| -> Result<ID3D11Texture2D> {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: usage,
                    BindFlags: flags,
                    CPUAccessFlags: access,
                    ..Default::default()
                };
                let src = data.map(|buf| D3D11_SUBRESOURCE_DATA {
                    pSysMem: buf.as_ptr().cast(),
                    SysMemPitch: 4 * w,
                    ..Default::default()
                });
                let mut out = None;
                unsafe {
                    device.CreateTexture2D(
                        &desc,
                        src.as_ref().map(std::ptr::from_ref),
                        Some(&mut out),
                    )?;
                }
                Ok(out.unwrap())
            };
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let color = texture(
            format,
            (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            D3D11_USAGE_DEFAULT,
            0,
            None,
        )?;
        let backdrop = texture(format, 0, D3D11_USAGE_DEFAULT, 0, Some(background))?;
        let readback = if cpu {
            Some(texture(
                format,
                0,
                D3D11_USAGE_STAGING,
                D3D11_CPU_ACCESS_READ.0 as u32,
                None,
            )?)
        } else {
            None
        };
        let z = texture(
            DXGI_FORMAT_D32_FLOAT,
            D3D11_BIND_DEPTH_STENCIL.0 as u32,
            D3D11_USAGE_DEFAULT,
            0,
            None,
        )?;
        let (mut view, mut depth) = (None, None);
        unsafe {
            device.CreateRenderTargetView(&color, None, Some(&mut view))?;
            device.CreateDepthStencilView(&z, None, Some(&mut depth))?;
        }
        Ok(Self {
            size: (w, h),
            backdrop,
            color,
            readback,
            view: view.unwrap(),
            depth: depth.unwrap(),
        })
    }
}

/// A private immediate context retains the mesh and shader bindings across frames.
/// Each vertex consists of two float4 attributes (POSITION and NORMAL).
pub struct Pass {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    params: ID3D11Buffer,
    count: u32,
    target: Option<Target>,
}
impl Pass {
    /// Load trusted, precompiled shader model 5 bytecode. Never selects WARP.
    pub fn new(vs: &[u8], ps: &[u8]) -> Result<Self> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let (mut vertex, mut pixel, mut layout) = (None, None, None);
            device.CreateVertexShader(vs, None, Some(&mut vertex))?;
            device.CreatePixelShader(ps, None, Some(&mut pixel))?;
            let attribute = |name, offset| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                AlignedByteOffset: offset,
                ..Default::default()
            };
            device.CreateInputLayout(
                &[attribute(s!("POSITION"), 0), attribute(s!("NORMAL"), 16)],
                vs,
                Some(&mut layout),
            )?;
            let mut raster = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut raster),
            )?;
            let mut params = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: 64,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut params),
            )?;
            context.VSSetShader(vertex.as_ref(), None);
            context.PSSetShader(pixel.as_ref(), None);
            context.IASetInputLayout(layout.as_ref());
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetState(raster.as_ref());
            context.VSSetConstantBuffers(0, Some(std::slice::from_ref(&params)));
            context.PSSetConstantBuffers(0, Some(std::slice::from_ref(&params)));
            Ok(Self {
                device,
                context,
                params: params.unwrap(),
                count: 0,
                target: None,
            })
        }
    }
    pub fn upload(&mut self, vertices: &[[f32; 8]], indices: &[u16]) -> Result<()> {
        if indices.iter().any(|&i| i as usize >= vertices.len()) || !indices.len().is_multiple_of(3)
        {
            return Err(E_INVALIDARG.into());
        }
        let buffer = |len: usize, ptr, flags: D3D11_BIND_FLAG| -> Result<ID3D11Buffer> {
            let size = u32::try_from(len).map_err(|_| windows::core::Error::from(E_INVALIDARG))?;
            if size == 0 {
                return Err(E_INVALIDARG.into());
            }
            let mut out = None;
            unsafe {
                self.device.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: size,
                        Usage: D3D11_USAGE_IMMUTABLE,
                        BindFlags: flags.0 as u32,
                        ..Default::default()
                    },
                    Some(&D3D11_SUBRESOURCE_DATA {
                        pSysMem: ptr,
                        ..Default::default()
                    }),
                    Some(&mut out),
                )?;
            }
            Ok(out.unwrap())
        };
        let vb = buffer(
            std::mem::size_of_val(vertices),
            vertices.as_ptr().cast(),
            D3D11_BIND_VERTEX_BUFFER,
        )?;
        let ib = buffer(
            std::mem::size_of_val(indices),
            indices.as_ptr().cast(),
            D3D11_BIND_INDEX_BUFFER,
        )?;
        unsafe {
            self.context
                .IASetVertexBuffers(0, 1, Some(&Some(vb)), Some(&32), Some(&0));
            self.context.IASetIndexBuffer(&ib, DXGI_FORMAT_R16_UINT, 0);
        }
        self.count = indices.len() as u32;
        Ok(())
    }
    /// Refresh the cached static background on the next frame.
    pub fn invalidate(&mut self) {
        self.target = None;
    }
    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }
    pub fn texture(&self) -> Option<&ID3D11Texture2D> {
        self.target.as_ref().map(|t| &t.color)
    }
    /// Draw over a static BGRA background, returning a tightly packed BGRA frame.
    pub fn render(
        &mut self,
        w: u32,
        h: u32,
        background: &[u8],
        params: &[f32; 16],
        pixels: &mut [u8],
    ) -> Result<()> {
        self.draw(w, h, background, params, Some(pixels))
    }
    /// With no pixel buffer the texture remains GPU resident. After the
    /// first upload the background can be empty until resize or invalidation.
    pub fn draw(
        &mut self,
        w: u32,
        h: u32,
        background: &[u8],
        params: &[f32; 16],
        pixels: Option<&mut [u8]>,
    ) -> Result<()> {
        if self.count == 0
            || !(1..=16384).contains(&w)
            || !(1..=16384).contains(&h)
            || (!background.is_empty() && background.len() != (w * h * 4) as usize)
            || pixels.as_ref().is_some_and(|p| p.len() != background.len())
        {
            return Err(E_INVALIDARG.into());
        }
        if self
            .target
            .as_ref()
            .is_none_or(|t| t.size != (w, h) || t.readback.is_some() != pixels.is_some())
        {
            if background.is_empty() {
                return Err(E_INVALIDARG.into());
            }
            self.target = Some(Target::new(
                &self.device,
                w,
                h,
                background,
                pixels.is_some(),
            )?);
        }
        let t = self.target.as_ref().unwrap();
        let c = &self.context;
        unsafe {
            c.CopyResource(&t.color, &t.backdrop);
            c.ClearDepthStencilView(&t.depth, D3D11_CLEAR_DEPTH.0, 1., 0);
            c.OMSetRenderTargets(Some(&[Some(t.view.clone())]), &t.depth);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            c.UpdateSubresource(&self.params, 0, None, params.as_ptr().cast(), 0, 0);
            c.DrawIndexed(self.count, 0, 0);
            c.OMSetRenderTargets(None, None);
            let Some(pixels) = pixels else { return Ok(()) };
            let staging = t.readback.as_ref().unwrap();
            c.CopyResource(staging, &t.color);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            c.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            // Rows can have driver padding. Both slices were checked before mapping.
            for (i, row) in pixels.chunks_exact_mut(w as usize * 4).enumerate() {
                let src = map.pData.cast::<u8>().add(i * map.RowPitch as usize);
                std::ptr::copy_nonoverlapping(src, row.as_mut_ptr(), row.len());
            }
            c.Unmap(staging, 0);
            self.device.GetDeviceRemovedReason()
        }
    }
}
