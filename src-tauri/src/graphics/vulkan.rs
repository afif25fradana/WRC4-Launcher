use std::ffi::{CStr, c_void};
use std::mem::MaybeUninit;
use std::ptr;

use crate::dto::{DxvkVersionId, VulkanStatus};
use crate::graphics::catalog::recommend_dxvk_for_vulkan_api;

pub const VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU: u32 = 1;
pub const VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: u32 = 2;
pub const VK_PHYSICAL_DEVICE_TYPE_CPU: u32 = 4;

const VK_SUCCESS: i32 = 0;
const VK_INCOMPLETE: i32 = 5;
const VK_STRUCTURE_TYPE_APPLICATION_INFO: i32 = 0;
const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: i32 = 1;
const VK_API_VERSION_1_0: u32 = 0x0040_0000;

type VkResult = i32;
type VkInstance = *mut c_void;
type VkPhysicalDevice = *mut c_void;

type PfnVkCreateInstance = unsafe extern "system" fn(
    *const VkInstanceCreateInfo,
    *const c_void,
    *mut VkInstance,
) -> VkResult;
type PfnVkDestroyInstance = unsafe extern "system" fn(VkInstance, *const c_void);
type PfnVkEnumeratePhysicalDevices =
    unsafe extern "system" fn(VkInstance, *mut u32, *mut VkPhysicalDevice) -> VkResult;
type PfnVkGetPhysicalDeviceProperties =
    unsafe extern "system" fn(VkPhysicalDevice, *mut VkPhysicalDeviceProperties);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VulkanProbeResult {
    pub status: VulkanStatus,
    pub api_version: Option<String>,
    pub gpu_name: Option<String>,
    pub recommended_dxvk: Option<DxvkVersionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedDeviceInfo {
    pub api_version: u32,
    pub device_type: u32,
    pub device_name: String,
}

#[repr(C)]
struct VkApplicationInfo {
    s_type: i32,
    p_next: *const c_void,
    p_application_name: *const i8,
    application_version: u32,
    p_engine_name: *const i8,
    engine_version: u32,
    api_version: u32,
}

#[repr(C)]
struct VkInstanceCreateInfo {
    s_type: i32,
    p_next: *const c_void,
    flags: u32,
    p_application_info: *const VkApplicationInfo,
    enabled_layer_count: u32,
    pp_enabled_layer_names: *const *const i8,
    enabled_extension_count: u32,
    pp_enabled_extension_names: *const *const i8,
}

#[repr(C)]
pub struct VkPhysicalDeviceProperties {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: u32,
    pub device_name: [u8; 256],
    pub pipeline_cache_uuid: [u8; 16],
    pub _limits_and_sparse: [u64; 66],
}

const _: () = assert!(
    std::mem::size_of::<VkPhysicalDeviceProperties>() == 824
        && std::mem::align_of::<VkPhysicalDeviceProperties>() == 8
);

struct OwnedVkInstance {
    handle: VkInstance,
    destroy: PfnVkDestroyInstance,
}

impl Drop for OwnedVkInstance {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is a valid `VkInstance` created by `vkCreateInstance` and `self.destroy` is resolved from the still-loaded `vulkan-1.dll`.
            unsafe { (self.destroy)(self.handle, ptr::null()) };
        }
    }
}

struct VulkanSession {
    // Declared before `_library` so `vkDestroyInstance` executes before `FreeLibrary`.
    instance: OwnedVkInstance,
    _library: libloading::Library,
}

pub fn format_vulkan_api_version(api_version: u32) -> String {
    let major = (api_version >> 22) & 0x7F;
    let minor = (api_version >> 12) & 0x3FF;
    let patch = api_version & 0xFFF;
    format!("{major}.{minor}.{patch}")
}

pub fn evaluate_probed_devices(devices: &[ProbedDeviceInfo]) -> VulkanProbeResult {
    let best = devices
        .iter()
        .filter(|dev| dev.device_type != VK_PHYSICAL_DEVICE_TYPE_CPU)
        .max_by_key(|dev| dev.api_version);

    match best {
        Some(dev) => VulkanProbeResult {
            status: VulkanStatus::Available,
            api_version: Some(format_vulkan_api_version(dev.api_version)),
            gpu_name: Some(dev.device_name.clone()),
            recommended_dxvk: recommend_dxvk_for_vulkan_api(dev.api_version),
        },
        None => VulkanProbeResult {
            status: VulkanStatus::VulkanUnavailable,
            api_version: None,
            gpu_name: None,
            recommended_dxvk: None,
        },
    }
}

