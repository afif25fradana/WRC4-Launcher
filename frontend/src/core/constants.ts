import type { DxvkSettings, GameTweaksConfig, ViewId, Wrc4Config } from "../ipc/types.ts";

export const VIEW_TITLES: Readonly<Record<ViewId, string>> = Object.freeze({
  play: "Play",
  video: "Video & Audio",
  mods: "Mods",
  tweaks: "Tweaks",
  system: "System",
});

export const DEFAULT_GAME_TWEAKS: Readonly<GameTweaksConfig> = Object.freeze({
  skipIntro: false,
  disableBloom: false,
  disableDof: false,
  disableMotionBlur: false,
  disableLensFlare: false,
  disableVignetting: false,
  shadowQuality: "Stock",
  disableWaterDrops: false,
  cleanCar: false,
  disableGroundGrass: false,
  reflectionsQuality: "Stock",
  cockpitFov: "Stock",
  cockpitHeadInertia: "Stock",
});

export const DEFAULT_WRC4_CONFIG: Readonly<Wrc4Config> = Object.freeze({
  languageId: 1,
  videoDeviceId: 0,
  wideScreen: true,
  windowed: false,
  tripleMonitor: false,
  vSync: false,
  multisampleQuality: 0,
  width: 800,
  height: 600,
  refreshRate: 60,
  audioDeviceId: 0,
  voices: 32,
  mute: false,
  speakers: "Stereo",
});

export const DEFAULT_DXVK_SETTINGS: Readonly<DxvkSettings> = Object.freeze({
  maxFrameRate: 60,
  presentInterval: 1,
  dpiAware: true,
  allowFse: false,
  enableGraphicsPipelineLibrary: "Auto",
  samplerAnisotropy: -1,
});

export const MIX_TARGET_LABELS: Readonly<Record<string, string>> = Object.freeze({
  "cars.mix": "Car models & liveries",
  "carselection.mix": "Car showroom assets",
  "cockpits.mix": "Interior cockpit views",
  "data.mix": "Game config, UI rules & visual tweaks",
  "driver.mix": "Driver & co-driver models",
  "gfx.mix": "Shared graphics & shaders",
  "gfxpak.mix": "Packed visual assets",
  "media.mix": "Media & gallery assets",
  "menu.mix": "2D menus & HUD",
  "menu3d.mix": "3D menu backgrounds",
  "movies.mix": "Intro & cutscene videos",
  "music.mix": "Soundtrack & menu music",
  "office.mix": "Career office scene",
  "podium.mix": "Podium celebration scene",
  "servicepark.mix": "Service park environment",
  "sfx.mix": "Engine & sound effects",
  "tracks\\alsace.mix": "Rallye de France - Alsace",
  "tracks\\argentina.mix": "Rally Argentina",
  "tracks\\australia.mix": "Rally Australia",
  "tracks\\finland.mix": "Rally Finland",
  "tracks\\germany.mix": "Rallye Deutschland",
  "tracks\\greece.mix": "Acropolis Rally (Greece)",
  "tracks\\mexico.mix": "Rally Mexico",
  "tracks\\montecarlo.mix": "Rallye Monte-Carlo",
  "tracks\\portugal.mix": "Rally de Portugal",
  "tracks\\sardinia.mix": "Rally Italia Sardegna",
  "tracks\\spain.mix": "Rally de España",
  "tracks\\sweden.mix": "Rally Sweden",
  "tracks\\wales.mix": "Wales Rally GB",
});

export const U32_MAX = 4294967295;
