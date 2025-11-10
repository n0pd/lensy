export interface PhotoSummary {
  id: number;
  filename: string;
  filepath: string;
  taken_at: string;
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
