use gpui_kit::assets::{AllAssets, Assets};
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

/// Composite asset source: the `gpui-kit` default bundle first, falling back to
/// the complete Lucide catalog so the icon picker can render any `IconName`.
#[derive(Clone, Copy, Default)]
pub struct ForgeAssets;

impl AssetSource for ForgeAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }
        match Assets.load(path) {
            Ok(Some(bytes)) => Ok(Some(bytes)),
            _ => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names = Assets.list(path).unwrap_or_default();
        if let Ok(more) = AllAssets.list(path) {
            for name in more {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        Ok(names)
    }
}
