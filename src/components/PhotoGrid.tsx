import { useState, useEffect, useMemo, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/tauri";
import { convertFileSrc } from "@tauri-apps/api/tauri";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import {
  ArrowUpDown,
  Calendar,
  Image as ImageIcon,
  HardDrive,
  TrendingUp,
  Grid3x3,
  Settings as SettingsIcon,
} from "lucide-react";
import { PhotoSummary, PhotoStats, PhotosResponse } from "../types/photo";
import { PhotoDetailModal } from "./PhotoDetailModal";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Progress } from "./ui/progress";
import { Card, CardContent, CardHeader, CardTitle } from "./ui/card";
import { Separator } from "./ui/separator";
import { ScrollArea } from "./ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "./ui/select";

type SortOrder = "newest" | "oldest" | "filename";
type GridDensity = "compact" | "normal" | "comfortable";

/**
 * Main photo grid component displaying VRChat screenshots.
 * 
 * Features:
 * - Paginated photo loading with infinite scroll
 * - Real-time thumbnail generation with event listeners
 * - Filtering by date range
 * - Sorting (newest, oldest, filename)
 * - Grid density adjustment
 * - Photo statistics display
 * - Detail modal for individual photos
 */
export function PhotoGrid() {
  const [photos, setPhotos] = useState<PhotoSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selectedPhoto, setSelectedPhoto] = useState<PhotoSummary | null>(null);
  const [selectedPhotoIndex, setSelectedPhotoIndex] = useState<number>(-1);
  const [regenerating, setRegenerating] = useState(false);
  const [regenerationProgress, setRegenerationProgress] = useState(0);
  const [sortOrder, setSortOrder] = useState<SortOrder>("newest");
  const [dateFrom, setDateFrom] = useState<string>("");
  const [dateTo, setDateTo] = useState<string>("");
  const [gridDensity, setGridDensity] = useState<GridDensity>("normal");
  const [, setTotalCount] = useState(0);
  const [stats, setStats] = useState<PhotoStats | null>(null);
  const [hasMore, setHasMore] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [nextOffset, setNextOffset] = useState(0); // 次に読み込むオフセット
  const scrollContainerRef = useRef<HTMLDivElement>(null);

  const INITIAL_BATCH_SIZE = 100; // 初回読み込み件数
  const BATCH_SIZE = 50; // 追加読み込み件数

  /**
   * Requests preview thumbnail generation for specified photos.
   * 
   * Previews are low-quality 64x64 thumbnails generated for fast initial display.
   * This is called for visible photos to provide immediate visual feedback.
   * 
   * @param photoIds - Array of photo IDs to generate previews for
   */
  const requestPreviewsForPhotos = useCallback(async (photoIds: number[]) => {
    if (photoIds.length === 0) return;

    try {
      await invoke("generate_previews", { photoIds });
    } catch (err) {
      console.error("Failed to request preview generation:", err);
    }
  }, []);

  /**
   * Requests standard quality thumbnail generation for specified photos.
   * 
   * Standard thumbnails are 200x200 high-quality images generated in the background.
   * This is typically called after previews are displayed, with a slight delay
   * to prioritize preview generation.
   * 
   * @param photoIds - Array of photo IDs to generate thumbnails for
   */
  const requestThumbnailsForPhotos = useCallback(async (photoIds: number[]) => {
    if (photoIds.length === 0) return;

    try {
      await invoke("generate_thumbnails", { photoIds });
    } catch (err) {
      console.error("Failed to request thumbnail generation:", err);
    }
  }, []);

  useEffect(() => {
    loadStats();

    // Listen for preview generation events
    const unlistenPreviewPromise = listen<{ photo_id: number; preview_path: string }>(
      'preview-generated',
      (event) => {
        const { photo_id, preview_path } = event.payload;

        // Update the photo in state
        setPhotos(prevPhotos =>
          prevPhotos.map(photo =>
            photo.id === photo_id
              ? { ...photo, preview_path }
              : photo
          )
        );
      }
    );

    // Listen for thumbnail generation events
    const unlistenThumbnailPromise = listen<{ photo_id: number; thumbnail_path: string }>(
      'thumbnail-generated',
      (event) => {
        const { photo_id, thumbnail_path } = event.payload;

        // Update the photo in state
        setPhotos(prevPhotos =>
          prevPhotos.map(photo =>
            photo.id === photo_id
              ? { ...photo, thumbnail_path }
              : photo
          )
        );

        // Update stats to reflect new thumbnail count
        loadStats();
      }
    );

    return () => {
      unlistenPreviewPromise.then(fn => fn());
      unlistenThumbnailPromise.then(fn => fn());
    };
  }, []);

  const loadStats = async () => {
    try {
      const photoStats = await invoke<PhotoStats>("get_photo_stats");
      setStats(photoStats);
      setTotalCount(photoStats.total_count);
    } catch (err) {
      console.error("Failed to get photo stats:", err);
    }
  };

  const loadInitialPhotos = useCallback(async () => {
    try {
      setLoading(true);
      setError(null);
      const response = await invoke<PhotosResponse>("get_photos", {
        limit: INITIAL_BATCH_SIZE,
        offset: 0,
      });
      console.log("Loaded initial photos:", response);
      console.log("Photo IDs:", response.photos.map(p => ({ id: p.id, filename: p.filename })));

      // 重複チェック
      const ids = response.photos.map(p => p.id);
      const uniqueIds = new Set(ids);
      if (ids.length !== uniqueIds.size) {
        console.error("⚠️ DUPLICATE IDs DETECTED!", {
          total: ids.length,
          unique: uniqueIds.size,
          duplicates: ids.filter((id, index) => ids.indexOf(id) !== index)
        });
      }

      setPhotos(response.photos);
      setNextOffset(INITIAL_BATCH_SIZE); // 次のオフセットを設定
      setHasMore(response.has_more);

      // Request previews for photos without preview_path
      const photosNeedingPreview = response.photos
        .filter(p => !p.preview_path)
        .map(p => p.id);
      if (photosNeedingPreview.length > 0) {
        requestPreviewsForPhotos(photosNeedingPreview);
      }

      // Request thumbnails for photos without thumbnail_path (background)
      const photosNeedingThumbnail = response.photos
        .filter(p => !p.thumbnail_path)
        .map(p => p.id);
      if (photosNeedingThumbnail.length > 0) {
        // Delay thumbnail generation to prioritize previews
        setTimeout(() => {
          requestThumbnailsForPhotos(photosNeedingThumbnail);
        }, 1000);
      }
    } catch (err) {
      console.error("Failed to load photos:", err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [requestPreviewsForPhotos, requestThumbnailsForPhotos]);

  useEffect(() => {
    loadInitialPhotos();
  }, [loadInitialPhotos]);

  const loadMorePhotos = useCallback(async () => {
    if (loadingMore || !hasMore) {
      console.log('loadMorePhotos: skipped', { loadingMore, hasMore });
      return;
    }

    console.log('loadMorePhotos: starting', { nextOffset, batchSize: BATCH_SIZE });

    try {
      setLoadingMore(true);
      const response = await invoke<PhotosResponse>("get_photos", {
        limit: BATCH_SIZE,
        offset: nextOffset,
      });
      console.log("Loaded more photos:", response);
      console.log("Additional Photo IDs:", response.photos.map(p => ({ id: p.id, filename: p.filename })));

      setPhotos(prev => [...prev, ...response.photos]);
      setNextOffset(prev => prev + BATCH_SIZE); // 次のオフセットを更新
      setHasMore(response.has_more);

      // Request previews for newly loaded photos
      const photosNeedingPreview = response.photos
        .filter(p => !p.preview_path)
        .map(p => p.id);
      if (photosNeedingPreview.length > 0) {
        requestPreviewsForPhotos(photosNeedingPreview);
      }

      // Request thumbnails for newly loaded photos (background)
      const photosNeedingThumbnail = response.photos
        .filter(p => !p.thumbnail_path)
        .map(p => p.id);
      if (photosNeedingThumbnail.length > 0) {
        setTimeout(() => {
          requestThumbnailsForPhotos(photosNeedingThumbnail);
        }, 1000);
      }
    } catch (err) {
      console.error("Failed to load more photos:", err);
      toast.error("追加の写真の読み込みに失敗しました");
    } finally {
      setLoadingMore(false);
    }
  }, [nextOffset, loadingMore, hasMore, BATCH_SIZE, requestPreviewsForPhotos, requestThumbnailsForPhotos]);

  const loadPhotos = async () => {
    setPhotos([]);
    setNextOffset(0); // オフセットをリセット
    setHasMore(true);
    await loadInitialPhotos();
    await loadStats();
  };

  const regenerateThumbnails = async () => {
    try {
      setRegenerating(true);
      setRegenerationProgress(0);

      // プログレスのシミュレーション（実際の進捗は取得できないため）
      const progressInterval = setInterval(() => {
        setRegenerationProgress(prev => {
          if (prev >= 90) return prev;
          return prev + 10;
        });
      }, 500);

      const count = await invoke<number>("regenerate_all_thumbnails");

      clearInterval(progressInterval);
      setRegenerationProgress(100);

      toast.success(`${count} 個のサムネイルを生成しました`);

      // Reload photos to show thumbnails
      await loadPhotos();
    } catch (err) {
      console.error("Failed to regenerate thumbnails:", err);
      toast.error(`サムネイル生成エラー: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setRegenerating(false);
      setRegenerationProgress(0);
    }
  };

  const getImageSrc = (photo: PhotoSummary): string | null => {
    // 標準サムネイル優先、なければプレビューサムネイルを使用
    const path = photo.thumbnail_path || photo.preview_path;
    if (path) {
      const src = convertFileSrc(path);
      console.log("Image path:", path, "-> converted:", src);
      return src;
    }
    return null;
  };

  const handlePhotoClick = (photo: PhotoSummary, index: number) => {
    setSelectedPhoto(photo);
    setSelectedPhotoIndex(index);
  };

  const handleNavigate = (direction: 'prev' | 'next') => {
    const currentIndex = selectedPhotoIndex;
    let newIndex = direction === 'prev' ? currentIndex - 1 : currentIndex + 1;

    if (newIndex >= 0 && newIndex < filteredAndSortedPhotos.length) {
      setSelectedPhotoIndex(newIndex);
      setSelectedPhoto(filteredAndSortedPhotos[newIndex]);
    }
  };

  const handleCloseModal = () => {
    setSelectedPhoto(null);
    setSelectedPhotoIndex(-1);
  };

  // フィルター・ソート処理
  const filteredAndSortedPhotos = useMemo(() => {
    let filtered = [...photos];

    // 日付フィルター
    if (dateFrom) {
      const fromDate = new Date(dateFrom);
      fromDate.setHours(0, 0, 0, 0);
      filtered = filtered.filter(photo => new Date(photo.taken_at) >= fromDate);
    }
    if (dateTo) {
      const toDate = new Date(dateTo);
      toDate.setHours(23, 59, 59, 999);
      filtered = filtered.filter(photo => new Date(photo.taken_at) <= toDate);
    }

    // ソート
    filtered.sort((a, b) => {
      switch (sortOrder) {
        case "newest":
          return new Date(b.taken_at).getTime() - new Date(a.taken_at).getTime();
        case "oldest":
          return new Date(a.taken_at).getTime() - new Date(b.taken_at).getTime();
        case "filename":
          return a.filename.localeCompare(b.filename);
        default:
          return 0;
      }
    });

    return filtered;
  }, [photos, dateFrom, dateTo, sortOrder]);

  // グリッド密度に応じたクラス
  const getGridColumns = () => {
    switch (gridDensity) {
      case "compact":
        return "grid-cols-3 md:grid-cols-4 lg:grid-cols-6 xl:grid-cols-8";
      case "normal":
        return "grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5";
      case "comfortable":
        return "grid-cols-2 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4";
      default:
        return "grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5";
    }
  };

  const formatFileSize = (bytes: number): string => {
    if (bytes === 0) return "0 B";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${(bytes / Math.pow(k, i)).toFixed(1)} ${sizes[i]}`;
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
      <div className="flex flex-col items-center justify-center h-64 gap-4">
        <div className="text-center space-y-2">
          <div className="text-lg font-semibold text-destructive">写真の読み込みに失敗しました</div>
          <div className="text-sm text-muted-foreground max-w-md">
            {error}
          </div>
          <div className="text-sm text-muted-foreground">
            以下を確認してください：
          </div>
          <ul className="text-sm text-muted-foreground text-left list-disc list-inside">
            <li>VRChat写真フォルダのパスが正しく設定されているか</li>
            <li>データベースファイルにアクセスできるか</li>
            <li>ログモニタリングが開始されているか</li>
          </ul>
        </div>
        <Button onClick={loadPhotos} variant="outline">
          再試行
        </Button>
      </div>
    );
  }

  if (photos.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center h-[calc(100vh-200px)] gap-6">
        <div className="w-24 h-24 rounded-full bg-muted flex items-center justify-center">
          <ImageIcon className="w-12 h-12 text-muted-foreground" />
        </div>
        <div className="text-center space-y-3 max-w-md">
          <div className="text-2xl font-semibold">写真が見つかりません</div>
          <div className="text-sm text-muted-foreground">
            VRChatで撮影した写真がまだデータベースに登録されていません。
          </div>
          <div className="text-sm text-muted-foreground">
            以下を確認してください：
          </div>
          <ul className="text-sm text-muted-foreground text-left list-disc list-inside space-y-1">
            <li>VRChat写真フォルダのパスが正しく設定されているか</li>
            <li>ログモニタリングが有効になっているか</li>
            <li>VRChatでスクリーンショットを撮影済みか</li>
          </ul>
        </div>
        <div className="flex gap-2">
          <Button onClick={loadPhotos} variant="outline">
            再読み込み
          </Button>
          <Button variant="default" asChild>
            <a href="#" onClick={(e) => {
              e.preventDefault();
              // 設定画面への遷移はApp.tsxで実装
              window.dispatchEvent(new CustomEvent('navigate-to-settings'));
            }}>
              <SettingsIcon className="mr-2 h-4 w-4" />
              設定を開く
            </a>
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-[calc(100vh-73px)]">
      {/* 左サイドバー */}
      <aside className="w-80 border-r bg-background">
        <ScrollArea className="h-full">
          <div className="p-4 space-y-6">
            {/* 統計情報 */}
            <div>
              <h3 className="text-sm font-semibold mb-3 flex items-center gap-2">
                <TrendingUp className="h-4 w-4" />
                統計情報
              </h3>
              <div className="space-y-3">
                <Card>
                  <CardHeader className="pb-2">
                    <CardTitle className="text-sm font-medium text-muted-foreground">
                      総写真数
                    </CardTitle>
                  </CardHeader>
                  <CardContent>
                    <div className="text-2xl font-bold">{stats?.total_count ?? 0}</div>
                  </CardContent>
                </Card>

                <Card>
                  <CardHeader className="pb-2">
                    <CardTitle className="text-sm font-medium text-muted-foreground">
                      総容量
                    </CardTitle>
                  </CardHeader>
                  <CardContent>
                    <div className="text-2xl font-bold">{formatFileSize(stats?.total_size ?? 0)}</div>
                  </CardContent>
                </Card>

                <Card>
                  <CardHeader className="pb-2">
                    <CardTitle className="text-sm font-medium text-muted-foreground">
                      最近7日間
                    </CardTitle>
                  </CardHeader>
                  <CardContent>
                    <div className="text-2xl font-bold">{stats?.recent_count ?? 0} 枚</div>
                  </CardContent>
                </Card>

                <Card>
                  <CardHeader className="pb-2">
                    <CardTitle className="text-sm font-medium text-muted-foreground">
                      サムネイル
                    </CardTitle>
                  </CardHeader>
                  <CardContent>
                    <div className="text-2xl font-bold">
                      {stats?.thumbnail_count ?? 0} / {stats?.total_count ?? 0}
                    </div>
                  </CardContent>
                </Card>
              </div>
            </div>

            <Separator />

            {/* フィルター */}
            <div>
              <h3 className="text-sm font-semibold mb-3 flex items-center gap-2">
                <Calendar className="h-4 w-4" />
                日付フィルター
              </h3>
              <div className="space-y-3">
                <div>
                  <label className="text-xs text-muted-foreground mb-1 block">開始日</label>
                  <Input
                    type="date"
                    value={dateFrom}
                    onChange={(e) => setDateFrom(e.target.value)}
                    className="w-full"
                  />
                </div>
                <div>
                  <label className="text-xs text-muted-foreground mb-1 block">終了日</label>
                  <Input
                    type="date"
                    value={dateTo}
                    onChange={(e) => setDateTo(e.target.value)}
                    className="w-full"
                  />
                </div>
                {(dateFrom || dateTo) && (
                  <Button
                    variant="outline"
                    size="sm"
                    className="w-full"
                    onClick={() => {
                      setDateFrom("");
                      setDateTo("");
                    }}
                  >
                    フィルタークリア
                  </Button>
                )}
              </div>
            </div>

            <Separator />

            {/* ソート */}
            <div>
              <h3 className="text-sm font-semibold mb-3 flex items-center gap-2">
                <ArrowUpDown className="h-4 w-4" />
                並び替え
              </h3>
              <Select value={sortOrder} onValueChange={(value) => setSortOrder(value as SortOrder)}>
                <SelectTrigger className="w-full">
                  <SelectValue placeholder="並び替え" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="newest">新しい順</SelectItem>
                  <SelectItem value="oldest">古い順</SelectItem>
                  <SelectItem value="filename">ファイル名順</SelectItem>
                </SelectContent>
              </Select>
            </div>

            <Separator />

            {/* グリッド密度 */}
            <div>
              <h3 className="text-sm font-semibold mb-3 flex items-center gap-2">
                <Grid3x3 className="h-4 w-4" />
                グリッド密度
              </h3>
              <Select value={gridDensity} onValueChange={(value) => setGridDensity(value as GridDensity)}>
                <SelectTrigger className="w-full">
                  <SelectValue placeholder="密度を選択" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="compact">コンパクト</SelectItem>
                  <SelectItem value="normal">標準</SelectItem>
                  <SelectItem value="comfortable">ゆったり</SelectItem>
                </SelectContent>
              </Select>
            </div>

            <Separator />

            {/* サムネイル再生成 */}
            <div>
              <h3 className="text-sm font-semibold mb-3 flex items-center gap-2">
                <HardDrive className="h-4 w-4" />
                キャッシュ
              </h3>
              <Button
                onClick={regenerateThumbnails}
                disabled={regenerating}
                variant="outline"
                className="w-full"
              >
                {regenerating ? "生成中..." : "サムネイル再生成"}
              </Button>
            </div>
          </div>
        </ScrollArea>
      </aside>

      {/* メインコンテンツ */}
      <main className="flex-1 overflow-hidden">
        <div
          ref={scrollContainerRef}
          className="h-full overflow-y-auto"
          onScroll={(e) => {
            const { scrollTop, scrollHeight, clientHeight } = e.currentTarget;
            const distanceFromBottom = scrollHeight - scrollTop - clientHeight;

            // デバッグ用（最初の数回だけログ）
            if (Math.random() < 0.1) { // 10%の確率でログ
              console.log('Scroll event:', {
                scrollTop,
                scrollHeight,
                clientHeight,
                distanceFromBottom,
                shouldLoad: distanceFromBottom < 200
              });
            }

            // スクロール位置が底から200px以内なら追加読み込み
            if (distanceFromBottom < 200) {
              loadMorePhotos();
            }
          }}
        >
          <div className="p-6">
            {/* サムネイル生成中のプログレスバー */}
            {regenerating && (
              <div className="mb-6 p-4 bg-muted rounded-lg space-y-2">
                <div className="flex items-center justify-between text-sm">
                  <span className="font-medium">サムネイル生成中...</span>
                  <span className="text-muted-foreground">{regenerationProgress}%</span>
                </div>
                <Progress value={regenerationProgress} className="h-2" />
              </div>
            )}

            {/* ヘッダー */}
            <div className="mb-6">
              <h2 className="text-2xl font-bold">
                写真
                {filteredAndSortedPhotos.length !== photos.length && (
                  <span className="text-lg text-muted-foreground ml-2 font-normal">
                    (フィルタ中: {filteredAndSortedPhotos.length} 枚)
                  </span>
                )}
              </h2>
            </div>

            {/* 写真グリッド */}
            <div className={`grid ${getGridColumns()} gap-4`}>
              {filteredAndSortedPhotos.map((photo, index) => {
                const imageSrc = getImageSrc(photo);

                // デバッグ: 最初の10枚だけログ出力
                if (index < 10) {
                  console.log(`Photo ${index}:`, {
                    id: photo.id,
                    filename: photo.filename,
                    has_thumbnail: !!photo.thumbnail_path,
                    has_preview: !!photo.preview_path,
                    imageSrc: imageSrc?.substring(0, 100)
                  });
                }

                return (
                  <div
                    key={photo.id}
                    className="group relative aspect-square overflow-hidden rounded-lg bg-muted cursor-pointer transition-all hover:shadow-xl hover:shadow-primary/20 hover:scale-[1.02]"
                    onClick={() => handlePhotoClick(photo, index)}
                  >
                    {imageSrc ? (
                      <img
                        src={imageSrc}
                        alt={photo.filename}
                        className="w-full h-full object-cover group-hover:scale-110 transition-transform duration-300"
                        loading="lazy"
                        onError={(e) => {
                          console.error("Failed to load image:", photo.filepath, photo.thumbnail_path);
                          e.currentTarget.style.display = "none";
                        }}
                      />
                    ) : (
                      <div className="w-full h-full flex items-center justify-center bg-muted">
                        <ImageIcon className="h-12 w-12 text-muted-foreground/40" />
                      </div>
                    )}
                    <div className="absolute inset-0 bg-gradient-to-t from-black/70 via-black/20 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-300">
                      <div className="absolute bottom-0 left-0 right-0 p-3">
                        <div className="text-white text-sm truncate font-semibold mb-1">
                          {photo.filename}
                        </div>
                        <div className="text-white/90 text-xs">
                          {new Date(photo.taken_at).toLocaleDateString("ja-JP", {
                            year: "numeric",
                            month: "long",
                            day: "numeric",
                          })}
                        </div>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>

            {/* ローディング表示 */}
            {loadingMore && (
              <div className="flex justify-center items-center py-8">
                <div className="text-muted-foreground">読み込み中...</div>
              </div>
            )}

            {/* すべて読み込み済み */}
            {!hasMore && photos.length > 0 && (
              <div className="flex justify-center items-center py-8">
                <div className="text-muted-foreground text-sm">すべての写真を読み込みました</div>
              </div>
            )}
          </div>
        </div>
      </main>

      {selectedPhoto && (
        <PhotoDetailModal
          photo={selectedPhoto}
          onClose={handleCloseModal}
          onNavigate={handleNavigate}
          hasPrev={selectedPhotoIndex > 0}
          hasNext={selectedPhotoIndex < filteredAndSortedPhotos.length - 1}
        />
      )}
    </div>
  );
}
