import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/tauri";
import { convertFileSrc } from "@tauri-apps/api/tauri";
import { PhotoSummary } from "../types/photo";
import { PhotoDetailModal } from "./PhotoDetailModal";

export function PhotoGrid() {
  const [photos, setPhotos] = useState<PhotoSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selectedPhoto, setSelectedPhoto] = useState<PhotoSummary | null>(null);
  const [regenerating, setRegenerating] = useState(false);

  useEffect(() => {
    loadPhotos();
  }, []);

  const loadPhotos = async () => {
    try {
      setLoading(true);
      setError(null);
      const result = await invoke<PhotoSummary[]>("get_photos", {
        limit: 100,
      });
      console.log("Loaded photos:", result);
      setPhotos(result);
    } catch (err) {
      console.error("Failed to load photos:", err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const regenerateThumbnails = async () => {
    try {
      setRegenerating(true);
      const count = await invoke<number>("regenerate_all_thumbnails");
      alert(`${count} 個のサムネイルを生成しました`);
      // Reload photos to show thumbnails
      await loadPhotos();
    } catch (err) {
      console.error("Failed to regenerate thumbnails:", err);
      alert(`サムネイル生成エラー: ${err}`);
    } finally {
      setRegenerating(false);
    }
  };

  const getImageSrc = (photo: PhotoSummary): string => {
    // サムネイルがあればサムネイルを使用、なければオリジナル
    const path = photo.thumbnail_path || photo.filepath;
    const src = convertFileSrc(path);
    console.log("Image path:", path, "-> converted:", src);
    return src;
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center h-64">
        <div className="text-lg text-muted-foreground">読み込み中...</div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex items-center justify-center h-64">
        <div className="text-lg text-destructive">エラー: {error}</div>
      </div>
    );
  }

  if (photos.length === 0) {
    return (
      <div className="flex items-center justify-center h-64">
        <div className="text-lg text-muted-foreground">
          写真が見つかりません
        </div>
      </div>
    );
  }

  return (
    <>
      <div className="p-4">
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-xl font-semibold">
            {photos.length} 枚の写真
          </h2>
          <button
            onClick={regenerateThumbnails}
            disabled={regenerating}
            className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded-lg disabled:opacity-50 disabled:cursor-not-allowed"
          >
            {regenerating ? "生成中..." : "サムネイル再生成"}
          </button>
        </div>

        <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-4">
          {photos.map((photo) => (
            <div
              key={photo.id}
              className="group relative aspect-square overflow-hidden rounded-lg bg-muted cursor-pointer hover:ring-2 hover:ring-primary transition-all"
              onClick={() => setSelectedPhoto(photo)}
            >
              <img
                src={getImageSrc(photo)}
                alt={photo.filename}
                className="w-full h-full object-cover group-hover:scale-105 transition-transform"
                loading="lazy"
                onError={(e) => {
                  console.error("Failed to load image:", photo.filepath, photo.thumbnail_path);
                  e.currentTarget.style.display = "none";
                }}
              />
              <div className="absolute inset-0 bg-gradient-to-t from-black/60 via-transparent to-transparent opacity-0 group-hover:opacity-100 transition-opacity">
                <div className="absolute bottom-0 left-0 right-0 p-2">
                  <div className="text-white text-xs truncate font-medium">
                    {photo.filename}
                  </div>
                  <div className="text-white/80 text-xs">
                    {new Date(photo.taken_at).toLocaleDateString("ja-JP")}
                  </div>
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>

      {selectedPhoto && (
        <PhotoDetailModal
          photo={selectedPhoto}
          onClose={() => setSelectedPhoto(null)}
        />
      )}
    </>
  );
}
