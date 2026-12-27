//! DirectWrite owns line breaking, bidirectional placement, clipping and trimming.
use super::*;
use windows::core::{implement, IUnknown, Ref, BOOL};

#[implement(IDWriteInlineObject)]
struct Glyph {
    side: f32,
    image: Option<(ID2D1RenderTarget, ID2D1Bitmap)>,
}

pub(super) fn object(
    size: u32,
    image: Option<(ID2D1RenderTarget, ID2D1Bitmap)>,
) -> IDWriteInlineObject {
    Glyph {
        side: (size as f32 * 1.2).round(),
        image,
    }
    .into()
}

impl IDWriteInlineObject_Impl for Glyph_Impl {
    fn GetMetrics(&self) -> Result<DWRITE_INLINE_OBJECT_METRICS> {
        Ok(DWRITE_INLINE_OBJECT_METRICS {
            width: self.side,
            height: self.side,
            baseline: self.side * 0.8,
            supportsSideways: false.into(),
        })
    }
    fn GetOverhangMetrics(&self) -> Result<DWRITE_OVERHANG_METRICS> {
        Ok(Default::default())
    }
    fn GetBreakConditions(
        &self,
        before: *mut DWRITE_BREAK_CONDITION,
        after: *mut DWRITE_BREAK_CONDITION,
    ) -> Result<()> {
        unsafe {
            *before = DWRITE_BREAK_CONDITION_NEUTRAL;
            *after = DWRITE_BREAK_CONDITION_NEUTRAL;
        }
        Ok(())
    }
    fn Draw(
        &self,
        _: *const std::ffi::c_void,
        _: Ref<'_, IDWriteTextRenderer>,
        x: f32,
        y: f32,
        _: BOOL,
        rtl: BOOL,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        if let Some((target, bitmap)) = &self.image {
            let left = if rtl.as_bool() { x - self.side } else { x };
            let dest = Rect(left, y, self.side, self.side);
            unsafe {
                target.DrawBitmap(
                    bitmap,
                    Some(&dest.raw()),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
        Ok(())
    }
}

#[test]
fn directwrite_paints_inline_pictures_at_measured_positions() {
    for scale in [1., 1.5] {
        let image = render_offscreen(640, 300, scale * 96., 0xffffff, |c| {
            let (width, h) = c.measure("😀😀", 24, 200.);
            assert_eq!(width, 58.);
            assert!(c.measure("😀😀", 24, 32.).1 > h);
            c.body(Rect(50., 35., 200., 85.), "😀😀", 24, 0);
            c.emoji(0, Rect(20., 100., 29., 29.));
        })
        .unwrap();
        let gold = |x: f32, y: f32| {
            let bounds = image::imageops::crop_imm(
                &image,
                (x * scale) as u32,
                (y * scale) as u32,
                (29. * scale) as u32,
                (32. * scale) as u32,
            );
            bounds
                .to_image()
                .pixels()
                .filter(|p| p[0] > 200 && p[1] > 105 && p[2] < 110)
                .count()
        };
        assert!(gold(20., 100.) > 140);
        assert!(gold(50., 35.) > 140);
        assert!(gold(79., 35.) > 140);
    }
}
