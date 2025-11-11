export interface AppConfig {
  version: string;
  paths: PathsConfig;
  osc: OscConfig;
  thumbnail: ThumbnailConfig;
  ui: UiConfig;
  monitoring: MonitoringConfig;
  performance: PerformanceConfig;
}

export interface PathsConfig {
  vrchat_photos: string;
  vrchat_log: string;
  database: string;
}

export interface OscConfig {
  enabled: boolean;
  port: number;
  address: string;
}

export interface ThumbnailConfig {
  size: [number, number];
  quality: number;
  format: string;
  cache_enabled: boolean;
}

export interface UiConfig {
  theme: string;
  grid_columns: string;
  thumbnail_size: string;
  show_metadata_overlay: boolean;
}

export interface MonitoringConfig {
  auto_start: boolean;
  scan_on_startup: boolean;
  initial_scan_completed: boolean;
  watch_log_file: boolean;
}

export interface PerformanceConfig {
  max_thumbnail_cache_mb: number;
  concurrent_thumbnail_generation: number;
}
