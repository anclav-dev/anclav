//! Images in memory: the current one, and one from before system layers.

use crate::ports::{BaseImage, ImageCatalog, PortResult};

/// The guest protocol the fake runtime speaks.
pub const FAKE_PROTOCOL: u32 = 1;

#[derive(Debug)]
pub struct FakeImages;

pub fn fake_image(id: &str) -> BaseImage {
    BaseImage {
        id: id.into(),
        rootfs: "/images/rootfs.raw".into(),
        kernel: "/images/vmlinuz".into(),
        initrd: "/images/initrd.img".into(),
        kernel_release: "6.12.0-test".into(),
        base_fs_uuid: "base-uuid".into(),
        system_layer: Some("/images/system.img".into()),
        browser_layer: Some("/images/browser.img".into()),
        guest_protocol: Some(FAKE_PROTOCOL),
    }
}

impl ImageCatalog for FakeImages {
    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(fake_image(id))
    }
    fn current(&self) -> PortResult<Option<BaseImage>> {
        Ok(Some(fake_image("test")))
    }
}

/// An image imported before images had a system layer.
#[derive(Debug)]
pub struct OldImages;

impl ImageCatalog for OldImages {
    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(BaseImage {
            system_layer: None,
            guest_protocol: None,
            ..fake_image(id)
        })
    }
    fn current(&self) -> PortResult<Option<BaseImage>> {
        self.get("old").map(Some)
    }
}
