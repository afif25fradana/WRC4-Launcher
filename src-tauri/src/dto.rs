use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameDirSource {
    RegistryVdf,
    Manual,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentStatus {
    pub game_dir: Option<String>,
    pub game_dir_source: GameDirSource,
    pub config_path: String,
    pub config_exists: bool,
    pub config_is_read_only: bool,
    pub steam_running: bool,
    pub steam_cloud_active: bool,
    pub steam_cloud_warning: Option<String>,
    #[serde(default)]
    pub post_launch_behavior: PostLaunchBehavior,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wrc4Config {
    pub language_id: u32,
    pub video_device_id: u32,
    pub wide_screen: bool,
    pub windowed: bool,
    pub triple_monitor: bool,
    pub v_sync: bool,
    pub multisample_quality: u32,
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub audio_device_id: u32,
    pub voices: u32,
    pub mute: bool,
    pub speakers: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSaveResult {
    pub backup_created: bool,
    pub baseline_backup_created: bool,
    pub is_read_only: bool,
    pub read_only_warning: Option<String>,
    pub steam_cloud_warning: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DxvkVersionId {
    V3_2,
    V2_7_1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GraphicsPipelineLibraryMode {
    #[default]
    Auto,
    True,
    False,
}

fn default_sampler_anisotropy() -> i32 {
    -1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DxvkSettings {
    pub max_frame_rate: u32,
    pub present_interval: i32,
    pub dpi_aware: bool,
    pub allow_fse: bool,
    pub enable_graphics_pipeline_library: GraphicsPipelineLibraryMode,
    #[serde(default = "default_sampler_anisotropy")]
    pub sampler_anisotropy: i32,
}

impl Default for DxvkSettings {
    fn default() -> Self {
        Self {
            max_frame_rate: 60,
            present_interval: 1,
            dpi_aware: true,
            allow_fse: false,
            enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::Auto,
            sampler_anisotropy: default_sampler_anisotropy(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActiveWrapper {
    None,
    Dxvk { version: DxvkVersionId },
    DgVoodoo2,
    UnknownExternalD3d9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VulkanStatus {
    Available,
    VulkanUnavailable,
    ProbeFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DxvkHudPreset {
    #[default]
    Off,
    FpsGpu,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedGpu {
    pub device_name: String,
    pub device_uuid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VulkanGpuInfo {
    pub device_name: String,
    pub api_version: String,
    pub device_uuid: Option<String>,
    pub is_discrete: bool,
    pub name_ambiguous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherOpenTarget {
    GameDir,
    ConfigDir,
    DxvkLog,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsStatus {
    pub vulkan_status: VulkanStatus,
    pub vulkan_api_version: Option<String>,
    pub gpu_name: Option<String>,
    pub recommended_dxvk: Option<DxvkVersionId>,
    pub active_wrapper: ActiveWrapper,
    pub steam_overlay_warning: bool,
    pub dxvk_config: Option<DxvkSettings>,
    pub gpus: Vec<VulkanGpuInfo>,
    pub selected_gpu: Option<SelectedGpu>,
    pub dxvk_hud: DxvkHudPreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirewallState {
    Enabled,
    Disabled,
    UnknownRequiresElevation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallStatus {
    pub state: FirewallState,
    pub rules_found: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AffinityMode {
    #[default]
    Default,
    SoftPCores,
    HardPCoresCap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefaultAffinityMode {
    SoftCpuSets,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuTopology {
    pub is_hybrid: bool,
    pub logical_count: u32,
    pub p_core_count: u32,
    pub e_core_count: u32,
    pub default_mode: DefaultAffinityMode,
    pub hard_cap_supported: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AsiInstallState {
    NotInstalled,
    InstalledManaged,
    UnknownExternalVersionDll,
    ManifestWithoutDll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsiStatus {
    pub state: AsiInstallState,
    pub embedded_available: bool,
    pub skip_stock_dialog: bool,
    pub deployed_sha256: Option<String>,
    pub backup_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub pid: u32,
    pub affinity_applied: AffinityMode,
    pub steam_app_id_injected: bool,
    #[serde(default)]
    pub dialog_skip_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeployMode {
    Hardlink,
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagingEntry {
    pub relative_path: String,
    pub deploy_mode: DeployMode,
    pub vanilla_sha256: String,
    pub deployed_sha256: String,
    pub backup_rel_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagingStatus {
    pub staging_dir: String,
    pub backup_dir: String,
    pub allowlisted_targets: Vec<String>,
    pub entries: Vec<StagingEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PostLaunchBehavior {
    #[default]
    KeepOpen,
    Minimize,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnapshotInfo {
    pub id: String,
    pub label: String,
    pub created_at_utc: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnapshotStatus {
    pub live_save_dir: String,
    pub snapshots_dir: String,
    pub live_file_count: usize,
    pub live_total_bytes: u64,
    pub steam_cloud_active: bool,
    pub steam_cloud_warning: Option<String>,
    pub snapshots: Vec<SaveSnapshotInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShadowQualityPreset {
    Off,
    Low,
    #[default]
    Stock,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CockpitFovPreset {
    #[default]
    Stock,
    Wide,
    ExtraWide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CockpitHeadInertiaPreset {
    #[default]
    Stock,
    Dynamic,
    Aggressive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReflectionsQualityPreset {
    #[default]
    Stock,
    Performance,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameTweaksConfig {
    pub skip_intro: bool,
    pub disable_bloom: bool,
    pub disable_dof: bool,
    pub disable_motion_blur: bool,
    pub disable_lens_flare: bool,
    pub disable_vignetting: bool,
    pub shadow_quality: ShadowQualityPreset,
    pub disable_water_drops: bool,
    pub clean_car: bool,
    pub cockpit_fov: CockpitFovPreset,
    pub cockpit_head_inertia: CockpitHeadInertiaPreset,
    pub reflections_quality: ReflectionsQualityPreset,
    pub disable_ground_grass: bool,
}

impl GameTweaksConfig {
    pub fn normalized(mut self) -> Self {
        if self.disable_motion_blur {
            self.disable_bloom = true;
        }
        self
    }

    pub fn is_vanilla(&self) -> bool {
        !self.skip_intro
            && !self.disable_bloom
            && !self.disable_dof
            && !self.disable_motion_blur
            && !self.disable_lens_flare
            && !self.disable_vignetting
            && self.shadow_quality == ShadowQualityPreset::Stock
            && !self.disable_water_drops
            && !self.clean_car
            && self.cockpit_fov == CockpitFovPreset::Stock
            && self.cockpit_head_inertia == CockpitHeadInertiaPreset::Stock
            && self.reflections_quality == ReflectionsQualityPreset::Stock
            && !self.disable_ground_grass
    }

    pub fn active_count(&self) -> usize {
        usize::from(self.skip_intro)
            + usize::from(self.disable_bloom)
            + usize::from(self.disable_dof)
            + usize::from(self.disable_motion_blur)
            + usize::from(self.disable_lens_flare)
            + usize::from(self.disable_vignetting)
            + usize::from(self.shadow_quality != ShadowQualityPreset::Stock)
            + usize::from(self.disable_water_drops)
            + usize::from(self.clean_car)
            + usize::from(self.cockpit_fov != CockpitFovPreset::Stock)
            + usize::from(self.cockpit_head_inertia != CockpitHeadInertiaPreset::Stock)
            + usize::from(self.reflections_quality != ReflectionsQualityPreset::Stock)
            + usize::from(self.disable_ground_grass)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataMixBaseSource {
    Vanilla,
    StagedMod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataMixLiveState {
    Vanilla,
    Tweaked,
    StagedModOnly,
    DriftedResetToVanilla,
    DriftedUnknownExternal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTweaksStatus {
    pub applied_tweaks: GameTweaksConfig,
    pub has_active_tweaks: bool,
    pub base_source: DataMixBaseSource,
    pub live_state: DataMixLiveState,
    pub live_sha256: Option<String>,
    pub expected_sha256: Option<String>,
    pub deploy_mode: Option<DeployMode>,
    pub vanilla_backup_exists: bool,
    pub composed_path: String,
    pub manifest_path: String,
    pub sha_data_mix_warning: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dxvk_settings_defaults_match_spec() {
        let defaults = DxvkSettings::default();
        let val = serde_json::to_value(defaults).expect("serialize DxvkSettings");
        assert_eq!(
            val,
            json!({
                "maxFrameRate": 60,
                "presentInterval": 1,
                "dpiAware": true,
                "allowFse": false,
                "enableGraphicsPipelineLibrary": "Auto",
                "samplerAnisotropy": -1
            })
        );

        let legacy: DxvkSettings = serde_json::from_str(
            r#"{"maxFrameRate":120,"presentInterval":0,"dpiAware":false,"allowFse":true,"enableGraphicsPipelineLibrary":"True"}"#,
        )
        .expect("deserialize legacy DxvkSettings without samplerAnisotropy");
        assert_eq!(legacy.sampler_anisotropy, -1);
    }

    #[test]
    fn enum_variants_serialize_to_exact_contract_strings() {
        assert_eq!(
            serde_json::to_value(GameDirSource::RegistryVdf).expect("serialize"),
            json!("RegistryVdf")
        );
        assert_eq!(
            serde_json::to_value(GameDirSource::Manual).expect("serialize"),
            json!("Manual")
        );
        assert_eq!(
            serde_json::to_value(GameDirSource::NotFound).expect("serialize"),
            json!("NotFound")
        );

        assert_eq!(
            serde_json::to_value(DxvkVersionId::V3_2).expect("serialize"),
            json!("V3_2")
        );
        assert_eq!(
            serde_json::to_value(DxvkVersionId::V2_7_1).expect("serialize"),
            json!("V2_7_1")
        );

        assert_eq!(
            serde_json::to_value(ActiveWrapper::None).expect("serialize"),
            json!("None")
        );
        assert_eq!(
            serde_json::to_value(ActiveWrapper::Dxvk {
                version: DxvkVersionId::V2_7_1
            })
            .expect("serialize"),
            json!({ "Dxvk": { "version": "V2_7_1" } })
        );
        assert_eq!(
            serde_json::to_value(ActiveWrapper::DgVoodoo2).expect("serialize"),
            json!("DgVoodoo2")
        );
        assert_eq!(
            serde_json::to_value(ActiveWrapper::UnknownExternalD3d9).expect("serialize"),
            json!("UnknownExternalD3d9")
        );

        assert_eq!(
            serde_json::to_value(VulkanStatus::Available).expect("serialize"),
            json!("Available")
        );
        assert_eq!(
            serde_json::to_value(VulkanStatus::VulkanUnavailable).expect("serialize"),
            json!("VulkanUnavailable")
        );
        assert_eq!(
            serde_json::to_value(VulkanStatus::ProbeFailed).expect("serialize"),
            json!("ProbeFailed")
        );

        assert_eq!(
            serde_json::to_value(FirewallState::UnknownRequiresElevation).expect("serialize"),
            json!("UnknownRequiresElevation")
        );
        assert_eq!(
            serde_json::to_value(AffinityMode::HardPCoresCap).expect("serialize"),
            json!("HardPCoresCap")
        );
        assert_eq!(
            serde_json::to_value(DefaultAffinityMode::SoftCpuSets).expect("serialize"),
            json!("SoftCpuSets")
        );
        assert_eq!(
            serde_json::to_value(DeployMode::Hardlink).expect("serialize"),
            json!("Hardlink")
        );
    }

    #[test]
    fn all_dto_structs_serialize_with_exact_camel_case_keys() {
        let env_status = EnvironmentStatus {
            game_dir: Some(r"C:\Games\WRC 4".to_string()),
            game_dir_source: GameDirSource::RegistryVdf,
            config_path: r"C:\Users\Test\AppData\Roaming\Milestone\WRC4\Config.ini".to_string(),
            config_exists: true,
            config_is_read_only: false,
            steam_running: true,
            steam_cloud_active: false,
            steam_cloud_warning: None,
            post_launch_behavior: PostLaunchBehavior::Minimize,
        };
        assert_eq!(
            serde_json::to_value(env_status).expect("serialize EnvironmentStatus"),
            json!({
                "gameDir": r"C:\Games\WRC 4",
                "gameDirSource": "RegistryVdf",
                "configPath": r"C:\Users\Test\AppData\Roaming\Milestone\WRC4\Config.ini",
                "configExists": true,
                "configIsReadOnly": false,
                "steamRunning": true,
                "steamCloudActive": false,
                "steamCloudWarning": null,
                "postLaunchBehavior": "Minimize"
            })
        );

        let snapshot_status = SaveSnapshotStatus {
            live_save_dir: r"C:\Users\Test\AppData\Roaming\Milestone\WRC4".to_string(),
            snapshots_dir: r"C:\Users\Test\AppData\Roaming\WRC4-Launcher\save_snapshots"
                .to_string(),
            live_file_count: 2,
            live_total_bytes: 1024,
            steam_cloud_active: true,
            steam_cloud_warning: Some("Cloud active".to_string()),
            snapshots: vec![SaveSnapshotInfo {
                id: "20261207-131542-pre-mod".to_string(),
                label: "Pre-mod backup".to_string(),
                created_at_utc: "2026-12-07T13:15:42Z".to_string(),
                file_count: 2,
                total_bytes: 1024,
            }],
        };
        assert_eq!(
            serde_json::to_value(snapshot_status).expect("serialize SaveSnapshotStatus"),
            json!({
                "liveSaveDir": r"C:\Users\Test\AppData\Roaming\Milestone\WRC4",
                "snapshotsDir": r"C:\Users\Test\AppData\Roaming\WRC4-Launcher\save_snapshots",
                "liveFileCount": 2,
                "liveTotalBytes": 1024,
                "steamCloudActive": true,
                "steamCloudWarning": "Cloud active",
                "snapshots": [{
                    "id": "20261207-131542-pre-mod",
                    "label": "Pre-mod backup",
                    "createdAtUtc": "2026-12-07T13:15:42Z",
                    "fileCount": 2,
                    "totalBytes": 1024
                }]
            })
        );

        let wrc4_cfg = Wrc4Config {
            language_id: 9,
            video_device_id: 0,
            wide_screen: true,
            windowed: false,
            triple_monitor: false,
            v_sync: true,
            multisample_quality: 4,
            width: 1920,
            height: 1080,
            refresh_rate: 60,
            audio_device_id: 0,
            voices: 32,
            mute: false,
            speakers: "Stereo".to_string(),
        };
        assert_eq!(
            serde_json::to_value(wrc4_cfg).expect("serialize Wrc4Config"),
            json!({
                "languageId": 9,
                "videoDeviceId": 0,
                "wideScreen": true,
                "windowed": false,
                "tripleMonitor": false,
                "vSync": true,
                "multisampleQuality": 4,
                "width": 1920,
                "height": 1080,
                "refreshRate": 60,
                "audioDeviceId": 0,
                "voices": 32,
                "mute": false,
                "speakers": "Stereo"
            })
        );

        let save_result = ConfigSaveResult {
            backup_created: true,
            baseline_backup_created: true,
            is_read_only: true,
            read_only_warning: Some("CANNOTSAVECONFIG".to_string()),
            steam_cloud_warning: None,
        };
        assert_eq!(
            serde_json::to_value(save_result).expect("serialize ConfigSaveResult"),
            json!({
                "backupCreated": true,
                "baselineBackupCreated": true,
                "isReadOnly": true,
                "readOnlyWarning": "CANNOTSAVECONFIG",
                "steamCloudWarning": null
            })
        );

        let gfx_status = GraphicsStatus {
            vulkan_status: VulkanStatus::Available,
            vulkan_api_version: Some("1.3.280".to_string()),
            gpu_name: Some("Test GPU".to_string()),
            recommended_dxvk: Some(DxvkVersionId::V2_7_1),
            active_wrapper: ActiveWrapper::Dxvk {
                version: DxvkVersionId::V2_7_1,
            },
            steam_overlay_warning: true,
            dxvk_config: None,
            gpus: Vec::new(),
            selected_gpu: None,
            dxvk_hud: DxvkHudPreset::Off,
        };
        assert_eq!(
            serde_json::to_value(gfx_status).expect("serialize GraphicsStatus"),
            json!({
                "vulkanStatus": "Available",
                "vulkanApiVersion": "1.3.280",
                "gpuName": "Test GPU",
                "recommendedDxvk": "V2_7_1",
                "activeWrapper": { "Dxvk": { "version": "V2_7_1" } },
                "steamOverlayWarning": true,
                "dxvkConfig": null,
                "gpus": [],
                "selectedGpu": null,
                "dxvkHud": "Off"
            })
        );

        let fw_status = FirewallStatus {
            state: FirewallState::Enabled,
            rules_found: vec!["WRC4-Launcher Outbound Block (WRC4.exe)".to_string()],
        };
        assert_eq!(
            serde_json::to_value(fw_status).expect("serialize FirewallStatus"),
            json!({
                "state": "Enabled",
                "rulesFound": ["WRC4-Launcher Outbound Block (WRC4.exe)"]
            })
        );

        let cpu = CpuTopology {
            is_hybrid: true,
            logical_count: 20,
            p_core_count: 12,
            e_core_count: 8,
            default_mode: DefaultAffinityMode::SoftCpuSets,
            hard_cap_supported: true,
        };
        assert_eq!(
            serde_json::to_value(cpu).expect("serialize CpuTopology"),
            json!({
                "isHybrid": true,
                "logicalCount": 20,
                "pCoreCount": 12,
                "eCoreCount": 8,
                "defaultMode": "SoftCpuSets",
                "hardCapSupported": true
            })
        );

        let launch = LaunchResult {
            pid: 4242,
            affinity_applied: AffinityMode::SoftPCores,
            steam_app_id_injected: true,
            dialog_skip_active: true,
        };
        assert_eq!(
            serde_json::to_value(launch).expect("serialize LaunchResult"),
            json!({
                "pid": 4242,
                "affinityApplied": "SoftPCores",
                "steamAppIdInjected": true,
                "dialogSkipActive": true
            })
        );

        let asi_status = AsiStatus {
            state: AsiInstallState::InstalledManaged,
            embedded_available: true,
            skip_stock_dialog: true,
            deployed_sha256: Some("abc123".to_string()),
            backup_exists: false,
        };
        assert_eq!(
            serde_json::to_value(asi_status).expect("serialize AsiStatus"),
            json!({
                "state": "InstalledManaged",
                "embeddedAvailable": true,
                "skipStockDialog": true,
                "deployedSha256": "abc123",
                "backupExists": false
            })
        );

        let staging = StagingStatus {
            staging_dir: r"C:\Games\WRC 4\_wrc4_launcher\staging".to_string(),
            backup_dir: r"C:\Games\WRC 4\_wrc4_launcher\vanilla_backup".to_string(),
            allowlisted_targets: vec!["Data.mix".to_string()],
            entries: vec![StagingEntry {
                relative_path: "Data.mix".to_string(),
                deploy_mode: DeployMode::Hardlink,
                vanilla_sha256: "13851f8c190e7e9cb2abb660264e0374d62bf9b5d99fcb802139ff043927a83e"
                    .to_string(),
                deployed_sha256: "0000000000000000000000000000000000000000000000000000000000000000"
                    .to_string(),
                backup_rel_path: "Data.mix.vanilla".to_string(),
            }],
        };
        assert_eq!(
            serde_json::to_value(staging).expect("serialize StagingStatus"),
            json!({
                "stagingDir": r"C:\Games\WRC 4\_wrc4_launcher\staging",
                "backupDir": r"C:\Games\WRC 4\_wrc4_launcher\vanilla_backup",
                "allowlistedTargets": ["Data.mix"],
                "entries": [{
                    "relativePath": "Data.mix",
                    "deployMode": "Hardlink",
                    "vanillaSha256": "13851f8c190e7e9cb2abb660264e0374d62bf9b5d99fcb802139ff043927a83e",
                    "deployedSha256": "0000000000000000000000000000000000000000000000000000000000000000",
                    "backupRelPath": "Data.mix.vanilla"
                }]
            })
        );

        let tweaks_status = GameTweaksStatus {
            applied_tweaks: GameTweaksConfig {
                skip_intro: true,
                shadow_quality: ShadowQualityPreset::Off,
                clean_car: true,
                ..GameTweaksConfig::default()
            },
            has_active_tweaks: true,
            base_source: DataMixBaseSource::StagedMod,
            live_state: DataMixLiveState::Tweaked,
            live_sha256: Some("aaaa".to_string()),
            expected_sha256: Some("aaaa".to_string()),
            deploy_mode: Some(DeployMode::Hardlink),
            vanilla_backup_exists: true,
            composed_path: r"C:\Games\WRC 4\_wrc4_launcher\tweaks\Data.mix.composed".to_string(),
            manifest_path: r"C:\Games\WRC 4\_wrc4_launcher\tweaks_manifest.json".to_string(),
            sha_data_mix_warning: true,
        };
        assert_eq!(
            serde_json::to_value(tweaks_status).expect("serialize GameTweaksStatus"),
            json!({
                "appliedTweaks": {
                    "skipIntro": true,
                    "disableBloom": false,
                    "disableDof": false,
                    "disableMotionBlur": false,
                    "disableLensFlare": false,
                    "disableVignetting": false,
                    "shadowQuality": "Off",
                    "disableWaterDrops": false,
                    "cleanCar": true,
                    "cockpitFov": "Stock",
                    "cockpitHeadInertia": "Stock",
                    "reflectionsQuality": "Stock",
                    "disableGroundGrass": false
                },
                "hasActiveTweaks": true,
                "baseSource": "StagedMod",
                "liveState": "Tweaked",
                "liveSha256": "aaaa",
                "expectedSha256": "aaaa",
                "deployMode": "Hardlink",
                "vanillaBackupExists": true,
                "composedPath": r"C:\Games\WRC 4\_wrc4_launcher\tweaks\Data.mix.composed",
                "manifestPath": r"C:\Games\WRC 4\_wrc4_launcher\tweaks_manifest.json",
                "shaDataMixWarning": true
            })
        );
    }

    #[test]
    fn game_tweaks_config_defaults_and_partial_deserialization() {
        let def = GameTweaksConfig::default();
        assert!(def.is_vanilla());
        assert_eq!(def.active_count(), 0);
        assert_eq!(def.shadow_quality, ShadowQualityPreset::Stock);

        let partial: GameTweaksConfig = serde_json::from_str(r#"{"skipIntro":true}"#)
            .expect("deserialize partial GameTweaksConfig");
        assert!(!partial.is_vanilla());
        assert_eq!(partial.active_count(), 1);
        assert_eq!(partial.shadow_quality, ShadowQualityPreset::Stock);
        assert!(!partial.disable_bloom);

        for (preset, expected) in [
            (ShadowQualityPreset::Off, "Off"),
            (ShadowQualityPreset::Low, "Low"),
            (ShadowQualityPreset::Stock, "Stock"),
            (ShadowQualityPreset::High, "High"),
        ] {
            assert_eq!(
                serde_json::to_value(preset).expect("preset"),
                json!(expected)
            );
        }

        for (state, expected) in [
            (DataMixLiveState::Vanilla, "Vanilla"),
            (DataMixLiveState::Tweaked, "Tweaked"),
            (DataMixLiveState::StagedModOnly, "StagedModOnly"),
            (
                DataMixLiveState::DriftedResetToVanilla,
                "DriftedResetToVanilla",
            ),
            (
                DataMixLiveState::DriftedUnknownExternal,
                "DriftedUnknownExternal",
            ),
        ] {
            assert_eq!(
                serde_json::to_value(state).expect("liveState"),
                json!(expected)
            );
        }
    }

    #[test]
    fn game_tweaks_config_13_key_round_trip_and_individual_field_toggles() {
        let full = GameTweaksConfig {
            skip_intro: true,
            disable_bloom: true,
            disable_dof: true,
            disable_motion_blur: true,
            disable_lens_flare: true,
            disable_vignetting: true,
            shadow_quality: ShadowQualityPreset::High,
            disable_water_drops: true,
            clean_car: true,
            cockpit_fov: CockpitFovPreset::ExtraWide,
            cockpit_head_inertia: CockpitHeadInertiaPreset::Dynamic,
            reflections_quality: ReflectionsQualityPreset::Performance,
            disable_ground_grass: true,
        };
        let serialized = serde_json::to_value(&full).expect("serialize 13-key GameTweaksConfig");
        assert_eq!(
            serialized,
            json!({
                "skipIntro": true,
                "disableBloom": true,
                "disableDof": true,
                "disableMotionBlur": true,
                "disableLensFlare": true,
                "disableVignetting": true,
                "shadowQuality": "High",
                "disableWaterDrops": true,
                "cleanCar": true,
                "cockpitFov": "ExtraWide",
                "cockpitHeadInertia": "Dynamic",
                "reflectionsQuality": "Performance",
                "disableGroundGrass": true
            })
        );
        let roundtrip: GameTweaksConfig =
            serde_json::from_value(serialized).expect("deserialize 13-key GameTweaksConfig");
        assert_eq!(roundtrip, full);
        assert!(!roundtrip.is_vanilla());
        assert_eq!(roundtrip.active_count(), 13);

        for (preset, expected) in [
            (CockpitFovPreset::Stock, "Stock"),
            (CockpitFovPreset::Wide, "Wide"),
            (CockpitFovPreset::ExtraWide, "ExtraWide"),
        ] {
            assert_eq!(
                serde_json::to_value(preset).expect("fov preset"),
                json!(expected)
            );
        }
        for (preset, expected) in [
            (CockpitHeadInertiaPreset::Stock, "Stock"),
            (CockpitHeadInertiaPreset::Dynamic, "Dynamic"),
            (CockpitHeadInertiaPreset::Aggressive, "Aggressive"),
        ] {
            let val = serde_json::to_value(preset).expect("inertia preset");
            assert_eq!(val, json!(expected));
            let decoded: CockpitHeadInertiaPreset =
                serde_json::from_value(val).expect("roundtrip inertia preset");
            assert_eq!(decoded, preset);
        }
        let aggressive_cfg: GameTweaksConfig =
            serde_json::from_str(r#"{"cockpitHeadInertia":"Aggressive"}"#)
                .expect("deserialize Aggressive cockpitHeadInertia");
        assert_eq!(
            aggressive_cfg.cockpit_head_inertia,
            CockpitHeadInertiaPreset::Aggressive
        );
        assert!(!aggressive_cfg.is_vanilla());
        assert_eq!(aggressive_cfg.active_count(), 1);
        for (preset, expected) in [
            (ReflectionsQualityPreset::Stock, "Stock"),
            (ReflectionsQualityPreset::Performance, "Performance"),
        ] {
            assert_eq!(
                serde_json::to_value(preset).expect("reflections preset"),
                json!(expected)
            );
        }

        type ToggleCase = (&'static str, fn(&mut GameTweaksConfig));
        let single_field_cases: [ToggleCase; 13] = [
            ("skip_intro", |c| c.skip_intro = true),
            ("disable_bloom", |c| c.disable_bloom = true),
            ("disable_dof", |c| c.disable_dof = true),
            ("disable_motion_blur", |c| c.disable_motion_blur = true),
            ("disable_lens_flare", |c| c.disable_lens_flare = true),
            ("disable_vignetting", |c| c.disable_vignetting = true),
            ("shadow_quality", |c| {
                c.shadow_quality = ShadowQualityPreset::Low;
            }),
            ("disable_water_drops", |c| c.disable_water_drops = true),
            ("clean_car", |c| c.clean_car = true),
            ("cockpit_fov", |c| c.cockpit_fov = CockpitFovPreset::Wide),
            ("cockpit_head_inertia", |c| {
                c.cockpit_head_inertia = CockpitHeadInertiaPreset::Dynamic;
            }),
            ("reflections_quality", |c| {
                c.reflections_quality = ReflectionsQualityPreset::Performance;
            }),
            ("disable_ground_grass", |c| c.disable_ground_grass = true),
        ];

        for (name, toggle) in single_field_cases {
            let mut cfg = GameTweaksConfig::default();
            toggle(&mut cfg);
            assert!(!cfg.is_vanilla(), "{name} must make config non-vanilla");
            assert_eq!(
                cfg.active_count(),
                1,
                "{name} must contribute exactly 1 to active_count()"
            );
        }
    }
}
