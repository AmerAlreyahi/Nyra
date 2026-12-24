//! wgpu's words in Direct3D's.
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*};

/// The formats an interface uses; `None`: not offered.
pub fn format(f: wgt::TextureFormat) -> Option<DXGI_FORMAT> {
    use wgt::TextureFormat as F;
    Some(match f {
        F::R8Unorm => DXGI_FORMAT_R8_UNORM,
        F::Rg8Unorm => DXGI_FORMAT_R8G8_UNORM,
        F::Rgba8Unorm => DXGI_FORMAT_R8G8B8A8_UNORM,
        F::Rgba8UnormSrgb => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        F::Bgra8Unorm => DXGI_FORMAT_B8G8R8A8_UNORM,
        F::Bgra8UnormSrgb => DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
        F::Rgb10a2Unorm => DXGI_FORMAT_R10G10B10A2_UNORM,
        F::R16Float => DXGI_FORMAT_R16_FLOAT,
        F::Rgba16Float => DXGI_FORMAT_R16G16B16A16_FLOAT,
        F::R32Float => DXGI_FORMAT_R32_FLOAT,
        F::R32Uint => DXGI_FORMAT_R32_UINT,
        F::Rgba32Float => DXGI_FORMAT_R32G32B32A32_FLOAT,
        _ => return None,
    })
}

/// The format a texture that is also seen in others is made with.
pub fn typeless(f: DXGI_FORMAT) -> DXGI_FORMAT {
    match f {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => {
            DXGI_FORMAT_R8G8B8A8_TYPELESS
        }
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => {
            DXGI_FORMAT_B8G8R8A8_TYPELESS
        }
        other => other,
    }
}

pub fn vertex(f: wgt::VertexFormat) -> Option<DXGI_FORMAT> {
    use wgt::VertexFormat as F;
    Some(match f {
        F::Unorm8x4 => DXGI_FORMAT_R8G8B8A8_UNORM,
        F::Uint8x4 => DXGI_FORMAT_R8G8B8A8_UINT,
        F::Uint16x2 => DXGI_FORMAT_R16G16_UINT,
        F::Uint16x4 => DXGI_FORMAT_R16G16B16A16_UINT,
        F::Unorm16x2 => DXGI_FORMAT_R16G16_UNORM,
        F::Unorm16x4 => DXGI_FORMAT_R16G16B16A16_UNORM,
        F::Float16x2 => DXGI_FORMAT_R16G16_FLOAT,
        F::Float16x4 => DXGI_FORMAT_R16G16B16A16_FLOAT,
        F::Float32 => DXGI_FORMAT_R32_FLOAT,
        F::Float32x2 => DXGI_FORMAT_R32G32_FLOAT,
        F::Float32x3 => DXGI_FORMAT_R32G32B32_FLOAT,
        F::Float32x4 => DXGI_FORMAT_R32G32B32A32_FLOAT,
        F::Uint32 => DXGI_FORMAT_R32_UINT,
        F::Uint32x2 => DXGI_FORMAT_R32G32_UINT,
        F::Uint32x3 => DXGI_FORMAT_R32G32B32_UINT,
        F::Uint32x4 => DXGI_FORMAT_R32G32B32A32_UINT,
        F::Sint32 => DXGI_FORMAT_R32_SINT,
        F::Sint32x2 => DXGI_FORMAT_R32G32_SINT,
        F::Sint32x3 => DXGI_FORMAT_R32G32B32_SINT,
        F::Sint32x4 => DXGI_FORMAT_R32G32B32A32_SINT,
        _ => return None,
    })
}

pub fn topology(t: wgt::PrimitiveTopology) -> D3D_PRIMITIVE_TOPOLOGY {
    match t {
        wgt::PrimitiveTopology::PointList => D3D_PRIMITIVE_TOPOLOGY_POINTLIST,
        wgt::PrimitiveTopology::LineList => D3D_PRIMITIVE_TOPOLOGY_LINELIST,
        wgt::PrimitiveTopology::LineStrip => D3D_PRIMITIVE_TOPOLOGY_LINESTRIP,
        wgt::PrimitiveTopology::TriangleList => D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
        wgt::PrimitiveTopology::TriangleStrip => D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    }
}

