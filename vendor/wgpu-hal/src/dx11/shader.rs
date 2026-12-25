//! Shaders: naga's HLSL, compiled for Direct3D 11 by the system's compiler, or taken from the ones
//! compiled when the app was built.
use alloc::{collections::BTreeMap, format, string::String, string::ToString as _, vec::Vec};
use std::sync::{Mutex, OnceLock};

use windows::core::PCSTR;
use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCompile, D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3,
};
use windows::Win32::Graphics::Direct3D::ID3DBlob;

use super::{PipelineLayout, ShaderModule};

/// The file of [`compiled_ahead`].
static AHEAD: OnceLock<&'static [u8]> = OnceLock::new();
/// While [`collect`] is on, every shader made.
static COLLECTED: Mutex<Option<BTreeMap<u64, Vec<u8>>>> = Mutex::new(None);

/// The shaders the app brings compiled, a file of [`collected`]: said before the first pipeline. Compiling
/// is most of what a pipeline takes, and loads the compiler; a shader not in the file is compiled as ever.
pub fn compiled_ahead(file: &'static [u8]) {
    let _ = AHEAD.set(file);
}

/// Compiles and keeps every shader from now on, whatever the file has.
pub fn collect() {
    *COLLECTED.lock().unwrap() = Some(BTreeMap::new());
}

/// What was made since [`collect`]: for each its key, the length of its code (both little-endian), its code.
pub fn collected() -> Vec<u8> {
    let made = COLLECTED.lock().unwrap().take().unwrap_or_default();
    let mut file = Vec::new();
    for (key, code) in made {
        file.extend(key.to_le_bytes());
        file.extend((code.len() as u32).to_le_bytes());
        file.extend(code);
    }
    file
}

/// The shaders of such a file.
pub fn shaders(mut file: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    core::iter::from_fn(move || {
        let (key, rest) = file.split_first_chunk::<8>()?;
        let (len, rest) = rest.split_first_chunk::<4>()?;
        let (code, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        file = rest;
        Some((u64::from_le_bytes(*key), code))
    })
}

/// FNV-1a of the source and the profile: the same on every PC and in every build.
fn key(source: &str, profile: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in source.bytes().chain([0]).chain(profile.bytes()) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn stage_bit(stage: naga::ShaderStage) -> wgt::ShaderStages {
    crate::auxil::map_naga_stage(stage)
}

/// naga writes for shader model 5.1: samplers as places in a heap (here each is a register of its own),
/// and the first vertex and instance in a `ConstantBuffer<T>`.
fn for_model_5_0(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let heap = line.contains("[2048]: register(s")
            || (line.contains("SamplerIndexArray") && line.contains("StructuredBuffer<uint>"));
        if heap {
            continue;
        }
        // `static const SamplerState name = nagaSamplerHeap[nagaGroup0SamplerIndexArray[3]];`
        let sampler = line
            .split_once(" = nagaSamplerHeap[")
            .and_then(|(left, right)| {
                let declared = left.trim().strip_prefix("static const ")?;
                Some((declared, right.split('[').nth(1)?.split(']').next()?))
            });
        if let Some((declared, n)) = sampler {
            out.push_str(&format!("{declared} : register(s{n});\n"));
            continue;
        }
        if let Some(rest) = line.strip_prefix("ConstantBuffer<NagaConstants> _NagaConstants: ") {
            let register = rest.trim_end_matches(';');
            out.push_str("cbuffer NagaFirst : ");
            out.push_str(register);
            out.push_str(" { NagaConstants _NagaConstants; }\n");
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The code of one stage of a pipeline.
pub fn compile(
    stage: &crate::ProgrammableStage<ShaderModule>,
    layout: &PipelineLayout,
    kind: naga::ShaderStage,
    fragment: Option<&crate::ProgrammableStage<ShaderModule>>,
) -> Result<Vec<u8>, crate::PipelineError> {
    use naga::back::hlsl;
    let bit = stage_bit(kind);
    let shader = &stage.module.naga;
    let linkage = |e: String| crate::PipelineError::Linkage(bit, e);
    let (module, info) = naga::back::pipeline_constants::process_overrides(
        &shader.module,
        &shader.info,
        Some((kind, stage.entry_point)),
        stage.constants,
    )
    .map_err(|e| crate::PipelineError::PipelineConstants(bit, format!("{e:?}")))?;
    let options = hlsl::Options {
        restrict_indexing: stage.module.checks.bounds_checks,
        force_loop_bounding: stage.module.checks.force_loop_bounding,
        ..layout.naga.clone()
    };
    let entry = hlsl::PipelineOptions {
        entry_point: Some((kind, stage.entry_point.to_string())),
    };
    let fragment =
        fragment.and_then(|f| hlsl::FragmentEntryPoint::new(&f.module.naga.module, f.entry_point));
    let mut source = String::new();
    let name = hlsl::Writer::new(&mut source, &options, &entry)
        .write(&module, &info, fragment.as_ref())
        .map_err(|e| linkage(format!("HLSL: {e:?}")))?
        .entry_point_names
        .pop()
        .ok_or(crate::PipelineError::EntryPoint(kind))?
        .map_err(|e| linkage(format!("{e}")))?;
    let source = for_model_5_0(&source);
    let profile = match kind {
        naga::ShaderStage::Vertex => "vs_5_0",
        _ => "ps_5_0",
    };
    let key = key(&source, profile);
    if COLLECTED.lock().unwrap().is_none() {
        let mut ahead = AHEAD.get().into_iter().flat_map(|f| shaders(f));
        if let Some((_, code)) = ahead.find(|s| s.0 == key) {
            return Ok(code.to_vec());
        }
        log::warn!("Direct3D 11: {name} is not among the shaders compiled ahead");
    }
    let code = fxc(&source, &name, profile).map_err(linkage)?;
    if let Some(made) = COLLECTED.lock().unwrap().as_mut() {
        made.insert(key, code.clone());
    }
    Ok(code)
}

fn fxc(source: &str, entry: &str, profile: &str) -> Result<Vec<u8>, String> {
    let entry = format!("{entry}\0");
    let profile = format!("{profile}\0");
    let bytes = |b: &ID3DBlob| unsafe {
        core::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec()
    };
    let (mut code, mut errors) = (None, None);
    let r = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(profile.as_ptr()),
            D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    match (r, code) {
        (Ok(()), Some(code)) => Ok(bytes(&code)),
        (r, _) => Err(format!(
            "{r:?}: {}\n{source}",
            errors
                .map(|e| String::from_utf8_lossy(&bytes(&e)).into_owned())
                .unwrap_or_default()
        )),
    }
}