fn unavailable_result() -> VulkanProbeResult {
    VulkanProbeResult {
        status: VulkanStatus::VulkanUnavailable,
        api_version: None,
        gpu_name: None,
        recommended_dxvk: None,
    }
}

pub fn probe_vulkan_live() -> VulkanProbeResult {
    // SAFETY: Loading `vulkan-1.dll` strictly from `System32` via `LOAD_LIBRARY_SEARCH_SYSTEM32` prevents DLL hijacking.
    let os_lib = match unsafe {
        libloading::os::windows::Library::load_with_flags(
            "vulkan-1.dll",
            libloading::os::windows::LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    } {
        Ok(lib) => lib,
        Err(_) => return unavailable_result(),
    };
    let lib: libloading::Library = os_lib.into();

    // SAFETY: Standard Vulkan 1.0 C ABI entry points exported by `vulkan-1.dll`.
    let (vk_create_instance, vk_destroy_instance, vk_enum_devices, vk_get_props) = unsafe {
        let Ok(create) = lib.get::<PfnVkCreateInstance>(b"vkCreateInstance\0") else {
            return unavailable_result();
        };
        let Ok(destroy) = lib.get::<PfnVkDestroyInstance>(b"vkDestroyInstance\0") else {
            return unavailable_result();
        };
        let Ok(enum_devs) =
            lib.get::<PfnVkEnumeratePhysicalDevices>(b"vkEnumeratePhysicalDevices\0")
        else {
            return unavailable_result();
        };
        let Ok(get_props) =
            lib.get::<PfnVkGetPhysicalDeviceProperties>(b"vkGetPhysicalDeviceProperties\0")
        else {
            return unavailable_result();
        };
        (*create, *destroy, *enum_devs, *get_props)
    };

    let app_name = c"WRC4-Launcher";
    let app_info = VkApplicationInfo {
        s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
        p_next: ptr::null(),
        p_application_name: app_name.as_ptr(),
        application_version: 1,
        p_engine_name: app_name.as_ptr(),
        engine_version: 1,
        api_version: VK_API_VERSION_1_0,
    };
    let create_info = VkInstanceCreateInfo {
        s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        p_application_info: &app_info,
        enabled_layer_count: 0,
        pp_enabled_layer_names: ptr::null(),
        enabled_extension_count: 0,
        pp_enabled_extension_names: ptr::null(),
    };

    let mut raw_instance: VkInstance = ptr::null_mut();
    // SAFETY: `create_info` and `raw_instance` are valid stack pointers for the duration of `vkCreateInstance`.
    let res = unsafe { vk_create_instance(&create_info, ptr::null(), &mut raw_instance) };
    if res != VK_SUCCESS || raw_instance.is_null() {
        return unavailable_result();
    }

    let session = VulkanSession {
        instance: OwnedVkInstance {
            handle: raw_instance,
            destroy: vk_destroy_instance,
        },
        _library: lib,
    };

    let mut count: u32 = 0;
    // SAFETY: Querying physical device count with null device array pointer per Vulkan spec.
    let res_count =
        unsafe { vk_enum_devices(session.instance.handle, &mut count, ptr::null_mut()) };
    if (res_count != VK_SUCCESS && res_count != VK_INCOMPLETE) || count == 0 {
        return unavailable_result();
    }

    let mut handles = vec![ptr::null_mut(); count as usize];
    // SAFETY: `handles` has capacity `count` matching the preceding `vkEnumeratePhysicalDevices` query.
    let res_list =
        unsafe { vk_enum_devices(session.instance.handle, &mut count, handles.as_mut_ptr()) };
    if res_list != VK_SUCCESS && res_list != VK_INCOMPLETE {
        return unavailable_result();
    }
    handles.truncate(count as usize);

    let mut devices = Vec::with_capacity(handles.len());
    for handle in handles {
        if handle.is_null() {
            continue;
        }
        let mut props = MaybeUninit::<VkPhysicalDeviceProperties>::zeroed();
        // SAFETY: `props` is a valid 824-byte aligned buffer for `vkGetPhysicalDeviceProperties`.
        unsafe { vk_get_props(handle, props.as_mut_ptr()) };
        // SAFETY: `vkGetPhysicalDeviceProperties` initializes all fields of `VkPhysicalDeviceProperties`.
        let props = unsafe { props.assume_init() };
        let name = CStr::from_bytes_until_nul(&props.device_name)
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_else(|_| String::from("Unknown GPU"));
        devices.push(ProbedDeviceInfo {
            api_version: props.api_version,
            device_type: props.device_type,
            device_name: name,
        });
    }

    evaluate_probed_devices(&devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn vk_make_api_version(major: u32, minor: u32, patch: u32) -> u32 {
        (major << 22) | (minor << 12) | patch
    }

    #[test]
    fn formats_vulkan_api_version_ignoring_variant_bits() {
        let v = (1 << 29) | vk_make_api_version(1, 3, 280);
        assert_eq!(format_vulkan_api_version(v), "1.3.280");
    }

    #[test]
    fn ignores_cpu_software_adapter_and_picks_highest_hardware_gpu() {
        let devices = vec![
            ProbedDeviceInfo {
                api_version: vk_make_api_version(1, 4, 303),
                device_type: VK_PHYSICAL_DEVICE_TYPE_CPU,
                device_name: "llvmpipe".to_string(),
            },
            ProbedDeviceInfo {
                api_version: vk_make_api_version(1, 3, 280),
                device_type: VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU,
                device_name: "AMD Radeon Graphics".to_string(),
            },
            ProbedDeviceInfo {
                api_version: vk_make_api_version(1, 4, 300),
                device_type: VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
                device_name: "NVIDIA GeForce RTX 4070".to_string(),
            },
        ];

        let probed = evaluate_probed_devices(&devices);
        assert_eq!(probed.status, VulkanStatus::Available);
        assert_eq!(probed.api_version.as_deref(), Some("1.4.300"));
        assert_eq!(probed.gpu_name.as_deref(), Some("NVIDIA GeForce RTX 4070"));
        assert_eq!(probed.recommended_dxvk, Some(DxvkVersionId::V3_2));
    }

    #[test]
    fn recommends_v2_7_1_for_vulkan_1_3_and_none_for_pre_1_3() {
        let v13 = evaluate_probed_devices(&[ProbedDeviceInfo {
            api_version: vk_make_api_version(1, 3, 250),
            device_type: VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
            device_name: "Radeon RX 5700".to_string(),
        }]);
        assert_eq!(v13.status, VulkanStatus::Available);
        assert_eq!(v13.recommended_dxvk, Some(DxvkVersionId::V2_7_1));

        let v12 = evaluate_probed_devices(&[ProbedDeviceInfo {
            api_version: vk_make_api_version(1, 2, 190),
            device_type: VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
            device_name: "Legacy GPU".to_string(),
        }]);
        assert_eq!(v12.status, VulkanStatus::Available);
        assert_eq!(v12.recommended_dxvk, None);
    }

    #[test]
    fn zero_hardware_devices_returns_vulkan_unavailable() {
        let only_cpu = evaluate_probed_devices(&[ProbedDeviceInfo {
            api_version: vk_make_api_version(1, 4, 0),
            device_type: VK_PHYSICAL_DEVICE_TYPE_CPU,
            device_name: "SwiftShader".to_string(),
        }]);
        assert_eq!(only_cpu.status, VulkanStatus::VulkanUnavailable);
        assert_eq!(only_cpu.recommended_dxvk, None);
        assert_eq!(only_cpu.gpu_name, None);

        let empty = evaluate_probed_devices(&[]);
        assert_eq!(empty.status, VulkanStatus::VulkanUnavailable);
        assert_eq!(empty.recommended_dxvk, None);
    }

    #[test]
    fn live_probe_never_panics() {
        let res = probe_vulkan_live();
        assert!(matches!(
            res.status,
            VulkanStatus::Available | VulkanStatus::VulkanUnavailable
        ));
    }
}