fn factor(f: wgt::BlendFactor, alpha: bool) -> D3D11_BLEND {
    use wgt::BlendFactor as F;
    match (f, alpha) {
        (F::Zero, _) => D3D11_BLEND_ZERO,
        (F::One, _) => D3D11_BLEND_ONE,
        (F::Src, false) => D3D11_BLEND_SRC_COLOR,
        (F::OneMinusSrc, false) => D3D11_BLEND_INV_SRC_COLOR,
        (F::Src | F::SrcAlpha, _) => D3D11_BLEND_SRC_ALPHA,
        (F::OneMinusSrc | F::OneMinusSrcAlpha, _) => D3D11_BLEND_INV_SRC_ALPHA,
        (F::Dst, false) => D3D11_BLEND_DEST_COLOR,
        (F::OneMinusDst, false) => D3D11_BLEND_INV_DEST_COLOR,
        (F::Dst | F::DstAlpha, _) => D3D11_BLEND_DEST_ALPHA,
        (F::OneMinusDst | F::OneMinusDstAlpha, _) => D3D11_BLEND_INV_DEST_ALPHA,
        (F::SrcAlphaSaturated, _) => D3D11_BLEND_SRC_ALPHA_SAT,
        (F::Constant, _) => D3D11_BLEND_BLEND_FACTOR,
        (F::OneMinusConstant, _) => D3D11_BLEND_INV_BLEND_FACTOR,
        // (two-source blending is a feature the adapter does not offer)
        _ => D3D11_BLEND_ONE,
    }
}

fn operation(o: wgt::BlendOperation) -> D3D11_BLEND_OP {
    match o {
        wgt::BlendOperation::Add => D3D11_BLEND_OP_ADD,
        wgt::BlendOperation::Subtract => D3D11_BLEND_OP_SUBTRACT,
        wgt::BlendOperation::ReverseSubtract => D3D11_BLEND_OP_REV_SUBTRACT,
        wgt::BlendOperation::Min => D3D11_BLEND_OP_MIN,
        wgt::BlendOperation::Max => D3D11_BLEND_OP_MAX,
    }
}

pub fn blend(t: Option<&wgt::ColorTargetState>) -> D3D11_RENDER_TARGET_BLEND_DESC {
    let mut d = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: false.into(),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_ZERO,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_ZERO,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: 0,
    };
    let Some(t) = t else { return d };
    d.RenderTargetWriteMask = t.write_mask.bits() as u8;
    if let Some(b) = &t.blend {
        d.BlendEnable = true.into();
        d.SrcBlend = factor(b.color.src_factor, false);
        d.DestBlend = factor(b.color.dst_factor, false);
        d.BlendOp = operation(b.color.operation);
        d.SrcBlendAlpha = factor(b.alpha.src_factor, true);
        d.DestBlendAlpha = factor(b.alpha.dst_factor, true);
        d.BlendOpAlpha = operation(b.alpha.operation);
    }
    d
}

pub fn address(a: wgt::AddressMode) -> D3D11_TEXTURE_ADDRESS_MODE {
    match a {
        wgt::AddressMode::ClampToEdge => D3D11_TEXTURE_ADDRESS_CLAMP,
        wgt::AddressMode::Repeat => D3D11_TEXTURE_ADDRESS_WRAP,
        wgt::AddressMode::MirrorRepeat => D3D11_TEXTURE_ADDRESS_MIRROR,
        wgt::AddressMode::ClampToBorder => D3D11_TEXTURE_ADDRESS_BORDER,
    }
}

pub fn filter(min: wgt::FilterMode, mag: wgt::FilterMode, mip: wgt::FilterMode) -> D3D11_FILTER {
    // (`D3D11_ENCODE_BASIC_FILTER`: a bit for each that is linear)
    let bit = |f: wgt::FilterMode, at: i32| i32::from(f == wgt::FilterMode::Linear) << at;
    D3D11_FILTER(bit(min, 4) | bit(mag, 2) | bit(mip, 0))
}
