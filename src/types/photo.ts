export interface PhotoSummary {
  id: number;
  filename: string;
  filepath: string;
  taken_at: string;
  preview_path: string | null;
  thumbnail_path: string | null;
  metadata: {
    filesize: number | null;
    width: number | null;
    height: number | null;
  };
  normalized: any;
  ranges: any;
  computed: any;
  settings: any;
  created_at: string;
  updated_at: string;
}

export interface PhotoDetail {
  photo: PhotoSummary;
  tags: Array<{
    id: number;
    name: string;
    color: string;
    created_at: string;
  }>;
}

export interface ScanResult {
  ingested_count: number;
}

export interface CleanupResult {
  removed_count: number;
}

export interface ScanProgress {
  phase: 'scanning' | 'ingesting' | 'thumbnails' | 'complete';
  current: number;
  total: number;
  message: string;
}

export interface PhotoStats {
  total_count: number;
  total_size: number;
  recent_count: number;
  thumbnail_count: number;
}

export interface PhotosResponse {
  photos: PhotoSummary[];
  total_count: number;
  has_more: boolean;
}

export interface RepairResult {
  missing_preview: number;
  missing_thumbnail: number;
  corrupted_preview: number;
  corrupted_thumbnail: number;
  repaired_preview: number;
  repaired_thumbnail: number;
}
