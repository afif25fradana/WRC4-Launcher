use crate::dto::DxvkVersionId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DxvkCatalogEntry<'a> {
    pub version: DxvkVersionId,
    pub tag: &'a str,
    pub url: &'a str,
    pub tarball_sha256: &'a str,
    pub archive_d3d9_entry: &'a str,
    pub known_d3d9_sha256: Option<&'a str>,
}

const DXVK_V3_2: DxvkCatalogEntry<'static> = DxvkCatalogEntry {
    version: DxvkVersionId::V3_2,
    tag: "v3.2",
    url: "https://github.com/doitsujin/dxvk/releases/download/v3.2/dxvk-3.2.tar.gz",
    tarball_sha256: "17449ed21602377971289eb2984750699825ac1bac3bbfa2426b2bba0f355692",
    archive_d3d9_entry: "dxvk-3.2/x32/d3d9.dll",
    known_d3d9_sha256: None,
};

const DXVK_V2_7_1: DxvkCatalogEntry<'static> = DxvkCatalogEntry {
    version: DxvkVersionId::V2_7_1,
    tag: "v2.7.1",
    url: "https://github.com/doitsujin/dxvk/releases/download/v2.7.1/dxvk-2.7.1.tar.gz",
    tarball_sha256: "d85ce7c79f57ecd765aaa1b9e7007cb875e6fde9f6d331df799bce73d513ce87",
    archive_d3d9_entry: "dxvk-2.7.1/x32/d3d9.dll",
    known_d3d9_sha256: None,
};

pub fn catalog_entry(version: DxvkVersionId) -> &'static DxvkCatalogEntry<'static> {
    match version {
        DxvkVersionId::V3_2 => &DXVK_V3_2,
        DxvkVersionId::V2_7_1 => &DXVK_V2_7_1,
    }
}

pub fn recommend_dxvk_for_vulkan_api(api_version: u32) -> Option<DxvkVersionId> {
    let major = (api_version >> 22) & 0x7F;
    let minor = (api_version >> 12) & 0x3FF;
    if (major, minor) >= (1, 4) {
        Some(DxvkVersionId::V3_2)
    } else if (major, minor) == (1, 3) {
        Some(DxvkVersionId::V2_7_1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn vk_make_api_version(variant: u32, major: u32, minor: u32, patch: u32) -> u32 {
        (variant << 29) | (major << 22) | (minor << 12) | patch
    }

    #[test]
    fn catalog_pins_expected_urls_hashes_and_entries() {
        let v32 = catalog_entry(DxvkVersionId::V3_2);
        assert_eq!(
            v32.url,
            "https://github.com/doitsujin/dxvk/releases/download/v3.2/dxvk-3.2.tar.gz"
        );
        assert_eq!(
            v32.tarball_sha256,
            "17449ed21602377971289eb2984750699825ac1bac3bbfa2426b2bba0f355692"
        );
        assert_eq!(v32.archive_d3d9_entry, "dxvk-3.2/x32/d3d9.dll");
        assert_eq!(v32.known_d3d9_sha256, None);

        let v271 = catalog_entry(DxvkVersionId::V2_7_1);
        assert_eq!(
            v271.url,
            "https://github.com/doitsujin/dxvk/releases/download/v2.7.1/dxvk-2.7.1.tar.gz"
        );
        assert_eq!(
            v271.tarball_sha256,
            "d85ce7c79f57ecd765aaa1b9e7007cb875e6fde9f6d331df799bce73d513ce87"
        );
        assert_eq!(v271.archive_d3d9_entry, "dxvk-2.7.1/x32/d3d9.dll");
        assert_eq!(v271.known_d3d9_sha256, None);
    }

    #[test]
    fn recommends_dxvk_tier_by_vulkan_api_version() {
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 4, 303)),
            Some(DxvkVersionId::V3_2)
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 3, 280)),
            Some(DxvkVersionId::V2_7_1)
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 2, 190)),
            None
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 0, 0)),
            None
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 4, 0)),
            Some(DxvkVersionId::V3_2)
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 3, 0)),
            Some(DxvkVersionId::V2_7_1)
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 1, 2, 4095)),
            None
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 0, 0, 0)),
            None
        );
        assert_eq!(
            recommend_dxvk_for_vulkan_api(vk_make_api_version(0, 2, 0, 0)),
            Some(DxvkVersionId::V3_2)
        );
    }
}
