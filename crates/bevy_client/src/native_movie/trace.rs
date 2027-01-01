use std::sync::{Arc, OnceLock};

use bevy::{
    diagnostic::FrameCount,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        gpu_readback::Readback,
        render_asset::RenderAssets,
        renderer::render_system,
        texture::GpuImage,
    },
};
use serde::Serialize;

/// Observe the standard texture readback without changing its render or mapping schedule.
pub(crate) struct CaptureTracePlugin;

impl Plugin for CaptureTracePlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os("SL_TRACE_RIG").is_some_and(|v| v == "1") {
            app.insert_resource(super::rig::Record);
        }
        app.add_plugins(ExtractComponentPlugin::<CopyStamp>::default());
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            stamp_submissions
                .in_set(RenderSystems::Render)
                .after(render_system),
        );
    }
}

#[derive(Clone, Copy, Debug)]
struct Submission {
    shader_frame: u32,
    render_pass: u64,
}

#[derive(Clone, Component, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub(super) struct CopyStamp(Arc<OnceLock<Submission>>);

fn stamp_submissions(
    frame: Res<FrameCount>,
    mut passes: Local<u64>,
    images: Res<RenderAssets<GpuImage>>,
    requests: Query<(&Readback, &CopyStamp)>,
) {
    *passes += 1;
    for (readback, copy) in &requests {
        // Bevy prepares a copy for each extracted texture readback with a
        // resident image. The capture target has an RGBA copy-compatible format.
        if let Readback::Texture(image) = readback
            && images.get(image).is_some()
        {
            let _ = copy.0.set(Submission {
                shader_frame: frame.0,
                render_pass: *passes,
            });
        }
    }
}

pub(super) struct RequestTrace {
    pub rig: Option<Box<super::rig::Sample>>,
    pub copy: CopyStamp,
    gameplay_frame: u32,
    request_frame: u32,
}

impl RequestTrace {
    pub(super) fn new(gameplay_frame: u32, request_frame: u32) -> Self {
        Self {
            rig: None,
            copy: CopyStamp::default(),
            gameplay_frame,
            request_frame,
        }
    }

    pub(super) fn finish(self, slot: u64, delivery_frame: u32) -> FrameTiming {
        let submitted = self.copy.0.get();
        FrameTiming {
            slot,
            gameplay_frame: self.gameplay_frame,
            request_frame: self.request_frame,
            shader_frame: submitted.map(|copy| copy.shader_frame),
            render_pass: submitted.map(|copy| copy.render_pass),
            delivery_frame,
            settle_updates: self.request_frame.wrapping_sub(self.gameplay_frame),
            updates_to_readback: submitted
                .map(|copy| delivery_frame.wrapping_sub(copy.shader_frame)),
            rig: self.rig,
            uncaptured_passes_since_last_copy: None,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FrameTiming {
    slot: u64,
    gameplay_frame: u32,
    request_frame: u32,
    shader_frame: Option<u32>,
    render_pass: Option<u64>,
    delivery_frame: u32,
    settle_updates: u32,
    updates_to_readback: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rig: Option<Box<super::rig::Sample>>,
    uncaptured_passes_since_last_copy: Option<u64>,
}

impl FrameTiming {
    pub(super) fn after(mut self, previous: Option<&Self>) -> Self {
        self.uncaptured_passes_since_last_copy = self
            .render_pass
            .zip(previous.and_then(|frame| frame.render_pass))
            .and_then(|(current, last)| current.checked_sub(last))
            .and_then(|passes| passes.checked_sub(1));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_distinguishes_frame_updates_from_submissions() {
        let request = RequestTrace::new(u32::MAX - 1, 0);
        request
            .copy
            .0
            .set(Submission {
                shader_frame: 0,
                render_pass: 7,
            })
            .unwrap();
        let first = request.finish(0, 3);
        assert_eq!(first.settle_updates, 2);
        assert_eq!(first.updates_to_readback, Some(3));
        assert_eq!(first.uncaptured_passes_since_last_copy, None);
        let next = RequestTrace::new(4, 6);
        next.copy
            .0
            .set(Submission {
                shader_frame: 6,
                render_pass: 12,
            })
            .unwrap();
        let next = next.finish(1, 7).after(Some(&first));
        assert_eq!(next.uncaptured_passes_since_last_copy, Some(4));
    }
}
